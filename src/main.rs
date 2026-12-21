#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(target_os = "macos")]
mod fixture;
mod panel;
mod platform;
mod protocol;
mod sampler;
mod status;
mod trend;
use speedbar::{
    motion::{Motion, icon},
    view::View,
};
use std::{
    env, io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
const VERSION: &str = env!("CARGO_PKG_VERSION");
static READY: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
fn still_installed(exe: &std::path::Path, owner: &std::fs::File) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((exe.metadata(), owner.metadata()), (Ok(a), Ok(b)) if (a.dev(), a.ino()) == (b.dev(), b.ino()))
}

fn main() {
    let home = env::var_os("CODEX_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|dir| dir.join(".codex")))
        .unwrap_or_default();
    let arg = env::args().nth(1);
    match arg.as_deref() {
        Some("--editor-stdio") => {
            let zh = env::args().nth(2).as_deref() == Some("zh");
            let _ = status::editor(
                io::stdin().lock(),
                io::stdout().lock(),
                speedbar::Monitor::new(&home),
                zh,
            );
            return;
        }
        Some("--version") => {
            println!("{VERSION}");
            return;
        }
        Some("--self-test") => {
            #[cfg(target_os = "macos")]
            fixture::render();
            #[cfg(windows)]
            println!("{VERSION}");
            return;
        }
        _ => (),
    }
    let direct = arg.as_deref() == Some("--follow");
    let (tx, rx) = mpsc::channel();
    if !direct {
        let client_home = home.clone();
        thread::spawn(move || {
            let _ = protocol::serve(io::stdin().lock(), io::stdout(), &client_home, || {
                let _ = tx.send(true);
            });
            let _ = tx.send(false);
            if READY.load(Ordering::Acquire) {
                platform::wake();
            }
        });
        if rx.recv() != Ok(true) {
            return;
        }
    }
    // Waiting clients keep serving MCP without creating a window or sampler.
    #[cfg(unix)]
    let Ok(exe) = env::current_exe() else { return };
    #[cfg(unix)]
    let Ok(owner) = std::fs::File::open(&exe) else {
        return;
    };
    loop {
        #[cfg(unix)]
        let claimed = owner.try_lock().is_ok();
        #[cfg(windows)]
        let claimed = platform::claim();
        if claimed {
            break;
        }
        if direct || rx.recv_timeout(Duration::from_secs(2)) != Err(mpsc::RecvTimeoutError::Timeout)
        {
            return;
        }
    }
    // A waiting client can win the old inode's lock after an upgrade has
    // removed its bundle. Don't let AppKit start against a deleted executable.
    #[cfg(unix)]
    if !still_installed(&exe, &owner) {
        return;
    }
    platform::setup();
    platform::restore();
    READY.store(true, Ordering::Release);
    platform::wake();
    let zh = platform::chinese();
    let mut sampler = sampler::Sampler::new(home);
    let mut panel = panel::Panel::default();
    let mut view: Option<View> = None;
    let mut shown_session = None;
    let mut motion = Motion::default();
    let mut next_check = Instant::now();
    let mut reduced = false;
    let start = next_check;
    platform::icon(&icon(0, false));
    while rx.try_recv().is_err() {
        if Instant::now() >= next_check {
            next_check = Instant::now() + Duration::from_secs(3);
            reduced = platform::reduced();
            #[cfg(unix)]
            if !still_installed(&exe, &owner) {
                break;
            }
        }
        let pulse = view.as_ref().is_some_and(|v| v.live) && !reduced;
        let state = platform::tick(direct, motion.moving(), pulse);
        let now = Instant::now();
        if platform::save().is_err() {
            eprintln!("Speedbar could not save window position")
        }
        match state {
            0 => {
                panel.close();
                sampler.hide();
                motion = Motion::default();
                view = None;
                shown_session = None;
                platform::icon(&icon(0, false));
            }
            3 => motion.pause(now),
            1 | 2 => {
                let fraction = motion.update(now, state == 2, reduced);
                if fraction == 0. && state == 1 {
                    panel.close();
                }
                panel.events(&mut sampler);
                let mut changed = false;
                if let Some(s) = sampler.update(now, panel.needs_details()) {
                    let v = View::new(&s, zh);
                    if view.as_ref() != Some(&v) || shown_session != sampler.session {
                        shown_session.clone_from(&sampler.session);
                        platform::display(&v, zh, shown_session.as_deref());
                        view = Some(v);
                        changed = true;
                    }
                }
                if (state == 2 || fraction > 0.)
                    && let Some(v) = &view
                {
                    panel.refresh(&sampler, v, zh, changed);
                }
                let active = view.as_ref().is_some_and(|v| v.live) && !reduced;
                platform::icon(&icon(now.duration_since(start).as_millis() as u64, active));
                platform::trend(&sampler.trend.frame(now, reduced));
                platform::present(fraction);
            }
            _ => break,
        }
    }
}

#[cfg(all(test, unix))]
#[test]
fn stale_executable_cannot_take_over_after_an_upgrade() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("speedbar");
    let owner = std::fs::File::create(&exe).unwrap();
    assert!(still_installed(&exe, &owner));
    std::fs::remove_file(&exe).unwrap();
    assert!(!still_installed(&exe, &owner));
    let next = std::fs::File::create(&exe).unwrap();
    assert!(!still_installed(&exe, &owner));
    assert!(still_installed(&exe, &next));
}
