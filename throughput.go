package main

// Keep matched sums so a long request carries its full weight across turns.
type throughput struct{ output, ms, samples int64 }

func (t *throughput) add(sample throughput) {
	t.output += sample.output
	t.ms += sample.ms
	t.samples += sample.samples
}

func (t throughput) rate() *float64 {
	if t.output <= 0 || t.ms <= 0 {
		return nil
	}
	rate := 1000 * float64(t.output) / float64(t.ms)
	return &rate
}

// Codex records item boundaries, not token arrivals. A complete response
// ending in a timed assistant message can approximate the generation window.
// Tool execution and reasoning-only fragments cannot close that window.
type generationWindow struct {
	first, last                 int64
	reasoning, message, invalid bool
}

func (w *generationWindow) observe(kind string, from, to, at, pending int64) {
	switch kind {
	case "Reasoning", "AgentMessage":
	default:
		return
	}
	if from <= 0 || from < pending || to <= from || to > at || from < w.last {
		w.invalid = true
		return
	}
	if w.first == 0 {
		w.first = from
	}
	w.last = to
	w.message = kind == "AgentMessage"
	w.reasoning = w.reasoning || kind == "Reasoning"
}

func (w generationWindow) sample(c counts, start, end int64) throughput {
	if w.invalid || !w.message || w.first < start || w.last > end || w.last-w.first < 1000 {
		return throughput{}
	}
	// Output already includes reasoning. Never divide those tokens by the
	// shorter visible-message interval if reasoning timing is missing.
	if c.Reason != nil && (!validCount(c.Reason) || *c.Reason > *c.Output || *c.Reason > 0 && !w.reasoning) {
		return throughput{}
	}
	return throughput{*c.Output, w.last - w.first, 1}
}
