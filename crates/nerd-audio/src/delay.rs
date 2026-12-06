//! Delay lines (preallocated ring buffers) and Schroeder allpass.

use crate::util::flush;

#[derive(Clone)]
pub struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    w: usize,
}

impl DelayLine {
    /// Room for delays up to `max_samples`.
    pub fn new(max_samples: usize) -> DelayLine {
        let n = (max_samples + 4).next_power_of_two();
        DelayLine {
            buf: vec![0.0; n],
            mask: n - 1,
            w: 0,
        }
    }

    #[inline(always)]
    pub fn push(&mut self, x: f32) {
        self.w = (self.w + 1) & self.mask;
        self.buf[self.w] = x;
    }

    /// Sample written `d` pushes ago (d = 0 is the latest).
    #[inline(always)]
    pub fn tap(&self, d: usize) -> f32 {
        self.buf[(self.w.wrapping_sub(d)) & self.mask]
    }

    /// Fractional read with linear interpolation.
    #[inline(always)]
    pub fn tap_frac(&self, d: f32) -> f32 {
        let i = d as usize;
        let f = d - i as f32;
        let a = self.buf[(self.w.wrapping_sub(i)) & self.mask];
        let b = self.buf[(self.w.wrapping_sub(i + 1)) & self.mask];
        a + (b - a) * f
    }

    pub fn clear(&mut self) {
        for v in self.buf.iter_mut() {
            *v = 0.0;
        }
    }

    pub fn capacity(&self) -> usize {
        self.buf.len()
    }
}

/// Schroeder allpass (diffuser).
#[derive(Clone)]
pub struct Allpass {
    line: DelayLine,
    len: usize,
    g: f32,
}

impl Allpass {
    pub fn new(len: usize, g: f32) -> Allpass {
        Allpass {
            line: DelayLine::new(len + 1),
            len,
            g,
        }
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let d = self.line.tap(self.len - 1);
        let v = flush(x - self.g * d);
        self.line.push(v);
        d + self.g * v
    }
}
