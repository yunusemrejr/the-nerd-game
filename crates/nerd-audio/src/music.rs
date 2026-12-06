//! Generative music: plucked strings, glassy FM bells, a breathy pad and a low pulse over just-intonation
//! harmony. Phrases of 20 to 60 seconds are built from Markov motifs and their variations, and are followed by rests.

use crate::env::Smooth;
use crate::filters::Svf;
use crate::fm::FmBell;
use crate::karplus::{Body, KsString};
use crate::noise::{Noise, Wander};
use crate::osc::Saw;
use crate::scales::{degree_hz, zone_harmony, Mode};
use crate::util::{clamp, fast_sin, lerp, pan_gains, saturate, tau_coef, CTRL};

#[derive(Clone, Copy, Default)]
pub struct MusicOut {
    pub l: f32,
    pub r: f32,
    pub send: f32,
}

const MOTIF_MAX: usize = 8;

#[derive(Clone, Copy)]
struct MNote {
    deg: i32,
    dur: f32,
    rest: bool,
}

#[derive(Clone, Copy)]
struct Motif {
    n: usize,
    notes: [MNote; MOTIF_MAX],
}

const NO_NOTE: MNote = MNote {
    deg: 0,
    dur: 1.0,
    rest: true,
};

impl Motif {
    /// A new motif by a first-order Markov walk over step sizes: steps are likely, leaps are rare and turn back.
    fn generate(rng: &mut Noise, mode_len: i32, start_hint: i32) -> Motif {
        let mut m = Motif {
            n: 3 + rng.below(4) as usize,
            notes: [NO_NOTE; MOTIF_MAX],
        };
        const STEPS: [i32; 7] = [-3, -2, -1, 0, 1, 2, 3];
        const BASE: [f32; 7] = [0.05, 0.13, 0.30, 0.07, 0.30, 0.13, 0.05];
        let mut deg = start_hint;
        let mut prev_step: i32 = 0;
        for i in 0..m.n {
            let mut w = BASE;
            for (k, s) in STEPS.iter().enumerate() {
                // After a leap, go back the other way; stay inside about an octave and a half of the start.
                if prev_step.abs() >= 2 && s.signum() == -prev_step.signum() {
                    w[k] *= 2.5;
                }
                let d = deg + s - start_hint;
                if d.abs() > mode_len + mode_len / 2 {
                    w[k] *= 0.1;
                }
                if i == 0 && *s != 0 {
                    w[k] *= 0.8;
                }
            }
            let total: f32 = w.iter().sum();
            let mut r = rng.unit() * total;
            let mut step = 0;
            for (k, wk) in w.iter().enumerate() {
                if r < *wk {
                    step = STEPS[k];
                    break;
                }
                r -= *wk;
            }
            if i > 0 {
                deg += step;
                prev_step = step;
            }
            let dur = match rng.below(20) {
                0..=5 => 1.0,
                6..=9 => 1.5,
                10..=16 => 2.0,
                _ => 3.0,
            };
            m.notes[i] = MNote {
                deg,
                dur,
                rest: i > 0 && rng.chance(0.12),
            };
        }
        // The last note rings longer.
        m.notes[m.n - 1].dur *= 1.5;
        m.notes[m.n - 1].rest = false;
        m
    }

    /// A related motif: repeat, transpose, invert, stretch or squeeze, fragment, or something new.
    fn vary(&self, rng: &mut Noise, mode_len: i32, start_hint: i32) -> Motif {
        let mut m = *self;
        match rng.below(10) {
            0..=2 => {}
            3..=4 => {
                let shift =
                    if rng.chance(0.5) { 1 } else { 2 } * if rng.chance(0.5) { 1 } else { -1 };
                for i in 0..m.n {
                    m.notes[i].deg += shift;
                }
            }
            5 => {
                let axis = m.notes[0].deg;
                for i in 0..m.n {
                    m.notes[i].deg = 2 * axis - m.notes[i].deg;
                }
            }
            6 => {
                for i in 0..m.n {
                    m.notes[i].dur *= 1.5;
                }
            }
            7 => {
                for i in 0..m.n {
                    m.notes[i].dur = (m.notes[i].dur * 0.75).max(0.75);
                }
            }
            8 => {
                if m.n > 3 {
                    let keep = m.n / 2;
                    let last = m.notes[m.n - 1];
                    m.notes[keep] = last;
                    m.n = keep + 1;
                }
            }
            _ => return Motif::generate(rng, mode_len, start_hint),
        }
        m
    }
}

