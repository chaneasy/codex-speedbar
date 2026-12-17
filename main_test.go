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
	if v.cache != "54.0%" || v.total != "10243" || v.speed != "≈48.6" || v.mode != "Gen" || v.generation != "≈48.6 tok/s" || v.turn != "—" {
		t.Fatal(v)
	}
	s.Unavailable = true
	s.Samples = 0
	s.CacheUnknown = true
	if v := format(s, true); v.input != "—" || v.cache != "—" || v.status != "数据暂不可用" {
		t.Fatal(v)
	}
}
func TestCompactRate(t *testing.T) {
	for rate, want := range map[float64]string{
		0.02: "<0.1", 48.6: "≈48.6", 999.9: "≈999.9", 999.99: "≈1.0k",
		1234: "≈1.2k", 47400: "≈47.4k", 154000: "≈154k", 999999: "≈1.0M",
	} {
		v := format(Snapshot{LastTPS: &rate, LastAt: 1}, true)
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
	put(t, root, "a", mainSample())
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
	s.update(at(2700))
	if s.busy {
		t.Fatal("polled too early")
	}
}
