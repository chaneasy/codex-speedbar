package main

import (
	"math"
	"time"
)

// Both native windows use the same critically damped motion. Keep the velocity
// when the pointer reverses direction so the panel never jumps or bounces.
type disclosure struct {
	position, velocity float64
	target             float64
	last               time.Time
}

func (d *disclosure) moving() bool { return d.position != d.target || d.velocity != 0 }

func (d *disclosure) update(now time.Time, open, reduced bool) float64 {
	target := 0.0
	if open {
		target = 1
	}
	if reduced {
		*d = disclosure{position: target, target: target, last: now}
		return target
	}
	if d.moving() && now.After(d.last) {
		dt := now.Sub(d.last).Seconds()
		omega := 25.0
		if d.target == 0 {
			omega = 30
		}
		offset := d.position - d.target
		slope := d.velocity + omega*offset
		decay := math.Exp(-omega * dt)
		d.position = d.target + (offset+slope*dt)*decay
		d.velocity = (d.velocity - omega*slope*dt) * decay
		if math.Abs(d.position-d.target) < 0.001 && math.Abs(d.velocity) < 0.04 {
			d.position, d.velocity = d.target, 0
		}
	}
	d.last, d.target = now, target
	return d.position
}
