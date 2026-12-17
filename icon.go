package main

import "math"

// The 16×16 mark sits at (10,10) within the header. Heights include the
// two round caps. Keep the feet fixed as the lit peak travels to the right.
type iconStroke struct{ x, dx, dy, alpha float64 }
type iconFrame [3]iconStroke

func (v view) icon(ms int64, reduced bool) (f iconFrame) {
	for i, h := range v.iconBars(ms, reduced) {
		alpha := 1.0
		if v.live && !reduced {
			alpha = .52 + (h-5)*.48/11
		}
		f[i] = iconStroke{1.8 + 4.8*float64(i), (h - 3) * 0.21255656, h - 3, alpha} // tan(12°)
	}
	return f
}

// GDI has no fractional line coordinates. Estimate antialiased coverage from
// the distance to each finite segment, including its circular ends.
func (f *iconFrame) coverage(x, y, scale float64) float64 {
	var alpha float64
	for _, s := range f {
		if s.alpha == 0 {
			continue
		}
		u, v := x-s.x, 14.5-y
		t := min(1.0, max(0.0, (u*s.dx+v*s.dy)/(s.dx*s.dx+s.dy*s.dy)))
		u -= t * s.dx
		v -= t * s.dy
		amount := min(1.0, .5+(1.5-math.Sqrt(u*u+v*v))*scale)
		alpha = max(alpha, amount*s.alpha)
	}
	return alpha
}
