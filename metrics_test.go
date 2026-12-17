package main

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

var epoch = time.Date(2025, 1, 1, 0, 0, 0, 0, time.UTC)

func at(ms int) time.Time { return epoch.Add(time.Duration(ms) * time.Millisecond) }
func record(ms int, kind string, p obj) string {
	b, err := json.Marshal(obj{"timestamp": at(ms), "type": kind, "payload": p})
	if err != nil {
		panic(err)
	}
	return string(b) + "\n"
}
func meta(id, source string) string {
	return record(0, "session_meta", obj{"id": id, "originator": "Codex Desktop", "thread_source": source, "base_instructions": "DO_NOT_RETURN"})
}
func start(ms int) string {
	return record(ms, "event_msg", obj{"type": "task_started", "turn_id": "t"})
}
func item(kind string, from, to int) string {
	return record(to, "event_msg", obj{"type": "item_completed", "turn_id": "t", "started_at_ms": at(from).UnixMilli(), "completed_at_ms": at(to).UnixMilli(), "item": obj{"type": kind, "text": "DO_NOT_RETURN"}})
}
func usage(ms int, id string, i, c, o, r int) string {
	return record(ms, "token_usage_record", obj{"turn_id": "t", "response_id": id, "usage": obj{"input_tokens": i, "cached_input_tokens": c, "output_tokens": o, "reasoning_output_tokens": r}, "thread_token_usage": obj{"total_tokens": 99999999}})
}
func put(t *testing.T, home, file, data string) string {
	t.Helper()
	p := filepath.Join(home, "sessions", "2025", "01", "01", "rollout-"+file+".jsonl")
	if err := os.MkdirAll(filepath.Dir(p), 0700); err != nil {
		t.Fatal(err)
	}
	f, err := os.OpenFile(p, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0600)
	if err != nil {
		t.Fatal(err)
	}
	if _, err = f.WriteString(data); err != nil {
		t.Fatal(err)
	}
	if err = f.Close(); err != nil {
		t.Fatal(err)
	}
	return p
}
func mainSample() string {
	return meta("a", "user") + start(1) + item("Reasoning", 100, 1300) + item("AgentMessage", 1300, 2100) + usage(2200, "resp1", 1000, 900, 100, 60)
}
func TestGenerationTimeIncludesReasoningOnce(t *testing.T) {
	dir := t.TempDir()
	put(t, dir, "a", mainSample()+record(10200, "event_msg", obj{"type": "task_complete", "duration_ms": 10200, "turn_id": "t"}))
	s := newPanel(epoch).poll(dir, at(11000))
	if s.LastTPS == nil || *s.LastTPS != 50 || s.LastAt != at(2100).UnixMilli() || s.Input != 1000 || s.Output != 100 || s.Partial || s.Unavailable {
		t.Fatalf("%+v", s)
	}
}
func TestAllProjectsSubagentsDuplicatesAndIDE(t *testing.T) {
	dir := t.TempDir()
	put(t, dir, "a", mainSample())
	put(t, dir, "a-copy", mainSample())
	put(t, dir, "b", meta("b", "subagent")+start(400)+item("AgentMessage", 700, 3700)+usage(3800, "resp2", 9000, 4500, 60, 0)+usage(3850, "resp2", 9000, 4500, 60, 0))
	put(t, dir, "c", strings.ReplaceAll(strings.ReplaceAll(mainSample(), "Codex Desktop", "codex_cli_rs"), "resp1", "cli"))
	put(t, dir, "d", strings.ReplaceAll(strings.ReplaceAll(mainSample(), "Codex Desktop", "codex_vscode"), "resp1", "ide"))
	a := newPanel(epoch)
	for range 2 {
		s := a.poll(dir, at(4000))
		if s.Input != 10000 || s.Cached != 5400 || s.Output != 160 || s.Samples != 2 || s.LastTPS == nil || *s.LastTPS != 20 {
			t.Fatalf("%+v", s)
		}
	}
}
func TestOnlyCompleteReliableWindows(t *testing.T) {
	message := item("AgentMessage", 10, 1010)
	for name, events := range map[string]string{
		"no timing": "", "missing reasoning": message + usage(1200, "r", 100, 10, 50, 20),
		"zero": item("AgentMessage", 100, 100), "backwards": item("AgentMessage", 101, 100),
		"overlap tool": item("Reasoning", 1, 3) + item("CommandExecution", 3, 9) + message,
		"tool args":    message + record(1011, "response_item", obj{"type": "function_call"}),
		"ambiguous":    message + item("AgentMessage", 1100, 1190),
		"pending":      record(3, "event_msg", obj{"type": "item_started", "item": obj{"type": "Reasoning"}, "started_at_ms": at(1).UnixMilli()}) + message,
		"cancelled":    message + record(1020, "event_msg", obj{"type": "turn_aborted", "turn_id": "t"}),
	} {
		t.Run(name, func(t *testing.T) {
			dir := t.TempDir()
			put(t, dir, "a", meta("a", "user")+start(1)+events+usage(1300, "r", 100, 10, 50, 0))
			s := newPanel(epoch).poll(dir, at(2000))
			if s.LastTPS != nil {
				t.Fatal("misleading speed", *s.LastTPS)
			}
		})
	}
}
func TestZeroDurationItemsAreNotAClock(t *testing.T) {
	for _, tc := range []struct {
		name                  string
		reasonEnd, messageEnd int
	}{
		{"two instant events five milliseconds apart", 100, 105},
		{"instant reasoning", 100, 1105},
		{"instant message", 104, 105},
	} {
		t.Run(tc.name, func(t *testing.T) {
			dir := t.TempDir()
			put(t, dir, "a", meta("a", "user")+start(1)+
				item("Reasoning", 100, tc.reasonEnd)+item("AgentMessage", 105, tc.messageEnd)+usage(1200, "bad", 1000, 990, 200, 40))
			a := newPanel(epoch)
			s := a.poll(dir, at(1300))
			if s.LastTPS != nil || s.LastAt != 0 || s.Input != 1000 || s.Cached != 990 || s.Output != 200 || s.Samples != 1 {
				t.Fatalf("invalid timing should affect speed only: %+v", s)
			}
			if v := format(s, true); v.speed != "—" || v.status != "本次计时不足" {
				t.Fatal(v)
			}
			put(t, dir, "a", item("AgentMessage", 1500, 2500)+usage(2600, "good", 50, 10, 35, 0))
			s = a.poll(dir, at(2700))
			if s.LastTPS == nil || *s.LastTPS != 35 || format(s, false).status != "After completion" {
				t.Fatal(s)
			}
			put(t, dir, "a", item("AgentMessage", 3000, 3000)+usage(3050, "again", 50, 0, 10, 0))
			s = a.poll(dir, at(3200))
			if s.LastTPS == nil || *s.LastTPS != 35 || s.LastAt != at(2500).UnixMilli() || s.Output != 245 || format(s, true).status != "本次计时不足，保留上次均速" {
				t.Fatal(s)
			}
		})
	}
}

