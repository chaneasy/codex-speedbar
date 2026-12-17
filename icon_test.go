package main

import (
	"math"
	"testing"
)

func TestIconGeometryAndLight(t *testing.T) {
	live := format(Snapshot{LiveTPS: 52.3}, true)
	predicted := format(Snapshot{LiveTPS: 52.3, Estimated: true}, false)
	still := view{}.icon(0, false)
	for i, stroke := range still {
		if stroke.dy != float64(3+i*4) || stroke.alpha != 1 {
			t.Fatalf("static stroke %d: %+v", i, stroke)
		}
	}
	for ms := int64(0); ms < 960; ms++ {
		f := live.icon(ms, false)
		if f != predicted.icon(ms, false) || f != live.icon(ms+960, false) || live.icon(ms, true) != still {
			t.Fatalf("invalid phase at %d ms", ms)
		}
		for i, s := range f {
			if s.x != still[i].x || s.x+s.dx+1.5 > 16 || s.dy > 13 || s.dy < 2 || math.Abs(s.dx/s.dy-math.Tan(math.Pi/15)) > 1e-7 {
				t.Fatalf("stroke moved out of bounds at %d ms: %+v", ms, s)
			}
			if s.alpha < .52 || s.alpha > 1 || math.Abs(s.alpha-(.52+.48*(s.dy-2)/11)) > 1e-9 {
				t.Fatalf("unexpected opacity at %d ms: %v", ms, s.alpha)
			}
		}
	}
	for i, ms := range []int64{400, 720, 80} {
		f := live.icon(ms, false)
		if f[i].dy != 13 || f[i].alpha != 1 {
			t.Fatalf("peak %d: %+v", i, f)
		}
		for _, scale := range []float64{1, 1.25, 1.5, 2} {
			if f.coverage(f[i].x+f[i].dx, 1.5, scale) != 1 || f.coverage(0, 0, scale) != 0 {
				t.Fatalf("invalid stroke mask at scale %.2f", scale)
			}
		}
	}
}

func TestWarningStyle(t *testing.T) {
	for _, zh := range []bool{true, false} {
		for _, sample := range []Snapshot{{Partial: true}, {Unavailable: true}, {CacheUnknown: true}} {
			if !format(sample, zh).warning {
				t.Fatalf("missing warning: %+v", sample)
			}
		}
		for _, sample := range []Snapshot{{}, {NoSelection: true}, {Generating: true}, {CatchingUp: true, Partial: true}} {
			if format(sample, zh).warning {
				t.Fatalf("unexpected warning: %+v", sample)
			}
		}
	}
}
