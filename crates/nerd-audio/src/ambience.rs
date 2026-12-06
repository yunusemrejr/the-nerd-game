//! World bed: wind, snowfall and rain, with an indoor/outdoor crossfade.

use crate::env::Smooth;
use crate::filters::Svf;
use crate::grains::GrainCloud;
use crate::noise::{Noise, Wander};
use crate::util::{clamp, lerp, CTRL};

const WIND_BASE: [f32; 3] = [210.0, 520.0, 1150.0];
const WIND_Q: [f32; 3] = [3.0, 4.5, 6.0];
const WIND_MIX: [f32; 3] = [1.0, 0.85, 0.55];

pub struct Ambience {
    sr: f32,
    dt: f32,
    wind: Smooth,
    snow: Smooth,
    rain: Smooth,
    noise: [Noise; 2],
    ctl: Noise,
    gust: Wander,
    drift: [Wander; 3],
    wind_f: [[Svf; 3]; 2],
    wind_lvl: f32,
    wind_target: f32,
    band_gain: [f32; 3],
    hiss: [Svf; 2],
    hiss_lvl: f32,
    rain_bed: [Svf; 2],
    rain_rumble: [Svf; 2],
    rain_lvl: f32,
    cloud: GrainCloud,
    cloud_noise: Noise,
}

impl Ambience {
    pub fn new(sr: f32, seed: u64) -> Ambience {
        let mut hiss = [Svf::new(); 2];
        let mut rain_bed = [Svf::new(); 2];
        let mut rain_rumble = [Svf::new(); 2];
        for i in 0..2 {
            hiss[i].set(7000.0, 0.6, sr);
            rain_bed[i].set(3200.0, 0.7, sr);
            rain_rumble[i].set(180.0, 0.8, sr);
        }
        let rate = sr / CTRL as f32;
        Ambience {
            sr,
            dt: CTRL as f32 / sr,
            wind: Smooth::new(0.0, 0.6, rate),
            snow: Smooth::new(0.0, 1.0, rate),
            rain: Smooth::new(0.0, 1.0, rate),
            noise: [Noise::new(seed, 11), Noise::new(seed, 12)],
            ctl: Noise::new(seed, 13),
            gust: Wander::new(sr, 1.4, 2.0, 6.0, 0.4),
            drift: [
                Wander::new(sr, 2.5, 1.5, 5.0, 0.5),
                Wander::new(sr, 2.0, 1.5, 4.5, 0.5),
                Wander::new(sr, 1.6, 1.0, 4.0, 0.5),
            ],
            wind_f: [[Svf::new(); 3]; 2],
            wind_lvl: 0.0,
            wind_target: 0.0,
            band_gain: [0.0; 3],
            hiss,
            hiss_lvl: 0.0,
            rain_bed,
            rain_rumble,
            rain_lvl: 0.0,
            cloud: GrainCloud::new(40, sr),
            cloud_noise: Noise::new(seed, 14),
        }
    }

    pub fn set(&mut self, wind: f32, snow: f32, rain: f32) {
        self.wind.set(clamp(wind, 0.0, 1.0));
        self.snow.set(clamp(snow, 0.0, 1.0));
        self.rain.set(clamp(rain, 0.0, 1.0));
    }

    /// Once per control block.
    pub fn control(&mut self) {
        let w = self.wind.next();
        let snow = self.snow.next();
        let rain = self.rain.next();
        let gust = self.gust.tick(self.dt, &mut self.ctl);
        // Wind level rises faster than linear so a light breeze stays quiet; gusts swing it by about 8 dB.
        self.wind_target = w.powf(1.4) * (0.3 + 0.7 * gust) * 2.2;
        for b in 0..3 {
            let d = self.drift[b].tick(self.dt, &mut self.ctl);
            let centre = WIND_BASE[b] * (0.65 + 1.2 * w) * (0.8 + 0.4 * d) * (0.85 + 0.3 * gust);
            let q = WIND_Q[b] * (0.8 + 0.5 * d);
            let mut f = Svf::new();
            f.set(centre, q, self.sr);
            self.wind_f[0][b].copy_coefs(&f);
            self.wind_f[1][b].copy_coefs(&f);
            // Weight bands by the band's own drift so the colour moves, not only the pitch.
            self.band_gain[b] =
                WIND_MIX[b] * (0.6 + 0.8 * d) * (q * centre / self.sr * 2.0).sqrt() * 2.2;
        }
        self.hiss_lvl = snow * 0.09;
        self.rain_lvl = rain;

        // Snow ticks: rare, tiny.
        if self.ctl.unit() < snow * 5.0 * self.dt {
            let f = self.ctl.range(4500.0, 10_000.0);
            let a = 0.01 + 0.03 * self.ctl.unit();
            let p = self.ctl.range(-0.8, 0.8);
            self.cloud
                .spawn(self.ctl.range(0.0006, 0.0016), f, 2.0, a, p);
        }
        // Rain droplets: density from rain amount.
        let rate = rain * 220.0 + rain * rain * 380.0;
        let mut p = rate * self.dt;
        while p > 0.0 {
            if self.ctl.unit() < p.min(1.0) {
                let pitch = (self.ctl.range(-1.0, 1.0) * 0.8).exp2();
                let f = 3200.0 * pitch;
                let a = 0.02 + 0.07 * self.ctl.unit().powi(3);
                let len = self.ctl.range(0.003, 0.010);
                let pan = self.ctl.range(-0.9, 0.9);
                self.cloud.spawn(len, f, self.ctl.range(5.0, 11.0), a, pan);
            }
            p -= 1.0;
        }
    }

    #[inline]
    pub fn process(&mut self) -> (f32, f32) {
        self.wind_lvl += 0.0015 * (self.wind_target - self.wind_lvl);
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let n = self.noise[ch].pink();
            let mut s = 0.0;
            if self.wind_lvl > 1.0e-5 {
                for b in 0..3 {
                    s += self.wind_f[ch][b].band(n) * self.band_gain[b];
                }
                s *= self.wind_lvl;
            }
            if self.hiss_lvl > 1.0e-5 {
                s += self.hiss[ch].band(self.noise[ch].white()) * self.hiss_lvl;
            }
            if self.rain_lvl > 1.0e-4 {
                let w = self.noise[ch].white();
                s += self.rain_bed[ch].band(w) * (0.2 * self.rain_lvl)
                    + self.rain_rumble[ch].band(w) * (0.2 * self.rain_lvl * self.rain_lvl);
            }
            out[ch] = s;
        }
        let (gl, gr) = self.cloud.process(&mut self.cloud_noise);
        (out[0] + gl, out[1] + gr)
    }
}

/// Indoor/outdoor treatment of the ambience bus: a low-pass whose cutoff and level follow `indoor` (0..1).
pub fn indoor_cutoff(indoor: f32) -> f32 {
    lerp(16_000.0, 650.0, indoor)
}

pub fn indoor_level(indoor: f32) -> f32 {
    lerp(1.0, 0.55, indoor)
}
