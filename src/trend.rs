//! The plot follows the displayed request average. Only the visible session's
//! samples live here, independently of token accounting and the text cache.
use speedbar::Snapshot;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const LIMIT: usize = 48;
const WINDOW: Duration = Duration::from_secs(24);
const STEP: Duration = Duration::from_millis(500);

struct Reading {
    at: Instant,
    speed: f64,
    estimated: bool,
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
    pub low: f64,
    pub high: f64,
    pub estimated: bool,
    pub active: bool,
    pub pulse: f64,
}
impl Frame {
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
            self.push(now, s.live, s.estimated);
        } else if self.active {
            // A completion can land in the same scan as the final usage event.
            if completed && let Some(speed) = s.previous.requests.value() {
                self.push(now, speed, false);
            }
            self.active = false;
        } else if completed {
            self.readings.clear();
        }
    }

    fn push(&mut self, now: Instant, speed: f64, estimated: bool) {
        // Coalesce bursts within a half-second, keeping the latest value.
        if self
            .bucket
            .is_some_and(|start| now.duration_since(start) < STEP)
        {
            self.readings.pop_back();
        } else {
            self.bucket = Some(now);
        }
        while self.readings.len() >= LIMIT
            || self
                .readings
                .front()
                .is_some_and(|r| now.duration_since(r.at) >= WINDOW)
        {
            self.readings.pop_front();
        }
        self.readings.push_back(Reading {
            at: now,
            speed,
            estimated,
        });
    }

    pub fn frame(&self, now: Instant, reduced: bool) -> Frame {
        let mut frame = Frame {
            points: [Point::default(); LIMIT + 1],
            len: self.readings.len(),
            low: 0.,
            high: 0.,
            estimated: false,
            active: self.active,
            pulse: 0.,
        };
        let Some(last) = self.readings.back() else {
            return frame;
        };
        frame.low = last.speed;
        frame.high = last.speed;
        for r in &self.readings {
            frame.low = frame.low.min(r.speed);
            frame.high = frame.high.max(r.speed);
            frame.estimated |= r.estimated;
        }
        // A minimum vertical span keeps rounding noise from filling the plot.
        let span = (frame.high - frame.low).max(frame.high * 0.16).max(1.);
        let mid = (frame.high + frame.low) * 0.5;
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
        let elapsed = end.duration_since(start);
        let offset = elapsed.saturating_sub(WINDOW);
        let x = |at: Instant| {
            at.duration_since(start)
                .saturating_sub(offset)
                .as_secs_f64()
                / WINDOW.as_secs_f64()
        };
        for (point, r) in frame.points.iter_mut().zip(&self.readings) {
            point.x = x(r.at);
            point.y = 0.5 - (r.speed - mid) / span;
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
        assert_eq!((f.points().len(), f.low, f.high), (48, 22., 69.));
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
        assert_eq!((full.points()[0].x, full.points()[1].x), (0.5, 1.));
        let scrolling = t.frame(start + WINDOW + STEP, false);
        assert!(scrolling.points()[0].x < 0.5);
        assert_eq!(scrolling.points().last().unwrap().x, 1.);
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
        assert!(!f.active && f.estimated);
        assert_eq!((f.low, f.high), (42.5, 52.));
        t.observe(&s, start + WINDOW, false);
        assert_eq!(f.points(), t.frame(start + WINDOW, false).points());
        s.live = 70.;
        t.observe(&s, start + WINDOW, false);
        let next = t.frame(start + WINDOW, false);
        assert!(next.active && !next.estimated);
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
