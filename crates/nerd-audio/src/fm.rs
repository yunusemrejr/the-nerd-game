//! Two-operator FM bell and celesta voice.

use crate::env::Env;
use crate::util::{decay_mul, fast_sin};

#[derive(Clone, Copy)]
pub struct FmBell {
    pc: f32,
    pm: f32,
    inc_c: f32,
    inc_m: f32,
    index: f32,
    index_mul: f32,
    amp: Env,
    gain: f32,
    pub pan_l: f32,
    pub pan_r: f32,
    pub send: f32,
}

impl FmBell {
    pub const fn new() -> FmBell {
        FmBell {
            pc: 0.0,
            pm: 0.0,
            inc_c: 0.0,
            inc_m: 0.0,
            index: 0.0,
            index_mul: 0.0,
            amp: Env::idle(),
            gain: 0.0,
            pan_l: 0.7,
            pan_r: 0.7,
            send: 0.5,
        }
    }

    /// Strike: carrier `freq`, modulator at `ratio` x freq, modulation `index` that decays over `index_t60` seconds.
    #[allow(clippy::too_many_arguments)]
    pub fn strike(
        &mut self,
        freq: f32,
        ratio: f32,
        index: f32,
        index_t60: f32,
        t60: f32,
        gain: f32,
        sr: f32,
    ) {
        self.pc = 0.0;
        self.pm = 0.0;
        self.inc_c = freq / sr;
        self.inc_m = freq * ratio / sr;
        self.index = index;
        self.index_mul = decay_mul(index_t60, sr);
        self.amp.trigger(0.002, t60, sr);
        self.gain = gain;
    }

    #[inline(always)]
    pub fn active(&self) -> bool {
        self.amp.active()
    }

    #[inline(always)]
    pub fn process(&mut self) -> f32 {
        if !self.amp.active() {
            return 0.0;
        }
        let a = self.amp.next();
        self.index *= self.index_mul;
        self.pm += self.inc_m;
        self.pm -= self.pm.floor();
        let m = fast_sin(self.pm) * self.index;
        self.pc += self.inc_c;
        self.pc -= self.pc.floor();
        fast_sin(self.pc + m) * a * self.gain
    }
}

impl Default for FmBell {
    fn default() -> Self {
        FmBell::new()
    }
}
