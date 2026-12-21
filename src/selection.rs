//! Two read-only SQLite connections live only on the sampler thread.
use crate::{Reader, Snapshot};
use percent_encoding::percent_decode_str;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

#[derive(Debug)]
pub struct Log {
    pub id: String,
    pub path: PathBuf,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub name: Option<String>,
}
struct Family {
    session: Arc<Session>,
    logs: Vec<Log>,
}

// Older indexes may lack name. The separate title field can contain the prompt.
fn session_name(db: &Connection, id: &str) -> Option<String> {
    let raw: String = db
        .prepare_cached("SELECT substr(name,1,128) FROM threads WHERE id=?1")
        .ok()?
        .query_row([id], |r| r.get(0))
        .ok()?;
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}
#[derive(PartialEq, Eq, Clone, Copy)]
pub(crate) struct Identity(u64, u64);
#[cfg(unix)]
impl Identity {
    pub fn metadata(m: &fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self(m.dev(), m.ino())
    }
    pub fn file(f: &fs::File) -> io::Result<Self> {
        Ok(Self::metadata(&f.metadata()?))
    }
    fn database(path: &Path) -> io::Result<Self> {
        let m = path.symlink_metadata()?;
        if !m.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self::metadata(&m))
    }
}
#[cfg(windows)]
impl Identity {
    pub fn file(f: &fs::File) -> io::Result<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle remains open and info is writable for the whole call.
        if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(
            info.dwVolumeSerialNumber as u64,
            (info.nFileIndexHigh as u64) << 32 | info.nFileIndexLow as u64,
        ))
    }
    fn database(path: &Path) -> io::Result<Self> {
        if !path.symlink_metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Self::file(&fs::File::open(path)?)
    }
}

fn thread_id(id: &str) -> Option<String> {
    (id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        }))
    .then(|| id.to_ascii_lowercase())
}

fn local_route(raw: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let route = value.as_str().or_else(|| value.get("route")?.as_str())?;
    if route.contains('#') || route.contains(';') || route.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    for i in memchr::memchr_iter(b'%', route.as_bytes()) {
        if !route
            .as_bytes()
            .get(i + 1..i + 3)?
            .iter()
            .all(u8::is_ascii_hexdigit)
        {
            return None;
        }
    }
    let (path, query) = route.split_once('?').unwrap_or((route, ""));
    let decoded = percent_decode_str(path).decode_utf8().ok()?;
    let id = decoded.strip_prefix("/local/")?;
    let mut host = false;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        match percent_decode_str(k).decode_utf8().ok()?.as_ref() {
            "threadAccess" | "temporary-chat" => return None,
            "hostId" => {
                if host || percent_decode_str(v).decode_utf8().ok()? != "local" {
                    return None;
                }
                host = true;
            }
            _ => (),
        }
    }
    thread_id(id)
}

const ROUTE: &str = r#"SELECT route.value FROM settings AS owner JOIN settings AS route
 ON route.scope='electron-owner-atoms:' || json_extract(owner.value,'$')
 WHERE owner.scope='global' AND owner.key='electron-renderer-content-owner'
 AND route.key='desktop-last-route-v1'"#;
const FAMILY:&str="WITH RECURSIVE family(id) AS (
 VALUES(?1) UNION SELECT child_thread_id FROM thread_spawn_edges JOIN family ON parent_thread_id=family.id
 ) SELECT family.id,coalesce(threads.rollout_path,'') FROM family
 LEFT JOIN threads ON threads.id=family.id ORDER BY family.id<>?1, family.id";

