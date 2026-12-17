package main

import (
	"bytes"
	"encoding/json"
	"math"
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

func closeTo(x, y float64) bool { return math.Abs(x-y) < 1e-8 }
func single(t *testing.T, data string, now int) Snapshot {
	t.Helper()
	dir := t.TempDir()
	f := put(t, dir, "a", meta("a", "user")+data)
	return (&panel{}).read(dir, []logFile{{"a", f}}, at(now))
}
func toolResult(ms int) string {
	return record(ms, "response_item", obj{"type": "function_call_output"})
}
func TestLiveEstimateThenCorrection(t *testing.T) {
	dir := t.TempDir()
	a := &panel{}
	path := put(t, dir, "a", meta("a", "user")+start(1000)+usage(6000, "a", 1000, 950, 500, 300)+toolResult(16000))
	read := func(ms int) Snapshot { return a.read(dir, []logFile{{"a", path}}, at(ms)) }
	if s := read(17000); !s.Estimated || !closeTo(s.LiveTPS, 100.0/3) || s.Output != 500 || s.LastTPS == nil || *s.LastTPS != 100 {
		t.Fatal(s)
	}
	if s := read(19500); s.LiveTPS != 100 || format(s, true).speed != "≈100.0" {
		t.Fatal(s)
	}
	put(t, dir, "a", usage(20000, "b", 500, 400, 600, 20)+finish(20000, 19000, 1000))
	for ms, want := range map[int]float64{20000: 150, 21000: 100, 22000: 50, 23000: 0} {
		s := read(ms)
		if s.Estimated || s.LiveTPS != want || s.LastTPS == nil || *s.LastTPS != 150 || s.Previous.TPS == nil || !closeTo(*s.Previous.TPS, 1100.0/19) || s.Output != 1100 || s.Cached != 1350 {
			t.Fatal(ms, s)
		}
		v := format(s, true)
		if ms < 23000 && v.mode != "实时" {
			t.Fatal(v)
		}
		if ms == 23000 && (v.mode != "上轮" || v.speed != "57.9" || v.speed+" tok/s" != v.previous.values[0]) {
			t.Fatal(v)
		}
	}
}
func TestEstimateHistoryAndExpiry(t *testing.T) {
	s := &stream{thread: key("a"), model: key("m")}
	rows := []measurement{{s.thread, s.model, 9000, 10000, 100}, {s.thread, s.model, 6000, 9000, 600}, {s.thread, s.model, 5000, 6000, 100}, {s.thread, s.model, 4000, 5000, 1000}, {key("b"), key("n"), 3000, 4000, 1000}}
	for _, tc := range []struct {
		now   int64
		model string
		want  float64
	}{{10000, "m", 160}, {620000, "m", 300}, {620000, "n", 1000}, {620000, "p", 400}, {1810001, "m", 0}} {
		s.model = key(tc.model)
		got, ok := estimate(rows, s, tc.now)
		if got != tc.want || ok != (tc.want > 0) {
			t.Fatal(tc, got, ok)
		}
	}
	data := start(1) + usage(1001, "r", 90, 20, 50, 0) + toolResult(2000)
	for _, tc := range []struct {
		extra string
		now   int
	}{{"", 302001}, {record(3000, "event_msg", obj{"type": "turn_aborted", "turn_id": "t"}), 6000}} {
		if s := single(t, data+tc.extra, tc.now); s.Estimated || s.Generating || s.LiveTPS != 0 {
			t.Fatal(s)
		}
	}
}
func TestRequestTimingBounds(t *testing.T) {
	for _, tc := range []struct {
		from, to int
		want     float64
	}{{100, 100, 200}, {100, 500, 200}, {100, 1100, 100}, {100, 99, 0}, {100, 900101, 0}} {
		s := single(t, start(tc.from)+usage(tc.to, "r", 100, 0, 100, 40), tc.to+3000)
		if s.Output != 100 || (tc.want == 0) != (s.LastTPS == nil) || s.LastTPS != nil && *s.LastTPS != tc.want {
			t.Fatal(tc, s)
		}
	}
	if s := single(t, usage(1000, "x", 100, 80, 50, 0), 2000); s.LastTPS != nil || s.Output != 50 {
		t.Fatal(s)
	}
}
func TestLegacyDeltaAndModernSwitch(t *testing.T) {
	old := func(ms, i, o int) string {
		return record(ms, "event_msg", obj{"type": "token_count", "info": obj{"total_token_usage": obj{"input_tokens": i, "output_tokens": o, "cached_input_tokens": i / 2, "total_tokens": i + o}, "last_token_usage": obj{"input_tokens": 20, "output_tokens": 10, "cached_input_tokens": 5}}})
	}
	data := start(1) + old(1000, 500, 200) + old(1001, 500, 200) + old(2000, 600, 250) + old(3000, 20, 10) + usage(4000, "new", 50, 10, 70, 0) + old(4001, 300, 200)
	s := single(t, data, 8000)
	if s.Samples != 4 || s.Input != 190 || s.Output != 140 || s.Cached != 70 || s.Partial {
		t.Fatal(s)
	}
}
func TestIncrementalLargeWriteAndArchive(t *testing.T) {
	dir := t.TempDir()
	file := put(t, dir, "a", mainSample())
	a := &panel{}
	read := func(ms int) Snapshot { return a.read(dir, []logFile{{"a", file}}, at(ms)) }
	read(2400)
	row := usage(5200, "r2", 20, 5, 80, 0)
	put(t, dir, "a", record(3200, "response_item", obj{"type": "function_call_output", "output": strings.Repeat("x", 3<<20)})+row[:70])
	if s := read(5000); s.Samples != 1 || s.Partial {
		t.Fatal(s)
	}
	put(t, dir, "a", row[70:])
	archived := filepath.Join(dir, "archived_sessions")
	if err := os.Mkdir(archived, 0700); err != nil {
		t.Fatal(err)
	}
	dst := filepath.Join(archived, filepath.Base(file))
	if err := os.Rename(file, dst); err != nil {
		t.Fatal(err)
	}
	file = dst
	if s := read(7000); s.Samples != 2 || s.Input != 1020 || s.LastTPS == nil || *s.LastTPS != 40 || s.Partial {
		t.Fatal(s)
	}
	if err := os.WriteFile(file, []byte(mainSample()), 0600); err != nil {
		t.Fatal(err)
	}
	if !read(7100).CatchingUp || read(7200).Samples != 1 {
		t.Fatal("did not rebuild truncated file")
	}
}
func TestInvalidSamplesAndOversize(t *testing.T) {
	s := single(t, strings.Repeat("x", maxLine+1)+"\n"+start(1000)+usage(5000, "bad", -1, 20, 40, 0)+usage(6000, "", 300, 20, 40, 0)+usage(7000, "badcache", 20, 50, 40, 0), 8000)
	if s.Input != 320 || !s.Partial || !s.CacheUnknown || format(s, false).cache != "6.7%" {
		t.Fatal(s)
	}
}
func TestNoBodyPathOrIdentifiersInResponse(t *testing.T) {
	dir := t.TempDir()
	path := put(t, dir, "secret-filename", mainSample()+"bad DO_NOT_RETURN\n")
	s := (&panel{}).read(dir, []logFile{{"a", path}}, at(4000))
	b, _ := json.Marshal(s)
	for _, secret := range []string{"DO_NOT_RETURN", "resp1", "secret-filename", dir, "thread_id"} {
		if bytes.Contains(b, []byte(secret)) {
			t.Fatal("leaked metadata")
		}
	}
}