/// Euclidean rhythm: whether step `i` of `n` carries one of `k` pulses.
fn euclid(k: usize, n: usize, i: usize) -> bool {
    k > 0 && (i * k) % n < k
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Rest,
    Phrase,
}

#[derive(Clone, Copy)]
struct PadTone {
    saws: [Saw; 3],
    freq: f32,
    target: f32,
    gain: f32,
}

pub struct Music {
    sr: f32,
    dt: f32,
    ctl: Noise,
    noise: Noise,
    mood: [Smooth; 3],
    hour: f32,
    zone: usize,
    pending_zone: Option<usize>,
    root: f32,
    mode: &'static Mode,
    // Transport.
    phase: Phase,
    phase_left: f32,
    beat: f32,
    beat_dur: f32,
    next_note: f32,
    motif: Motif,
    motif_i: usize,
    motif_done: bool,
    // Harmony.
    chord_root: i32,
    chord_left: f32,
    sus_left: f32,
    // Voices.
    strings: [KsString; 6],
    string_next: usize,
    body: Body,
    bells: [FmBell; 8],
    bell_next: usize,
    pad: [PadTone; 3],
    pad_l: Svf,
    pad_r: Svf,
    pad_cut: Wander,
    pad_level: Smooth,
    breath: Svf,
    // Sub.
    sub_ph: f32,
    sub_inc: f32,
    sub_target: f32,
    sub_env: f32,
    sub_mul: f32,
    sub_drone: Smooth,
    euclid_step: usize,
    euclid_clock: f32,
    euclid_rot: usize,
    pad_glide: f32,
    bell_pan: Wander,
    pub phrases_started: u32,
}

impl Music {
    pub fn new(sr: f32, seed: u64) -> Music {
        let rate = sr / CTRL as f32;
        let z = zone_harmony(0);
        let mut ctl = Noise::new(seed, 31);
        let mode_len = z.mode.ratios.len() as i32;
        let motif = Motif::generate(&mut ctl, mode_len, 0);
        let mut breath = Svf::new();
        breath.set(900.0, 3.0, sr);
        Music {
            sr,
            dt: CTRL as f32 / sr,
            ctl,
            noise: Noise::new(seed, 32),
            mood: [
                Smooth::new(0.3, 1.0, rate),
                Smooth::new(0.2, 1.0, rate),
                Smooth::new(0.3, 1.0, rate),
            ],
            hour: 12.0,
            zone: 0,
            pending_zone: None,
            root: z.root_hz,
            mode: z.mode,
            phase: Phase::Rest,
            phase_left: 2.5,
            beat: 0.0,
            beat_dur: 1.8,
            next_note: 0.0,
            motif,
            motif_i: 0,
            motif_done: true,
            chord_root: 0,
            chord_left: 0.0,
            sus_left: 0.0,
            strings: std::array::from_fn(|_| KsString::new(sr)),
            string_next: 0,
            body: Body::new(sr),
            bells: [FmBell::new(); 8],
            bell_next: 0,
            pad: [PadTone {
                saws: [
                    Saw::with_phase(0.0),
                    Saw::with_phase(0.31),
                    Saw::with_phase(0.67),
                ],
                freq: z.root_hz,
                target: z.root_hz,
                gain: 0.0,
            }; 3],
            pad_l: Svf::new(),
            pad_r: Svf::new(),
            pad_cut: Wander::new(sr, 3.0, 4.0, 9.0, 0.5),
            pad_level: Smooth::new(0.0, 2.5, rate),
            breath,
            sub_ph: 0.0,
            sub_inc: z.root_hz * 0.5 / sr,
            sub_target: z.root_hz * 0.5 / sr,
            sub_env: 0.0,
            sub_mul: crate::util::decay_mul(0.55, sr),
            sub_drone: Smooth::new(0.0, 2.0, rate),
            euclid_step: 0,
            euclid_clock: 0.0,
            euclid_rot: 0,
            pad_glide: tau_coef(1.3, rate),
            bell_pan: Wander::new(sr, 0.4, 0.3, 1.2, 0.5),
            phrases_started: 0,
        }
    }

