use rusqlite::{Connection, params};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;
pub const A: &str = "aaaaaaaa-1111-2222-3333-444444444444";
pub const CHILD: &str = "cccccccc-1111-2222-3333-444444444444";
pub const EPOCH: i64 = 1_735_689_600_000;
pub struct Fixture {
    pub routes: Connection,
    pub threads: Connection,
    pub path: PathBuf,
    pub dir: TempDir,
}
impl Fixture {
    pub fn home(&self) -> &Path {
        self.dir.path()
    }
    pub fn new(main: &[u8]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let sessions = home.join("sessions/2025/01/01");
        fs::create_dir_all(&sessions).unwrap();
        let path = sessions.join("rollout-a.jsonl");
        fs::write(&path, main).unwrap();
        let routes = Connection::open(home.join(".codex-global-state.sqlite")).unwrap();
        routes.execute_batch(r#"PRAGMA journal_mode=WAL; CREATE TABLE settings(scope TEXT,key TEXT,value TEXT,PRIMARY KEY(scope,key)) WITHOUT ROWID;
 INSERT INTO settings VALUES ('global','electron-renderer-content-owner','"a"'), ('electron-owner-atoms:a','desktop-last-route-v1','{"route":"/local/aaaaaaaa-1111-2222-3333-444444444444","row":{}}'),('electron-owner-atoms:b','desktop-last-route-v1','"/local/bbbbbbbb-1111-2222-3333-444444444444"')"#).unwrap();
        let threads = Connection::open(home.join("state_5.sqlite")).unwrap();
        threads.execute_batch("PRAGMA journal_mode=WAL;CREATE TABLE threads(id TEXT PRIMARY KEY,rollout_path TEXT);CREATE TABLE thread_spawn_edges(parent_thread_id TEXT,child_thread_id TEXT PRIMARY KEY)").unwrap();
        threads
            .execute(
                "INSERT INTO threads VALUES (?1,?2), ('bbbbbbbb-1111-2222-3333-444444444444',?3)",
                params![A, path.to_str(), sessions.join("rollout-b.jsonl").to_str()],
            )
            .unwrap();
        Self {
            routes,
            threads,
            path,
            dir,
        }
    }
    pub fn child(&self, content: &[u8]) {
        let path = self.path.with_file_name("rollout-child.jsonl");
        fs::write(&path, content).unwrap();
        self.threads
            .execute(
                "INSERT INTO threads VALUES (?,?)",
                params![CHILD, path.to_str()],
            )
            .unwrap();
        self.threads
            .execute(
                "INSERT INTO thread_spawn_edges VALUES (?,?)",
                params![A, CHILD],
            )
            .unwrap();
    }
    pub fn clear(&self) {
        self.routes
            .execute(
                "UPDATE settings SET value='\"/\"' WHERE scope='electron-owner-atoms:a'",
                [],
            )
            .unwrap();
    }
}
