use crate::{
    Log, Snapshot,
    event::Header,
    metrics::{Stream, Totals},
    selection::Identity,
};
use cap_std::fs::Dir;
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

const MAX_LINE: usize = 8 << 20;
const SCAN_BUDGET: usize = 32 << 20;

fn open_log(home: &Path, path: &Path) -> io::Result<File> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    let rel = path.strip_prefix(home).map_err(|_| invalid())?;
    let mut components = rel.components();
    let Some(Component::Normal(folder)) = components.next() else {
        return Err(invalid());
    };
    let name = components.as_path();
    if !home.is_absolute()
        || (folder != "sessions" && folder != "archived_sessions")
        || !name.components().all(|p| matches!(p, Component::Normal(_)))
        || !name
            .file_name()
            .and_then(|f| f.to_str())
            .is_some_and(|s| s.starts_with("rollout-") && s.ends_with(".jsonl"))
    {
        return Err(invalid());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let root = options.open(home.join(folder))?;
    if !root.metadata()?.is_dir() {
        return Err(invalid());
    }
    // All child components are resolved relative to this directory handle.
    let dir = Dir::from_std_file(root);
    if !dir.symlink_metadata(name)?.is_file() {
        return Err(invalid());
    }
    let file = dir.open(name)?.into_std();
    if !file.metadata()?.is_file() {
        return Err(invalid());
    }
    Ok(file)
}
struct Cursor {
    file: Identity,
    modified: SystemTime,
    offset: u64,
    stream: Option<Stream>,
    skipping: bool,
}
impl Cursor {
    fn line(&mut self, bytes: &[u8], log: &Log, root: bool, totals: &mut Totals) -> io::Result<()> {
        if let Some(stream) = &mut self.stream {
            if self.skipping || bytes.len() > MAX_LINE {
                stream.gap(totals);
            } else {
                stream.ingest(bytes, totals);
            }
        } else {
            if self.skipping || bytes.len() > MAX_LINE {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let h: Header = serde_json::from_slice(bytes)?;
            if h.r#type != "session_meta"
                || h.payload.id.is_empty()
                || !h.payload.id.eq_ignore_ascii_case(&log.id)
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.stream = Some(Stream::new(
                &log.id,
                root,
                h.timestamp.timestamp_millis(),
                h.payload.subagent_history_start_ordinal.unwrap_or(0),
                h.payload
                    .agent_path
                    .filter(|p| !p.is_empty())
                    .unwrap_or_else(|| "/root".into()),
            ));
        }
        self.skipping = false;
        Ok(())
    }
}
#[derive(Default)]
pub struct Reader {
    selected: String,
    files: HashMap<String, Cursor>,
    handles: HashMap<PathBuf, File>,
    home: PathBuf,
    totals: Totals,
    pub(crate) revision: u64,
    buffer: Vec<u8>,
    tail: Vec<u8>,
}
enum Progress {
    Ready,
    Replaced,
}
impl Reader {
    pub(crate) fn details(&self) -> std::sync::Arc<crate::requests::Details> {
        self.totals.details.clone()
    }
    fn reset(&mut self, id: &str) {
        self.revision = self.revision.wrapping_add(1);
        self.selected.clear();
        self.selected.push_str(id);
        self.totals = Totals::default();
        self.files.clear();
        self.handles.clear();
    }
    pub fn read(&mut self, home: &Path, logs: &[Log], now: i64) -> Snapshot {
        let Some(first) = logs.first() else {
            return Snapshot::unavailable();
        };
        if self.home != home
            || self.selected != first.id
            || logs
                .iter()
                .filter(|l| self.files.contains_key(&l.id))
                .count()
                != self.files.len()
        {
            self.reset(&first.id);
            self.home = home.to_path_buf();
        }
        let mut budget = SCAN_BUDGET;
        let mut missing = false;
        self.totals.snapshot.catching_up = false;
        for (i, log) in logs.iter().enumerate() {
            if budget == 0 {
                self.totals.snapshot.catching_up = true;
                break;
            }
            match self.consume(home, log, i == 0, &mut budget) {
                Ok(Progress::Replaced) => {
                    self.reset(&first.id);
                    return Snapshot {
                        catching_up: true,
                        ..Snapshot::default()
                    };
                }
                Err(_) if i == 0 => return Snapshot::unavailable(),
                Err(_) => missing = true,
                Ok(Progress::Ready) => (),
            }
        }
        let Some(root) = self.files.get(&first.id).and_then(|f| f.stream.as_ref()) else {
            return Snapshot::unavailable();
        };
        let mut result = root.live(self.totals.snapshot, now);
        result.partial |= missing;
        result
    }
    fn consume(
        &mut self,
        home: &Path,
        log: &Log,
        root: bool,
        budget: &mut usize,
    ) -> io::Result<Progress> {
        // Reuse verified file descriptors, never reopen a path without going
        // through the confined open above. Bound descriptor use for large trees.
        let mut temporary;
        let (f, stat, file) = if let Some(f) = self.handles.get_mut(&log.path) {
            let stat = log.path.symlink_metadata()?;
            if !stat.is_file() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            #[cfg(unix)]
            let file = Identity::metadata(&stat);
            #[cfg(windows)]
            let file = Identity::file(&File::open(&log.path)?)?;
            if Identity::file(f)? != file {
                return Ok(Progress::Replaced);
            }
            (f, stat, file)
        } else {
            let opened = open_log(home, &log.path)?;
            let file = Identity::file(&opened)?;
            let stat = opened.metadata()?;
            let f = if self.handles.len() < 16 {
                self.handles.entry(log.path.clone()).or_insert(opened)
            } else {
                temporary = opened;
                &mut temporary
            };
            (f, stat, file)
        };
        let modified = stat.modified()?;
        if !self.files.contains_key(&log.id) {
            self.files.insert(
                log.id.clone(),
                Cursor {
                    file,
                    modified,
                    offset: 0,
                    stream: None,
                    skipping: false,
                },
            );
        }
        let c = self.files.get_mut(&log.id).ok_or(io::ErrorKind::NotFound)?;
        if file != c.file
            || stat.len() < c.offset
            || (stat.len() == c.offset && modified != c.modified)
        {
            return Ok(Progress::Replaced);
        }
        c.modified = modified;
        if c.offset == stat.len() && c.stream.is_some() {
            return Ok(Progress::Ready);
        }
        f.seek(SeekFrom::Start(c.offset))?;
        self.buffer.resize(64 << 10, 0);
        self.tail.clear();
        let mut remaining = stat.len() - c.offset;
        while remaining > 0 {
            // Finish a started record even when the budget falls inside it. Only
            // commit complete lines, except when discarding a known oversize record.
            if *budget == 0 && self.tail.is_empty() {
                self.totals.snapshot.catching_up = true;
                break;
            }
            let want = remaining.min(self.buffer.len() as u64) as usize;
            let n = f.read(&mut self.buffer[..want])?;
            if n == 0 {
                return Ok(Progress::Replaced);
            }
            remaining -= n as u64;
            let bytes = &self.buffer[..n];
            let mut start = 0;
            for end in memchr::memchr_iter(b'\n', bytes) {
                let part = &bytes[start..=end];
                let size = self.tail.len() + part.len();
                if self.tail.is_empty() {
                    c.line(part, log, root, &mut self.totals)?;
                } else {
                    if size > MAX_LINE {
                        c.skipping = true;
                    } else {
                        self.tail.extend_from_slice(part);
                    }
                    c.line(&self.tail, log, root, &mut self.totals)?;
                    self.tail.clear();
                }
                c.offset += size as u64;
                *budget = budget.saturating_sub(size);
                start = end + 1;
                if *budget == 0 && c.offset < stat.len() {
                    self.totals.snapshot.catching_up = true;
                    return Ok(Progress::Ready);
                }
            }
            let rest = &bytes[start..];
            let size = self.tail.len() + rest.len();
            if c.skipping || size > MAX_LINE {
                c.skipping = true;
                c.offset += size as u64;
                *budget = budget.saturating_sub(size);
                self.tail.clear();
            } else {
                self.tail.extend_from_slice(rest);
            }
        }
        if self.tail.capacity() > 256 << 10 {
            self.tail = Vec::new();
        }
        if c.stream.is_none() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Progress::Ready)
    }
}