    pub fn set_mood(&mut self, energy: f32, tension: f32, wonder: f32) {
        self.mood[0].set(saturate(energy));
        self.mood[1].set(saturate(tension));
        self.mood[2].set(saturate(wonder));
    }

    pub fn set_zone(&mut self, zone: usize, hour: f32) {
        self.hour = hour.rem_euclid(24.0);
        let zone = zone.min(9);
        if zone != self.zone {
            self.pending_zone = Some(zone);
            // Rests are the natural place to change key; during a phrase it happens at the next motif.
            if self.phase == Phase::Rest {
                self.apply_zone();
            }
        }
    }

    fn apply_zone(&mut self) {
        if let Some(z) = self.pending_zone.take() {
            let h = zone_harmony(z);
            self.zone = z;
            self.root = h.root_hz;
            self.mode = h.mode;
            self.chord_root = 0;
            self.chord_left = 0.0;
        }
    }

    fn night(&self) -> f32 {
        let h = self.hour;
        if !(5.0..22.0).contains(&h) {
            1.0
        } else if h < 8.0 {
            (8.0 - h) / 3.0
        } else if h >= 19.0 {
            (h - 19.0) / 3.0
        } else {
            0.0
        }
    }

    fn mode_len(&self) -> i32 {
        self.mode.ratios.len() as i32
    }

    fn lydian(&self) -> bool {
        // Wonder colours the fourth towards lydian, deterministically per note through the control rng.
        let w = self.mood[2].cur;
        self.mode.fourth.is_some() && w > 0.35 && w > 0.35 + 0.65 * self.hash_roll()
    }

    fn hash_roll(&self) -> f32 {
        // A stable pseudo-random value per beat so a held colour does not flicker within one note.
        let k = (self.beat * 4.0) as u32;
        (k.wrapping_mul(2_654_435_761) >> 8) as f32 / 16_777_216.0
    }

    fn register(&self) -> f32 {
        // Tension pulls the melody down an octave; night darkens it a little.
        let t = self.mood[1].cur;
        let low = if t > 0.55 {
            saturate((t - 0.55) / 0.3)
        } else {
            0.0
        };
        (1.0 - 0.5 * low) * (1.0 - 0.12 * self.night())
    }

    fn start_phrase(&mut self) {
        self.apply_zone();
        let e = self.mood[0].cur;
        self.phase = Phase::Phrase;
        self.phase_left = self.ctl.range(20.0, 60.0);
        self.beat = 0.0;
        self.next_note = 0.6;
        self.motif_i = 0;
        self.motif_done = true;
        self.chord_root = 0;
        self.chord_left = 0.0;
        self.euclid_rot = self.ctl.below(8) as usize;
        self.euclid_step = 0;
        self.euclid_clock = 0.0;
        self.phrases_started += 1;
        let n = self.mode_len();
        let start = [0, 2, 4][self.ctl.below(3) as usize] % n;
        self.motif = Motif::generate(&mut self.ctl, n, start);
        self.beat_dur = lerp(2.3, 1.1, e) * self.ctl.range(0.92, 1.08);
    }

    fn start_rest(&mut self) {
        let e = self.mood[0].cur;
        self.phase = Phase::Rest;
        self.phase_left = lerp(18.0, 6.0, e) * self.ctl.range(0.7, 1.3);
        self.apply_zone();
    }

    fn pluck(&mut self, deg: i32) {
        let e = self.mood[0].cur;
        let w = self.mood[2].cur;
        let reg = self.register();
        let lyd = self.lydian();
        let f = degree_hz(self.root * 2.0 * reg, self.mode, deg, lyd);
        let i = match self.strings.iter().position(|s| !s.active) {
            Some(i) => i,
            None => {
                self.string_next = (self.string_next + 1) % self.strings.len();
                self.string_next
            }
        };
        let bright = 0.35 + 0.35 * e + 0.15 * w;
        let t60 = self.ctl.range(2.5, 4.5);
        self.strings[i].pluck(f, bright, t60, self.sr, &mut self.noise);
        // Wonder doubles some notes with a soft bell an octave up.
        if self.ctl.chance(w * 0.55) {
            self.bell(f * 2.0, 0.12, 0.0);
        }
    }

