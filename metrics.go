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
	Input   *int64 `json:"input_tokens"`
	Output  *int64 `json:"output_tokens"`
	Cached  *int64 `json:"cached_input_tokens"`
	Reason  *int64 `json:"reasoning_output_tokens"`
	Written *int64 `json:"cache_write_input_tokens"`
	Total   *int64 `json:"total_tokens"`
}

// Do not decode chat text, tool arguments or tool output.
type event struct {
	Time    time.Time `json:"timestamp"`
	Ordinal *int64    `json:"ordinal"`
	Type    string    `json:"type"`
	P       struct {
		Type      string `json:"type"`
		Role      string `json:"role"`
		Recipient string `json:"recipient"`
		Model     string `json:"model"`
		Thread    string `json:"thread_id"`
		Turn      string `json:"turn_id"`
		Response  string `json:"response_id"`
		Usage     counts `json:"usage"`
		Info      *struct {
			Total *counts `json:"total_token_usage"`
			Last  *counts `json:"last_token_usage"`
		} `json:"info"`
		TurnUsage   counts `json:"turn_token_usage"`
		Duration    *int64 `json:"duration_ms"`
		FirstToken  *int64 `json:"time_to_first_token_ms"`
		StartedMS   int64  `json:"started_at_ms"`
		CompletedMS int64  `json:"completed_at_ms"`
		Item        struct {
			Type string `json:"type"`
		} `json:"item"`
	} `json:"payload"`
}

type Snapshot struct {
	Input, Output, Cached                         int64
	Samples                                       int
	CacheUnknown                                  bool
	CacheInput                                    int64
	LiveTPS                                       float64
	Estimated, Generating                         bool
	LastTPS                                       *float64
	LastAt                                        int64
	Previous                                      completedTurn
	History                                       turnHistory
	Partial, Unavailable, CatchingUp, NoSelection bool
}

type stream struct {
	thread, model                        digest
	created, firstOrdinal                int64
	agentPath                            string
	root, modern                         bool
	previous                             *counts
	round                                roundTotals
	pending, inFlight, lastLine, lastEnd int64
	streaming                            bool
	generation                           generationWindow
}

// The current round is mutable. Publish the previous round only at task_complete.
// Snapshots cross the UI goroutine boundary, so published data is immutable.
type roundTotals struct {
	id                                string
	started, incomplete, cacheUnknown bool
	input, output, cached, cacheInput int64
	reported                          counts
	requestTPS, decodeTPS             *float64
	requests, decodes                 throughput
}

type completedTurn struct {
	At                         int64
	Input, Output, Cached      *int64
	TPS, RequestTPS, DecodeTPS *float64
	Requests                   throughput
	CacheInput                 *int64
	PartialCache               bool
	DurationMS, FirstTokenMS   *int64
}

type turnHistory struct {
	Completed, Latencies               int64
	TimedOutput, TimedMS, FirstTokenMS int64
	Requests, Decodes                  throughput
}

func (r roundTotals) count(reported *int64, observed int64) *int64 {
	if reported != nil {
		if validCount(reported) && *reported >= observed {
			return reported
		}
		return nil
	}
	if r.started && !r.incomplete {
		return &observed
	}
	return nil
}

