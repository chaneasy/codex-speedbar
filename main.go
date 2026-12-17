// Codex Speedbar uses MCP only for lifecycle. No data is exposed to the model.
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"time"
)

const version = "0.1.0-preview.4"

type obj = map[string]any
type request struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id"`
	Method  string          `json:"method"`
	Params  json.RawMessage `json:"params"`
}

// Native APIs must be driven by the original application thread.
func init() { runtime.LockOSThread() }

func serve(in io.Reader, out io.Writer, start func()) {
	initialized, running := false, false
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
			if initialized && !running && r.Method == "notifications/initialized" {
				running = true
				start()
			}
			continue
		} else {
			switch r.Method {
			case "ping":
				result = obj{}
			case "initialize":
				var p struct {
					ProtocolVersion          string
					ClientInfo, Capabilities obj
				}
				if json.Unmarshal(r.Params, &p) != nil || p.ProtocolVersion == "" || p.ClientInfo == nil || p.Capabilities == nil {
					code = -32602
					break
				}
				switch p.ProtocolVersion {
				case "2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25":
				default:
					p.ProtocolVersion = "2025-11-25"
				}
				initialized = true
				result = obj{"protocolVersion": p.ProtocolVersion, "capabilities": obj{"tools": obj{}}, "serverInfo": obj{"name": "codex-speedbar", "version": version}}
			case "tools/list":
				if initialized {
					result = obj{"tools": []any{}}
				} else {
					code = -32000
				}
			case "resources/list":
				result = obj{"resources": []any{}}
			case "resources/templates/list":
				result = obj{"resourceTemplates": []any{}}
			default:
				code = -32601
			}
		}
		msg := obj{"jsonrpc": "2.0", "id": r.ID}
		if code != 0 {
			msg["error"] = obj{"code": code, "message": map[int]string{-32700: "Invalid JSON", -32600: "Invalid request", -32601: "Unknown method", -32602: "Invalid parameters", -32000: "Initialize first"}[code]}
		} else {
			msg["result"] = result
		}
		if enc.Encode(msg) != nil {
			return
		}
	}
}

// A single compact readout, and an expanded breakdown on hover. The labels
// always distinguish completed responses from live generation.
type view struct {
	mode, speed, cache, when, status string
	generation, turn, ttft, duration string
	input, output, total             string
}

func (v view) details() [7]string {
	return [7]string{v.generation, v.turn, v.ttft, v.duration, v.input, v.output, v.total}
}

func seconds(ms *int64) string {
	if ms == nil {
		return "—"
	}
	if *ms > 0 && *ms < 5 {
		return "<0.01 s"
	}
	return fmt.Sprintf("%.2f s", float64(*ms)/1000)
}

// Keep the compact meter within six glyphs on both desktop platforms.
func compactRate(rate float64) string {
	if rate < 0.05 {
		return "<0.1"
	}
	if rate < 999.95 {
		return fmt.Sprintf("≈%.1f", rate)
	}
	for _, unit := range "kMGTP" {
		rate /= 1000
		if rate < 99.95 {
			return fmt.Sprintf("≈%.1f%c", rate, unit)
		}
		if rate < 999.5 {
			return fmt.Sprintf("≈%.0f%c", rate, unit)
		}
	}
	return "—"
}

func format(s Snapshot, zh bool) view {
	label := func(en, cn string) string {
		if zh {
			return cn
		}
		return en
	}
	v := view{mode: label("Waiting", "等待测速"), speed: "—", cache: "—", generation: "—", turn: "—", ttft: seconds(s.FirstTokenMS), duration: seconds(s.DurationMS), status: label("Waiting for a reply", "等待回复完成")}
	if s.TurnTPS != nil && *s.TurnTPS > 0 {
		v.mode = label("Turn", "整轮")
		v.speed = strings.TrimPrefix(compactRate(*s.TurnTPS), "≈")
		v.turn = v.speed + " tok/s"
		v.status = label("Includes waiting and tools", "含等待和工具耗时")
	}
	if s.LastTPS != nil && s.LastAt > 0 {
		v.mode = label("Gen", "生成")
		v.speed = compactRate(*s.LastTPS)
		v.generation = v.speed + " tok/s"
		v.status = label("Excludes tool time", "不含工具等待")
	}
	if s.LastAt > 0 {
		v.when = time.UnixMilli(s.LastAt).Local().Format("15:04:05")
	}
	if s.Input > 0 && !s.CacheUnknown {
		v.cache = fmt.Sprintf("%.1f%%", 100*float64(s.Cached)/float64(s.Input))
	}
	quantity := func(n int64) string {
		if s.Unavailable && s.Samples == 0 {
			return "—"
		}
		return fmt.Sprintf("%d", n)
	}
	v.input = quantity(s.Input)
	v.output = quantity(s.Output)
	v.total = quantity(s.Input + s.Output)
	switch {
	case s.Unavailable:
		v.status = label("Data unavailable", "数据暂不可用")
	case s.CatchingUp:
		v.status = label("Catching up…", "正在补算…")
	case s.Partial || s.CacheUnknown:
		v.status = label("Partial usage", "部分用量不可用")
	case s.Boundary:
		v.status = label("Partial first reply skipped", "已排除跨界用量")
	case s.Samples > 0 && v.speed == "—":
		v.status = label("Waiting for valid timing", "等待可用的计时数据")
	}
	return v
}

type sampler struct {
	home    string
	state   *panel
	next    time.Time
	pending chan Snapshot
	current Snapshot
	busy    bool
}

// Only the UI thread calls update. Keep disk I/O off that thread, with at
// most one scan in flight. No polling occurs while the overlay is hidden.
func (s *sampler) update(now time.Time) Snapshot {
	if s.state == nil {
		s.state = newPanel(now)
		s.pending = make(chan Snapshot, 1)
	}
	select {
	case s.current = <-s.pending:
		s.busy = false
	default:
	}
	if !s.next.IsZero() && !now.Before(s.next) {
		s.next = time.Time{}
	}
	if s.next.IsZero() && s.pending != nil && !s.busy {
		s.next = now.Add(3 * time.Second)
		s.busy = true
		go func() { s.pending <- s.state.poll(s.home, now) }()
	}
	return s.current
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
	if len(os.Args) > 1 && os.Args[1] == "--version" {
		fmt.Println(version)
		return
	}
	if len(os.Args) > 1 && os.Args[1] == "--self-test" {
		selfTest()
		return
	}
	direct := len(os.Args) > 1 && os.Args[1] == "--follow"
	done := make(chan struct{})
	start := make(chan struct{})
	if direct {
		close(start)
	} else {
		go func() { serve(os.Stdin, os.Stdout, func() { close(start) }); close(done) }()
	}
	select {
	case <-done:
		return
	case <-start:
	}
	// A host can open more than one MCP connection. Elect one window owner.
	for !claim() {
		if direct {
			return
		}
		select {
		case <-done:
			return
		case <-time.After(2 * time.Second):
		}
	}
	runOverlay(&sampler{home: home}, done, direct)
}