    fn bell(&mut self, freq: f32, gain: f32, pan_hint: f32) {
        if freq > self.sr * 0.4 {
            return;
        }
        let i = match self.bells.iter().position(|b| !b.active()) {
            Some(i) => i,
            None => {
                self.bell_next = (self.bell_next + 1) % self.bells.len();
                self.bell_next
            }
        };
        let w = self.mood[2].cur;
        let ratio = [3.5, 4.0, 5.04, std::f32::consts::SQRT_2][self.ctl.below(4) as usize];
        let index = self.ctl.range(1.2, 2.4) * (0.7 + 0.6 * w);
        let t60 = self.ctl.range(2.2, 4.0);
        let pan = clamp(pan_hint + (self.bell_pan.value - 0.5) * 1.2, -0.8, 0.8);
        let (l, r) = pan_gains(pan);
        let b = &mut self.bells[i];
        b.strike(freq, ratio, index, 0.35, t60, gain, self.sr);
        b.pan_l = l;
        b.pan_r = r;
        b.send = 0.85;
    }

    fn chord_degrees(&self) -> [i32; 3] {
        let t = self.mode.triad;
        let sus = self.sus_left > 0.0;
        [
            self.chord_root + t[0],
            self.chord_root + t[1] + if sus { 1 } else { 0 },
            self.chord_root + t[2],
        ]
    }

    fn next_chord(&mut self) {
        let n = self.mode_len();
        let r = self.ctl.unit();
        let step = if self.chord_root != 0 && self.ctl.chance(0.35) {
            -self.chord_root
        } else if r < 0.3 {
            3
        } else if r < 0.5 {
            4
        } else if r < 0.7 {
            5.min(n - 1)
        } else if r < 0.85 {
            1
        } else {
            2
        };
        self.chord_root = (self.chord_root + step).rem_euclid(n);
        self.chord_left = self.ctl.range(8.0, 14.0);
        let t = self.mood[1].cur;
        // Tension holds the chord on a suspension for the first half of its stay, then resolves.
        self.sus_left = if self.ctl.chance(t * 0.8) {
            self.chord_left * 0.5
        } else {
            0.0
        };
    }

    fn set_pad_targets(&mut self) {
        let degs = self.chord_degrees();
        let reg = self.register();
        for (i, d) in degs.iter().enumerate() {
            let f = degree_hz(self.root * reg, self.mode, *d, false);
            self.pad[i].target = f;
        }
    }

    /// Once per control block.
    pub fn control(&mut self) {
        let dt = self.dt;
        for m in self.mood.iter_mut() {
            m.next();
        }
        let e = self.mood[0].cur;
        let t = self.mood[1].cur;
        let w = self.mood[2].cur;
        let night = self.night();
        self.bell_pan.tick(dt, &mut self.ctl);
        let cutw = self.pad_cut.tick(dt, &mut self.ctl);

        // Transport.
        self.phase_left -= dt;
        match self.phase {
            Phase::Rest => {
                if self.phase_left <= 0.0 {
                    self.start_phrase();
                }
            }
            Phase::Phrase => {
                self.beat += dt / self.beat_dur;
                if self.motif_done && self.phase_left <= 0.0 && self.beat >= self.next_note {
                    self.start_rest();
                }
            }
        }

        let in_phrase = self.phase == Phase::Phrase;
        self.pad_level.set(if in_phrase {
            0.55 + 0.45 * (0.5 + 0.5 * e)
        } else {
            0.05
        });
        self.sub_drone.set(if in_phrase {
            0.35 + 0.65 * (1.0 - w)
        } else {
            0.0
        });
        let pl = self.pad_level.next();
        self.sub_drone.next();

        if in_phrase {
            // Notes.
            while self.beat >= self.next_note && self.phase == Phase::Phrase {
                if self.motif_done {
                    // Start the next motif: variation of the last one, in a possibly new key.
                    self.apply_zone();
                    let n = self.mode_len();
                    let start = self.motif.notes[0].deg.rem_euclid(n);
                    self.motif = self.motif.vary(&mut self.ctl, n, start);
                    self.motif_i = 0;
                    self.motif_done = false;
                }
                let note = self.motif.notes[self.motif_i];
                if !note.rest {
                    self.pluck(note.deg);
                }
                self.next_note += note.dur;
                self.motif_i += 1;
                if self.motif_i >= self.motif.n {
                    self.motif_done = true;
                    // Silence inside the phrase: 1 to 5 beats between statements.
                    self.next_note += self.ctl.range(1.0, 5.0) * (1.3 - 0.5 * e);
                }
            }
            // Chords.
            self.chord_left -= dt;
            if self.sus_left > 0.0 {
                self.sus_left -= dt;
            }
            if self.chord_left <= 0.0 {
                self.next_chord();
            }
            self.set_pad_targets();
            // Sparkle: independent bells, denser with wonder.
            let rate = w * w * 0.35 + 0.02 * w;
            if self.ctl.unit() < rate * dt {
                let n = self.mode_len();
                let deg = self.ctl.below(n as u32 * 2) as i32 + self.mode.triad[0];
                let f = degree_hz(
                    self.root * 4.0 * self.register(),
                    self.mode,
                    deg,
                    self.lydian(),
                );
                let pan = self.ctl.range(-0.6, 0.6);
                self.bell(f, 0.10 + 0.06 * w, pan);
            }
            // Pulse from a Euclidean rhythm (eight steps per four beats).
            if e > 0.2 {
                self.euclid_clock += dt / (self.beat_dur * 0.5);
                if self.euclid_clock >= 1.0 {
                    self.euclid_clock -= 1.0;
                    let k = 1 + (e * 4.0) as usize;
                    if euclid(k, 8, (self.euclid_step + self.euclid_rot) % 8) {
                        self.sub_env = 1.0;
                        self.sub_inc = self.sub_target * 1.5;
                    }
                    self.euclid_step += 1;
                }
            }
        }
        self.sub_target = self.root * 0.5 * self.register() / self.sr;

        // Pad glide, cutoff and gain.
        for p in self.pad.iter_mut() {
            p.freq += self.pad_glide * (p.target - p.freq);
            p.gain += self.pad_glide * (pl * 0.07 - p.gain);
        }
        let cutoff = (380.0 + 1700.0 * (0.25 + 0.45 * e + 0.3 * w) * (0.5 + cutw))
            * (1.0 - 0.3 * night)
            * (1.0 - 0.25 * t);
        let mut f = Svf::new();
        f.set(cutoff, 0.8, self.sr);
        self.pad_l.copy_coefs(&f);
        self.pad_r.copy_coefs(&f);
        self.breath.set(self.pad[1].freq * 4.0, 3.0, self.sr);
    }

