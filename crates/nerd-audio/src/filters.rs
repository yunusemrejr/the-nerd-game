//! Filters: biquad, state-variable (TPT), one-pole and DC blocker.

use crate::util::{clamp, flush, PI, TAU};

/// RBJ biquad, transposed direct form II.
#[derive(Clone, Copy)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn new() -> Biquad {
        Biquad {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn set(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let inv = 1.0 / a0;
        self.b0 = b0 * inv;
        self.b1 = b1 * inv;
        self.b2 = b2 * inv;
        self.a1 = a1 * inv;
        self.a2 = a2 * inv;
    }

    fn trig(fc: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let w = TAU * clamp(fc, 10.0, sr * 0.45) / sr;
        let alpha = w.sin() / (2.0 * q.max(0.05));
        (w.cos(), alpha, w)
    }

    pub fn lowpass(&mut self, fc: f32, q: f32, sr: f32) {
        let (c, a, _) = Self::trig(fc, q, sr);
        self.set(
            (1.0 - c) * 0.5,
            1.0 - c,
            (1.0 - c) * 0.5,
            1.0 + a,
            -2.0 * c,
            1.0 - a,
        );
    }

    pub fn highpass(&mut self, fc: f32, q: f32, sr: f32) {
        let (c, a, _) = Self::trig(fc, q, sr);
        self.set(
            (1.0 + c) * 0.5,
            -(1.0 + c),
            (1.0 + c) * 0.5,
            1.0 + a,
            -2.0 * c,
            1.0 - a,
        );
    }

    /// Constant 0 dB peak gain band-pass.
    pub fn bandpass(&mut self, fc: f32, q: f32, sr: f32) {
        let (c, a, _) = Self::trig(fc, q, sr);
        self.set(a, 0.0, -a, 1.0 + a, -2.0 * c, 1.0 - a);
    }

    pub fn peak(&mut self, fc: f32, q: f32, gain_db: f32, sr: f32) {
        let (c, a, _) = Self::trig(fc, q, sr);
        let amp = (gain_db * 0.083_048_2).exp2(); // 10^(dB/40)
        self.set(
            1.0 + a * amp,
            -2.0 * c,
            1.0 - a * amp,
            1.0 + a / amp,
            -2.0 * c,
            1.0 - a / amp,
        );
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = flush(self.b1 * x - self.a1 * y + self.z2);
        self.z2 = flush(self.b2 * x - self.a2 * y);
        y
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

impl Default for Biquad {
    fn default() -> Self {
        Biquad::new()
    }
}

/// Outputs of one state-variable filter step.
#[derive(Clone, Copy, Default)]
pub struct SvfOut {
    pub lp: f32,
    pub bp: f32,
    pub hp: f32,
}

/// Topology-preserving-transform state-variable filter: stable under fast modulation.
#[derive(Clone, Copy)]
pub struct Svf {
    g: f32,
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    ic1: f32,
    ic2: f32,
}

impl Svf {
    /// Const placeholder for static initialisers; call `set` before use.
    pub const fn const_default() -> Svf {
        Svf {
            g: 0.0,
            k: 1.0,
            a1: 1.0,
            a2: 0.0,
            a3: 0.0,
            ic1: 0.0,
            ic2: 0.0,
        }
    }

    pub fn new() -> Svf {
        let mut s = Svf {
            g: 0.0,
            k: 0.0,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            ic1: 0.0,
            ic2: 0.0,
        };
        s.set(1000.0, 0.7, 48_000.0);
        s
    }

    /// Cutoff in Hz and Q (0.5 = no resonance, higher rings).
    pub fn set(&mut self, fc: f32, q: f32, sr: f32) {
        self.g = (PI * clamp(fc, 5.0, sr * 0.45) / sr).tan();
        self.k = 1.0 / q.max(0.1);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }

    /// Copy the coefficients (not the state) of another filter.
    pub fn copy_coefs(&mut self, o: &Svf) {
        self.g = o.g;
        self.k = o.k;
        self.a1 = o.a1;
        self.a2 = o.a2;
        self.a3 = o.a3;
    }

    #[inline(always)]
    pub fn process(&mut self, v0: f32) -> SvfOut {
        let v3 = v0 - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        SvfOut {
            lp: v2,
            bp: v1,
            hp: v0 - self.k * v1 - v2,
        }
    }

    /// Band-pass with unity gain at the centre (bp scaled by k).
    #[inline(always)]
    pub fn band(&mut self, x: f32) -> f32 {
        let o = self.process(x);
        o.bp * self.k
    }

    #[inline(always)]
    pub fn low(&mut self, x: f32) -> f32 {
        self.process(x).lp
    }

    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }
}

impl Default for Svf {
    fn default() -> Self {
        Svf::new()
    }
}

/// One-pole low-pass with a coefficient set directly or from a cutoff.
#[derive(Clone, Copy, Default)]
pub struct OnePole {
    pub k: f32,
    pub y: f32,
}

impl OnePole {
    pub fn new(fc: f32, sr: f32) -> OnePole {
        let mut o = OnePole { k: 0.0, y: 0.0 };
        o.set_cutoff(fc, sr);
        o
    }

    pub fn set_cutoff(&mut self, fc: f32, sr: f32) {
        self.k = 1.0 - (-TAU * clamp(fc, 1.0, sr * 0.45) / sr).exp();
    }

    #[inline(always)]
    pub fn low(&mut self, x: f32) -> f32 {
        self.y = flush(self.y + self.k * (x - self.y));
        self.y
    }

    #[inline(always)]
    pub fn high(&mut self, x: f32) -> f32 {
        x - self.low(x)
    }
}

/// DC blocker (high-pass at about 10 Hz).
#[derive(Clone, Copy, Default)]
pub struct DcBlock {
    x1: f32,
    y1: f32,
}

impl DcBlock {
    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + 0.9995 * self.y1;
        self.x1 = x;
        self.y1 = flush(y);
        y
    }
}
