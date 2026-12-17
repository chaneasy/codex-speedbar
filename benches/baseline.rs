//! Reuse the exact JSONL input bytes from the archived baseline.
#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/common/data.rs"]
mod data;
use common::{A, EPOCH, Fixture};
use data::data;
use speedbar::{Log, Monitor, Reader, Snapshot, motion::icon, replay, view::View};
use std::{
    fs,
    hint::black_box,
    io::Write,
    time::{Duration, Instant},
};
fn report(name: &str, n: usize, elapsed: Duration, bytes: usize) {
    let ns = elapsed.as_secs_f64() * 1e9 / n as f64;
    print!("Benchmark{name} {n} {ns:.2} ns/op");
    if bytes != 0 {
        print!(" {:.2} MB/s", bytes as f64 * 1000. / ns);
    }
    println!();
}
fn measure(name: &str, bytes: usize, mut op: impl FnMut()) {
    op();
    let mut n = 0;
    let mut batch = 1;
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(500) {
        for _ in 0..batch {
            op();
        }
        n += batch;
        batch = (batch * 2).min(65536);
    }
    report(name, n, start.elapsed(), bytes);
}
fn verify(s: Snapshot) {
    assert_eq!(
        (s.samples, s.history.completed, s.output),
        (1024, 1024, 102400)
    );
    assert!(!s.unavailable && !s.catching_up && !s.partial);
    black_box(s);
}
fn main() {
    if cfg!(debug_assertions) && !std::env::args().any(|arg| arg == "--bench") {
        return;
    }
    let main = data("main");
    let updates = data("updates");
    for _ in 0..5 {
        for (scenario, expected) in [
            ("NoSelection", 0),
            ("Unchanged", 1),
            ("WithChild", 2),
            ("Append", 1),
        ] {
            let f = Fixture::new(&main);
            let mut m = Monitor::new(f.home());
            match scenario {
                "NoSelection" => f.clear(),
                "WithChild" => f.child(&data("child")),
                _ => (),
            }
            let snap = m.poll(EPOCH + 3000);
            assert_eq!(snap.samples, expected, "{snap:?}");
            assert_eq!(snap.no_selection, expected == 0);
            if scenario == "Append" {
                let mut file = fs::OpenOptions::new().append(true).open(&f.path).unwrap();
                let mut elapsed = Duration::ZERO;
                let mut rows = updates.split_inclusive(|b| *b == b'\n');
                for i in 1..=4096 {
                    for _ in 0..2 {
                        file.write_all(rows.next().unwrap()).unwrap();
                    }
                    let now = EPOCH + i as i64 * 3000 + 2000;
                    let start = Instant::now();
                    let s = m.poll(now);
                    assert_eq!(s.samples, i + 1);
                    assert!(!s.partial && !s.catching_up && !s.unavailable);
                    black_box(s);
                    elapsed += start.elapsed();
                }
                report("Poll/Append", 4096, elapsed, 0);
            } else {
                measure(&format!("Poll/{scenario}"), 0, || {
                    let s = m.poll(EPOCH + 3000);
                    assert_eq!(s.samples, expected);
                    assert!(!s.partial && !s.unavailable && !s.catching_up);
                    assert_eq!(s.no_selection, expected == 0);
                    black_box(s);
                });
            }
        }
        let f = Fixture::new(&main);
        let log = |id: &str| {
            [Log {
                id: id.into(),
                path: f.path.clone(),
            }]
        };
        let files = log(A);
        let mut reader = Reader::default();
        measure("ReadUnchanged", 0, || {
            let s = reader.read(f.home(), &files, EPOCH + 3000);
            assert_eq!(s.samples, 1);
            black_box(s);
        });
        let files = log("a");
        let now = EPOCH + 1024 * 3000;
        for size in [0, 8192] {
            let file = data(&format!("replay{size}"));
            fs::write(&f.path, &file).unwrap();
            measure(&format!("Replay/ToolBytes={size}/File"), file.len(), || {
                verify(Reader::default().read(f.home(), &files, now))
            });
            let lines = &file[memchr::memchr(b'\n', &file).unwrap() + 1..];
            measure(
                &format!("Replay/ToolBytes={size}/Memory"),
                lines.len(),
                || verify(replay(black_box(lines), now)),
            );
        }
        fs::write(&f.path, data("format")).unwrap();
        let s = Reader::default().read(f.home(), &files, EPOCH + 5100);
        assert!(s.live > 0. && s.history.completed == 1);
        measure("Format", 0, || {
            black_box(View::new(black_box(&s), true));
        });
        let mut ms = 0;
        measure("Icon", 0, || {
            black_box(icon(black_box(ms), true));
            ms += 33;
        });
    }
}