struct Database<T> {
    file: Identity,
    db: Connection,
    cache: Option<(i64, T)>,
}
impl<T> Database<T> {
    fn check<'a>(slot: &'a mut Option<Self>, path: &Path) -> Option<(&'a mut Self, i64)> {
        let file = Identity::database(path).ok()?;
        if slot.as_ref().is_none_or(|s| s.file != file) {
            *slot = None;
            let path = path.parent()?.canonicalize().ok()?.join(path.file_name()?);
            let db = Connection::open_with_flags(
                &path,
                OpenFlags::SQLITE_OPEN_READ_ONLY
                    | OpenFlags::SQLITE_OPEN_NO_MUTEX
                    | OpenFlags::SQLITE_OPEN_NOFOLLOW,
            )
            .ok()?;
            db.busy_timeout(Duration::from_millis(50)).ok()?;
            if Identity::database(&path).ok()? != file {
                return None;
            }
            *slot = Some(Self {
                file,
                db,
                cache: None,
            });
        }
        let s = slot.as_mut()?;
        // data_version observes commits from other connections, including WAL commits.
        // Its value is only comparable on the same open connection.
        let version =
            s.db.prepare_cached("PRAGMA data_version")
                .ok()?
                .query_row([], |r| r.get(0))
                .ok()?;
        Some((s, version))
    }
}
#[derive(Default)]
struct Index {
    routes: Option<Database<Option<String>>>,
    threads: Option<Database<Family>>,
}
impl Index {
    fn selection(&mut self, path: &Path) -> Option<Option<&str>> {
        let (state, v) = Database::check(&mut self.routes, path)?;
        if state.cache.as_ref().is_none_or(|(old, _)| *old != v) {
            let raw: Option<String> = state
                .db
                .prepare_cached(ROUTE)
                .ok()?
                .query_row([], |r| r.get(0))
                .optional()
                .ok()?;
            state.cache = Some((v, raw.as_deref().and_then(local_route)));
        }
        Some(state.cache.as_ref()?.1.as_deref())
    }
    fn family(&mut self, path: &Path, id: &str) -> Option<&Family> {
        let (state, v) = Database::check(&mut self.threads, path)?;
        if state
            .cache
            .as_ref()
            .is_none_or(|(old, family)| *old != v || family.session.id != id)
        {
            let mut stmt = match state.db.prepare_cached(FAMILY) {
                Ok(q) => q,
                Err(_) => {
                    let exists: i64 = state
                        .db
                        .query_row(
                            "SELECT count(*) FROM sqlite_schema WHERE name='thread_spawn_edges'",
                            [],
                            |r| r.get(0),
                        )
                        .ok()?;
                    if exists != 0 {
                        return None;
                    }
                    state
                        .db
                        .prepare_cached("SELECT id,rollout_path FROM threads WHERE id=?1")
                        .ok()?
                }
            };
            let logs = stmt
                .query_map([id], |r| {
                    Ok(Log {
                        id: r.get(0)?,
                        path: PathBuf::from(r.get::<_, String>(1)?),
                    })
                })
                .ok()?
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            if logs
                .first()
                .is_none_or(|l| l.id != id || l.path.as_os_str().is_empty())
            {
                return None;
            }
            let session = Arc::new(Session {
                id: id.to_owned(),
                name: session_name(&state.db, id),
            });
            state.cache = Some((v, Family { session, logs }));
        }
        Some(&state.cache.as_ref()?.1)
    }
}

pub struct Monitor {
    home: PathBuf,
    routes: PathBuf,
    threads: PathBuf,
    index: Index,
    reader: Reader,
    active: bool,
}
impl Monitor {
    /// Call after a successful poll. Subsequent writes copy only if a panel holds this snapshot.
    pub fn details(&self) -> std::sync::Arc<crate::requests::Details> {
        self.reader.details()
    }
    /// Rebuilds can renumber requests even when the root log path stays unchanged.
    pub fn revision(&self) -> u64 {
        self.reader.revision
    }
    fn active_family(&self) -> Option<&Family> {
        if !self.active {
            return None;
        }
        Some(&self.index.threads.as_ref()?.cache.as_ref()?.1)
    }
    /// Validated root thread for the last poll, never a child or a stale route.
    pub fn active_session(&self) -> Option<Arc<Session>> {
        Some(Arc::clone(&self.active_family()?.session))
    }
    pub fn active_id(&self) -> Option<&str> {
        Some(&self.active_family()?.session.id)
    }
    pub fn active_path(&self) -> Option<&Path> {
        Some(&self.active_family()?.logs.first()?.path)
    }
    pub fn new(home: &Path) -> Self {
        Self {
            home: home.into(),
            routes: home.join(".codex-global-state.sqlite"),
            threads: home.join("state_5.sqlite"),
            index: Index::default(),
            reader: Reader::default(),
            active: false,
        }
    }
    pub fn poll(&mut self, now: i64) -> Snapshot {
        self.sample(now, None)
    }
    /// Select exactly the thread supplied by the requesting client. An invalid
    /// or missing thread must never fall back to the desktop or another client.
    pub fn poll_thread(&mut self, id: &str, now: i64) -> Snapshot {
        self.sample(now, Some(id))
    }
    fn sample(&mut self, now: i64, requested: Option<&str>) -> Snapshot {
        self.active = false;
        if let Some(s) = self.scan(now, requested) {
            return s;
        }
        // Discard failed handles so a repaired or replaced database can recover.
        self.index = Index::default();
        Snapshot::unavailable()
    }
    fn scan(&mut self, now: i64, requested: Option<&str>) -> Option<Snapshot> {
        if !self.home.is_absolute() {
            return None;
        }
        let selected = match requested {
            Some(id) => thread_id(id),
            None => self.index.selection(&self.routes)?.map(str::to_owned),
        };
        let Some(id) = selected else {
            return Some(Snapshot::unselected());
        };
        let family = self.index.family(&self.threads, &id)?;
        let snapshot = self.reader.read(&self.home, &family.logs, now);
        if requested.is_none() && self.index.selection(&self.routes)? != Some(&id) {
            return Some(Snapshot::unselected());
        }
        self.active = !snapshot.no_selection && !snapshot.unavailable;
        Some(snapshot)
    }
}
