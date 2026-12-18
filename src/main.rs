#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(target_os = "macos")]
mod fixture;
mod panel;
mod platform;
mod protocol;
mod sampler;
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

fn main() {
    let arg = env::args().nth(1);
    match arg.as_deref() {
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
        thread::spawn(move || {
            let _ = protocol::serve(io::stdin().lock(), io::stdout(), || {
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
    let home = env::var_os("CODEX_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|dir| dir.join(".codex")))
        .unwrap_or_default();
    platform::setup();
    platform::restore();
    READY.store(true, Ordering::Release);
    platform::wake();
    let zh = platform::chinese();
    let mut sampler = sampler::Sampler::new(home);
    let mut panel = panel::Panel::default();
    let mut view: Option<View> = None;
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
            {
                use std::os::unix::fs::MetadataExt;
                let (Ok(a), Ok(b)) = (exe.metadata(), owner.metadata()) else {
                    break;
                };
                if (a.dev(), a.ino()) != (b.dev(), b.ino()) {
                    break;
                }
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
                    if view.as_ref() != Some(&v) {
                        platform::display(&v, zh);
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
                if fraction > 0. {
                    platform::trend(&sampler.trend.frame(now, reduced));
                }
                platform::present(fraction);
            }
            _ => break,
        }
    }
}
