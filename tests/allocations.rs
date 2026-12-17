//! Separate from timing. This counts Rust heap requests on the test thread,
//! excluding allocations from system SQLite, native drawing, and other threads.
mod common;
#[path = "../tests/common/data.rs"]
mod data;
use common::{A, EPOCH, Fixture};
use data::data;
use speedbar::{Log, Monitor, Reader, Snapshot, motion::icon, replay, view::View};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    fs,
    hint::black_box,
    io::Write,
};

struct Counting;
thread_local! {static TOTAL: Cell<(usize,usize)> = const { Cell::new((0,0)) };}
#[global_allocator]
static ALLOCATOR: Counting = Counting;
// SAFETY: every pointer/layout pair is forwarded unchanged to the system
// allocator. Updating a const-initialized TLS cell requires no allocation.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        TOTAL.with(|c| {
            let (n, bytes) = c.get();
            c.set((n + 1, bytes + layout.size()))
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
fn count<T>(name: &str, n: usize, mut op: impl FnMut() -> T) {
    TOTAL.set((0, 0));
    for _ in 0..n {
        black_box(op());
    }
    let (calls, bytes) = TOTAL.get();
    println!(
        "Alloc/{name} {:.2} B/op {:.2} allocs/op",
        bytes as f64 / n as f64,
        calls as f64 / n as f64
    );
}
#[test]
#[ignore = "run separately with cargo test --release --test allocations -- --ignored --nocapture"]
fn rust_heap_requests() {
    let f = Fixture::new(&data("main"));
    let mut m = Monitor::new(f.home());
    let now = EPOCH + 3000;
    assert_eq!(m.poll(now).samples, 1);
    count("Poll/Unchanged", 100, || m.poll(now));
    let logs = [Log {
        id: A.into(),
        path: f.path.clone(),
    }];
    let mut r = Reader::default();
    r.read(f.home(), &logs, now);
    count("ReadUnchanged", 100, || r.read(f.home(), &logs, now));
    let updates = data("updates");
    let mut rows = updates.split_inclusive(|b| *b == b'\n');
    let mut file = fs::OpenOptions::new().append(true).open(&f.path).unwrap();
    let mut i = 0;
    count("Poll/Append", 4096, || {
        i += 1;
        for _ in 0..2 {
            file.write_all(rows.next().unwrap()).unwrap();
        }
        let s = m.poll(EPOCH + i * 3000 + 2000);
        assert_eq!(s.samples, i as usize + 1);
        s
    });
    f.child(&data("child"));
    assert_eq!(m.poll(now).samples, 4098);
    count("Poll/WithChild", 100, || m.poll(now));
    f.clear();
    assert!(m.poll(now).no_selection);
    count("Poll/NoSelection", 100, || m.poll(now));
    let check = |s: Snapshot| {
        assert_eq!(s.history.completed, 1024);
        s
    };
    let logs = [Log {
        id: "a".into(),
        path: f.path.clone(),
    }];
    for size in [0, 8192] {
        let bytes = data(&format!("replay{size}"));
        fs::write(&f.path, &bytes).unwrap();
        let lines = &bytes[memchr::memchr(b'\n', &bytes).unwrap() + 1..];
        count(&format!("Replay/ToolBytes={size}/File"), 5, || {
            check(Reader::default().read(f.home(), &logs, EPOCH + 3072000))
        });
        count(&format!("Replay/ToolBytes={size}/Memory"), 5, || {
            check(replay(lines, EPOCH + 3072000))
        });
    }
    fs::write(&f.path, data("format")).unwrap();
    let s = Reader::default().read(f.home(), &logs, EPOCH + 5100);
    black_box(View::new(&s, true));
    count("Format", 100, || View::new(&s, true));
    count("Icon", 100, || icon(black_box(123), true));
}
