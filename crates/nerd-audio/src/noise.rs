//! Noise sources and slow random movement, all seeded.

use crate::util::{flush, tau_coef};
use nerd_math::Pcg32;

/// Seeded noise generator with white, pink and brown outputs.
#[derive(Clone)]
pub struct Noise {
    rng: Pcg32,
    b0: f32,
    b1: f32,
    b2: f32,
    brown: f32,
}

impl Noise {
    pub fn new(seed: u64, stream: u64) -> Noise {
        Noise {
            rng: Pcg32::new(seed, stream),
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            brown: 0.0,
        }
    }

    /// Uniform white noise in [-1, 1).
    #[inline(always)]
    pub fn white(&mut self) -> f32 {
        (self.rng.next_u32() as i32) as f32 * (1.0 / 2_147_483_648.0)
    }

    /// Uniform in [0, 1).
    #[inline(always)]
    pub fn unit(&mut self) -> f32 {
        self.rng.next_f32()
    }

    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        self.rng.range(lo, hi)
    }

    #[inline]
    pub fn below(&mut self, n: u32) -> u32 {
        self.rng.below(n)
    }

    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.rng.chance(p)
    }

    /// Approximately normal, mean 0, sd 1.
    #[inline]
    pub fn gauss(&mut self) -> f32 {
        self.rng.gaussian()
    }

    /// Pink-ish noise (three-pole filter of white, roughly -3 dB per octave), level about the same as white.
    #[inline]
    pub fn pink(&mut self) -> f32 {
        let w = self.white();
        self.b0 = flush(0.997_65 * self.b0 + w * 0.099_046);
        self.b1 = flush(0.963 * self.b1 + w * 0.296_516_4);
        self.b2 = flush(0.57 * self.b2 + w * 1.052_691_3);
        (self.b0 + self.b1 + self.b2 + w * 0.184_8) * 0.25
    }

    /// Brown noise (leaky integrated white), level about 0.2.
    #[inline]
    pub fn brown(&mut self) -> f32 {
        let w = self.white();
        self.brown = flush((self.brown + 0.02 * w) * 0.998);
        self.brown * 1.1
    }
}

/// Smoothed random walk in [0, 1] (gusts, slow drifts). Call `tick` once per control block.
#[derive(Clone)]
pub struct Wander {
    pub value: f32,
    target: f32,
    timer: f32,
    k: f32,
    min_hold: f32,
    max_hold: f32,
}

impl Wander {
    /// `smooth_s` is the smoothing time; a new target is drawn every `min_hold..max_hold` seconds.
    pub fn new(sr: f32, smooth_s: f32, min_hold: f32, max_hold: f32, start: f32) -> Wander {
        Wander {
            value: start,
            target: start,
            timer: 0.0,
            k: tau_coef(smooth_s, sr / crate::util::CTRL as f32),
            min_hold,
            max_hold,
        }
    }

    pub fn tick(&mut self, dt: f32, noise: &mut Noise) -> f32 {
        self.timer -= dt;
        if self.timer <= 0.0 {
            self.timer = noise.range(self.min_hold, self.max_hold);
            // Pulled towards the middle so long excursions are rare.
            let r = noise.unit();
            self.target = 0.5 + (r - 0.5) * 0.5 + (noise.unit() - 0.5) * 0.5;
        }
        self.value += self.k * (self.target - self.value);
        self.value
    }
}
