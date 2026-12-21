//! Narrow ABI shared by the native renderers. The main thread owns the window.
use crate::trend::{Frame, Point};
use serde::{Deserialize, Serialize};
use speedbar::{Session, motion::Stroke, view::View};
use std::{
    ffi::{CStr, CString, c_char, c_int},
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Placement {
    display: String,
    right: f64,
    top: f64,
}
#[repr(C)]
struct Position {
    display: [c_char; 64],
    right: f64,
    top: f64,
}
unsafe extern "C" {
    fn setupBar();
    fn wakeBar();
    fn tickBar(direct: c_int, moving: c_int, pulse: c_int) -> c_int;
    fn presentBar(fraction: f64);
    fn isChinese() -> c_int;
    fn reduceMotion() -> c_int;
    fn setIconBars(frame: *const Stroke);
    fn setTrend(points: *const Point, count: c_int, active: c_int, pulse: f64);
    fn showValues(
        fields: *const *const c_char,
        count: c_int,
        warn: c_int,
        live: c_int,
        description: *const c_char,
    );
    fn restorePosition(display: *const c_char, right: f64, top: f64);
    fn takePosition(result: *mut Position) -> c_int;
    fn takeLogChange() -> c_int;
    fn watchLog(path: *const c_char);
    #[cfg(target_os = "macos")]
    fn drawFixture(chinese: c_int, fraction: f64, dark: c_int, up: c_int);
    #[cfg(windows)]
    fn claimBar() -> c_int;
}
#[cfg(windows)]
pub fn claim() -> bool {
    unsafe { claimBar() != 0 }
}
pub fn setup() {
    unsafe { setupBar() }
}
pub fn wake() {
    unsafe { wakeBar() }
}
pub fn tick(direct: bool, moving: bool, pulse: bool) -> i32 {
    unsafe { tickBar(direct.into(), moving.into(), pulse.into()) }
}
pub fn present(value: f64) {
    unsafe { presentBar(value) }
}
pub fn chinese() -> bool {
    unsafe { isChinese() != 0 }
}
pub fn reduced() -> bool {
    unsafe { reduceMotion() != 0 }
}
pub fn changed() -> bool {
    unsafe { takeLogChange() != 0 }
}
pub fn watch(path: Option<&Path>) {
    let s = path
        .and_then(Path::to_str)
        .and_then(|s| CString::new(s).ok())
        .unwrap_or_default();
    unsafe { watchLog(s.as_ptr()) }
}
pub fn icon(frame: &[Stroke; 3]) {
    unsafe { setIconBars(frame.as_ptr()) }
}
#[cfg(target_os = "macos")]
pub fn fixture(zh: bool, value: f64, dark: bool, up: bool) {
    unsafe { drawFixture(zh.into(), value, dark.into(), up.into()) }
}
pub fn trend(frame: &Frame) {
    let points = frame.points();
    // Both native windows copy the slice before returning to the event loop.
    unsafe {
        setTrend(
            points.as_ptr(),
            points.len() as c_int,
            frame.active.into(),
            frame.pulse,
        )
    }
}
pub fn display(view: &View, zh: bool, session: Option<&Session>) {
    // Pointers are formed only after the last allocation. Both renderers copy
    // the strings synchronously, before the backing buffer goes out of scope.
    let name = session.and_then(|s| s.name.as_deref());
    let mut bytes = Vec::with_capacity(128 + name.map_or(0, str::len));
    let fields = &view.fields;
    let offsets = [
        fields[0].as_ref(),
        fields[1].as_ref(),
        fields[2].as_ref(),
        session.map_or("—", |s| s.id.as_str()),
        name.unwrap_or_else(|| match (session.is_some(), zh) {
            (false, true) if view.warning => "无法读取会话",
            (false, false) if view.warning => "Unable to read chat",
            (true, true) => "未命名会话",
            (true, false) => "Untitled chat",
            (false, true) => "未选择本地会话",
            (false, false) => "No local chat",
        }),
    ]
    .map(|s| {
        let pos = bytes.len();
        bytes.extend_from_slice(s.as_bytes());
        bytes.push(0);
        pos
    });
    let ptrs = offsets.map(|offset| bytes[offset..].as_ptr().cast());
    let mut description = view.description(zh);
    if let Some(name) = name {
        description.push_str(if zh {
            "，会话名称 "
        } else {
            ", Chat name "
        });
        description.push_str(name);
    }
    if let Some(session) = session {
        description.push_str(if zh { "，会话 ID " } else { ", Chat ID " });
        description.push_str(&session.id);
    }
    let description = CString::new(description).unwrap_or_default();
    unsafe {
        showValues(
            ptrs.as_ptr(),
            ptrs.len() as i32,
            view.warning.into(),
            view.live.into(),
            description.as_ptr(),
        )
    }
}
fn position_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let base = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support");
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("APPDATA")?);
    Some(base.join("Codex Speedbar/position.json"))
}
pub fn restore() {
    let Some(p) = position_path()
        .and_then(|path| fs::read(path).ok())
        .and_then(|data| serde_json::from_slice::<Placement>(&data).ok())
    else {
        return;
    };
    if !(0.0..=1e6).contains(&p.right) || !(0.0..=1e6).contains(&p.top) || p.display.is_empty() {
        return;
    }
    if let Ok(id) = CString::new(p.display) {
        unsafe { restorePosition(id.as_ptr(), p.right, p.top) }
    }
}
pub fn save() -> io::Result<()> {
    let mut p = Position {
        display: [0; 64],
        right: 0.,
        top: 0.,
    };
    if unsafe { takePosition(&mut p) } == 0 {
        return Ok(());
    }
    let Some(path) = position_path() else {
        return Ok(());
    };
    p.display[63] = 0;
    // SAFETY: the last byte above guarantees a terminator within the array.
    let display = unsafe { CStr::from_ptr(p.display.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    if display.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    }
    let bytes = serde_json::to_vec(&Placement {
        display,
        right: p.right,
        top: p.top,
    })?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(&tmp)?;
    let written = io::Write::write_all(&mut f, &bytes);
    drop(f);
    let result = written.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
