package main

import (
	"bytes"
	"encoding/json"
	"strings"
	"testing"
	"time"
)

func TestLifecycleOnly(t *testing.T) {
	var input, output bytes.Buffer
	send := func(id int, method string, p obj) {
		t.Helper()
		if err := json.NewEncoder(&input).Encode(obj{"id": id, "jsonrpc": "2.0", "method": method, "params": p}); err != nil {
			t.Fatal(err)
		}
	}
	send(0, "tools/list", nil)
	send(1, "initialize", obj{"protocolVersion": "2025-06-18", "clientInfo": obj{}, "capabilities": obj{}})
	for range 2 {
		input.WriteString(`{"jsonrpc":"2.0","method":"notifications/initialized"}` + "\n")
	}
	send(2, "tools/list", nil)
	send(3, "resources/list", nil)
	send(4, "resources/read", obj{"uri": "file:///secret"})
	send(5, "tools/call", obj{"name": "speedbar_read"})
	send(6, "ping", nil)
	input.WriteString("broken\n")
	calls := 0
	serve(&input, &output, func() { calls++ })
	if calls != 1 || strings.Contains(output.String(), "secret") || strings.Contains(output.String(), "speedbar_read") {
		t.Fatal("unexpected lifecycle or result")
	}
	d := json.NewDecoder(&output)
	for i, code := range []int{-32000, 0, 0, 0, -32601, -32601, 0, -32700} {
		var v struct {
			ID     int
			Error  struct{ Code int }
			Result json.RawMessage
		}
		if e := d.Decode(&v); e != nil {
			t.Fatal(e)
		}
		if v.Error.Code != code || (i != 7 && v.ID != i) {
			t.Fatalf("%d: %+v", i, v)
		}
		if i == 2 && string(v.Result) != `{"tools":[]}` {
			t.Fatal("unexpected tools")
		}
		if i == 3 && string(v.Result) != `{"resources":[]}` {
			t.Fatal("unexpected resources")
		}
	}
}
func TestLabels(t *testing.T) {
	initial := format(Snapshot{}, true)
	if initial.mode != "等待测速" || initial.speed != "—" || initial.cache != "—" {
		t.Fatal(initial)
	}
	rate := 48.6
	s := Snapshot{LastTPS: &rate, LastAt: 1, Input: 10000, Output: 243, Cached: 5400}
	v := format(s, false)
	if v.cache != "54.0%" || v.session.tokens[2] != "10.24K" || v.speed != "48.6" || v.mode != "Last" || v.previous.values[1] != "—" || v.previous.values[0] != "—" {
		t.Fatal(v)
	}
	s.Unavailable = true
	s.Samples = 0
	s.CacheUnknown = true
	if v := format(s, true); v.session.tokens[0] != "—" || v.cache != "—" || v.status != "数据暂不可用" {
		t.Fatal(v)
	}
}
func TestTokenCounts(t *testing.T) {
	for _, tc := range []struct {
		in, out              int64
		input, output, total string
	}{
		{0, 0, "0", "0", "0"},
		{999, 1, "999", "1", "1K"},
		{999_000, 1_000, "999K", "1K", "1M"},
		{999_994, 1, "999.99K", "1", "1M"},
		{10_000, 1_100, "10K", "1.1K", "11.1K"},
		{10_000_000, 5_000, "10M", "5K", "10.01M"},
		{12_608_556, 44_516, "12.61M", "44.52K", "12.65M"},
	} {
		for _, zh := range []bool{true, false} {
			v := format(Snapshot{Input: tc.in, Output: tc.out}, zh)
			if v.session.tokens[0] != tc.input || v.session.tokens[1] != tc.output || v.session.tokens[2] != tc.total {
				t.Errorf("%d + %d (zh=%t): %s + %s = %s", tc.in, tc.out, zh, v.session.tokens[0], v.session.tokens[1], v.session.tokens[2])
			}
		}
	}
}