func (s *stream) endTurn(a *panel, e event) {
	p, r := e.P, s.round
	s.round = roundTotals{}
	s.generation = generationWindow{}
	s.pending, s.inFlight, s.streaming = 0, 0, false
	if !s.root || p.Type != "task_complete" || r.output == 0 {
		return
	}
	last := completedTurn{
		At: e.Time.UnixMilli(), RequestTPS: r.requestTPS, DecodeTPS: r.decodeTPS, Requests: r.requests,
		Input: r.count(r.reported.Input, r.input), Output: r.count(r.reported.Output, r.output),
	}
	if !r.cacheUnknown || r.reported.Cached != nil {
		last.Cached = r.count(r.reported.Cached, r.cached)
	}
	last.CacheInput = last.Input
	// A reported turn total can fill gaps. Otherwise keep numerator and
	// denominator restricted to exactly the same observed requests.
	if last.Cached == nil || last.Input == nil || *last.Cached > *last.Input ||
		(r.reported.Cached == nil && *last.Input != r.cacheInput) {
		last.Cached, last.CacheInput = &r.cached, &r.cacheInput
		last.PartialCache = true
	}
	a.History.Requests.add(r.requests)
	a.History.Decodes.add(r.decodes)
	a.History.Completed++
	if p.Duration != nil && *p.Duration > 0 {
		last.DurationMS = p.Duration
		if last.Output != nil {
			rate := float64(*last.Output) * 1000 / float64(*p.Duration)
			last.TPS = &rate
			// Match numerator and denominator. Never divide live or child output
			// by the duration of completed main-thread turns.
			a.History.TimedOutput += *last.Output
			a.History.TimedMS += *p.Duration
			if a.LastTPS == nil {
				a.LastAt = last.At
			}
		}
	}
	if p.FirstToken != nil && *p.FirstToken >= 0 && (last.DurationMS == nil || *p.FirstToken <= *last.DurationMS) {
		last.FirstTokenMS = p.FirstToken
		a.History.FirstTokenMS += *p.FirstToken
		a.History.Latencies++
	}
	a.Previous = last
}

func (s *stream) gap(a *panel) {
	a.Partial = true
	s.round.incomplete = true
	s.round.reported = counts{}
	s.round.requestTPS, s.round.decodeTPS = nil, nil
	s.generation = generationWindow{}
	s.pending, s.inFlight, s.streaming = 0, 0, false
}

func (s *stream) ingest(b []byte, a *panel) {
	var e event
	if json.Unmarshal(b, &e) != nil || e.Time.IsZero() {
		s.gap(a)
		return
	}
	at, p := e.Time.UnixMilli(), e.P
	if at < s.created-2000 || (e.Ordinal != nil && *e.Ordinal < s.firstOrdinal) || (p.Thread != "" && key(strings.ToLower(p.Thread)) != s.thread) {
		return
	}
	s.lastLine = at
	switch e.Type {
	case "turn_context":
		if p.Model != "" {
			s.model = key(p.Model)
		}
	case "response_item":
		switch {
		case strings.HasSuffix(p.Type, "_output"), p.Type == "message" && (p.Role == "user" || p.Role == "developer" || p.Role == "system"):
			s.input(at)
		case p.Type == "agent_message" && p.Recipient == s.agentPath && !s.streaming:
			s.pending = at
		case p.Type == "reasoning", strings.HasSuffix(p.Type, "_call"), p.Type == "message" && p.Role == "assistant":
			if strings.HasSuffix(p.Type, "_call") {
				s.generation.invalid = true
			}
			s.streaming = true
			s.inFlight = s.pending
			if s.inFlight == 0 {
				s.inFlight = at
			}
		}
	case "event_msg":
		if p.Type != "task_started" && p.Turn != "" && s.round.id != "" && p.Turn != s.round.id {
			return
		}
		switch p.Type {
		case "item_completed":
			s.generation.observe(p.Item.Type, p.StartedMS, p.CompletedMS, at, s.pending)
		case "task_started":
			if !s.round.started || p.Turn != s.round.id {
				s.round = roundTotals{id: p.Turn, started: true}
				s.streaming = false
			}
			s.input(at)
		case "user_message":
			s.input(at)
		case "stream_error":
			s.retry(at)
		case "task_complete", "turn_aborted":
			s.endTurn(a, e)
		case "token_count":
			// A stream ended without new usage. Discard its timing even on
			// the first attempt, before the first token_usage_record arrives.
			if s.modern || p.Info == nil {
				if s.streaming || s.generation.first != 0 {
					s.retry(at)
				}
				return
			}
			s.legacy(a, e)
		}
	case "token_usage_record":
		s.modern = true
		if len(p.Response) > 512 {
			s.gap(a)
			return
		}
		id := key(p.Response)
		if p.Response == "" {
			id = s.usageKey("modern", at)
		}
		s.record(a, e, id, p.Usage)
	}
}

