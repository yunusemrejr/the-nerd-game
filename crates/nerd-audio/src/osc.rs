//! Oscillators.

use crate::util::fast_sin;

/// Phase accumulator in cycles.
#[derive(Clone, Copy, Default)]
pub struct Phase {
    pub p: f32,
}

impl Phase {
    #[inline(always)]
    pub fn advance(&mut self, inc: f32) -> f32 {
        let p = self.p;
        self.p += inc;
        if self.p >= 1.0 {
            self.p -= 1.0;
        }
        p
    }
}

#[derive(Clone, Copy, Default)]
pub struct Sine {
    ph: Phase,
}

impl Sine {
    #[inline(always)]
    pub fn next(&mut self, inc: f32) -> f32 {
        fast_sin(self.ph.advance(inc))
    }
}

/// PolyBLEP residual for a discontinuity at phase 0; `t` is the phase in [0,1), `dt` the increment.
#[inline(always)]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// Band-limited sawtooth (PolyBLEP), output in about [-1, 1].
#[derive(Clone, Copy, Default)]
pub struct Saw {
    ph: Phase,
}

impl Saw {
    pub fn with_phase(p: f32) -> Saw {
        Saw { ph: Phase { p } }
    }

    #[inline(always)]
    pub fn next(&mut self, inc: f32) -> f32 {
        let t = self.ph.advance(inc);
        2.0 * t - 1.0 - poly_blep(t, inc)
    }
}

/// Band-limited pulse train for glottal-style sources (PolyBLEP saw minus shifted saw).
#[derive(Clone, Copy, Default)]
pub struct Pulse {
    ph: Phase,
}

impl Pulse {
    pub const fn const_default() -> Pulse {
        Pulse {
            ph: Phase { p: 0.0 },
        }
    }

    #[inline(always)]
    pub fn next(&mut self, inc: f32, width: f32) -> f32 {
        let t = self.ph.advance(inc);
        let mut t2 = t + width;
        if t2 >= 1.0 {
            t2 -= 1.0;
        }
        let a = 2.0 * t - 1.0 - poly_blep(t, inc);
        let b = 2.0 * t2 - 1.0 - poly_blep(t2, inc);
        (a - b) * 0.5
    }
}
