package main

import (
	"strings"
	"testing"
)

func finish(ms int, duration, first any) string {
	return record(ms, "event_msg", obj{"type": "task_complete", "turn_id": "t", "duration_ms": duration, "time_to_first_token_ms": first})
}
func turnUsage(ms int, id string, out, total int) string {
	return record(ms, "token_usage_record", obj{"turn_id": "t", "response_id": id,
		"usage":            obj{"input_tokens": 1000, "cached_input_tokens": 900, "output_tokens": out, "reasoning_output_tokens": 0},
		"turn_token_usage": obj{"output_tokens": total}, "thread_token_usage": obj{"output_tokens": 100000}})
}
func TestGenerationPreferredOverTurn(t *testing.T) {
	dir := t.TempDir()
	put(t, dir, "a", mainSample()+finish(10001, 10000, 1550))
	s := newPanel(epoch).poll(dir, at(12000))
	v := format(s, true)
	if v.mode != "生成" || v.speed != "≈50.0" || v.generation != "≈50.0 tok/s" || v.turn != "10.0 tok/s" || v.duration != "10.00 s" || v.ttft != "1.55 s" {
		t.Fatal(v)
	}
}
func TestBatchFlushFallsBackToFullTurn(t *testing.T) {
	dir := t.TempDir()
	put(t, dir, "a", meta("a", "user")+start(1)+item("Reasoning", 19300, 19300)+item("AgentMessage", 19305, 19305)+usage(19500, "final", 3000, 2400, 210, 60))
	a := newPanel(epoch)
	s := a.poll(dir, at(19600))
	if format(s, false).mode != "Waiting" {
		t.Fatal(s)
	}
	put(t, dir, "a", finish(20001, 20000, 19200))
	s = a.poll(dir, at(21000))
	v := format(s, true)
	if v.mode != "整轮" || v.speed != "10.5" || v.turn != "10.5 tok/s" || v.generation != "—" || v.ttft != "19.20 s" || v.duration != "20.00 s" || v.cache != "80.0%" || v.output != "210" || v.when == "" {
		t.Fatal(v)
	}
	if format(s, false).mode != "Turn" {
		t.Fatal(s)
	}
}
func TestToolsAndDuplicatesIncludedOnce(t *testing.T) {
	for _, reported := range []bool{false, true} {
		dir := t.TempDir()
		a := newPanel(epoch)
		first, second := usage(1010, "r1", 1000, 900, 40, 0), usage(9900, "r2", 1000, 900, 60, 0)
		if reported {
			first, second = turnUsage(1010, "r1", 40, 40), turnUsage(9900, "r2", 60, 100)
		}
		put(t, dir, "a", meta("a", "user")+start(1)+record(1000, "response_item", obj{"type": "function_call"})+first+first+item("CommandExecution", 1100, 9100)+item("AgentMessage", 9850, 9850)+second+first+finish(10001, 10000, 600))
		v := format(a.poll(dir, at(10500)), false)
		if v.mode != "Turn" || v.speed != "10.0" || v.output != "100" || v.ttft != "0.60 s" {
			t.Fatalf("reported %t: %+v", reported, v)
		}
	}
}
func TestFullTurnCanUseAuthoritativeTotalAfterLateStart(t *testing.T) {
	for _, tc := range []struct {
		name string
		data string
		want string
	}{
		{"reported", turnUsage(1500, "last", 20, 80), "40.0"},
		{"absent", usage(1500, "last", 1000, 900, 20, 0), "—"},
		{"contradictory", turnUsage(1500, "last", 20, 5), "—"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			dir := t.TempDir()
			put(t, dir, "a", meta("a", "user")+start(1)+turnUsage(1000, "cross", 60, 60)+tc.data+finish(2001, 2000, 100))
			v := format(newPanel(at(500)).poll(dir, at(2200)), true)
			if v.output != "20" || v.speed != tc.want {
				t.Fatal(v)
			}
		})
	}
}
func TestFirstReplyStraddlesStartup(t *testing.T) {
	dir := t.TempDir()
	put(t, dir, "a", meta("a", "user")+start(1)+turnUsage(1900, "first", 70, 100)+finish(2001, 2000, 400))
	s := newPanel(at(500)).poll(dir, at(2200))
	v := format(s, true)
	if !s.Boundary || s.Input != 0 || s.Output != 0 || s.Samples != 0 || v.mode != "整轮" || v.speed != "50.0" || v.ttft != "0.40 s" {
		t.Fatal(s, v)
	}
}

func TestNoCrossSessionMixing(t *testing.T) {
	dir := t.TempDir()
	a := newPanel(epoch)
	put(t, dir, "a", meta("a", "user")+start(3000)+usage(6000, "later", 40, 20, 90, 0)+finish(6001, 3000, nil))
	put(t, dir, "z", mainSample()+finish(2500, 2499, 501))
	s := a.poll(dir, at(7000))
	v := format(s, true)
	if v.generation != "—" || v.mode != "整轮" || v.speed != "30.0" || v.ttft != "—" || v.output != "190" {
		t.Fatal(v)
	}
	// A new timed reply should clear the previous turn details immediately.
	put(t, dir, "z", start(8100)+item("AgentMessage", 8400, 9400)+usage(9500, "fresh", 60, 40, 35, 0))
	v = format(a.poll(dir, at(9600)), false)
	if v.turn != "—" || v.ttft != "—" || v.duration != "—" || v.mode != "Gen" || v.speed != "≈35.0" {
		t.Fatal(v)
	}
}
func TestBadDurationsAndCancelledTurns(t *testing.T) {
	for _, tc := range []struct{ name, completion, rate, latency string }{
		{"no time", finish(3000, nil, nil), "—", "—"},
		{"zero", finish(3000, 0, nil), "—", "—"},
		{"negative", finish(3000, -1, -1), "—", "—"},
		{"zero latency", finish(3000, 2000, 0), "10.0", "0.00 s"},
		{"latency exceeds turn", finish(3000, 2000, 2001), "10.0", "—"},
		{"aborted", strings.Replace(finish(3000, 2000, 50), "task_complete", "turn_aborted", 1), "—", "—"},
		{"wrong id", strings.Replace(finish(3000, 2000, 50), `"turn_id":"t"`, `"turn_id":"other"`, 1), "—", "—"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			dir := t.TempDir()
			put(t, dir, "a", meta("a", "user")+start(1)+usage(2000, "r1", 50, 40, 20, 0)+tc.completion)
			v := format(newPanel(epoch).poll(dir, at(4000)), false)
			if v.speed != tc.rate || v.ttft != tc.latency {
				t.Fatal(v)
			}
		})
	}
}
func TestPriorGenerationDoesNotMaskFallback(t *testing.T) {
	dir := t.TempDir()
	a := newPanel(epoch)
	put(t, dir, "a", mainSample()+finish(2300, 2299, 40))
	a.poll(dir, at(2400))
	put(t, dir, "a", start(3000)+item("AgentMessage", 9000, 9000)+usage(9200, "r2", 50, 0, 70, 0)+finish(10000, 7000, 5000))
	v := format(a.poll(dir, at(10100)), false)
	if v.mode != "Turn" || v.speed != "10.0" || v.ttft != "5.00 s" || v.generation != "—" || v.output != "170" {
		t.Fatal(v)
	}
}
