package main

import (
	"math"
	"testing"
	"time"
)

func TestDisclosure(t *testing.T) {
	var d disclosure
	start := time.Unix(0, 0)
	for _, open := range []bool{true, false} {
		last := d.position
		for ms := 0; ms <= 400; ms += 10 {
			p := d.update(start.Add(time.Duration(ms)*time.Millisecond), open, false)
			if p < 0 || p > 1 || (open && p < last) || (!open && p > last) || math.Abs(p-last) > .15 {
				t.Fatalf("open=%t ms=%d %f -> %f", open, ms, last, p)
			}
			last = p
		}
		if d.moving() || (d.position == 1) != open {
			t.Fatal(d)
		}
		start = start.Add(time.Second)
	}
}

func TestDisclosureInterruptAndReduceMotion(t *testing.T) {
	var d disclosure
	now := time.Now()
	d.update(now, true, false)
	now = now.Add(70 * time.Millisecond)
	before := d.update(now, true, false)
	speed := d.velocity
	if before <= 0 || before >= 1 || speed <= 0 {
		t.Fatal(d)
	}
	if d.update(now, false, false) != before || d.velocity != speed {
		t.Fatal("jump on reversal")
	}
	for i := 0; i < 25; i++ {
		now = now.Add(31 * time.Millisecond)
		if p := d.update(now, i%2 == 0, false); p < 0 || p > 1 {
			t.Fatal(p)
		}
	}
	if d.update(now, false, true) != 0 || d.moving() || d.update(now, true, true) != 1 || d.moving() {
		t.Fatal(d)
	}
}

func TestDisclosureFrameIndependence(t *testing.T) {
	var a, b disclosure
	now := time.Now()
	a.update(now, true, false)
	b.update(now, true, false)
	for i := 1; i <= 12; i++ {
		a.update(now.Add(time.Duration(i)*10*time.Millisecond), true, false)
	}
	b.update(now.Add(120*time.Millisecond), true, false)
	if math.Abs(a.position-b.position) > 1e-9 {
		t.Fatal(a, b)
	}
}
