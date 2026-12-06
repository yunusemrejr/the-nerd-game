//! Feedback delay network reverb: 8 lines in one buffer, Householder mixing, per-line damping, slow modulation on two lines.

use crate::delay::Allpass;
use crate::util::{fast_sin, flush, CTRL, TAU};

const N: usize = 8;
const BASE: [f32; N] = [
    1087.0, 1283.0, 1481.0, 1699.0, 1877.0, 2063.0, 2251.0, 2423.0,
];
const MODULATED: [usize; 2] = [1, 6];

pub struct Reverb {
    sr: f32,
    buf: Vec<f32>,
    cap: usize,
    mask: usize,
    w: usize,
    len: [f32; N],
    gain: [f32; N],
    d_int: [usize; N],
    d_frac: f32,
    d_frac2: f32,
    damp_k: f32,
    damp_y: [f32; N],
    mod_depth: f32,
    mod_phase: [f32; 2],
    mod_inc: [f32; 2],
    diffuser: [Allpass; 2],
}

impl Reverb {
    /// `size` scales all delay lengths (1.0 is a mid-size room, 1.6 a hall).
    pub fn new(sr: f32, size: f32, rt60: f32, damp_hz: f32) -> Reverb {
        let scale = sr / 48_000.0;
        let max_len = (BASE[N - 1] * scale * size.max(1.0) * 1.1) as usize + 64;
        let cap = max_len.next_power_of_two();
        let mut r = Reverb {
            sr,
            buf: vec![0.0; cap * N],
            cap,
            mask: cap - 1,
            w: 0,
            len: [0.0; N],
            gain: [0.0; N],
            d_int: [0; N],
            d_frac: 0.0,
            d_frac2: 0.0,
            damp_k: 0.5,
            damp_y: [0.0; N],
            mod_depth: 2.0 * scale,
            mod_phase: [0.0, 0.5],
            mod_inc: [0.13 / sr * CTRL as f32, 0.17 / sr * CTRL as f32],
            diffuser: [
                Allpass::new((142.0 * scale) as usize, 0.6),
                Allpass::new((107.0 * scale) as usize, 0.6),
            ],
        };
        r.configure(size, rt60, damp_hz);
        r.control();
        r
    }

    /// Set size, decay time (seconds to -60 dB) and damping cutoff.
    pub fn configure(&mut self, size: f32, rt60: f32, damp_hz: f32) {
        let scale = self.sr / 48_000.0;
        for i in 0..N {
            self.len[i] =
                (BASE[i] * scale * size).min(self.cap as f32 - 8.0 - self.mod_depth * 2.0);
            let secs = self.len[i] / self.sr;
            self.gain[i] = 10.0f32.powf(-3.0 * secs / rt60.max(0.05));
        }
        self.damp_k = 1.0 - (-TAU * damp_hz.clamp(200.0, self.sr * 0.45) / self.sr).exp();
    }

    /// Slow modulation of two line lengths; once per control block.
    pub fn control(&mut self) {
        for i in 0..N {
            self.d_int[i] = self.len[i] as usize;
        }
        for (k, &line) in MODULATED.iter().enumerate() {
            self.mod_phase[k] += self.mod_inc[k];
            if self.mod_phase[k] >= 1.0 {
                self.mod_phase[k] -= 1.0;
            }
            let d = self.len[line] + self.mod_depth * fast_sin(self.mod_phase[k]);
            self.d_int[line] = d as usize;
            let f = d - self.d_int[line] as f32;
            if k == 0 {
                self.d_frac = f;
            } else {
                self.d_frac2 = f;
            }
        }
    }

    /// Feed one sample (mono sum of the two inputs); returns the wet stereo sample.
    #[inline]
    pub fn process(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let d0 = self.diffuser[0].process((in_l + in_r) * 0.5);
        let x = self.diffuser[1].process(d0) * 0.35;
        let w = self.w;
        let mask = self.mask;
        let mut v = [0.0f32; N];
        let mut sum = 0.0;
        for i in 0..N {
            let base = i * self.cap;
            let mut t = self.buf[base + (w.wrapping_sub(self.d_int[i]) & mask)];
            if i == MODULATED[0] || i == MODULATED[1] {
                let f = if i == MODULATED[0] {
                    self.d_frac
                } else {
                    self.d_frac2
                };
                let t2 = self.buf[base + (w.wrapping_sub(self.d_int[i] + 1) & mask)];
                t += (t2 - t) * f;
            }
            self.damp_y[i] = flush(self.damp_y[i] + self.damp_k * (t - self.damp_y[i]));
            let t = self.damp_y[i] * self.gain[i];
            v[i] = t;
            sum += t;
        }
        let mix = sum * (2.0 / N as f32);
        let nw = (w + 1) & mask;
        let mut l = 0.0;
        let mut r = 0.0;
        for i in 0..N {
            // Injection with alternating signs so the lines start decorrelated.
            let inj = if i & 1 == 0 { x } else { -x };
            self.buf[i * self.cap + nw] = v[i] - mix + inj;
            if i & 1 == 0 {
                l += v[i];
            } else {
                r += v[i];
            }
        }
        self.w = nw;
        (l * 0.5, r * 0.5)
    }
}
