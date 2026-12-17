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
func TestRequestAndTurnAreIndependent(t *testing.T) {
	first := turnUsage(1010, "r1", 40, 40)
	second := turnUsage(9900, "r2", 60, 100)
	data := start(1) + record(1000, "response_item", obj{"type": "function_call"}) + first + first + toolResult(9100) + item("AgentMessage", 9850, 9850) + second + first + finish(10001, 10000, 600)
	v := format(single(t, data, 14000), false)
	if v.mode != "Avg" || v.speed != "55.3" || v.speed+" tok/s" != v.previous.values[2] || v.previous.values[1] != "75.0 tok/s" || v.previous.values[0] != "10.0 tok/s" || v.session.tokens[1] != "100" || v.previous.values[4] != "0.60 s" {
		t.Fatal(v)
	}
}
func TestTurnTotalsAndMissingTiming(t *testing.T) {
	for _, tc := range []struct{ data, want string }{{turnUsage(1500, "last", 20, 80), "40.0"}, {usage(1500, "last", 1000, 900, 20, 0), "—"}, {turnUsage(1500, "last", 20, 5), "—"}} {
		v := format(single(t, tc.data+finish(2001, 2000, 100), 6000), true)
		if v.session.tokens[1] != "20" || v.speed != tc.want {
			t.Fatal(v)
		}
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
			v := format(single(t, turnUsage(2000, "r1", 20, 20)+tc.completion, 6000), false)
			if v.speed != tc.rate || v.previous.values[4] != tc.latency {
				t.Fatal(v)
			}
		})
	}
}

func TestCompletedTurnAndSession(t *testing.T) {
	dir := t.TempDir()
	p := &panel{}
	file := put(t, dir, "a", meta("a", "user")+start(1)+usage(1001, "first", 1000, 900, 100, 0))
	poll := func(ms int) view { return format(p.read(dir, []logFile{{"a", file}}, at(ms)), true) }
	if v := poll(1100); v.previous.tokens != [3]string{"—", "—", "—"} || v.session.tokens[0] != "1K" || v.session.values[1] != "0 轮" {
		t.Fatal(v)
	}
	put(t, dir, "a", finish(2001, 2000, 100))
	first := poll(2200).previous
	if first.title != "上一轮" || first.tokens != [3]string{"1K", "100", "1.1K"} || first.values != [7]string{"50.0 tok/s", "100.0 tok/s", "100.0 tok/s", "—", "0.10 s", "2.00 s", "90.0%"} {
		t.Fatal(first)
	}
	// Long pause between turns. Progress changes the cumulative display only.
	put(t, dir, "a", start(60000)+usage(61000, "second", 500, 200, 10, 0))
	if v := poll(62000); v.previous != first || v.session.tokens != [3]string{"1.5K", "110", "1.61K"} || v.session.values[0] != "50.0 tok/s" {
		t.Fatal(v)
	}
	put(t, dir, "a", toolResult(63000)+usage(67000, "third", 500, 300, 90, 0)+finish(68000, 8000, 500)+finish(68000, 8000, 500))
	v := poll(70000)
	if v.previous.values != [7]string{"12.5 tok/s", "22.5 tok/s", "20.0 tok/s", "—", "0.50 s", "8.00 s", "50.0%"} || v.previous.tokens != [3]string{"1K", "100", "1.1K"} {
		t.Fatal(v.previous)
	}
	if v.session.title != "整轮" || v.session.values != [7]string{"20.0 tok/s", "2 轮", "33.3 tok/s", "—", "0.30 s", "10.00 s", "70.0%"} || v.session.tokens != [3]string{"2K", "200", "2.2K"} {
		t.Fatal(v.session)
	}
	put(t, dir, "a", start(71000)+usage(72000, "cancel", 200, 0, 10, 0)+record(72100, "event_msg", obj{"type": "turn_aborted", "turn_id": "t"}))
	if aborted := poll(76000); aborted.previous != v.previous || aborted.session.values[1] != "2 轮" || aborted.session.tokens[1] != "210" {
		t.Fatal(aborted)
	}
}

func TestReportedTurnAndMissingCache(t *testing.T) {
	row := record(2000, "token_usage_record", obj{"turn_id": "t", "response_id": "r", "usage": obj{"input_tokens": 100, "output_tokens": 10}, "turn_token_usage": obj{"input_tokens": 1000, "cached_input_tokens": 630, "output_tokens": 50}})
	v := format(single(t, row+finish(3000, 2500, 200), 7000), false)
	if v.previous.tokens != [3]string{"1K", "50", "1.05K"} || v.previous.values[6] != "63.0%" || v.session.values[6] != "—" || v.session.tokens[0] != "100" {
		t.Fatal(v)
	}
}
