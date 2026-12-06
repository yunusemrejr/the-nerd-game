//! Envelopes and parameter smoothers.

use crate::util::{decay_mul, tau_coef};

/// Linear attack, exponential decay to -60 dB, then idle.
#[derive(Clone, Copy)]
pub struct Env {
    v: f32,
    step: f32,
    mul: f32,
    attacking: bool,
    active: bool,
}

impl Env {
    pub const fn idle() -> Env {
        Env {
            v: 0.0,
            step: 0.0,
            mul: 0.0,
            attacking: false,
            active: false,
        }
    }

    /// Start (or restart from the current level) with the given attack and decay times in seconds.
    pub fn trigger(&mut self, attack: f32, decay: f32, sr: f32) {
        self.mul = decay_mul(decay, sr);
        if attack <= 1.0e-4 {
            self.v = 1.0;
            self.attacking = false;
        } else {
            self.step = 1.0 / (attack * sr);
            self.attacking = true;
        }
        self.active = true;
    }

    #[inline(always)]
    pub fn next(&mut self) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.attacking {
            self.v += self.step;
            if self.v >= 1.0 {
                self.v = 1.0;
                self.attacking = false;
            }
        } else {
            self.v *= self.mul;
            if self.v < 1.0e-4 {
                self.v = 0.0;
                self.active = false;
            }
        }
        self.v
    }

    #[inline(always)]
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn kill(&mut self) {
        self.v = 0.0;
        self.active = false;
    }
}

/// One-pole smoothed parameter.
#[derive(Clone, Copy)]
pub struct Smooth {
    pub cur: f32,
    pub target: f32,
    k: f32,
}

impl Smooth {
    /// `rate` is the number of `next` calls per second; `seconds` the smoothing time constant.
    pub fn new(start: f32, seconds: f32, rate: f32) -> Smooth {
        Smooth {
            cur: start,
            target: start,
            k: tau_coef(seconds, rate),
        }
    }

    #[inline(always)]
    pub fn next(&mut self) -> f32 {
        self.cur += self.k * (self.target - self.cur);
        self.cur
    }

    pub fn set(&mut self, target: f32) {
        self.target = target;
    }
}
