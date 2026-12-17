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

const version = "0.2.1"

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

// Each section owns its own metrics. Only the compact header follows live speed.
type view struct {
	mode, speed, cache, when, status string
	previous, session                section
	live, warning                    bool
}

// A traveling pulse signals live sampling. Heights are independent of throughput.
// Interpolate the original keyframes so the pulse keeps its 960 ms period.
func (v view) iconBars(ms int64, reducedMotion bool) [3]float64 {
	if !v.live || reducedMotion {
		return [3]float64{6, 10, 14}
	}
	wave := [...]float64{5, 6, 8, 11, 14, 16, 15, 13, 10, 8, 6, 5}
	i := int(ms / 80 % int64(len(wave)))
	fraction := float64(ms%80) / 80
	height := func(offset int) float64 {
		j := (i + offset) % len(wave)
		return wave[j] + (wave[(j+1)%len(wave)]-wave[j])*fraction
	}
	return [3]float64{height(0), height(8), height(4)}
}

const metricCount = 7

type section struct {
	title, note string
	labels      [metricCount]string
	values      [metricCount]string
	tokens      [3]string
}

func (s section) fields() []string {
	fields := []string{s.title, s.note}
	for i, name := range s.labels {
		fields = append(fields, name, s.values[i])
	}
	return append(fields, s.tokens[:]...)
}

// Only publish a new accessible description when the readings change.
// Units and token labels are drawn separately from the numeric fields.
func (v view) description(zh bool) string {
	cache := "Cache hit"
	tokens := [3]string{"Input tokens", "Output tokens", "Total tokens"}
	if zh {
		cache = "缓存命中"
		tokens = [3]string{"输入 Token", "输出 Token", "合计 Token"}
	}
	header := "Codex Speedbar " + v.mode
	if v.speed != "—" {
		header += " " + v.speed + " tok/s"
	}
	parts := []string{header, cache + " " + v.cache}
	for _, group := range []section{v.previous, v.session} {
		parts = append(parts, strings.TrimSpace(group.title+" "+group.note))
		for i, name := range group.labels {
			parts = append(parts, name+" "+group.values[i])
		}
		for i, name := range tokens {
			parts = append(parts, name+" "+group.tokens[i])
		}
	}
	return strings.Join(append(parts, strings.TrimSpace(v.status+" "+v.when)), ", ")
}

func rateText(rate *float64) string {
	if rate == nil {
		return "—"
	}
	return strings.TrimPrefix(compactRate(*rate), "≈") + " tok/s"
}

func decodeText(rate *float64) string {
	if rate == nil {
		return "—"
	}
	return "≈" + rateText(rate)
}

func tokenRow(in, out *int64) [3]string {
	row := [3]string{"—", "—", "—"}
	if in != nil {
		row[0] = tokenCount(*in)
	}
	if out != nil {
		row[1] = tokenCount(*out)
	}
	if in != nil && out != nil {
		row[2] = tokenCount(*in + *out)
	}
	return row
}