func TestPanelBoundaryAndResume(t *testing.T) {
	dir := t.TempDir()
	put(t, dir, "a", mainSample())
	early := newPanel(epoch)
	late := newPanel(at(1000))
	early.poll(dir, at(2300))
	l := late.poll(dir, at(2300))
	if !l.Boundary || l.Input != 0 || l.LastTPS != nil {
		t.Fatal(l)
	}
	put(t, dir, "a", item("AgentMessage", 3000, 4000)+usage(4100, "resp2", 500, 0, 10, 0))
	e := early.poll(dir, at(10000))
	l = late.poll(dir, at(10000))
	if e.Input != 1500 || l.Input != 500 || l.CacheUnknown || l.Cached != 0 || l.LastTPS == nil || *l.LastTPS != 10 {
		t.Fatal(e, l)
	}
}
func TestIncrementalLargeWriteAndArchive(t *testing.T) {
	dir := t.TempDir()
	file := put(t, dir, "a", mainSample())
	a := newPanel(epoch)
	a.poll(dir, at(2400))
	row := usage(5200, "r2", 20, 5, 80, 0)
	put(t, dir, "a", record(2401, "response_item", obj{"type": "function_call_output", "output": strings.Repeat("x", 3<<20)})+item("AgentMessage", 3000, 5000)+row[:70])
	if s := a.poll(dir, at(5000)); s.Samples != 1 || s.Partial {
		t.Fatal(s)
	}
	put(t, dir, "a", row[70:])
	archived := filepath.Join(dir, "archived_sessions")
	if e := os.Mkdir(archived, 0700); e != nil {
		t.Fatal(e)
	}
	if e := os.Rename(file, filepath.Join(archived, filepath.Base(file))); e != nil {
		t.Fatal(e)
	}
	s := a.poll(dir, at(7000))
	if s.Samples != 2 || s.Input != 1020 || s.LastTPS == nil || *s.LastTPS != 40 || s.Partial {
		t.Fatal(s)
	}
}
func TestReplayAndOversize(t *testing.T) {
	dir := t.TempDir()
	a := newPanel(at(1000))
	old := record(1, "response_item", obj{"type": "message", "text": strings.Repeat("x", 1024)})
	file := put(t, dir, "a", meta("a", "user")+strings.Repeat(old, 1100)+start(2000)+item("AgentMessage", 2500, 3500)+usage(3500, "first", 100, 80, 50, 0))
	s := a.poll(dir, at(4000))
	if s.Samples != 1 || s.LastTPS == nil || *s.LastTPS != 50 {
		t.Fatal(s)
	}
	if e := os.WriteFile(file, []byte(mainSample()), 0600); e != nil {
		t.Fatal(e)
	}
	a.poll(dir, at(4500))
	put(t, dir, "a", strings.Repeat("x", maxLine+100)+"\n"+start(5000)+item("AgentMessage", 6000, 8000)+usage(8200, "r3", 40, 8, 70, 0))
	s = a.poll(dir, at(9000))
	if !s.Partial || s.Input != 140 || s.LastTPS == nil || *s.LastTPS != 35 {
		t.Fatal(s)
	}
}
func TestMissingDirectoryAndSymlinks(t *testing.T) {
	dir := t.TempDir()
	a := newPanel(epoch)
	if !a.poll(dir, epoch).Unavailable {
		t.Fatal("missing sessions")
	}
	file := put(t, dir, "a", mainSample())
	if e := os.Symlink(file, filepath.Join(filepath.Dir(file), "rollout-other.jsonl")); e != nil {
		t.Log("symlinks unavailable")
	}
	s := a.poll(dir, at(3000))
	if s.Unavailable || len(a.files) != 1 {
		t.Fatal(s)
	}
}
func TestMissingInvalidOrLegacyUsage(t *testing.T) {
	dir := t.TempDir()
	a := newPanel(epoch)
	put(t, dir, "a", meta("a", "user")+start(1)+record(100, "event_msg", obj{"type": "token_count"}))
	if s := a.poll(dir, at(4100)); !s.Partial || s.Input != 0 {
		t.Fatal(s)
	}
	put(t, dir, "a", usage(5000, "bad", -1, 20, 40, 0)+usage(6000, "", 300, 20, 40, 0)+usage(7000, "badcache", 20, 50, 40, 0))
	s := a.poll(dir, at(8000))
	if s.Input != 20 || !s.Partial || !s.CacheUnknown {
		t.Fatal(s)
	}
}
func TestNoBodyPathOrIdentifiersInResponse(t *testing.T) {
	dir := t.TempDir()
	put(t, dir, "secret-filename", mainSample()+"bad DO_NOT_RETURN\n")
	s := newPanel(epoch).poll(dir, at(4000))
	b, _ := json.Marshal(s)
	for _, secret := range []string{"DO_NOT_RETURN", "resp1", "secret-filename", dir, "thread_id"} {
		if bytes.Contains(b, []byte(secret)) {
			t.Fatal("leaked metadata")
		}
	}
}
