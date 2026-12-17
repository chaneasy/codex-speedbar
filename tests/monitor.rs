mod common;
use common::{A, CHILD, EPOCH, Fixture};
use serde_json::json;
use speedbar::{
    Log, Monitor, Reader, Snapshot,
    motion::{Motion, icon},
    replay,
    view::View,
};
use std::{
    fs,
    io::Write,
    time::{Duration, Instant},
};
fn line(t: i64, kind: &str, payload: serde_json::Value) -> String {
    let time = chrono::DateTime::from_timestamp_millis(EPOCH + t).unwrap();
    format!(
        "{}\n",
        json!({"timestamp":time,"type":kind,"payload":payload})
    )
}
fn header(id: &str) -> String {
    line(0, "session_meta", json!({"id":id}))
}
fn usage(id: &str, out: i64) -> String {
    line(
        2100,
        "token_usage_record",
        json!({"turn_id":"test","response_id":id,"usage":{"input_tokens":1000,"output_tokens":out,"cached_input_tokens":900}}),
    )
}
fn start() -> String {
    line(
        100,
        "event_msg",
        json!({"type":"task_started","turn_id":"test"}),
    )
}
fn main_log() -> String {
    header(A) + &start() + &usage("main", 100)
}
fn setup() -> (Fixture, Monitor) {
    let f = Fixture::new(main_log().as_bytes());
    let m = Monitor::new(f.home());
    (f, m)
}
#[test]
fn observes_wal_route_and_family_changes() {
    let (f, mut m) = setup();
    let first = m.poll(EPOCH + 3000);
    assert_eq!((first.output, first.live), (100, 50.));
    f.child((header(CHILD) + &start() + &usage("child", 75) + &usage("child", 75)).as_bytes());
    let both = m.poll(EPOCH + 3000);
    assert_eq!((both.output, both.live), (175, 50.));
    f.threads
        .execute("DELETE FROM thread_spawn_edges", [])
        .unwrap();
    assert_eq!(m.poll(EPOCH + 3000), first);
    f.clear();
    assert_eq!(m.poll(EPOCH + 3000), Snapshot::unselected());
    f.routes
        .execute("UPDATE settings SET value='\"b\"' WHERE scope='global'", [])
        .unwrap();
    assert!(m.poll(EPOCH).unavailable);
    fs::write(
        f.path.with_file_name("rollout-b.jsonl"),
        header("bbbbbbbb-1111-2222-3333-444444444444") + &usage("other", 33),
    )
    .unwrap();
    assert_eq!(m.poll(EPOCH + 3000).output, 33);
}
#[test]
fn rejects_remote_temporary_and_ambiguous_routes() {
    let (f, mut m) = setup();
    for suffix in [
        "?threadAccess=shared",
        "?hostId=remote",
        "?temporary-chat=true",
        "?hostId=local&hostId=local",
        "?%68ostId=remote",
        "#fragment",
        "/extra",
        "?bad=%xz",
    ] {
        f.routes
            .execute(
                "UPDATE settings SET value=? WHERE scope='electron-owner-atoms:a'",
                [json!(format!("/local/{A}{suffix}")).to_string()],
            )
            .unwrap();
        assert!(m.poll(EPOCH).no_selection, "{suffix}");
    }
}
#[test]
fn missing_index_never_creates_files() {
    let d = tempfile::tempdir().unwrap();
    assert!(Monitor::new(d.path()).poll(EPOCH).unavailable);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
}
#[test]
fn retries_partial_lines_and_rebuilds_truncated_or_replaced_logs() {
    let (f, mut m) = setup();
    assert_eq!(m.poll(EPOCH).samples, 1);
    let row = usage("next", 42);
    let mut w = fs::OpenOptions::new().append(true).open(&f.path).unwrap();
    w.write_all(&row.as_bytes()[..50]).unwrap();
    assert_eq!(m.poll(EPOCH).samples, 1);
    w.write_all(&row.as_bytes()[50..]).unwrap();
    drop(w);
    assert_eq!(m.poll(EPOCH).output, 142);
    fs::write(&f.path, main_log()).unwrap();
    assert!(m.poll(EPOCH).catching_up);
    assert_eq!(m.poll(EPOCH).output, 100);
    let temp = f.path.with_extension("tmp");
    fs::write(&temp, header(A) + &start() + &usage("new", 133)).unwrap();
    fs::rename(temp, &f.path).unwrap();
    assert!(m.poll(EPOCH).catching_up);
    assert_eq!(m.poll(EPOCH).output, 133);
}
#[test]
fn archived_log_keeps_counts_and_rejects_wrong_headers() {
    let (f, mut m) = setup();
    assert_eq!(m.poll(EPOCH).output, 100);
    let dir = f.home().join("archived_sessions");
    fs::create_dir_all(&dir).unwrap();
    let new = dir.join("rollout-archived.jsonl");
    fs::rename(&f.path, &new).unwrap();
    f.threads
        .execute(
            "UPDATE threads SET rollout_path=? WHERE id=?",
            [new.to_str().unwrap(), A],
        )
        .unwrap();
    assert_eq!(m.poll(EPOCH).output, 100);
    fs::write(&new, header(CHILD)).unwrap();
    assert!(m.poll(EPOCH).catching_up);
    assert!(m.poll(EPOCH).unavailable);
}
#[cfg(unix)]
#[test]
fn replaced_database_invalidates_cached_queries() {
    let (f, mut m) = setup();
    assert_eq!(m.poll(EPOCH).output, 100);
    let replacement = f.home().join("new.sqlite");
    let db = rusqlite::Connection::open(&replacement).unwrap();
    db.execute_batch("CREATE TABLE settings(scope TEXT,key TEXT,value TEXT)")
        .unwrap();
    drop(db);
    // Detach the old WAL files with their original database.
    let path = f.home().join(".codex-global-state.sqlite");
    for suffix in ["", "-shm", "-wal"] {
        let old = path.with_file_name(format!(".codex-global-state.sqlite{suffix}"));
        if old.exists() {
            fs::rename(&old, f.home().join(format!("old{suffix}"))).unwrap();
        }
    }
    fs::rename(replacement, path).unwrap();
    assert!(m.poll(EPOCH).no_selection);
}
#[cfg(unix)]
#[test]
fn rejects_paths_outside_session_tree_even_through_symlinks() {
    use std::os::unix::fs::symlink;
    let (f, mut m) = setup();
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("rollout-outside.jsonl");
    fs::write(&secret, main_log()).unwrap();
    let link = f.home().join("sessions/link");
    symlink(outside.path(), &link).unwrap();
    for p in [
        secret,
        link.join("rollout-outside.jsonl"),
        f.path.with_extension("zst"),
    ] {
        f.threads
            .execute(
                "UPDATE threads SET rollout_path=? WHERE id=?",
                [p.to_str().unwrap(), A],
            )
            .unwrap();
        assert!(m.poll(EPOCH).unavailable);
    }
}
#[test]
fn repeated_oversize_records_respect_budget_and_resume() {
    let mut data = header(A);
    data.push_str(&"x".repeat((32 << 20) + 70000));
    data.push('\n');
    data.push_str(&usage("ok", 13));
    let f = Fixture::new(data.as_bytes());
    let mut reader = Reader::default();
    let logs = [Log {
        id: A.into(),
        path: f.path.clone(),
    }];
    assert!(reader.read(f.home(), &logs, EPOCH).catching_up);
    let result = reader.read(f.home(), &logs, EPOCH);
    assert_eq!(result.output, 13);
    assert!(result.partial && !result.catching_up);
}
#[test]
fn projection_expires_and_never_becomes_a_measurement() {
    let input = start()
        + &usage("main", 100)
        + &line(
            3100,
            "response_item",
            json!({"type":"function_call_output"}),
        );
    let s = replay(input.as_bytes(), EPOCH + 4500);
    assert!(s.estimated && s.generating);
    assert_eq!(s.live, 50.);
    assert_eq!(s.output, 100);
    assert_eq!(s.history.completed, 0);
    assert_eq!(replay(input.as_bytes(), EPOCH + 303101).live, 0.);
}
#[test]
fn no_text_or_identifiers_in_accessibility_description() {
    let input = start()
        + &usage("PRIVATE_RESPONSE", 100)
        + &line(
            2200,
            "response_item",
            json!({"type":"message","text":"PRIVATE_TEXT"}),
        );
    let v = View::new(&replay(input.as_bytes(), EPOCH + 2600), false);
    assert!(!v.description(false).contains("PRIVATE"));
}
#[test]
fn reduced_motion_and_reversal_are_continuous() {
    let start = Instant::now();
    let mut d = Motion::default();
    d.update(start, true, false);
    let t = start + Duration::from_millis(70);
    let p = d.update(t, true, false);
    assert!(p > 0. && p < 1.);
    assert_eq!(p, d.update(t, false, false));
    assert_eq!(d.update(t, true, true), 1.);
    assert!(!d.moving());
    for ms in 0..960 {
        assert_eq!(icon(ms, true), icon(ms + 960, true));
        assert_eq!(icon(ms, false), icon(0, false));
    }
}
