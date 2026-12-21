//! The plot follows the displayed request average. Only the visible session's
//! samples live here, independently of token accounting and the text cache.
use speedbar::Snapshot;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

// 48 half-second buckets plus a boundary predecessor and a partial bucket.
// The frame may contain one additional point holding the latest reading.
const LIMIT: usize = 50;
const WINDOW: Duration = Duration::from_secs(24);
const STEP: Duration = Duration::from_millis(500);

struct Reading {
    at: Instant,
    speed: f64,
}

#[derive(Default)]
pub struct Trend {
    readings: VecDeque<Reading>,
    bucket: Option<Instant>,
    started: Option<Instant>,
    active: bool,
    completed_at: i64,
}

#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

pub struct Frame {
    points: [Point; LIMIT + 1],
    len: usize,
    low: f64,
    high: f64,
    pub active: bool,
    pub pulse: f64,
}
impl Frame {
    fn append(&mut self, x: f64, speed: f64) {
        self.points[self.len] = Point { x, y: speed };
        self.len += 1;
        self.low = self.low.min(speed);
        self.high = self.high.max(speed);
    }
    pub fn points(&self) -> &[Point] {
        &self.points[..self.len]
    }
}

impl Trend {
    pub fn observe(&mut self, s: &Snapshot, now: Instant, switched: bool) {
        if switched {
            *self = Self::default();
        }
        if s.unavailable || s.no_selection || s.catching_up || (s.generating && s.live <= 0.) {
            *self = Self::default();
            return;
        }
        let completed = s.previous.at != self.completed_at;
        self.completed_at = s.previous.at;
        if s.live.is_finite() && s.live > 0. {
            if !self.active || completed {
                self.readings.clear();
                self.bucket = None;
                self.started = Some(now);
            }
            self.active = true;
            self.push(now, s.live);
        } else if self.active {
            // A completion can land in the same scan as the final usage event.
            if completed && let Some(speed) = s.previous.requests.value() {
                self.push(now, speed);
            }
            self.active = false;
        } else if completed {
            self.readings.clear();
        }
    }

    fn push(&mut self, now: Instant, speed: f64) {
        // Never connect the line across an entire window without samples.
        if self
            .readings
            .back()
            .is_some_and(|r| now.duration_since(r.at) >= WINDOW)
        {
            self.readings.clear();
            self.started = Some(now);
            self.bucket = None;
        }
        let mut at = now;
        if self
            .bucket
            .is_some_and(|start| now.duration_since(start) < STEP)
        {
            // Replacing the first reading must not move the starting point.
            if self.bucket == self.started {
                at = self.started.unwrap_or(now);
            }
            self.readings.pop_back();
        } else {
            self.bucket = Some(now);
        }
        // Keep the sample immediately before the viewport. Dropping it when
        // it expires leaves a half-second gap that repeatedly opens and closes.
        while self.readings.len() >= LIMIT
            || self
                .readings
                .get(1)
                .is_some_and(|r| now.duration_since(r.at) >= WINDOW)
        {
            self.readings.pop_front();
        }
        self.readings.push_back(Reading { at, speed });
    }