func TestLiveIcon(t *testing.T) {
	rate := 48.6
	still := [3]float64{6, 10, 14}
	for _, zh := range []bool{true, false} {
		for _, estimated := range []bool{true, false} {
			v := format(Snapshot{LiveTPS: rate, Estimated: estimated}, zh)
			frames := map[[3]float64]bool{}
			for ms := int64(0); ms < 960; ms += 80 {
				frames[v.iconBars(ms, false)] = true
				if v.iconBars(ms, true) != still {
					t.Fatal("reduced motion must suppress animation")
				}
			}
			if len(frames) != 12 || v.iconBars(0, false) != v.iconBars(960, false) {
				t.Fatal("expected a continuous loop at a constant rate")
			}
		}
		for _, s := range []Snapshot{
			{}, {Generating: true}, {NoSelection: true}, {Unavailable: true},
			{LiveTPS: rate, CatchingUp: true}, {LastTPS: &rate, LastAt: 1},
			{Previous: completedTurn{At: 1, TPS: &rate}},
		} {
			if v := format(s, zh); v.live || v.iconBars(400, false) != still {
				t.Fatalf("unexpected motion in %s", v.mode)
			}
		}
	}
}

func TestLiveIconInterpolatesAcrossLoop(t *testing.T) {
	v := view{live: true}
	for ms := int64(0); ms < 960; ms += 80 {
		a, b := v.iconBars(ms, false), v.iconBars(ms+80, false)
		mid := v.iconBars(ms+40, false)
		for i := range mid {
			if mid[i] != (a[i]+b[i])/2 {
				t.Fatalf("bar %d at %d ms: %v -> %v -> %v", i, ms+40, a, mid, b)
			}
		}
	}
}

func TestDisplayViewRefresh(t *testing.T) {
	// Simulate an in-flight scan without starting a disk read.
	s := sampler{state: &panel{}, busy: true, pending: make(chan Snapshot, 1), next: at(500)}
	if got := s.displayView(epoch, false); got != format(Snapshot{}, false) {
		t.Fatal(got)
	}
	sample := Snapshot{LiveTPS: 42, Input: 1000, Cached: 750}
	s.pending <- sample
	for _, zh := range []bool{false, false, true} {
		if got := s.displayView(at(16), zh); got != format(sample, zh) {
			t.Fatal(got)
		}
	}
	s.hidden, s.busy = true, true
	if got := s.displayView(at(32), true); got != format(Snapshot{NoSelection: true}, true) {
		t.Fatal("stale values after hiding", got)
	}
}

func TestCompactRate(t *testing.T) {
	for rate, want := range map[float64]string{
		0.02: "<0.1", 48.6: "≈48.6", 999.9: "≈999.9", 999.99: "≈1.0k",
		1234: "≈1.2k", 47400: "≈47.4k", 154000: "≈154k", 999999: "≈1.0M",
	} {
		v := format(Snapshot{LiveTPS: rate, Estimated: true}, true)
		if v.speed != want {
			t.Errorf("%v: got %q, want %q", rate, v.speed, want)
		}
	}
}
func TestNoEmptyConnectionStart(t *testing.T) {
	var out bytes.Buffer
	serve(strings.NewReader(""), &out, func() { t.Fatal("must not start on probe") })
	if out.Len() != 0 {
		t.Fatal("unexpected output")
	}
}
func TestSingleInFlight(t *testing.T) {
	root := t.TempDir()
	fixture(t, root)
	s := sampler{home: root}
	s.update(epoch)
	deadline := time.Now().Add(3 * time.Second)
	for s.busy && time.Now().Before(deadline) {
		time.Sleep(time.Millisecond)
		s.update(epoch)
	}
	if s.busy || s.current.Samples != 1 || s.current.Input != 1000 {
		t.Fatal(s.current)
	}
	s.update(at(499))
	if s.busy {
		t.Fatal("polled too early")
	}
}

func TestAccessibleReadings(t *testing.T) {
	sample := Snapshot{LiveTPS: 52.3, Estimated: true, Input: 1000, Cached: 942, Output: 50}
	for zh, want := range map[bool][]string{
		true:  {"实时 ≈52.3 tok/s", "缓存命中 94.2%", "上一轮", "整轮", "输出 Token 50"},
		false: {"Live ≈52.3 tok/s", "Cache hit 94.2%", "Last turn", "Session", "Output tokens 50"},
	} {
		got := format(sample, zh).description(zh)
		for _, label := range want {
			if !strings.Contains(got, label) {
				t.Fatalf("missing %q in %q", label, got)
			}
		}
		if strings.Contains(format(Snapshot{}, zh).description(zh), "— tok/s") {
			t.Fatal("unit with missing rate")
		}
	}
}
