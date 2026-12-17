package main

import (
	"bytes"
	"encoding/json"
	"strings"
	"testing"
	"time"
)

func TestMCP(t *testing.T) {
	var input, output bytes.Buffer
	send := func(id int, method string, p obj) {
		json.NewEncoder(&input).Encode(obj{"id": id, "jsonrpc": "2.0", "method": method, "params": p})
	}
	send(0, "tools/list", nil)
	send(1, "initialize", obj{"protocolVersion": "2025-06-18", "clientInfo": obj{}, "capabilities": obj{}})
	input.WriteString(`{"jsonrpc":"2.0","method":"notifications/initialized"}` + "\n")
	send(2, "tools/list", nil)
	send(3, "resources/list", nil)
	send(4, "resources/read", obj{"uri": uri})
	send(5, "resources/read", obj{"uri": "file:///secret"})
	send(6, "tools/call", obj{"name": "speedbar_open"})
	id := strings.Repeat("1", 32)
	send(7, "tools/call", obj{"name": "speedbar_read", "arguments": obj{"panel": id, "path": "secret"}})
	send(8, "tools/call", obj{"name": "speedbar_read", "arguments": obj{"panel": id}})
	send(9, "tools/call", obj{"name": "speedbar_read", "arguments": obj{"panel": id, "close": true}})
	send(10, "bad", nil)
	input.WriteString("broken\n")
	home := t.TempDir()
	s := server{home: home}
	s.run(&input, &output)
	if len(s.panels) != 0 || strings.Contains(output.String(), "secret") || strings.Contains(output.String(), home) {
		t.Fatal("state/path leak")
	}
	d := json.NewDecoder(&output)
	for i, code := range []int{-32000, 0, 0, 0, 0, -32602, 0, -32602, 0, 0, -32601, -32700} {
		var v struct {
			ID     int
			Error  struct{ Code int }
			Result json.RawMessage
		}
		if e := d.Decode(&v); e != nil {
			t.Fatal(e)
		}
		if v.Error.Code != code || (i != 11 && v.ID != i) {
			t.Fatalf("%d: %+v", i, v)
		}
		b := string(v.Result)
		if i == 2 && (strings.Count(b, `"visibility":["app"]`) != 2 || !strings.Contains(b, `"type":"thread"`)) {
			t.Fatal(b)
		}
		if i == 4 && (!strings.Contains(b, "ui/initialize") || !strings.Contains(b, `"connectDomains":[]`)) {
			t.Fatal("invalid panel resource")
		}
		if i == 8 && !strings.Contains(b, `"unavailable":true`) {
			t.Fatal(b)
		}
	}
}
func TestBadInputDoesNotStartReader(t *testing.T) {
	s := server{ready: true}
	for _, args := range []obj{{}, {"panel": "../anything"}, {"panel": strings.Repeat("0", 32), "close": 5}} {
		p, _ := json.Marshal(obj{"name": "speedbar_read", "arguments": args})
		if _, code := s.handle(request{Method: "tools/call", Params: p}, time.Now()); code != -32602 || len(s.panels) > 0 {
			t.Fatal(args)
		}
	}
}
