//! Granular clouds: pools of very short band-passed noise bursts, used for rain, snow ticks and footsteps.

use crate::filters::Svf;
use crate::noise::Noise;
use crate::util::pan_gains;

#[derive(Clone, Copy)]
struct Grain {
    pos: f32,
    inc: f32,
    amp: f32,
    gl: f32,
    gr: f32,
    filter: Svf,
    active: bool,
}

pub struct GrainCloud {
    grains: Vec<Grain>,
    mask: u64,
    next: usize,
    sr: f32,
}

impl GrainCloud {
    pub fn new(max_grains: usize, sr: f32) -> GrainCloud {
        let g = Grain {
            pos: 0.0,
            inc: 0.0,
            amp: 0.0,
            gl: 0.0,
            gr: 0.0,
            filter: Svf::new(),
            active: false,
        };
        GrainCloud {
            grains: vec![g; max_grains.min(64)],
            mask: 0,
            next: 0,
            sr,
        }
    }

    /// Start a grain: `len_s` seconds long, band-pass at `freq` with `q`, peak amplitude `amp`.
    pub fn spawn(&mut self, len_s: f32, freq: f32, q: f32, amp: f32, pan: f32) {
        let sr = self.sr;
        let n = self.grains.len();
        // Reuse a free slot if there is one, otherwise steal the next round-robin slot.
        let mut slot = self.next;
        for k in 0..n {
            let i = (self.next + k) % n;
            if !self.grains[i].active {
                slot = i;
                break;
            }
        }
        self.next = (slot + 1) % n;
        self.mask |= 1 << slot;
        let (gl, gr) = pan_gains(pan);
        let g = &mut self.grains[slot];
        g.pos = 0.0;
        g.inc = 1.0 / (len_s.max(0.0005) * sr);
        // Normalise for the narrowness of the band so `amp` is roughly the RMS level of the grain.
        g.amp = amp * (q.max(0.3) * sr * 0.5 / freq.max(50.0)).sqrt() * 1.73;
        g.gl = gl;
        g.gr = gr;
        g.filter.reset();
        g.filter.set(freq, q, sr);
        g.active = true;
    }

    pub fn active_count(&self) -> usize {
        self.mask.count_ones() as usize
    }

    #[inline]
    pub fn process(&mut self, noise: &mut Noise) -> (f32, f32) {
        let mut l = 0.0;
        let mut r = 0.0;
        let mut mask = self.mask;
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let g = &mut self.grains[i];
            let t = g.pos;
            g.pos += g.inc;
            if g.pos >= 1.0 {
                g.active = false;
                self.mask &= !(1u64 << i);
            }
            // Raised parabola window, squared: smooth in and out.
            let w = 4.0 * t * (1.0 - t);
            let w = w * w;
            let s = g.filter.band(noise.white()) * w * g.amp;
            l += s * g.gl;
            r += s * g.gr;
        }
        (l, r)
    }
}
