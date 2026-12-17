package main

import (
	"crypto/sha256"
	"encoding/json"
	"strconv"
	"strings"
	"time"
)

// Source identifiers never enter a snapshot.
type digest [32]byte

func key(s string) digest { return sha256.Sum256([]byte(s)) }

type counts struct {
	Input  *int64 `json:"input_tokens"`
	Output *int64 `json:"output_tokens"`
	Cached *int64 `json:"cached_input_tokens"`
	Reason *int64 `json:"reasoning_output_tokens"`
}

// Only decode these fields. Other fields may include chat text or tool output.
type event struct {
	Time time.Time `json:"timestamp"`
	Type string    `json:"type"`
	P    struct {
		Type     string `json:"type"`
		Thread   string `json:"thread_id"`
		Turn     string `json:"turn_id"`
		Response string `json:"response_id"`
		Start    int64  `json:"started_at_ms"`
		End      int64  `json:"completed_at_ms"`
		Item     struct {
			Type string `json:"type"`
			ID   string `json:"id"`
		} `json:"item"`
		Usage     counts `json:"usage"`
		TurnUsage struct {
			Output *int64 `json:"output_tokens"`
		} `json:"turn_token_usage"`
		Duration   *int64 `json:"duration_ms"`
		FirstToken *int64 `json:"time_to_first_token_ms"`
	} `json:"payload"`
}

type Snapshot struct {
	Since        int64    `json:"since"`
	Input        int64    `json:"input"`
	Output       int64    `json:"output"`
	Cached       int64    `json:"cached"`
	Samples      int      `json:"samples"`
	CacheUnknown bool     `json:"cacheUnknown,omitempty"`
	LastTPS      *float64 `json:"lastTps"`
	LastAt       int64    `json:"lastAt,omitempty"`
	TurnTPS      *float64 `json:"turnTps,omitempty"`
	DurationMS   *int64   `json:"durationMs,omitempty"`
	FirstTokenMS *int64   `json:"firstTokenMs,omitempty"`
	observedAt   int64
	Partial      bool   `json:"partial,omitempty"`
	Boundary     bool   `json:"boundary,omitempty"`
	Unavailable  bool   `json:"unavailable,omitempty"`
	CatchingUp   bool   `json:"catchingUp,omitempty"`
	Mode         string `json:"mode"`
}
type panel struct {
	Snapshot
	files   map[digest]*cursor
	seen    map[digest]struct{}
	touched time.Time
}

func newPanel(t time.Time) *panel {
	return &panel{Snapshot: Snapshot{Since: t.UnixMilli(), Mode: "completed"}, files: make(map[digest]*cursor), seen: make(map[digest]struct{}), touched: t}
}

type window struct {
	start, end, messageEnd      int64
	reasoning, invalid, untimed bool
	pending, completed          map[digest]bool
}
type stream struct {
	thread, turn digest
	eligible     bool
	round        roundTotals
	window       window
	modern       bool
	legacyAt     int64
}

// One turn can include several model responses and tool calls. Keep the
// per-turn sum separate from both global usage and the final response rate.
type roundTotals struct {
	startedAt  int64
	incomplete bool
	output     int64
	reported   *int64
	generation *float64
	lastAt     int64
}

// A complete turn count can time a turn already in progress at startup.
// It must never be added to the meter's independent since-start counters.
func (r roundTotals) turnOutput() int64 {
	if r.reported != nil {
		if validCount(r.reported) && *r.reported >= r.output {
			return *r.reported
		}
		return 0
	}
	if r.startedAt == 0 || r.incomplete {
		return 0
	}
	return r.output
}

func (a *panel) publish(at int64, r roundTotals, duration, first *int64) {
	if at < a.observedAt {
		return
	}
	// Replace all timing fields together, including absent ones. Different
	// sessions may be read in any order.
	a.observedAt = at
	a.LastTPS, a.LastAt = r.generation, r.lastAt
	a.TurnTPS, a.DurationMS, a.FirstTokenMS = nil, nil, nil
	if duration != nil && *duration > 0 {
		a.DurationMS = duration
		if output := r.turnOutput(); output > 0 {
			rate := float64(output) * 1000 / float64(*duration)
			a.TurnTPS = &rate
			if a.LastTPS == nil {
				a.LastAt = at
			}
		}
	}
	if first != nil && *first >= 0 && (a.DurationMS == nil || *first <= *a.DurationMS) {
		a.FirstTokenMS = first
	}
}

