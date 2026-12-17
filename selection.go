package main

import (
	"database/sql"
	"encoding/json"
	"errors"
	"io/fs"
	"net/url"
	"os"
	"path/filepath"
	"regexp"
	"strings"

	_ "modernc.org/sqlite"
)

// Use a fresh read-only handle per poll. Desktop can replace either database
// while the overlay is hidden. Immutable mode would miss live WAL changes.
func openState(home, name string) (*sql.DB, error) {
	if !filepath.IsAbs(home) {
		return nil, fs.ErrInvalid
	}
	path := filepath.Join(home, name)
	info, err := os.Lstat(path)
	if err != nil {
		return nil, err
	}
	if !info.Mode().IsRegular() {
		return nil, fs.ErrInvalid
	}
	path = filepath.ToSlash(path)
	if !strings.HasPrefix(path, "/") {
		path = "/" + path
	}
	uri := url.URL{Scheme: "file", Path: path, RawQuery: "mode=ro&_pragma=busy_timeout(50)"}
	return sql.Open("sqlite", uri.String())
}

var threadID = regexp.MustCompile(`(?i)^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$`)

// Both settings must come from one snapshot. Other accounts (including
// signed-out) may still have a perfectly valid, but stale, local route.
func selection(home string) (string, error) {
	db, err := openState(home, ".codex-global-state.sqlite")
	if err != nil {
		return "", err
	}
	defer db.Close()
	var raw string
	err = db.QueryRow(`SELECT route.value FROM settings AS owner JOIN settings AS route
 ON route.scope='electron-owner-atoms:' || json_extract(owner.value,'$')
 WHERE owner.scope='global' AND owner.key='electron-renderer-content-owner'
 AND route.key='desktop-last-route-v1'`).Scan(&raw)
	if errors.Is(err, sql.ErrNoRows) {
		return "", nil
	}
	if err != nil {
		return "", err
	}
	return localRoute(raw), nil
}

func localRoute(raw string) string {
	var value struct {
		Route string `json:"route"`
	}
	if json.Unmarshal([]byte(raw), &value) != nil && json.Unmarshal([]byte(raw), &value.Route) != nil {
		return ""
	}
	u, err := url.Parse(value.Route)
	if err != nil || u.IsAbs() || u.Host != "" || u.Fragment != "" || !strings.HasPrefix(u.Path, "/local/") {
		return ""
	}
	q, err := url.ParseQuery(u.RawQuery)
	if err != nil || q.Has("threadAccess") || q.Has("temporary-chat") || (q.Has("hostId") && (len(q["hostId"]) != 1 || q.Get("hostId") != "local")) {
		return ""
	}
	id := strings.TrimPrefix(u.Path, "/local/")
	if !threadID.MatchString(id) {
		return ""
	}
	return strings.ToLower(id)
}

type logFile struct{ id, path string }

// UNION (not UNION ALL) also bounds traversal if the index has a cycle.
func family(home, id string) ([]logFile, error) {
	db, err := openState(home, "state_5.sqlite")
	if err != nil {
		return nil, err
	}
	defer db.Close()
	rows, err := db.Query(`WITH RECURSIVE family(id) AS (
 VALUES(?) UNION SELECT child_thread_id FROM thread_spawn_edges JOIN family ON parent_thread_id=family.id
 ) SELECT family.id,coalesce(threads.rollout_path,'') FROM family
 LEFT JOIN threads ON threads.id=family.id ORDER BY family.id<>?, family.id`, id, id)
	if err != nil {
		// Older indices without a spawn table can still identify the selected log.
		var exists int
		if e := db.QueryRow("SELECT count(*) FROM sqlite_schema WHERE name='thread_spawn_edges'").Scan(&exists); e != nil || exists != 0 {
			return nil, err
		}
		rows, err = db.Query("SELECT id,rollout_path FROM threads WHERE id=?", id)
		if err != nil {
			return nil, err
		}
	}
	defer rows.Close()
	var files []logFile
	for rows.Next() {
		var f logFile
		if err := rows.Scan(&f.id, &f.path); err != nil {
			return nil, err
		}
		files = append(files, f)
	}
	if err := rows.Err(); err != nil {
		return nil, err
	}
	if len(files) == 0 || files[0].id != id || files[0].path == "" {
		return nil, fs.ErrNotExist
	}
	return files, nil
}
