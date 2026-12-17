package main

const (
	maxRequestMS  = 15 * 60 * 1000
	historyMS     = 10 * 60 * 1000
	maxReferences = 10
	staleMS       = 5 * 60 * 1000
)

// Reference samples belong to the selected thread. Never train on a projected
// rate, or use a short timestamp interval to predict a much longer request.
type reference struct {
	model  digest
	end    int64
	sample throughput
}

func (s *stream) remember(end int64, sample throughput) {
	if sample.ms < 500 {
		return
	}
	if len(s.recent) == maxReferences {
		copy(s.recent, s.recent[1:])
		s.recent = s.recent[:maxReferences-1]
	}
	s.recent = append(s.recent, reference{s.model, end, sample})
}

// Estimate only the unsettled request. Its weight grows with elapsed time,
// capped at one mean reference duration so a stall cannot swamp the turn.
func (s *stream) projectedRate(now int64) (float64, bool) {
	var history throughput
	for _, r := range s.recent {
		if r.model == s.model && r.end <= s.inFlight && r.end >= now-historyMS {
			history.add(r.sample)
		}
	}
	rate := history.rate()
	if rate == nil || now <= s.inFlight {
		return 0, false
	}
	weight := float64(min(now-s.inFlight, history.ms/history.samples))
	measured := s.round.requests
	return (1000*float64(measured.output) + *rate*weight) / (float64(measured.ms) + weight), true
}

func (a *panel) live(now int64) Snapshot {
	result := a.Snapshot
	root := a.files[a.selected]
	if result.CatchingUp || root == nil {
		return result
	}
	s := &root.stream
	if now-s.lastLine > staleMS {
		return result
	}
	if s.inFlight > 0 && s.inFlight <= now && now-s.inFlight <= maxRequestMS {
		result.Generating = true
		if rate, ok := s.projectedRate(now); ok {
			result.LiveTPS, result.Estimated = rate, true
			result.HistoryOnly = s.round.requests.samples == 0
			return result
		}
	}
	// During tools, hold the measured request average without adding idle time.
	// endTurn publishes these same sums and clears the open round atomically.
	if rate := s.round.requests.rate(); rate != nil {
		result.LiveTPS = *rate
	}
	return result
}