func hitRate(in, cached *int64) string {
	if in == nil || *in == 0 || cached == nil {
		return "—"
	}
	return fmt.Sprintf("%.1f%%", 100*float64(*cached)/float64(*in))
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

func tokenCount(n int64) string {
	if n < 1_000 {
		return fmt.Sprintf("%d", n)
	}
	// One hundredth of a K is 10 tokens. Promote when rounding would show 1000K.
	step, unit := int64(10), "K"
	if n >= 999_995 {
		step, unit = 10_000, "M"
	}
	hundredths := n / step
	if n%step >= step/2 {
		hundredths++
	}
	s := fmt.Sprintf("%d.%02d", hundredths/100, hundredths%100)
	return strings.TrimSuffix(strings.TrimRight(s, "0"), ".") + unit
}

func format(s Snapshot, zh bool) view {
	label := func(en, cn string) string {
		if zh {
			return cn
		}
		return en
	}
	v := view{mode: label("Waiting", "等待测速"), speed: "—", cache: "—", status: label("Waiting for a reply", "等待回复完成")}
	empty := [metricCount]string{"—", "—", "—", "—", "—", "—", "—"}
	turnRate, requestRate := label("Turn avg.", "问答均速"), label("Request avg.", "请求均速")
	v.previous = section{
		title: label("Last turn", "上一轮"), note: label("No completed turn", "暂无已完成问答"),
		labels: [metricCount]string{
			turnRate, label("Final request", "末次请求"),
			requestRate, label("Final decode", "末次生成速度"),
			label("First token", "首字延迟"), label("Turn duration", "问答耗时"), label("Cache hit rate", "缓存命中率"),
		},
		values: empty, tokens: tokenRow(nil, nil),
	}
	v.session = section{
		title: label("Session", "整轮"), note: label("All activity", "当前会话累计"),
		labels: [metricCount]string{
			turnRate, label("Completed turns", "已完成问答"),
			requestRate, label("Avg. decode", "生成均速"),
			label("Avg. first token", "平均首字延迟"), label("Total duration", "累计耗时"), label("Cache hit rate", "缓存命中率"),
		},
		values: empty, tokens: tokenRow(nil, nil),
	}
	if s.NoSelection || s.Unavailable {
		v.mode = label("No thread", "等待会话")
		v.status = label("Select a local chat", "等待识别本地会话")
		if s.Unavailable {
			v.warning = true
			v.mode = label("Unavailable", "暂不可用")
			v.status = label("Data unavailable", "数据暂不可用")
		}
		v.previous.note = ""
		return v
	}
	last, h := s.Previous, s.History
	lastAvg := last.Requests.rate()
	if last.At > 0 {
		v.previous.note = time.UnixMilli(last.At).Local().Format("15:04:05") + label("", " 完成")
		v.previous.values = [metricCount]string{
			rateText(last.TPS), rateText(last.RequestTPS), rateText(lastAvg), decodeText(last.DecodeTPS),
			seconds(last.FirstTokenMS), seconds(last.DurationMS), hitRate(last.CacheInput, last.Cached),
		}
		if last.PartialCache {
			v.previous.labels[6] = label("Cache hit (partial)", "缓存命中率（部分）")
		}
		v.previous.tokens = tokenRow(last.Input, last.Output)
	}
	cacheInput := s.Input
	if s.CacheUnknown {
		cacheInput = s.CacheInput
		v.session.labels[6] = label("Cache hit (partial)", "缓存命中率（部分）")
	}
	v.cache = hitRate(&cacheInput, &s.Cached)
	v.session.tokens = tokenRow(&s.Input, &s.Output)
	v.session.values[1] = fmt.Sprintf("%d", h.Completed) + label("", " 轮")
	v.session.values[2] = rateText(h.Requests.rate())
	v.session.values[3] = decodeText(h.Decodes.rate())
	if h.Requests.samples > 0 {
		v.session.labels[3] += fmt.Sprintf(" (%d/%d)", h.Decodes.samples, h.Requests.samples)
	}
	v.session.values[6] = v.cache
	if h.TimedMS > 0 {
		avg := float64(h.TimedOutput) * 1000 / float64(h.TimedMS)
		v.session.values[0] = rateText(&avg)
		v.session.values[5] = seconds(&h.TimedMS)
	}
	if h.Latencies > 0 {
		avg := h.FirstTokenMS / h.Latencies
		v.session.values[4] = seconds(&avg)
	}
	shownAt := s.LastAt
	switch {
	case s.LiveTPS > 0:
		v.live = true
		v.mode = label("Live", "实时")
		v.speed = compactRate(s.LiveTPS)
		if s.HistoryOnly {
			v.mode = label("Est.", "预估")
			v.status = label("Based on prior requests", "仅参考历史请求")
		} else if s.Estimated {
			v.status = label("Est. request avg. this turn", "本轮请求均速，含估算")
		} else {
			v.speed = strings.TrimPrefix(v.speed, "≈")
			v.status = label("Request avg. this turn", "本轮已完成请求均速")
		}
	case s.Generating:
		v.mode = label("Measuring…", "正在测速")
		v.status = label("Waiting for a sample", "等待有效速度样本")
	case lastAvg != nil:
		v.mode = label("Avg", "均速")
		v.speed = strings.TrimPrefix(compactRate(*lastAvg), "≈")
		shownAt = last.At
		v.status = label("Last turn request avg.", "上轮请求均速，含首字等待")
	case last.TPS != nil && *last.TPS > 0:
		v.mode = label("Turn", "上轮")
		v.speed = strings.TrimPrefix(compactRate(*last.TPS), "≈")
		shownAt = last.At
		v.status = label("Includes waiting and tools", "含等待和工具耗时")
	case s.LastTPS != nil && s.LastAt > 0:
		v.mode = label("Last", "最近")
		v.speed = strings.TrimPrefix(compactRate(*s.LastTPS), "≈")
		v.status = label("Last request incl. first wait", "最近请求，含首字等待")
	}
	if shownAt > 0 {
		v.when = time.UnixMilli(shownAt).Local().Format("15:04:05")
	}

	switch {
	case s.CatchingUp:
		v.live = false
		v.mode = label("Loading…", "正在补算")
		v.speed, v.cache = "—", "—"
		v.status = label("Catching up…", "正在补算…")
	case s.Partial:
		v.warning = true
		v.status = label("Partial usage", "部分用量不可用")
	case s.CacheUnknown || last.PartialCache:
		v.warning = true
		v.status = label("Incomplete cache data", "部分缓存数据缺失")
	case !s.Generating && s.Samples > 0 && v.speed == "—":
		v.status = label("Waiting for valid timing", "等待可用的计时数据")
	}
	return v
}

type sampler struct {
	home      string
	state     *panel
	next      time.Time
	pending   chan Snapshot
	current   Snapshot
	formatted view
	chinese   bool
	busy      bool
	hidden    bool
}

// Animation frames usually reuse the same immutable snapshot.
func (s *sampler) displayView(now time.Time, zh bool) view {
	before := s.current
	if current := s.update(now); current != before || s.formatted.mode == "" || s.chinese != zh {
		s.formatted, s.chinese = format(current, zh), zh
	}
	return s.formatted
}

// Only the UI thread calls update. Keep disk I/O off that thread, with at
// most one scan in flight. No polling occurs while the overlay is hidden.
func (s *sampler) update(now time.Time) Snapshot {
	if s.state == nil {
		s.state = &panel{}
		s.current = Snapshot{NoSelection: true}
		s.pending = make(chan Snapshot, 1)
	}
	select {
	case s.current = <-s.pending:
		s.busy = false
	default:
	}
	if s.hidden {
		s.current = Snapshot{NoSelection: true}
		if s.busy {
			return s.current
		}
		s.hidden = false
		s.next = time.Time{}
	}
	if !s.next.IsZero() && !now.Before(s.next) {
		s.next = time.Time{}
	}
	if s.next.IsZero() && s.pending != nil && !s.busy {
		s.next = now.Add(500 * time.Millisecond)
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
