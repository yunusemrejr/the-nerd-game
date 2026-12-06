//! The engine: owns every generator, routes events, mixes, applies the reverbs and the output limiter.

use crate::ambience::{indoor_cutoff, indoor_level, Ambience};
use crate::env::Smooth;
use crate::filters::Svf;
use crate::limiter::Limiter;
use crate::music::Music;
use crate::reverb::Reverb;
use crate::sfx::Sfx;
use crate::util::{clamp, finite_or, saturate, CTRL};

/// Event kinds (docs/ABI.md "AudioEvent").
pub mod kind {
    pub const FOOTSTEP: u32 = 1;
    pub const AMBIENCE: u32 = 2;
    pub const ZONE: u32 = 3;
    pub const MOOD: u32 = 4;
    pub const UI: u32 = 5;
    pub const CREATURE: u32 = 6;
    pub const DOOR: u32 = 7;
    pub const INK: u32 = 8;
    pub const EUREKA: u32 = 9;
    pub const THUNDER: u32 = 10;
    /// Settings (not game events): music, effects and ambience volume, `a` in 0..1.
    pub const VOLUME_MUSIC: u32 = 100;
    pub const VOLUME_EFFECTS: u32 = 101;
    pub const VOLUME_AMBIENCE: u32 = 102;
}

const HALL_WET: f32 = 0.5;
const ROOM_WET: f32 = 0.55;

pub struct Engine {
    sr: f32,
    amb: Ambience,
    sfx: Sfx,
    music: Music,
    hall: Reverb,
    room: Reverb,
    limiter: Limiter,
    amb_lp: [Svf; 2],
    amb_gain: f32,
    indoor: Smooth,
    vol_music: Smooth,
    vol_fx: Smooth,
    vol_amb: Smooth,
    last_zone: Option<usize>,
    pos: usize,
}

impl Engine {
    pub fn new(sample_rate: f32, seed: u64) -> Engine {
        let sr = clamp(finite_or(sample_rate, 48_000.0), 8_000.0, 192_000.0);
        let rate = sr / CTRL as f32;
        let mut lp = Svf::new();
        lp.set(16_000.0, 0.7, sr);
        Engine {
            sr,
            amb: Ambience::new(sr, seed),
            sfx: Sfx::new(sr, seed),
            music: Music::new(sr, seed),
            hall: Reverb::new(sr, 1.6, 5.5, 4500.0),
            room: Reverb::new(sr, 0.5, 0.7, 5000.0),
            limiter: Limiter::new(sr),
            amb_lp: [lp; 2],
            amb_gain: 1.0,
            indoor: Smooth::new(0.0, 1.2, rate),
            vol_music: Smooth::new(1.0, 0.1, rate),
            vol_fx: Smooth::new(1.0, 0.1, rate),
            vol_amb: Smooth::new(1.0, 0.1, rate),
            last_zone: None,
            pos: 0,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    /// Number of non-finite samples the limiter had to replace (should stay 0).
    pub fn nonfinite_count(&self) -> u32 {
        self.limiter.nonfinite
    }

    /// True while the music generator is inside a rest between phrases.
    pub fn music_resting(&self) -> bool {
        self.music.is_resting()
    }

    pub fn phrases_started(&self) -> u32 {
        self.music.phrases_started
    }

    pub fn active_voices(&self) -> usize {
        self.sfx.active_voices()
    }

    /// Handle one event. Unknown kinds and non-finite arguments are ignored or replaced by neutral values.
    pub fn event(&mut self, kind_id: u32, a: f32, b: f32, c: f32) {
        match kind_id {
            kind::FOOTSTEP => self.sfx.footstep(a, b, c),
            kind::AMBIENCE => self
                .amb
                .set(finite_or(a, 0.0), finite_or(b, 0.0), finite_or(c, 0.0)),
            kind::ZONE => {
                let zone = clamp(finite_or(a, 0.0).round(), 0.0, 9.0) as usize;
                self.music.set_zone(zone, finite_or(b, 12.0));
                self.indoor
                    .set(if finite_or(c, 0.0) > 0.5 { 1.0 } else { 0.0 });
                if self.last_zone != Some(zone) {
                    self.last_zone = Some(zone);
                    self.sfx.zone_swell(zone);
                }
            }
            kind::MOOD => {
                self.music
                    .set_mood(finite_or(a, 0.3), finite_or(b, 0.2), finite_or(c, 0.3))
            }
            kind::UI => self.sfx.ui(a),
            kind::CREATURE => self.sfx.creature(a, b, c),
            kind::DOOR => self.sfx.door(a, b),
            kind::INK => self.sfx.ink(a, b),
            kind::EUREKA => self.sfx.eureka(a),
            kind::THUNDER => self.sfx.thunder(a),
            kind::VOLUME_MUSIC => self.vol_music.set(saturate(finite_or(a, 1.0))),
            kind::VOLUME_EFFECTS => self.vol_fx.set(saturate(finite_or(a, 1.0))),
            kind::VOLUME_AMBIENCE => self.vol_amb.set(saturate(finite_or(a, 1.0))),
            _ => {}
        }
    }

    fn control(&mut self) {
        self.amb.control();
        self.sfx.control();
        self.music.control();
        self.hall.control();
        self.room.control();
        let ind = self.indoor.next();
        self.vol_music.next();
        self.vol_fx.next();
        self.vol_amb.next();
        let mut f = Svf::new();
        f.set(indoor_cutoff(ind), 0.7, self.sr);
        self.amb_lp[0].copy_coefs(&f);
        self.amb_lp[1].copy_coefs(&f);
        self.amb_gain = indoor_level(ind);
    }

    /// Render `out.len() / 2` stereo frames (interleaved L, R). An odd trailing sample is zeroed.
    pub fn render(&mut self, out: &mut [f32]) {
        let (frames, _) = out.as_chunks_mut::<2>();
        for frame in frames {
            if self.pos == 0 {
                self.control();
            }
            self.pos += 1;
            if self.pos == CTRL {
                self.pos = 0;
            }
            let (ar, al) = {
                let (l, r) = self.amb.process();
                (self.amb_lp[1].low(r), self.amb_lp[0].low(l))
            };
            let ind = self.indoor.cur;
            let amb_g = self.amb_gain * self.vol_amb.cur * 0.9;
            let (al, ar) = (al * amb_g, ar * amb_g);
            let s = self.sfx.process();
            let m = self.music.process();
            let fx = self.vol_fx.cur;
            let mu = self.vol_music.cur;
            let dry_l = al + s.l * fx + m.l * mu;
            let dry_r = ar + s.r * fx + m.r * mu;
            let hall_in = s.send * fx + m.send * mu;
            let (hl, hr) = self.hall.process(hall_in, hall_in);
            let room_in = ind * ((al + ar) * 0.25 + (s.l + s.r) * fx * 0.3);
            let (rl, rr) = if ind > 0.002 {
                self.room.process(room_in, room_in)
            } else {
                (0.0, 0.0)
            };
            let (ol, or) = self.limiter.process(
                dry_l + hl * HALL_WET + rl * ROOM_WET * ind,
                dry_r + hr * HALL_WET + rr * ROOM_WET * ind,
            );
            frame[0] = ol;
            frame[1] = or;
        }
        if out.len() % 2 == 1 {
            let n = out.len();
            out[n - 1] = 0.0;
        }
    }
}
