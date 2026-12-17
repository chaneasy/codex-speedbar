package main

import (
	"database/sql"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const (
	chatA = "aaaaaaaa-1111-2222-3333-444444444444"
	chatB = "bbbbbbbb-1111-2222-3333-444444444444"
	child = "cccccccc-1111-2222-3333-444444444444"
)

func execute(t *testing.T, db *sql.DB, q string, args ...any) {
	t.Helper()
	if _, err := db.Exec(q, args...); err != nil {
		t.Fatal(err)
	}
}
func fixture(t *testing.T, dir string) (*sql.DB, *sql.DB) {
	t.Helper()
	create := func(name string) *sql.DB {
		db, err := sql.Open("sqlite", filepath.Join(dir, name))
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { db.Close() })
		execute(t, db, "PRAGMA journal_mode=WAL")
		return db
	}
	routes := create(".codex-global-state.sqlite")
	execute(t, routes, `CREATE TABLE settings(scope TEXT,key TEXT,value TEXT,PRIMARY KEY(scope,key)) WITHOUT ROWID;
 INSERT INTO settings VALUES ('global','electron-renderer-content-owner','"a"')`)
	execute(t, routes, `INSERT INTO settings VALUES ('electron-owner-atoms:a','desktop-last-route-v1',?), ('electron-owner-atoms:b','desktop-last-route-v1',?)`, `{"route":"/local/`+chatA+`","row":{}}`, `"/local/`+chatB+`"`)
	db := create("state_5.sqlite")
	execute(t, db, `CREATE TABLE threads(id TEXT PRIMARY KEY,rollout_path TEXT);CREATE TABLE thread_spawn_edges(parent_thread_id TEXT,child_thread_id TEXT PRIMARY KEY)`)
	a := put(t, dir, "a", strings.Replace(mainSample(), meta("a", "user"), meta(chatA, "user"), 1))
	b := put(t, dir, "b", meta(chatB, "user")+start(1000)+usage(5000, "resp1", 400, 100, 120, 0))
	execute(t, db, "INSERT INTO threads VALUES (?,?),(?,?)", chatA, a, chatB, b)
	return routes, db
}

func TestSelectedThreadOnly(t *testing.T) {
	dir := t.TempDir()
	routes, _ := fixture(t, dir)
	a := &panel{}
	check := func(i, o int64, cache string, speed float64) {
		t.Helper()
		s := a.poll(dir, at(15000))
		if s.Input != i || s.Output != o || format(s, false).cache != cache || s.LastTPS == nil || *s.LastTPS != speed || s.Partial || s.Unavailable {
			t.Fatalf("%+v", s)
		}
	}
	check(1000, 100, "90.0%", 100000.0/2199)
	put(t, dir, "b", start(6000)+usage(7000, "extra", 600, 500, 60, 0))
	check(1000, 100, "90.0%", 100000.0/2199)
	execute(t, routes, `UPDATE settings SET value='"b"' WHERE scope='global'`)
	check(1000, 180, "60.0%", 60)
	execute(t, routes, `UPDATE settings SET value='"/"' WHERE scope='electron-owner-atoms:b'`)
	if s := a.poll(dir, at(15000)); !s.NoSelection || s.Input != 0 || s.LastTPS != nil || format(s, true).session.tokens[0] != "—" {
		t.Fatal(s)
	}
	execute(t, routes, `UPDATE settings SET value='"a"' WHERE scope='global'`)
	check(1000, 100, "90.0%", 100000.0/2199)
	a = &panel{}
	check(1000, 100, "90.0%", 100000.0/2199)
	execute(t, routes, "DELETE FROM settings WHERE scope='electron-owner-atoms:a'")
	if s := a.poll(dir, at(15000)); !s.NoSelection || s.Input != 0 {
		t.Fatal(s)
	}
}

func TestParallelChildAndCopiedHistory(t *testing.T) {
	dir := t.TempDir()
	_, db := fixture(t, dir)
	h := record(0, "session_meta", obj{"id": child, "subagent_history_start_ordinal": 4})
	copied := strings.Replace(usage(200, "inherited", 100, 0, 150, 0), "{", `{"ordinal":2,`, 1)
	path := put(t, dir, "child", h+copied+start(100)+usage(1100, "child", 500, 450, 60, 0)+usage(1100, "child", 500, 450, 60, 0)+toolResult(1200))
	execute(t, db, "INSERT INTO threads VALUES(?,?)", child, path)
	execute(t, db, "INSERT INTO thread_spawn_edges VALUES(?,?)", chatA, child)
	p := &panel{}
	s := p.poll(dir, at(3000))
	if s.Input != 1500 || s.Output != 160 || s.Samples != 2 || s.Cached != 1350 || !closeTo(s.LiveTPS, 100000.0/2199) || s.Estimated || s.LastAt != at(2200).UnixMilli() {
		t.Fatal(s)
	}
	execute(t, db, "DELETE FROM thread_spawn_edges")
	if s := p.poll(dir, at(5000)); s.Input != 1000 || s.Samples != 1 {
		t.Fatal(s)
	}
}

