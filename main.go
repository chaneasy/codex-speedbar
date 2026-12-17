// Speedbar is a read-only stdio MCP server. It does not start a network listener.
package main

import (
	"bufio"
	_ "embed"
	"encoding/json"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"time"
)

//go:embed web/panel.html
var panelHTML string

const (
	version = "0.1.0-preview.1"
	uri     = "ui://codex-speedbar/panel.html"
	mime    = "text/html;profile=mcp-app"
)

type obj = map[string]any
type request struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id"`
	Method  string          `json:"method"`
	Params  json.RawMessage `json:"params"`
}
type server struct {
	home   string
	ready  bool
	panels map[string]*panel
}

var validKey = regexp.MustCompile(`^[a-f0-9]{32}$`)

func description() obj { return obj{"uri": uri, "name": "Codex Speedbar", "mimeType": mime} }
func tools() []obj {
	tool := func(name, title string, entry bool) obj {
		ui := obj{"visibility": []string{"app"}}
		meta := obj{"ui": ui, "openai/visibility": "private"}
		shape := obj{"type": "object", "properties": obj{}, "additionalProperties": false}
		if entry {
			ui["resourceUri"] = uri
			meta["openai/ui"] = obj{"entrypoints": []obj{{"type": "thread"}}}
		} else {
			shape["properties"] = obj{"panel": obj{"type": "string", "pattern": validKey.String()}, "close": obj{"type": "boolean"}}
			shape["required"] = []string{"panel"}
		}
		return obj{"name": name, "title": title, "description": title, "inputSchema": shape, "_meta": meta, "annotations": obj{"readOnlyHint": true, "destructiveHint": false, "openWorldHint": false}}
	}
	return []obj{tool("speedbar_open", "Codex Speedbar", true), tool("speedbar_read", "Speedbar panel snapshot", false)}
}
func (s *server) handle(r request, now time.Time) (any, int) {
	if r.Method == "ping" {
		return obj{}, 0
	}
	if r.Method == "initialize" {
		var p struct {
			ProtocolVersion          string
			ClientInfo, Capabilities obj
		}
		if json.Unmarshal(r.Params, &p) != nil || p.ProtocolVersion == "" || p.ClientInfo == nil || p.Capabilities == nil {
			return nil, -32602
		}
		switch p.ProtocolVersion {
		case "2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25":
		default:
			p.ProtocolVersion = "2025-11-25"
		}
		s.ready = true
		return obj{"protocolVersion": p.ProtocolVersion, "capabilities": obj{"tools": obj{}, "resources": obj{}}, "serverInfo": obj{"name": "codex-speedbar", "version": version}}, 0
	}
	if !s.ready {
		return nil, -32000
	}
	switch r.Method {
	case "tools/list":
		return obj{"tools": tools()}, 0
	case "resources/list":
		return obj{"resources": []obj{description()}}, 0
	case "resources/templates/list":
		return obj{"resourceTemplates": []any{}}, 0
	case "resources/read":
		var p struct{ URI string }
		if json.Unmarshal(r.Params, &p) != nil || p.URI != uri {
			return nil, -32602
		}
		a := description()
		a["text"] = panelHTML
		a["_meta"] = obj{"ui": obj{"prefersBorder": false, "csp": obj{"connectDomains": []string{}, "resourceDomains": []string{}, "frameDomains": []string{}}}}
		return obj{"contents": []obj{a}}, 0
	case "tools/call":
		var p struct {
			Name      string
			Arguments obj
		}
		if json.Unmarshal(r.Params, &p) != nil {
			return nil, -32602
		}
		reply := obj{"content": []any{}}
		if p.Name == "speedbar_open" && len(p.Arguments) == 0 {
			return reply, 0
		}
		if p.Name != "speedbar_read" {
			return nil, -32602
		}
		id, _ := p.Arguments["panel"].(string)
		if !validKey.MatchString(id) {
			return nil, -32602
		}
		for field, v := range p.Arguments {
			if field == "panel" {
				continue
			}
			if _, ok := v.(bool); field != "close" || !ok {
				return nil, -32602
			}
		}
		if p.Arguments["close"] == true {
			delete(s.panels, id)
			return reply, 0
		}
		if s.panels == nil {
			s.panels = make(map[string]*panel)
		}
		for k, a := range s.panels {
			if now.Sub(a.touched) > 24*time.Hour {
				delete(s.panels, k)
			}
		}
		a := s.panels[id]
		if a == nil {
			if len(s.panels) >= 64 {
				return nil, -32001
			}
			a = newPanel(now)
			s.panels[id] = a
		}
		reply["structuredContent"] = a.poll(s.home, now)
		return reply, 0
	default:
		return nil, -32601
	}
}
func (s *server) run(in io.Reader, out io.Writer) {
	scanner := bufio.NewScanner(in)
	scanner.Buffer(nil, 2<<20)
	enc := json.NewEncoder(out)
	for scanner.Scan() {
		var r request
		var result any
		var code int
		if json.Unmarshal(scanner.Bytes(), &r) != nil {
			r.ID = nil
			code = -32700
		} else if r.JSONRPC != "2.0" || r.Method == "" {
			code = -32600
		} else if len(r.ID) == 0 {
			continue
		} else {
			result, code = s.handle(r, time.Now())
		}
		msg := obj{"jsonrpc": "2.0", "id": r.ID}
		if code != 0 {
			msg["error"] = obj{"code": code, "message": map[int]string{-32700: "Invalid JSON", -32600: "Invalid request", -32601: "Unknown method", -32602: "Invalid parameters", -32000: "Initialize first", -32001: "Panel limit reached"}[code]}
		} else {
			msg["result"] = result
		}
		if enc.Encode(msg) != nil {
			return
		}
	}
}
func main() {
	home := os.Getenv("CODEX_HOME")
	if home == "" {
		if h, e := os.UserHomeDir(); e == nil {
			home = filepath.Join(h, ".codex")
		}
	}
	if !filepath.IsAbs(home) {
		home = ""
	}
	s := server{home: home}
	s.run(os.Stdin, os.Stdout)
}
