//! Karplus-Strong plucked string with in-loop damping, and a shared body resonator.

use crate::delay::DelayLine;
use crate::filters::Biquad;
use crate::noise::Noise;
use crate::util::{clamp, flush};

#[derive(Clone)]
pub struct KsString {
    line: DelayLine,
    delay: f32,
    gain: f32,
    damp: f32,
    lp: f32,
    pub active: bool,
    quiet: u32,
}

impl KsString {
    pub fn new(sr: f32) -> KsString {
        // Lowest note about 30 Hz.
        KsString {
            line: DelayLine::new((sr / 30.0) as usize + 8),
            delay: 100.0,
            gain: 0.99,
            damp: 0.5,
            lp: 0.0,
            active: false,
            quiet: 0,
        }
    }

    /// Pluck at `freq` Hz. `bright` 0..1 sets the excitation colour and the loop damping, `t60` the decay time in seconds.
    pub fn pluck(&mut self, freq: f32, bright: f32, t60: f32, sr: f32, noise: &mut Noise) {
        let freq = clamp(freq, 30.0, sr * 0.4);
        let damp = clamp(0.25 + 0.7 * bright, 0.2, 0.95); // loop one-pole coefficient: higher is brighter
        let group = (1.0 - damp) / damp;
        let d = (sr / freq - group).max(4.0);
        self.delay = d;
        self.damp = damp;
        self.gain = 10.0f32.powf(-3.0 / (t60.max(0.1) * freq));
        self.lp = 0.0;
        // Excitation: noise low-passed by brightness, written as the initial contents of the loop.
        // Its RMS is known analytically (white sd 0.577, one-pole variance c/(2-c), window RMS 0.707),
        // so every pluck gets a similar level whatever its colour.
        let n = d as usize + 2;
        let c = clamp(0.15 + 0.8 * bright, 0.1, 0.95);
        let rms = (c / (2.0 - c)).sqrt() * 0.577 * 0.707;
        let g = 0.09 / rms;
        let mut y = 0.0;
        for i in 0..n {
            y += c * (noise.white() - y);
            let w = ((i as f32 + 0.5) / n as f32 * std::f32::consts::PI).sin();
            self.line.push(y * w * g);
        }
        self.active = true;
        self.quiet = 0;
    }

    #[inline(always)]
    pub fn process(&mut self) -> f32 {
        if !self.active {
            return 0.0;
        }
        let y = self.line.tap_frac(self.delay - 1.0);
        self.lp = flush(self.lp + self.damp * (y - self.lp));
        self.line.push(self.lp * self.gain);
        if y.abs() < 1.0e-5 {
            self.quiet += 1;
            if self.quiet > 4800 {
                self.active = false;
            }
        } else {
            self.quiet = 0;
        }
        y
    }
}

/// Wooden-box body: three fixed resonances mixed with the direct sound.
#[derive(Clone)]
pub struct Body {
    bands: [Biquad; 3],
}

impl Body {
    pub fn new(sr: f32) -> Body {
        let mut bands = [Biquad::new(); 3];
        bands[0].bandpass(190.0, 6.0, sr);
        bands[1].bandpass(410.0, 8.0, sr);
        bands[2].bandpass(1150.0, 5.0, sr);
        Body { bands }
    }

    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        x * 0.8
            + self.bands[0].process(x) * 0.5
            + self.bands[1].process(x) * 0.4
            + self.bands[2].process(x) * 0.35
    }
}