func (w *window) observe(e event) {
	p := e.P
	if p.Item.Type != "Reasoning" && p.Item.Type != "AgentMessage" {
		if w.start != 0 && p.Item.Type != "UserMessage" {
			w.invalid = true
		}
		return
	}
	if p.Start <= 0 || len(p.Item.ID) > 512 {
		w.invalid = true
		return
	}
	if w.completed == nil {
		w.completed = map[digest]bool{}
		w.pending = map[digest]bool{}
	}
	if len(w.completed)+len(w.pending) >= 256 {
		w.invalid = true
		return
	}
	id := key(p.Item.Type + "/" + p.Item.ID + "/" + strconv.FormatInt(p.Start, 10))
	if w.completed[id] {
		return
	}
	if w.messageEnd > 0 && p.Start >= w.messageEnd {
		w.invalid = true
	}
	if w.start == 0 || p.Start < w.start {
		w.start = p.Start
	}
	if p.Type == "item_started" {
		w.pending[id] = true
		return
	}
	delete(w.pending, id)
	w.completed[id] = true
	if p.End < p.Start || p.End > e.Time.UnixMilli()+1000 {
		w.invalid = true
		return
	}
	// Some clients flush completed items with identical start and end
	// timestamps. The gap between those events is not generation time.
	if p.End == p.Start {
		w.untimed = true
	}
	w.end = max(w.end, p.End)
	if p.Item.Type == "Reasoning" {
		w.reasoning = true
	} else {
		w.messageEnd = max(w.messageEnd, p.End)
	}
}

func (s *stream) ingest(b []byte, a *panel) {
	var e event
	if err := json.Unmarshal(b, &e); err != nil || e.Time.IsZero() {
		s.window.invalid = true
		s.round.incomplete = true
		a.Partial = true
		return
	}
	at := e.Time.UnixMilli()
	if at < a.Since {
		return
	}
	p := e.P
	if p.Thread != "" && key(strings.ToLower(p.Thread)) != s.thread {
		return
	} // copied history
	if e.Type == "event_msg" && p.Type == "task_started" {
		if p.Turn != "" && (key(p.Turn) != s.turn || at != s.round.startedAt) {
			s.turn = key(p.Turn)
			s.eligible = true
			s.round = roundTotals{startedAt: at}
			s.window = window{}
		}
		return
	}
	if e.Type == "turn_context" {
		return
	}
	if p.Turn != "" && key(p.Turn) != s.turn {
		if s.turn != (digest{}) {
			if e.Type == "token_usage_record" {
				a.Partial = true
			}
			return
		}
		s.turn = key(p.Turn)
	}
	if e.Type == "event_msg" {
		switch p.Type {
		case "item_started", "item_completed":
			s.window.observe(e)
		case "turn_aborted", "task_complete":
			if p.Turn == "" {
				return
			}
			if p.Type == "task_complete" && (s.round.output > 0 || s.round.turnOutput() > 0) {
				a.publish(at, s.round, p.Duration, p.FirstToken)
			}
			s.round = roundTotals{}
			s.window = window{}
			s.eligible = false
			s.turn = digest{}
		case "token_count":
			if !s.modern {
				s.legacyAt = at
			}
		}
		return
	}
	if e.Type == "response_item" {
		switch p.Type {
		case "function_call", "custom_tool_call", "web_search_call", "local_shell_call", "image_generation_call", "computer_call":
			s.window.invalid = true
		}
		return
	}
	if e.Type != "token_usage_record" {
		return
	}
	s.modern = true
	if len(p.Response) == 0 || len(p.Response) > 512 || p.Turn == "" {
		s.window = window{}
		s.round.incomplete = true
		s.round.reported = nil
		s.round.generation = nil
		s.round.lastAt = 0
		a.Partial = true
		return
	}
	id := key(p.Response)
	if _, exists := a.seen[id]; exists {
		return
	}
	a.seen[id] = struct{}{}
	// An untimed final response must not inherit an earlier generation rate.
	s.round.generation, s.round.lastAt, s.round.reported = nil, 0, nil
	w := s.window
	s.window = window{}
	// The first completion can straddle panel opening. Its end establishes
	// a lower bound for the next request in this turn.
	eligible := s.eligible
	s.eligible = true
	if !eligible || (w.start > 0 && w.start < a.Since) {
		s.round.incomplete = true
		if validCount(p.Usage.Output) && validCount(p.TurnUsage.Output) && *p.TurnUsage.Output >= *p.Usage.Output {
			s.round.reported = p.TurnUsage.Output
		}
		a.Boundary = true
		return
	}
	c := p.Usage
	if !validCount(c.Input) || !validCount(c.Output) {
		s.round.incomplete = true
		a.Partial = true
		return
	}
	a.Input += *c.Input
	a.Output += *c.Output
	s.round.output += *c.Output
	s.round.reported = p.TurnUsage.Output
	a.Samples++
	if validCount(c.Cached) && *c.Cached <= *c.Input {
		a.Cached += *c.Cached
	} else {
		a.CacheUnknown = true
	}
	// A text window cannot be used to time a tool call or unfinished output.
	if w.untimed || w.invalid || len(w.pending) > 0 || w.start == 0 || w.end <= w.start || w.end != w.messageEnd || *c.Output == 0 || w.end > at+1000 {
		return
	}
	if !validCount(c.Reason) || *c.Reason > *c.Output || (*c.Reason > 0 && !w.reasoning) {
		return
	}
	rate := float64(*c.Output) * 1000 / float64(w.end-w.start)
	s.round.generation = &rate
	s.round.lastAt = w.end
	a.publish(w.end, s.round, nil, nil)
}
func validCount(v *int64) bool { return v != nil && *v >= 0 && *v <= 1<<40 }