func (s *stream) input(at int64) {
	if !s.streaming {
		s.generation = generationWindow{}
		s.pending, s.inFlight = at, at
	}
}

func (s *stream) retry(at int64) {
	s.generation = generationWindow{}
	s.pending, s.inFlight, s.streaming = at, 0, false
}

func (s *stream) usageKey(kind string, n int64) digest {
	return key(kind + string(s.thread[:]) + strconv.FormatInt(n, 10))
}
func validCount(v *int64) bool { return v != nil && *v >= 0 && *v <= 1_000_000_000_000 }

func (s *stream) legacy(a *panel, e event) {
	total, last := e.P.Info.Total, e.P.Info.Last
	if total == nil || !validCount(total.Total) {
		s.gap(a)
		return
	}
	c := last
	if prev := s.previous; prev != nil {
		if *total.Total == *prev.Total {
			if s.streaming || s.generation.first != 0 {
				s.retry(e.Time.UnixMilli())
			}
			return
		}
		reset := *total.Total < *prev.Total
		diff := func(v, old *int64) *int64 {
			if !validCount(v) || !validCount(old) {
				return nil
			}
			d := *v - *old
			if d < 0 {
				reset = true
			}
			return &d
		}
		delta := counts{Input: diff(total.Input, prev.Input), Output: diff(total.Output, prev.Output), Cached: diff(total.Cached, prev.Cached)}
		diff(total.Reason, prev.Reason)
		diff(total.Written, prev.Written)
		if !reset && delta.Input != nil && delta.Output != nil {
			c = &delta
		}
	} else if last == nil {
		c = total
	}
	s.previous = total
	if c == nil {
		s.gap(a)
		return
	}
	s.record(a, e, s.usageKey("legacy", *total.Total), *c)
}

func (s *stream) record(a *panel, e event, id digest, c counts) {
	if _, ok := a.seen[id]; ok {
		return
	}
	if !validCount(c.Input) || !validCount(c.Output) {
		s.gap(a)
		return
	}
	a.seen[id] = struct{}{}
	start, end := s.pending, e.Time.UnixMilli()
	window := s.generation
	s.generation = generationWindow{}
	s.pending, s.inFlight, s.streaming, s.lastEnd = end, 0, false, end
	if e.P.Turn != "" && s.round.id != "" && e.P.Turn != s.round.id {
		s.round = roundTotals{id: e.P.Turn}
		start = 0
	}
	if s.round.id == "" {
		s.round.id = e.P.Turn
	}
	s.round.input += *c.Input
	s.round.output += *c.Output
	s.round.reported = e.P.TurnUsage
	a.Input += *c.Input
	a.Output += *c.Output
	a.Samples++
	if validCount(c.Cached) && *c.Cached <= *c.Input {
		a.CacheInput += *c.Input
		s.round.cacheInput += *c.Input
		a.Cached += *c.Cached
		s.round.cached += *c.Cached
	} else {
		a.CacheUnknown = true
		s.round.cacheUnknown = true
	}
	if s.root {
		s.round.requestTPS, s.round.decodeTPS = nil, nil
		a.LastTPS, a.LastAt = nil, 0
	}
	// End-to-end timing includes the first-token wait. Tool return events
	// overwrite pending, so time spent executing the tool is excluded.
	if start == 0 || end < start || end-start > 900_000 || *c.Output == 0 {
		return
	}
	r := measurement{agent: s.thread, model: s.model, start: min(start, end-500), end: end, output: *c.Output}
	if end >= a.keepFrom {
		a.recent = append(a.recent, r)
	}
	if s.root {
		rate := r.speed()
		a.LastTPS, a.LastAt = &rate, end
		s.round.requestTPS = &rate
		if end > start {
			s.round.requests.add(throughput{r.output, end - start, 1})
		}
		if sample := window.sample(c, start, end); sample.ms > 0 {
			s.round.decodeTPS = sample.rate()
			s.round.decodes.add(sample)
		}
	}
}
