//! Output stage: slow gain reduction plus a bounded soft clip, so the output never exceeds -1 dBFS.

use crate::util::tau_coef;

/// -1 dBFS.
pub const CEILING: f32 = 0.891_250_9;
const KNEE: f32 = 0.62;

pub struct Limiter {
    env: f32,
    gain: f32,
    atk: f32,
    rel: f32,
    /// Count of non-finite samples replaced by silence (a bug indicator; tests assert 0).
    pub nonfinite: u32,
}

impl Limiter {
    pub fn new(sr: f32) -> Limiter {
        Limiter {
            env: 0.0,
            gain: 1.0,
            atk: tau_coef(0.002, sr),
            rel: tau_coef(0.25, sr),
            nonfinite: 0,
        }
    }

    #[inline(always)]
    fn clip(x: f32) -> f32 {
        let a = x.abs();
        if a <= KNEE {
            x
        } else {
            // Tanh-like knee that approaches CEILING asymptotically (rational form, no transcendental).
            let room = CEILING - KNEE;
            let u = (a - KNEE) / room;
            let y = KNEE + room * (u / (1.0 + u));
            y.copysign(x)
        }
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (l, r) = if l.is_finite() && r.is_finite() {
            (l, r)
        } else {
            self.nonfinite += 1;
            (0.0, 0.0)
        };
        let peak = l.abs().max(r.abs());
        let k = if peak > self.env { self.atk } else { self.rel };
        self.env += k * (peak - self.env);
        let target = if self.env > 0.7 { 0.7 / self.env } else { 1.0 };
        let kg = if target < self.gain {
            self.atk
        } else {
            self.rel
        };
        self.gain += kg * (target - self.gain);
        (Self::clip(l * self.gain), Self::clip(r * self.gain))
    }
}
