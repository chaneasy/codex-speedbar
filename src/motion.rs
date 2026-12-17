use std::time::Instant;
#[derive(Default)]
pub struct Motion {
    position: f64,
    velocity: f64,
    target: f64,
    last: Option<Instant>,
}
impl Motion {
    pub fn moving(&self) -> bool {
        self.position != self.target || self.velocity != 0.
    }
    pub fn pause(&mut self, now: Instant) {
        self.last = Some(now);
    }
    pub fn update(&mut self, now: Instant, open: bool, reduced: bool) -> f64 {
        let target = if open { 1. } else { 0. };
        if reduced {
            self.position = target;
            self.velocity = 0.;
        } else if self.moving()
            && let Some(last) = self.last
        {
            let dt = now.duration_since(last).as_secs_f64();
            let omega = if self.target == 0. { 30. } else { 25. };
            let offset = self.position - self.target;
            let slope = self.velocity + omega * offset;
            let decay = (-omega * dt).exp();
            self.position = self.target + (offset + slope * dt) * decay;
            self.velocity = (self.velocity - omega * slope * dt) * decay;
            if (self.position - self.target).abs() < 0.001 && self.velocity.abs() < 0.04 {
                self.position = self.target;
                self.velocity = 0.;
            }
        }
        self.last = Some(now);
        self.target = target;
        self.position
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Stroke {
    pub x: f64,
    pub dx: f64,
    pub dy: f64,
    pub alpha: f64,
}
pub fn icon(ms: u64, animate: bool) -> [Stroke; 3] {
    const WAVE: [f64; 12] = [5., 6., 8., 11., 14., 16., 15., 13., 10., 8., 6., 5.];
    std::array::from_fn(|i| {
        let j = ((ms / 80 % 12) as usize + [0, 8, 4][i]) % 12;
        let h = if animate {
            WAVE[j] + (WAVE[(j + 1) % 12] - WAVE[j]) * (ms % 80) as f64 / 80.
        } else {
            [6., 10., 14.][i]
        };
        Stroke {
            x: 1.8 + 4.8 * i as f64,
            dx: (h - 3.) * 0.21255656,
            dy: h - 3.,
            alpha: if animate {
                0.52 + (h - 5.) * 0.48 / 11.
            } else {
                1.
            },
        }
    })
}
