package main

import (
	"strings"
	"testing"
)

func TestMatchedRequestAndGenerationWindows(t *testing.T) {
	// Two requests, separated by a long tool wait. Reasoning is already in output.
	data := start(1000) + item("AgentMessage", 1500, 2500) + usage(3000, "a", 100, 0, 100, 0) +
		toolResult(12000) + item("Reasoning", 13000, 15000) + item("AgentMessage", 15000, 18000) + usage(20000, "b", 100, 50, 200, 110) + finish(21000, 20000, 500)
	s := single(t, data, 25000)
	v := format(s, true)
	if v.previous.values != [7]string{"15.0 tok/s", "25.0 tok/s", "30.0 tok/s", "≈40.0 tok/s", "0.50 s", "20.00 s", "25.0%"} || v.session.values[2] != "30.0 tok/s" || v.session.values[3] != "≈50.0 tok/s" {
		t.Fatal(v)
	}
	if len(v.session.fields()) != 19 || !strings.Contains(v.description(true), "末次生成速度 ≈40.0 tok/s") {
		t.Fatal(v.description(true))
	}
	cancelled := start(26000) + item("AgentMessage", 26100, 30000) + usage(30100, "c", 90, 0, 700, 0) + record(30200, "event_msg", obj{"type": "turn_aborted", "turn_id": "t"})
	after := single(t, data+cancelled, 35000)
	if after.History != s.History || format(after, true).previous != v.previous {
		t.Fatal(after)
	}
}

func TestDecodeRequiresCompleteOutputTiming(t *testing.T) {
	for _, tc := range []struct {
		name, events string
		reason       int
		want         string
	}{
		{"exactly one second", item("AgentMessage", 1000, 2000), 0, "≈100.0 tok/s"},
		{"short", item("AgentMessage", 1000, 1999), 0, "—"},
		{"no reasoning timing", item("AgentMessage", 1000, 2500), 40, "—"},
		{"only reasoning", item("Reasoning", 1000, 2500), 40, "—"},
		{"no item", "", 0, "—"},
		{"tool execution", item("CommandExecution", 1000, 2500), 0, "—"},
		{"tool after text", item("AgentMessage", 1000, 2500) + record(2800, "response_item", obj{"type": "function_call"}), 0, "—"},
		{"reversed", item("AgentMessage", 3000, 1000), 0, "—"},
		{"before request", item("AgentMessage", 100, 2500), 0, "—"},
		{"foreign turn", strings.Replace(item("AgentMessage", 1000, 2500), `"turn_id":"t"`, `"turn_id":"other"`, 1), 0, "—"},
		{"overlap", item("Reasoning", 1000, 2300) + item("AgentMessage", 2100, 3000), 20, "—"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			v := format(single(t, start(500)+tc.events+usage(3500, "r", 100, 50, 100, tc.reason)+finish(4000, 3500, 500), 8000), false)
			if v.previous.values[3] != tc.want || v.session.values[3] != tc.want || v.previous.values[2] != "33.3 tok/s" {
				t.Fatal(v)
			}
		})
	}
}

func TestRetryBoundariesAndExcludedSamples(t *testing.T) {
	for _, kind := range []string{"token_count", "stream_error"} {
		data := start(1000) + item("Reasoning", 2000, 5000) + record(5000, "response_item", obj{"type": "reasoning"}) + record(7000, "event_msg", obj{"type": kind}) + item("AgentMessage", 7500, 9500) + usage(10000, "r", 50, 0, 150, 0) + finish(11000, 10000, 1000)
		v := format(single(t, data, 16000), true)
		if v.previous.values[0] != "15.0 tok/s" || v.previous.values[1] != "50.0 tok/s" || v.previous.values[2] != "50.0 tok/s" || v.previous.values[3] != "≈75.0 tok/s" {
			t.Fatal(kind, v)
		}
	}
	data := start(1000) + usage(5000, "zero", 50, 0, 0, 0) + usage(5000, "instant", 50, 0, 10, 0) + usage(5100, "fast", 100, 0, 15, 0) + finish(6000, 5000, 500)
	v := format(single(t, data, 9000), false)
	if v.previous.values[1] != "150.0 tok/s" || v.previous.values[2] != "150.0 tok/s" || v.previous.tokens[1] != "25" {
		t.Fatal(v)
	}
}

func TestNoStaleDecodeAndPartialCache(t *testing.T) {
	partial := record(7000, "token_usage_record", obj{"response_id": "missing", "usage": obj{"input_tokens": 900, "output_tokens": 50}})
	data := start(1000) + item("AgentMessage", 1500, 3500) + usage(4000, "a", 100, 80, 100, 0) + partial + finish(8000, 7000, 300)
	v := format(single(t, data, 12000), true)
	if v.previous.values[3] != "—" || v.session.values[3] != "≈50.0 tok/s" || v.session.labels[3] != "生成均速 (1/2)" || v.previous.values[6] != "80.0%" || v.session.values[6] != v.cache || v.cache != "80.0%" || !v.warning || !strings.Contains(v.previous.labels[6], "部分") || v.session.tokens[0] != "1K" {
		t.Fatal(v)
	}
	empty := format(single(t, start(1000)+partial+finish(8000, 7000, 300), 12000), false)
	if empty.cache != "—" || empty.previous.values[6] != "—" {
		t.Fatal(empty)
	}
}