    pub fn frame(&self, now: Instant, reduced: bool) -> Frame {
        let mut frame = Frame {
            points: [Point::default(); LIMIT + 1],
            len: 0,
            low: 0.,
            high: 0.,
            active: self.active,
            pulse: 0.,
        };
        let Some(last) = self.readings.back() else {
            return frame;
        };
        frame.low = last.speed;
        frame.high = last.speed;
        let mut end = last.at;
        if self.active && !reduced {
            end += now.duration_since(last.at).min(Duration::from_secs(1));
            frame.pulse = now
                .duration_since(self.started.unwrap_or(last.at))
                .as_secs_f64()
                .fract();
        }
        // Keep the origin fixed for the first window. Once full, the trace
        // scrolls beneath the right edge. The tip holds the latest value
        // between samples without adding synthetic readings to the history.
        let start = self.started.unwrap_or(last.at);
        let origin = start + end.duration_since(start).saturating_sub(WINDOW);
        let x = |at: Instant| at.duration_since(origin).as_secs_f64() / WINDOW.as_secs_f64();
        let mut before: Option<&Reading> = None;
        for r in &self.readings {
            if r.at < origin {
                before = Some(r);
                continue;
            }
            // Clip the segment in time space, before computing the vertical
            // scale. Neither stale extrema nor stacked x=0 samples survive.
            if let Some(left) = before.take()
                && r.at > origin
            {
                let t = origin.duration_since(left.at).as_secs_f64()
                    / r.at.duration_since(left.at).as_secs_f64();
                let speed = left.speed + (r.speed - left.speed) * t;
                frame.append(0., speed);
            }
            frame.append(x(r.at), r.speed);
        }
        let span = (frame.high - frame.low).max(frame.high * 0.16).max(1.);
        let mid = (frame.high + frame.low) * 0.5;
        for point in &mut frame.points[..frame.len] {
            point.y = 0.5 - (point.y - mid) / span;
        }
        if end > last.at {
            frame.points[frame.len] = Point {
                x: x(end),
                y: frame.points[frame.len - 1].y,
            };
            frame.len += 1;
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use speedbar::{Completed, Rate};

    fn live(speed: f64) -> Snapshot {
        Snapshot {
            live: speed,
            ..Snapshot::default()
        }
    }
    #[test]
    fn bursts_keep_latest_reading_and_window_is_bounded() {
        let mut t = Trend::default();
        let start = Instant::now();
        t.observe(&live(10.), start, false);
        t.observe(&live(21.), start + Duration::from_millis(80), false);
        assert_eq!(t.frame(start + STEP, true).points().len(), 1);
        for i in 1..=48 {
            t.observe(&live(21. + f64::from(i)), start + STEP * i, false);
        }
        let f = t.frame(start + WINDOW, false);
        assert_eq!((f.points().len(), f.low, f.high), (49, 21., 69.));
        t.observe(&live(5.), start + WINDOW * 2, false);
        assert_eq!(t.frame(start + WINDOW * 2, false).points().len(), 1);
    }

    #[test]
    fn flat_rates_scroll_by_elapsed_time_without_inventing_variation() {
        let mut t = Trend::default();
        let start = Instant::now();
        t.observe(&live(50.), start, false);
        t.observe(&live(50.), start + STEP, false);
        let later = start + STEP + Duration::from_millis(250);
        let f = t.frame(later, false);
        assert_eq!(f.points()[0], Point { x: 0., y: 0.5 });
        assert_eq!(f.points()[1].y, 0.5);
        assert_eq!(
            f.points()[2],
            Point {
                x: 0.75 / 24.,
                y: 0.5
            }
        );
        assert!(f.pulse > 0.);
        let still = t.frame(later, true);
        assert_eq!(still.points(), t.frame(start + STEP, true).points());
        assert_eq!(still.pulse, 0.);
    }

    #[test]
    fn trace_fills_from_left_before_scrolling() {
        let mut t = Trend::default();
        let start = Instant::now();
        t.observe(&live(10.), start, false);
        assert_eq!(t.frame(start, false).points()[0].x, 0.);
        t.observe(&live(20.), start + WINDOW / 2, false);
        let half = t.frame(start + WINDOW / 2, false);
        assert_eq!((half.points()[0].x, half.points()[1].x), (0., 0.5));
        t.observe(&live(30.), start + WINDOW, false);
        let full = t.frame(start + WINDOW, false);
        assert_eq!(
            (full.points()[0].x, full.points()[1].x, full.points()[2].x),
            (0., 0.5, 1.)
        );
        let scrolling = t.frame(start + WINDOW + STEP, false);
        assert_eq!(scrolling.points()[0].x, 0.);
        assert!(scrolling.points()[1].x < 0.5);
        assert_eq!(scrolling.points().last().unwrap().x, 1.);
    }

    #[test]
    fn moving_left_edge_interpolates_without_jumps_or_duplicate_points() {
        let start = Instant::now();
        let mut t = Trend::default();
        t.observe(&live(50.), start, false);
        t.observe(&live(51.), start + Duration::from_millis(80), false);
        assert_eq!(t.frame(start + STEP, false).points()[0].x, 0.);
        for i in 1..=48 {
            let speed = match i {
                1 => 53.,
                2 => 49.,
                3 => 55.,
                _ => 52.,
            };
            t.observe(&live(speed), start + STEP * i, false);
        }
        for ms in (0..=500).step_by(10) {
            let now = start + WINDOW + Duration::from_millis(ms);
            let frame = t.frame(now, false);
            let expected = 51. + 2. * ms as f64 / 500.;
            let left = frame.points()[0];
            assert_eq!(left.x, 0.);
            assert!((left.y - (0.5 - (expected - 52.) / (55. * 0.16))).abs() < 1e-9);
            assert!(frame.points().windows(2).all(|pair| pair[0].x < pair[1].x));
            assert_eq!(frame.points().last().unwrap().x, 1.);
        }
        let now = start + WINDOW + STEP;
        let before = t.frame(now, false);
        t.observe(&live(52.), now, false);
        assert_eq!(before.points(), t.frame(now, false).points());
    }
    #[test]
    fn irregular_sampling_keeps_the_trace_pinned_to_the_viewport() {
        let start = Instant::now();
        let mut t = Trend::default();
        let mut ms = 0;
        for i in 0..420 {
            let now = start + Duration::from_millis(ms);
            t.observe(&live(40. + (i % 15) as f64), now, false);
            for reduced in [false, true] {
                let f = t.frame(now + Duration::from_millis(110), reduced);
                assert_eq!(f.points()[0].x, 0.);
                assert!(f.points().windows(2).all(|pair| pair[0].x < pair[1].x));
                assert!(f.points().iter().all(|p| (0.0..=1.0).contains(&p.x) && (-1e-10..=1.+1e-10).contains(&p.y)));
            }
            ms += [82, 430, 501, 628, 92, 175, 573][i % 7];
        }
    }

    #[test]
    fn final_measurement_freezes_then_next_turn_starts_fresh() {
        let mut t = Trend::default();
        let start = Instant::now();
        t.observe(
            &Snapshot {
                estimated: true,
                ..live(52.)
            },
            start,
            false,
        );
        let mut s = Snapshot {
            previous: Completed {
                at: 1,
                requests: Rate {
                    output: 85,
                    ms: 2000,
                    samples: 1,
                },
                ..Completed::default()
            },
            ..Snapshot::default()
        };
        t.observe(&s, start + STEP, false);
        let f = t.frame(start + STEP, false);
        assert!(!f.active);
        assert_eq!((f.low, f.high), (42.5, 52.));
        t.observe(&s, start + WINDOW, false);
        assert_eq!(f.points(), t.frame(start + WINDOW, false).points());
        s.live = 70.;
        t.observe(&s, start + WINDOW, false);
        let next = t.frame(start + WINDOW, false);
        assert!(next.active);
        assert_eq!((next.points().len(), next.low), (1, 70.));
        assert_eq!(next.points()[0].x, 0.);
    }

    #[test]
    fn switched_log_and_unavailable_states_never_reuse_another_curve() {
        let mut t = Trend::default();
        let now = Instant::now();
        t.observe(&live(40.), now, false);
        t.observe(&live(10.), now + STEP, true);
        assert_eq!(t.frame(now + STEP, false).high, 10.);
        for s in [
            Snapshot::unavailable(),
            Snapshot::unselected(),
            Snapshot {
                catching_up: true,
                ..live(1.)
            },
            Snapshot {
                generating: true,
                ..Snapshot::default()
            },
        ] {
            t.observe(&live(15.), now + STEP, false);
            t.observe(&s, now + STEP, false);
            assert!(t.frame(now + STEP, false).points().is_empty());
        }
    }
}