func TestFailClosed(t *testing.T) {
	dir := t.TempDir()
	p := &panel{}
	if s := p.poll(dir, epoch); !s.Unavailable {
		t.Fatal(s)
	}
	if entries, _ := os.ReadDir(dir); len(entries) > 0 {
		t.Fatal("created missing database")
	}
	_, db := fixture(t, dir)
	wrong := put(t, dir, "wrong", meta(chatB, "user")+usage(500, "x", 500, 0, 40, 0))
	outside := put(t, t.TempDir(), "outside", meta(chatA, "user")+usage(500, "y", 500, 0, 40, 0))
	bad := []string{wrong, outside, wrong + ".zst"}
	link := filepath.Join(filepath.Dir(wrong), "rollout-link.jsonl")
	if os.Symlink(outside, link) == nil {
		bad = append(bad, link)
	}
	for _, path := range bad {
		execute(t, db, "UPDATE threads SET rollout_path=? WHERE id=?", path, chatA)
		if s := p.poll(dir, at(7000)); !s.Unavailable || s.Input != 0 {
			t.Fatal(s)
		}
	}
}
func TestRouteParsing(t *testing.T) {
	if localRoute(`"/local/`+chatA+`?projectId=xyz&hostId=local"`) != chatA {
		t.Fatal("local route")
	}
	for _, r := range []string{"/", "/local/nope", "/c/" + chatA, "/local/" + chatA + "?hostId=remote", "/local/" + chatA + "?threadAccess=shared", "/local/" + chatA + "/extra", "/local/" + chatA + "?temporary-chat=true"} {
		if localRoute(`"`+r+`"`) != "" {
			t.Fatal(r)
		}
	}
}

func TestSwitchWithinAccountDoesNotCarryEstimates(t *testing.T) {
	dir := t.TempDir()
	routes, db := fixture(t, dir)
	p := &panel{}
	put(t, dir, "a", toolResult(3000))
	if s := p.poll(dir, at(6500)); !s.Estimated || s.LiveTPS == 0 {
		t.Fatal(s)
	}
	fresh := put(t, dir, "fresh", meta(chatB, "user")+start(4000))
	execute(t, db, "UPDATE threads SET rollout_path=? WHERE id=?", fresh, chatB)
	execute(t, routes, "UPDATE settings SET value=? WHERE scope='electron-owner-atoms:a'", `{"route":"/local/`+chatB+`"}`)
	if s := p.poll(dir, at(7000)); !s.Generating || s.Estimated || s.LiveTPS != 0 || s.Samples != 0 || s.LastTPS != nil || format(s, true).cache != "—" {
		t.Fatal(s)
	}
	put(t, dir, "fresh", usage(8000, "resp1", 200, 100, 400, 0))
	if s := p.poll(dir, at(8000)); s.LiveTPS != 100 || s.Output != 400 || s.Estimated || format(s, true).speed != "100.0" {
		t.Fatal(s)
	}
	execute(t, routes, "UPDATE settings SET value=? WHERE scope='electron-owner-atoms:a'", `"/local/`+chatA+`"`)
	if s := p.poll(dir, at(9000)); !s.Estimated || s.Output != 100 || format(s, true).cache != "90.0%" {
		t.Fatal(s)
	}
}

func TestReadOnlyState(t *testing.T) {
	dir := t.TempDir()
	fixture(t, dir)
	db, err := openState(dir, "state_5.sqlite")
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	if _, err := db.Exec("CREATE TABLE forbidden(id)"); err == nil {
		t.Fatal("writable state handle")
	}
}

func TestTurnSectionsSwitchAndIgnoreChildTiming(t *testing.T) {
	dir := t.TempDir()
	routes, db := fixture(t, dir)
	put(t, dir, "a", finish(2500, 2499, 501))
	path := put(t, dir, "child", meta(child, "subagent")+start(100)+usage(3000, "child", 500, 450, 60, 0)+finish(3300, 3200, 300))
	execute(t, db, "INSERT INTO threads VALUES(?,?)", child, path)
	execute(t, db, "INSERT INTO thread_spawn_edges VALUES(?,?)", chatA, child)
	p := &panel{}
	poll := func() view { return format(p.poll(dir, at(10000)), false) }
	a := poll()
	if a.previous.tokens != [3]string{"1K", "100", "1.1K"} || a.session.tokens != [3]string{"1.5K", "160", "1.66K"} || a.session.values[1] != "1" || a.session.values[0] != "40.0 tok/s" {
		t.Fatal(a)
	}
	execute(t, routes, "UPDATE settings SET value=? WHERE scope='electron-owner-atoms:a'", `"/local/`+chatB+`"`)
	if b := poll(); b.previous.tokens[2] != "—" || b.session.tokens[2] != "520" || b.session.values[1] != "0" {
		t.Fatal(b)
	}
	execute(t, routes, "UPDATE settings SET value=? WHERE scope='electron-owner-atoms:a'", `"/local/`+chatA+`"`)
	if again := poll(); again != a {
		t.Fatal(again)
	}
}