    #[inline]
    pub fn process(&mut self) -> MusicOut {
        let mut l = 0.0;
        let mut r = 0.0;
        let mut send = 0.0;

        // Plucks through the body.
        let mut sp = 0.0;
        for s in self.strings.iter_mut() {
            sp += s.process();
        }
        if sp != 0.0 {
            let y = self.body.process(sp) * 1.05;
            let (gl, gr) = pan_gains(0.0);
            l += y * gl;
            r += y * gr;
            send += y * 0.35;
        }

        // Bells.
        for b in self.bells.iter_mut() {
            if b.active() {
                let y = b.process();
                l += y * b.pan_l;
                r += y * b.pan_r;
                send += y * b.send;
            }
        }

        // Pad.
        let mut pl = 0.0;
        let mut pr = 0.0;
        for p in self.pad.iter_mut() {
            if p.gain < 1.0e-5 {
                continue;
            }
            let inc = p.freq / self.sr;
            let a = p.saws[0].next(inc * 0.9975);
            let b = p.saws[1].next(inc);
            let c = p.saws[2].next(inc * 1.0031);
            pl += (a * 0.85 + b * 0.5 + c * 0.15) * p.gain;
            pr += (a * 0.15 + b * 0.5 + c * 0.85) * p.gain;
        }
        let breath = self.breath.band(self.noise.pink()) * 0.03 * self.pad[1].gain * 20.0;
        let padl = self.pad_l.low(pl + breath);
        let padr = self.pad_r.low(pr + breath);
        l += padl;
        r += padr;
        send += (padl + padr) * 0.5 * 0.4;

        // Sub pulse and drone.
        self.sub_inc += (self.sub_target - self.sub_inc) * 0.0015;
        self.sub_env *= self.sub_mul;
        self.sub_ph += self.sub_inc;
        self.sub_ph -= self.sub_ph.floor();
        let sub = fast_sin(self.sub_ph)
            * (self.sub_env * self.sub_env * 0.16 * self.mood[0].cur + self.sub_drone.cur * 0.035);
        l += sub;
        r += sub;

        MusicOut { l, r, send }
    }

    pub fn is_resting(&self) -> bool {
        self.phase == Phase::Rest
    }
}
