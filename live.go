package main

import "slices"

// Agent Speed METRICS sections 3.3, 6.2–6.3. All timestamps here are in milliseconds.
const windowMS = 3000
const historyMS = 30 * 60 * 1000

type measurement struct {
	agent, model       digest
	start, end, output int64
}

func (m measurement) speed() float64 { return 1000 * float64(m.output) / float64(m.end-m.start) }

// Rows are newest first. Weight by duration, never average the individual rates.
// References never cross the selected conversation's family boundary.
func estimate(rows []measurement, s *stream, now int64) (float64, bool) {
	var self, model, all struct {
		tokens, ms int64
		count      int
	}
	for _, r := range rows {
		if r.end > now {
			continue
		}
		if r.end < now-historyMS {
			break
		}
		if all.count < 10 {
			all.tokens += r.output
			all.ms += r.end - r.start
			all.count++
		}
		if model.count < 10 && s.model != (digest{}) && s.model == r.model {
			model.tokens += r.output
			model.ms += r.end - r.start
			model.count++
		}
		if r.agent == s.thread && r.end >= now-600_000 {
			self.tokens += r.output
			self.ms += r.end - r.start
			self.count++
			if self.count == 3 {
				break
			}
		}
	}
	if self.ms > 0 {
		return 1000 * float64(self.tokens) / float64(self.ms), true
	}
	if model.ms > 0 {
		return 1000 * float64(model.tokens) / float64(model.ms), true
	}
	if all.ms > 0 {
		return 1000 * float64(all.tokens) / float64(all.ms), true
	}
	return 0, false
}

func (a *panel) live(now int64) Snapshot {
	result := a.Snapshot
	if result.CatchingUp {
		return result
	}
	a.recent = slices.DeleteFunc(a.recent, func(r measurement) bool { return r.end < now-historyMS })
	slices.SortStableFunc(a.recent, func(x, y measurement) int {
		if x.end > y.end {
			return -1
		}
		if x.end < y.end {
			return 1
		}
		return 0
	})
	left := now - windowMS
	var measured, predicted float64
	for _, r := range a.recent {
		if r.end <= left {
			break
		}
		overlap := max(int64(0), min(now, r.end)-max(left, r.start))
		measured += r.speed() * float64(overlap) / windowMS
	}
	for _, c := range a.files {
		s := &c.stream
		if s.inFlight == 0 || now-s.lastLine > 300_000 || s.inFlight > now {
			continue
		}
		result.Generating = true
		if speed, ok := estimate(a.recent, s, now); ok {
			overlap := max(int64(0), now-max(left, s.inFlight, s.lastEnd))
			predicted += speed * float64(overlap) / windowMS
		}
	}
	result.LiveTPS = measured + predicted
	result.Estimated = predicted > 0
	return result
}
