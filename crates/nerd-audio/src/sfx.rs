//! One-shot and continuous sound effects: footsteps, margin pen, eureka, ui, creatures, doors, thunder, zone swells.

use crate::env::Env;
use crate::filters::Svf;
use crate::grains::GrainCloud;
use crate::noise::Noise;
use crate::osc::Pulse;
use crate::scales::zone_harmony;
use crate::util::{clamp, decay_mul, fast_sin, finite_or, pan_gains, saturate, CTRL};

/// Stereo output of the effects bus plus a mono send into the hall reverb.
#[derive(Clone, Copy, Default)]
pub struct SfxOut {
    pub l: f32,
    pub r: f32,
    pub send: f32,
}

#[derive(Clone, Copy)]
struct ToneSpec {
    freq: f32,
    freq_end: f32,
    glide_s: f32,
    attack: f32,
    decay: f32,
    gain: f32,
    pan: f32,
    send: f32,
    fm_ratio: f32,
    fm_index: f32,
    fm_decay: f32,
    trem_hz: f32,
    trem_depth: f32,
}

impl Default for ToneSpec {
    fn default() -> Self {
        ToneSpec {
            freq: 440.0,
            freq_end: 440.0,
            glide_s: 0.0,
            attack: 0.002,
            decay: 0.3,
            gain: 0.1,
            pan: 0.0,
            send: 0.0,
            fm_ratio: 1.0,
            fm_index: 0.0,
            fm_decay: 0.2,
            trem_hz: 0.0,
            trem_depth: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct Tone {
    active: bool,
    ph: f32,
    inc: f32,
    glide: f32,
    glide_left: u32,
    fm_ph: f32,
    fm_ratio: f32,
    fm_index: f32,
    fm_mul: f32,
    env: Env,
    gain: f32,
    gl: f32,
    gr: f32,
    send: f32,
    trem_ph: f32,
    trem_inc: f32,
    trem_depth: f32,
}

const TONE_IDLE: Tone = Tone {
    active: false,
    ph: 0.0,
    inc: 0.0,
    glide: 1.0,
    glide_left: 0,
    fm_ph: 0.0,
    fm_ratio: 1.0,
    fm_index: 0.0,
    fm_mul: 1.0,
    env: Env::idle(),
    gain: 0.0,
    gl: 0.0,
    gr: 0.0,
    send: 0.0,
    trem_ph: 0.0,
    trem_inc: 0.0,
    trem_depth: 0.0,
};

#[derive(Clone, Copy, PartialEq)]
enum Source {
    White,
    Pink,
    Brown,
    Creak,
}

#[derive(Clone, Copy)]
struct NoiseSpec {
    source: Source,
    lowpass: bool,
    freq: f32,
    freq_end: f32,
    sweep_s: f32,
    q: f32,
    attack: f32,
    decay: f32,
    gain: f32,
    pan: f32,
    send: f32,
    creak_hz: f32,
    am_hz: f32,
    am_depth: f32,
}

impl Default for NoiseSpec {
    fn default() -> Self {
        NoiseSpec {
            source: Source::White,
            lowpass: false,
            freq: 1000.0,
            freq_end: 1000.0,
            sweep_s: 0.0,
            q: 1.0,
            attack: 0.002,
            decay: 0.2,
            gain: 0.1,
            pan: 0.0,
            send: 0.0,
            creak_hz: 100.0,
            am_hz: 0.0,
            am_depth: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct NVoice {
    active: bool,
    source: Source,
    lowpass: bool,
    svf: Svf,
    freq: f32,
    freq_mul: f32,
    sweep_blocks: u32,
    q: f32,
    env: Env,
    gain: f32,
    gl: f32,
    gr: f32,
    send: f32,
    creak_inc: f32,
    creak_ph: f32,
    am_ph: f32,
    am_inc: f32,
    am_depth: f32,
}

const NVOICE_IDLE: NVoice = NVoice {
    active: false,
    source: Source::White,
    lowpass: false,
    svf: Svf::const_default(),
    freq: 1000.0,
    freq_mul: 1.0,
    sweep_blocks: 0,
    q: 1.0,
    env: Env::idle(),
    gain: 0.0,
    gl: 0.0,
    gr: 0.0,
    send: 0.0,
    creak_inc: 0.0,
    creak_ph: 0.0,
    am_ph: 0.0,
    am_inc: 0.0,
    am_depth: 0.0,
};

#[derive(Clone, Copy)]
struct Creature {
    active: bool,
    src: Pulse,
    inc: f32,
    f0: f32,
    mid: f32,
    end: f32,
    t: f32,
    dt: f32,
    f1: Svf,
    f2: Svf,
    lp: Svf,
    f1_hz: f32,
    f2_hz: f32,
    follow: f32,
    breath: f32,
    trem_ph: f32,
    trem_inc: f32,
    trem_depth: f32,
    env: Env,
    gain: f32,
    gl: f32,
    gr: f32,
    send: f32,
    width: f32,
}

const CREATURE_IDLE: Creature = Creature {
    active: false,
    src: Pulse::const_default(),
    inc: 0.0,
    f0: 0.0,
    mid: 1.0,
    end: 1.0,
    t: 0.0,
    dt: 0.0,
    f1: Svf::const_default(),
    f2: Svf::const_default(),
    lp: Svf::const_default(),
    f1_hz: 500.0,
    f2_hz: 1500.0,
    follow: 0.4,
    breath: 0.1,
    trem_ph: 0.0,
    trem_inc: 0.0,
    trem_depth: 0.0,
    env: Env::idle(),
    gain: 0.0,
    gl: 0.0,
    gr: 0.0,
    send: 0.0,
    width: 0.2,
};

#[derive(Clone, Copy)]
struct Step {
    active: bool,
    life: f32,
    dur: f32,
    rate: f32,
    f_lo: f32,
    f_hi: f32,
    q: f32,
    len_lo: f32,
    len_hi: f32,
    amp: f32,
    pan: f32,
}

struct Surface {
    f_lo: f32,
    f_hi: f32,
    q: f32,
    len_lo: f32,
    len_hi: f32,
    rate: f32,
    dur: f32,
    amp: f32,
    thump_hz: f32,
    thump: f32,
    thump_t60: f32,
    click: f32,
    /// Ringing modes (Hz, gain, t60) for resonant floors.
    rings: &'static [(f32, f32, f32)],
}

// Surface ids: 0 packed snow, 1 powder, 2 ice, 3 wood, 4 stone, 5 metal grating, 6 carpet.
static SURFACES: [Surface; 7] = [
    Surface {
        f_lo: 1500.0,
        f_hi: 3600.0,
        q: 1.6,
        len_lo: 0.002,
        len_hi: 0.007,
        rate: 900.0,
        dur: 0.10,
        amp: 0.12,
        thump_hz: 72.0,
        thump: 0.20,
        thump_t60: 0.12,
        click: 0.0,
        rings: &[],
    },
    Surface {
        f_lo: 700.0,
        f_hi: 2300.0,
        q: 1.0,
        len_lo: 0.004,
        len_hi: 0.014,
        rate: 2200.0,
        dur: 0.20,
        amp: 0.085,
        thump_hz: 55.0,
        thump: 0.14,
        thump_t60: 0.16,
        click: 0.0,
        rings: &[],
    },
    Surface {
        f_lo: 3800.0,
        f_hi: 8500.0,
        q: 3.0,
        len_lo: 0.0012,
        len_hi: 0.0035,
        rate: 380.0,
        dur: 0.075,
        amp: 0.08,
        thump_hz: 95.0,
        thump: 0.10,
        thump_t60: 0.08,
        click: 0.10,
        rings: &[(2300.0, 0.02, 0.10)],
    },
    Surface {
        f_lo: 600.0,
        f_hi: 1700.0,
        q: 1.4,
        len_lo: 0.002,
        len_hi: 0.006,
        rate: 260.0,
        dur: 0.055,
        amp: 0.10,
        thump_hz: 118.0,
        thump: 0.40,
        thump_t60: 0.14,
        click: 0.12,
        rings: &[(210.0, 0.14, 0.22), (430.0, 0.06, 0.15)],
    },
    Surface {
        f_lo: 2200.0,
        f_hi: 5200.0,
        q: 2.2,
        len_lo: 0.0015,
        len_hi: 0.004,
        rate: 320.0,
        dur: 0.045,
        amp: 0.13,
        thump_hz: 105.0,
        thump: 0.26,
        thump_t60: 0.09,
        click: 0.18,
        rings: &[],
    },
    Surface {
        f_lo: 3000.0,
        f_hi: 7500.0,
        q: 3.0,
        len_lo: 0.0012,
        len_hi: 0.003,
        rate: 400.0,
        dur: 0.06,
        amp: 0.10,
        thump_hz: 90.0,
        thump: 0.14,
        thump_t60: 0.08,
        click: 0.12,
        rings: &[
            (640.0, 0.07, 0.30),
            (1480.0, 0.05, 0.22),
            (2620.0, 0.03, 0.18),
        ],
    },
    Surface {
        f_lo: 450.0,
        f_hi: 1300.0,
        q: 0.9,
        len_lo: 0.004,
        len_hi: 0.012,
        rate: 600.0,
        dur: 0.085,
        amp: 0.07,
        thump_hz: 62.0,
        thump: 0.30,
        thump_t60: 0.10,
        click: 0.0,
        rings: &[],
    },
];

// Delayed actions.
const P_UI_SECOND: u8 = 1;
const P_THUNDER: u8 = 2;
const P_LATCH: u8 = 3;
const P_THUD: u8 = 4;
const P_EUREKA_STACK: u8 = 5;
const P_CHIRP_AGAIN: u8 = 6;
const P_BELL_NOTE: u8 = 7;
const P_CREAK: u8 = 8;

#[derive(Clone, Copy)]
struct Pending {
    left: f32,
    what: u8,
    a: f32,
    b: f32,
    c: f32,
    live: bool,
}

const BAR_RATIOS: [f32; 13] = [
    1.0, 2.76, 5.40, 8.93, 13.34, 18.64, 1.5, 4.14, 8.10, 13.39, 2.0, 5.52, 10.8,
];

pub struct Sfx {
    sr: f32,
    dt: f32,
    tones: [Tone; 40],
    tone_mask: u64,
    tone_next: usize,
    nvoices: [NVoice; 10],
    nv_mask: u16,
    nv_next: usize,
    creatures: [Creature; 4],
    cr_mask: u8,
    cr_next: usize,
    steps: [Step; 6],
    step_next: usize,
    cloud: GrainCloud,
    pending: [Pending; 24],
    noise: Noise,
    ctl: Noise,
    // Margin pen.
    pen: Svf,
    pen_hp: Svf,
    pen_level: f32,
    pen_pressure: f32,
    pen_speed: f32,
    pen_age: f32,
    pen_down: bool,
    pen_wob: f32,
    pen_pan: f32,
}

impl Sfx {
    pub fn new(sr: f32, seed: u64) -> Sfx {
        let mut pen = Svf::new();
        pen.set(3000.0, 2.5, sr);
        let mut pen_hp = Svf::new();
        pen_hp.set(1400.0, 0.7, sr);
        Sfx {
            sr,
            dt: CTRL as f32 / sr,
            tones: [TONE_IDLE; 40],
            tone_mask: 0,
            tone_next: 0,
            nvoices: [NVOICE_IDLE; 10],
            nv_mask: 0,
            nv_next: 0,
            creatures: [CREATURE_IDLE; 4],
            cr_mask: 0,
            cr_next: 0,
            steps: [Step {
                active: false,
                life: 0.0,
                dur: 0.1,
                rate: 0.0,
                f_lo: 0.0,
                f_hi: 0.0,
                q: 1.0,
                len_lo: 0.002,
                len_hi: 0.005,
                amp: 0.0,
                pan: 0.0,
            }; 6],
            step_next: 0,
            cloud: GrainCloud::new(64, sr),
            pending: [Pending {
                left: 0.0,
                what: 0,
                a: 0.0,
                b: 0.0,
                c: 0.0,
                live: false,
            }; 24],
            noise: Noise::new(seed, 21),
            ctl: Noise::new(seed, 22),
            pen,
            pen_hp,
            pen_level: 0.0,
            pen_pressure: 0.0,
            pen_speed: 0.0,
            pen_age: 1.0,
            pen_down: false,
            pen_wob: 0.0,
            pen_pan: 0.0,
        }
    }

    // ----- voice allocation -----

    fn tone(&mut self, s: ToneSpec) {
        let sr = self.sr;
        if s.freq <= 0.0 || s.freq > sr * 0.45 {
            return;
        }
        let i = match self.tones.iter().position(|t| !t.active) {
            Some(i) => i,
            None => {
                self.tone_next = (self.tone_next + 1) % self.tones.len();
                self.tone_next
            }
        };
        self.tone_mask |= 1 << i;
        let (gl, gr) = pan_gains(s.pan);
        let t = &mut self.tones[i];
        *t = TONE_IDLE;
        t.active = true;
        t.inc = s.freq / sr;
        if s.glide_s > 0.0 && s.freq_end > 0.0 {
            let n = (s.glide_s * sr) as u32;
            t.glide_left = n;
            t.glide = (s.freq_end / s.freq).powf(1.0 / n as f32);
        }
        t.fm_ratio = s.fm_ratio;
        t.fm_index = s.fm_index;
        t.fm_mul = decay_mul(s.fm_decay, sr);
        t.env.trigger(s.attack, s.decay, sr);
        t.gain = s.gain;
        t.gl = gl;
        t.gr = gr;
        t.send = s.send;
        t.trem_inc = s.trem_hz / sr;
        t.trem_depth = s.trem_depth;
    }

    fn nvoice(&mut self, s: NoiseSpec) {
        let sr = self.sr;
        let i = match self.nvoices.iter().position(|v| !v.active) {
            Some(i) => i,
            None => {
                self.nv_next = (self.nv_next + 1) % self.nvoices.len();
                self.nv_next
            }
        };
        self.nv_mask |= 1 << i;
        let (gl, gr) = pan_gains(s.pan);
        let v = &mut self.nvoices[i];
        *v = NVOICE_IDLE;
        v.active = true;
        v.source = s.source;
        v.lowpass = s.lowpass;
        v.freq = s.freq;
        v.q = s.q;
        v.svf.set(s.freq, s.q, sr);
        if s.sweep_s > 0.0 && s.freq_end > 0.0 {
            let blocks = ((s.sweep_s * sr) / CTRL as f32) as u32;
            v.sweep_blocks = blocks.max(1);
            v.freq_mul = (s.freq_end / s.freq).powf(1.0 / v.sweep_blocks as f32);
        }
        v.env.trigger(s.attack, s.decay, sr);
        // Band-pass noise is normalised so `gain` is about the RMS level; low-passed brown noise is used as is.
        let norm = if s.lowpass {
            1.0
        } else {
            (s.q.max(0.3) * sr * 0.5 / s.freq.max(50.0))
                .sqrt()
                .min(40.0)
                * 1.73
        };
        v.gain = s.gain * if s.source == Source::Creak { 1.0 } else { norm };
        v.gl = gl;
        v.gr = gr;
        v.send = s.send;
        v.creak_inc = s.creak_hz / sr;
        v.am_inc = s.am_hz / sr;
        v.am_depth = s.am_depth;
    }

    fn pend(&mut self, delay: f32, what: u8, a: f32, b: f32, c: f32) {
        if let Some(p) = self.pending.iter_mut().find(|p| !p.live) {
            *p = Pending {
                left: delay,
                what,
                a,
                b,
                c,
                live: true,
            };
        }
    }

    // ----- events -----

    /// Footstep: `surface` id, `speed` in m/s, `pan` -1..1.
    pub fn footstep(&mut self, surface: f32, speed: f32, pan: f32) {
        let id = clamp(finite_or(surface, 0.0).round(), 0.0, 6.0) as usize;
        let sp = &SURFACES[id];
        let s = saturate(finite_or(speed, 3.0) / 6.0);
        let loud = 0.3 + 0.7 * s.powf(0.8);
        let var = self.ctl.range(0.82, 1.18);
        let pan = clamp(finite_or(pan, 0.0), -1.0, 1.0);
        let i = match self.steps.iter().position(|t| !t.active) {
            Some(i) => i,
            None => {
                self.step_next = (self.step_next + 1) % self.steps.len();
                self.step_next
            }
        };
        let shade = self.ctl.range(0.85, 1.15);
        self.steps[i] = Step {
            active: true,
            life: 0.0,
            dur: sp.dur * self.ctl.range(0.85, 1.2) * (0.8 + 0.4 * s),
            rate: sp.rate * (0.5 + 0.9 * s) * var,
            f_lo: sp.f_lo * shade,
            f_hi: sp.f_hi * shade,
            q: sp.q,
            len_lo: sp.len_lo,
            len_hi: sp.len_hi,
            // Dense surfaces overlap many grains; scale by the expected overlap so every surface has a similar level.
            amp: sp.amp * loud * 1.2 / (sp.rate * 0.5 * (sp.len_lo + sp.len_hi)).max(0.8).sqrt(),
            pan,
        };
        let jitter = self.ctl.range(0.92, 1.08);
        self.tone(ToneSpec {
            freq: sp.thump_hz * 1.7 * jitter,
            freq_end: sp.thump_hz * jitter,
            glide_s: 0.03,
            attack: 0.002,
            decay: sp.thump_t60 * (0.8 + 0.4 * s),
            gain: sp.thump * loud * 0.5,
            pan: pan * 0.5,
            ..Default::default()
        });
        for &(hz, g, t60) in sp.rings {
            let g = g * 0.6 * loud * self.ctl.range(0.7, 1.2);
            self.tone(ToneSpec {
                freq: hz * jitter,
                decay: t60,
                gain: g,
                pan,
                attack: 0.001,
                ..Default::default()
            });
        }
        if sp.click > 0.0 {
            self.nvoice(NoiseSpec {
                freq: 3200.0 * shade,
                q: 0.8,
                attack: 0.0005,
                decay: 0.012,
                gain: sp.click * loud * 0.3,
                pan,
                ..Default::default()
            });
        }
    }

    pub fn ui(&mut self, id: f32) {
        match clamp(finite_or(id, 0.0).round(), 0.0, 5.0) as u32 {
            0 => self.tone(ToneSpec {
                freq: 1500.0,
                freq_end: 1250.0,
                glide_s: 0.03,
                decay: 0.05,
                gain: 0.07,
                ..Default::default()
            }),
            1 => {
                self.tone(ToneSpec {
                    freq: 880.0,
                    decay: 0.2,
                    gain: 0.10,
                    fm_ratio: 2.0,
                    fm_index: 1.2,
                    fm_decay: 0.08,
                    ..Default::default()
                });
                self.pend(0.07, P_UI_SECOND, 1320.0, 0.09, 0.0);
            }
            2 => {
                self.tone(ToneSpec {
                    freq: 700.0,
                    freq_end: 560.0,
                    glide_s: 0.1,
                    decay: 0.14,
                    gain: 0.09,
                    fm_ratio: 2.0,
                    fm_index: 0.8,
                    fm_decay: 0.06,
                    ..Default::default()
                });
                self.pend(0.07, P_UI_SECOND, 440.0, 0.08, 0.0);
            }
            3 => {
                self.nvoice(NoiseSpec {
                    source: Source::Pink,
                    freq: 1500.0,
                    freq_end: 4300.0,
                    sweep_s: 0.22,
                    q: 1.1,
                    attack: 0.03,
                    decay: 0.2,
                    gain: 0.07,
                    pan: -0.1,
                    ..Default::default()
                });
                self.tone(ToneSpec {
                    freq: 150.0,
                    freq_end: 105.0,
                    glide_s: 0.08,
                    decay: 0.16,
                    gain: 0.14,
                    ..Default::default()
                });
                self.pend(0.13, P_BELL_NOTE, 1318.5, 0.08, 0.5);
            }
            4 => {
                self.nvoice(NoiseSpec {
                    source: Source::Pink,
                    freq: 3800.0,
                    freq_end: 1400.0,
                    sweep_s: 0.16,
                    q: 1.1,
                    attack: 0.01,
                    decay: 0.15,
                    gain: 0.06,
                    pan: 0.1,
                    ..Default::default()
                });
                self.tone(ToneSpec {
                    freq: 120.0,
                    freq_end: 80.0,
                    glide_s: 0.08,
                    decay: 0.15,
                    gain: 0.14,
                    ..Default::default()
                });
            }
            _ => {
                self.pend(0.0, P_BELL_NOTE, 784.0, 0.10, 0.4);
                self.pend(0.11, P_BELL_NOTE, 1176.0, 0.09, 0.4);
            }
        }
    }

    /// Margin pen: `pressure` 0..1 (0 ends the stroke), `speed` 0..1.
    pub fn ink(&mut self, pressure: f32, speed: f32) {
        let p = saturate(finite_or(pressure, 0.0));
        if p <= 0.001 {
            self.pen_end();
            return;
        }
        self.pen_pressure = p;
        self.pen_speed = saturate(finite_or(speed, 0.0));
        self.pen_age = 0.0;
        self.pen_down = true;
    }

    fn pen_end(&mut self) {
        if self.pen_down && self.pen_level > 0.01 {
            self.tone(ToneSpec {
                freq: 520.0,
                freq_end: 210.0,
                glide_s: 0.025,
                decay: 0.06,
                gain: 0.10 * self.pen_level.clamp(0.4, 1.0),
                pan: self.pen_pan,
                ..Default::default()
            });
            self.nvoice(NoiseSpec {
                freq: 2600.0,
                q: 1.2,
                attack: 0.0005,
                decay: 0.012,
                gain: 0.04,
                pan: self.pen_pan,
                ..Default::default()
            });
        }
        self.pen_down = false;
        self.pen_pressure = 0.0;
    }

    pub fn eureka(&mut self, tier: f32) {
        let t = clamp(finite_or(tier, 0.0).round(), 0.0, 9.0) as usize;
        let tf = t as f32;
        let f0 = 330.0 * (tf / 20.0).exp2();
        let n_bell = 4 + t;
        for (i, &ratio) in BAR_RATIOS.iter().enumerate().take(n_bell) {
            let f = f0 * ratio;
            let side = if i & 1 == 0 { -1.0 } else { 1.0 };
            self.tone(ToneSpec {
                freq: f,
                attack: 0.001,
                decay: (1.7 + 0.3 * tf) / (1.0 + 0.45 * i as f32),
                gain: 0.10 / (1.0 + 0.55 * i as f32),
                pan: side * (0.1 + 0.06 * i as f32).min(0.7),
                send: 0.55,
                ..Default::default()
            });
        }
        self.pend(0.30, P_EUREKA_STACK, tf, f0, 0.0);
        if t >= 2 {
            self.tone(ToneSpec {
                freq: f0,
                freq_end: f0 * 2.0,
                glide_s: 0.5 + 0.05 * tf,
                attack: 0.08,
                decay: 0.9 + 0.12 * tf,
                gain: 0.05 + 0.006 * tf,
                send: 0.6,
                fm_ratio: 2.0,
                fm_index: 0.4,
                fm_decay: 0.8,
                ..Default::default()
            });
        }
        if t >= 4 {
            for (k, d) in [0.997f32, 1.0, 1.0035].iter().enumerate() {
                self.tone(ToneSpec {
                    freq: f0 * 4.0 * d,
                    attack: 0.35,
                    decay: 1.4 + 0.35 * tf,
                    gain: 0.03,
                    pan: (k as f32 - 1.0) * 0.6,
                    send: 0.7,
                    trem_hz: 4.5 + k as f32 * 0.8,
                    trem_depth: 0.6,
                    ..Default::default()
                });
            }
        }
    }

    pub fn creature(&mut self, species: f32, distance: f32, pan: f32) {
        self.creature_voice(species, distance, pan);
        if clamp(finite_or(species, 0.0).round(), 0.0, 4.0) as u32 == 0 {
            // A hare calls twice.
            self.pend(0.14, P_CHIRP_AGAIN, species, distance, pan);
        }
    }

    fn creature_voice(&mut self, species: f32, distance: f32, pan: f32) {
        let sp = clamp(finite_or(species, 0.0).round(), 0.0, 4.0) as u32;
        let d = saturate(finite_or(distance, 0.3));
        let pan = clamp(finite_or(pan, 0.0), -1.0, 1.0) * (1.0 - 0.3 * d);
        // species: f0, contour (mid, end), formants, duration, follow, breath, tremolo, pulse width
        let (f0, mid, end, f1, f2, dur, follow, breath, trem_hz, trem_depth, width) = match sp {
            0 => (
                1000.0, 1.6, 1.3, 1200.0, 2800.0, 0.09, 0.5, 0.1, 0.0, 0.0, 0.3,
            ),
            1 => (
                420.0, 1.5, 0.9, 700.0, 1800.0, 0.22, 0.4, 0.15, 0.0, 0.0, 0.25,
            ),
            2 => (
                120.0, 1.35, 1.2, 450.0, 900.0, 0.7, 0.3, 0.05, 5.0, 0.25, 0.2,
            ),
            3 => (
                85.0, 0.9, 0.7, 380.0, 1100.0, 0.28, 0.3, 0.4, 22.0, 0.5, 0.15,
            ),
            _ => (
                1700.0, 1.5, 1.15, 1700.0, 3400.0, 0.45, 1.0, 0.02, 6.0, 0.15, 0.5,
            ),
        };
        let i = match self.creatures.iter().position(|c| !c.active) {
            Some(i) => i,
            None => {
                self.cr_next = (self.cr_next + 1) % self.creatures.len();
                self.cr_next
            }
        };
        self.cr_mask |= 1 << i;
        let (gl, gr) = pan_gains(pan);
        let sr = self.sr;
        let jitter = self.ctl.range(0.94, 1.06) * (1.0 - 0.05 * d);
        let lvl = (1.0 - 0.85 * d).powi(2);
        let c = &mut self.creatures[i];
        *c = CREATURE_IDLE;
        c.active = true;
        c.f0 = f0 * jitter;
        c.mid = mid;
        c.end = end;
        c.t = 0.0;
        c.dt = CTRL as f32 / sr / dur;
        c.f1_hz = f1;
        c.f2_hz = f2;
        c.follow = follow;
        c.breath = breath;
        c.width = width;
        c.trem_inc = trem_hz / sr;
        c.trem_depth = trem_depth;
        c.lp.set(
            clamp(9000.0 * (1.0 - d).powf(1.5) + 900.0, 900.0, 9000.0),
            0.7,
            sr,
        );
        c.f1.set(f1, 5.0, sr);
        c.f2.set(f2, 6.0, sr);
        c.env.trigger(0.012 + 0.1 * dur, dur * 1.1, sr);
        c.gain = 0.55 * lvl;
        c.gl = gl;
        c.gr = gr;
        c.send = 0.12 + 0.4 * d;
        c.inc = c.f0 / sr;
    }

    pub fn door(&mut self, open: f32, material: f32) {
        let open = open >= 0.5;
        let metal = material >= 0.5;
        if open {
            self.latch(metal, 1.0);
            self.pend(0.06, P_CREAK, if metal { 1.0 } else { 0.0 }, 1.0, 0.0);
        } else {
            self.pend(0.0, P_CREAK, if metal { 1.0 } else { 0.0 }, 0.0, 0.0);
            self.pend(0.42, P_THUD, if metal { 1.0 } else { 0.0 }, 0.0, 0.0);
            self.pend(0.45, P_LATCH, if metal { 1.0 } else { 0.0 }, 0.0, 0.0);
        }
    }

    fn latch(&mut self, metal: bool, level: f32) {
        if metal {
            self.nvoice(NoiseSpec {
                freq: 2800.0,
                q: 0.8,
                attack: 0.0005,
                decay: 0.02,
                gain: 0.07 * level,
                ..Default::default()
            });
            for (hz, g, t60) in [
                (1850.0, 0.07, 0.30),
                (2900.0, 0.04, 0.22),
                (730.0, 0.05, 0.35),
            ] {
                self.tone(ToneSpec {
                    freq: hz,
                    attack: 0.0008,
                    decay: t60,
                    gain: g * level,
                    send: 0.1,
                    ..Default::default()
                });
            }
        } else {
            self.nvoice(NoiseSpec {
                freq: 1800.0,
                q: 0.9,
                attack: 0.0005,
                decay: 0.016,
                gain: 0.07 * level,
                ..Default::default()
            });
            self.tone(ToneSpec {
                freq: 240.0,
                freq_end: 170.0,
                glide_s: 0.02,
                decay: 0.07,
                gain: 0.11 * level,
                ..Default::default()
            });
        }
    }

    fn creak(&mut self, metal: bool, opening: bool) {
        let dur = if metal {
            self.ctl.range(0.5, 0.8)
        } else {
            self.ctl.range(0.45, 0.75)
        };
        let (a, b) = if metal {
            (1100.0, 2300.0)
        } else {
            (380.0, 700.0)
        };
        let (f_start, f_end) = if opening { (a, b) } else { (b, a) };
        self.nvoice(NoiseSpec {
            source: Source::Creak,
            freq: f_start,
            freq_end: f_end,
            sweep_s: dur,
            q: if metal { 14.0 } else { 7.0 },
            attack: 0.08,
            decay: dur,
            gain: if metal { 0.55 } else { 0.7 },
            send: 0.05,
            creak_hz: if metal { 140.0 } else { 85.0 },
            am_hz: 6.5,
            am_depth: 0.4,
            ..Default::default()
        });
    }

    pub fn thunder(&mut self, distance: f32) {
        let d = saturate(finite_or(distance, 0.5));
        self.pend(0.12 + d * 4.5, P_THUNDER, d, 0.0, 0.0);
    }

    fn thunder_now(&mut self, d: f32) {
        let cutoff = 900.0 - 760.0 * d;
        if d < 0.45 {
            self.nvoice(NoiseSpec {
                freq: 2400.0,
                q: 0.6,
                attack: 0.0008,
                decay: 0.16,
                gain: 0.2 * (1.0 - d / 0.45),
                ..Default::default()
            });
        }
        let am_hz = self.ctl.range(0.7, 1.6);
        self.nvoice(NoiseSpec {
            source: Source::Brown,
            lowpass: true,
            freq: cutoff * 1.6,
            freq_end: cutoff * 0.6,
            sweep_s: 3.0 + 3.0 * d,
            q: 0.9,
            attack: 0.03 + 0.5 * d,
            decay: 2.5 + 3.5 * d,
            gain: 0.5 * (1.0 - 0.6 * d),
            send: 0.2,
            am_hz,
            am_depth: 0.5,
            ..Default::default()
        });
        self.tone(ToneSpec {
            freq: 52.0,
            freq_end: 40.0,
            glide_s: 2.0,
            attack: 0.1 + 0.3 * d,
            decay: 2.0 + 2.5 * d,
            gain: 0.12 * (1.0 - 0.6 * d),
            ..Default::default()
        });
    }

    pub fn zone_swell(&mut self, zone: usize) {
        let h = zone_harmony(zone);
        let root = h.root_hz * 2.0;
        self.tone(ToneSpec {
            freq: root,
            attack: 1.3,
            decay: 3.2,
            gain: 0.05,
            pan: -0.3,
            send: 0.6,
            ..Default::default()
        });
        self.tone(ToneSpec {
            freq: root * 1.5,
            attack: 1.6,
            decay: 3.2,
            gain: 0.04,
            pan: 0.3,
            send: 0.6,
            ..Default::default()
        });
        self.nvoice(NoiseSpec {
            source: Source::Pink,
            freq: 400.0,
            freq_end: 1100.0,
            sweep_s: 2.2,
            q: 0.9,
            attack: 1.1,
            decay: 2.4,
            gain: 0.03,
            send: 0.4,
            ..Default::default()
        });
    }

    fn fire(&mut self, p: Pending) {
        match p.what {
            P_UI_SECOND => self.tone(ToneSpec {
                freq: p.a,
                decay: 0.2,
                gain: p.b,
                fm_ratio: 2.0,
                fm_index: 1.0,
                fm_decay: 0.08,
                ..Default::default()
            }),
            P_THUNDER => self.thunder_now(p.a),
            P_LATCH => self.latch(p.a >= 0.5, 0.9),
            P_THUD => {
                let metal = p.a >= 0.5;
                self.tone(ToneSpec {
                    freq: if metal { 70.0 } else { 80.0 },
                    freq_end: 45.0,
                    glide_s: 0.08,
                    decay: 0.2,
                    gain: 0.2,
                    ..Default::default()
                });
                self.nvoice(NoiseSpec {
                    source: Source::Brown,
                    lowpass: true,
                    freq: 320.0,
                    q: 0.7,
                    attack: 0.001,
                    decay: 0.12,
                    gain: 1.0,
                    ..Default::default()
                });
            }
            P_EUREKA_STACK => {
                let t = p.a as usize;
                let f0 = p.b;
                let n = 3 + t * 2 / 3;
                for k in 1..=n {
                    self.tone(ToneSpec {
                        freq: f0 * k as f32,
                        attack: 0.25,
                        decay: 1.5 + 0.22 * p.a,
                        gain: 0.09 / (k as f32).powf(1.1),
                        pan: if k & 1 == 0 { 0.2 } else { -0.2 },
                        send: 0.5,
                        ..Default::default()
                    });
                }
            }
            P_CHIRP_AGAIN => self.creature_voice(p.a, p.b, p.c),
            P_BELL_NOTE => self.tone(ToneSpec {
                freq: p.a,
                decay: 0.9,
                gain: p.b,
                send: p.c,
                fm_ratio: 3.5,
                fm_index: 1.8,
                fm_decay: 0.25,
                pan: 0.0,
                ..Default::default()
            }),
            P_CREAK => self.creak(p.a >= 0.5, p.b >= 0.5),
            _ => {}
        }
    }

    // ----- audio and control rate -----

    /// Once per control block.
    pub fn control(&mut self) {
        let dt = self.dt;
        let sr = self.sr;
        // Delayed actions.
        for i in 0..self.pending.len() {
            if self.pending[i].live {
                self.pending[i].left -= dt;
                if self.pending[i].left <= 0.0 {
                    let p = self.pending[i];
                    self.pending[i].live = false;
                    self.fire(p);
                }
            }
        }
        // Noise voices sweep.
        for v in self.nvoices.iter_mut() {
            if v.active && v.sweep_blocks > 0 {
                v.sweep_blocks -= 1;
                v.freq *= v.freq_mul;
                v.svf.set(v.freq, v.q, sr);
            }
        }
        // Creature contours.
        for c in self.creatures.iter_mut() {
            if c.active {
                c.t += c.dt;
                if c.t >= 1.0 {
                    c.t = 1.0;
                }
                // Piecewise contour: start 1 -> mid at 40% -> end.
                let x = c.t;
                let m = if x < 0.4 {
                    1.0 + (c.mid - 1.0) * (x / 0.4)
                } else {
                    c.mid + (c.end - c.mid) * ((x - 0.4) / 0.6)
                };
                c.inc = c.f0 * m / sr;
                let fm = m.powf(c.follow);
                c.f1.set(c.f1_hz * fm, 5.0, sr);
                c.f2.set(c.f2_hz * fm, 6.0, sr);
            }
        }
        // Footstep grain bursts.
        for k in 0..self.steps.len() {
            if !self.steps[k].active {
                continue;
            }
            let st = self.steps[k];
            let x = st.life / st.dur;
            if x >= 1.0 {
                self.steps[k].active = false;
                continue;
            }
            // Energy falls quickly after the initial contact.
            let e = (1.0 - x) * (1.0 - x);
            let mut expect = st.rate * e * dt;
            while expect > 0.0 {
                if self.ctl.unit() < expect.min(1.0) {
                    let f = st.f_lo * (st.f_hi / st.f_lo).powf(self.ctl.unit());
                    let a = st.amp * (0.4 + 0.6 * self.ctl.unit()) * (0.3 + 0.7 * e).sqrt();
                    let len = self.ctl.range(st.len_lo, st.len_hi);
                    let pan = clamp(st.pan + self.ctl.range(-0.12, 0.12), -1.0, 1.0);
                    self.cloud.spawn(len, f, st.q, a, pan);
                }
                expect -= 1.0;
            }
            self.steps[k].life += dt;
        }
        // Margin pen: follow the stroke, end it when the events stop.
        self.pen_age += dt;
        if self.pen_down && self.pen_age > 0.12 {
            self.pen_end();
        }
        let active = self.pen_down;
        let target = if active {
            self.pen_pressure.powf(1.2) * (0.25 + 0.75 * self.pen_speed)
        } else {
            0.0
        };
        if active || self.pen_level > 1.0e-4 {
            let jitter = 1.0 + 0.12 * self.ctl.gauss();
            let fc = (1700.0 + 3600.0 * self.pen_speed) * (0.8 + 0.4 * self.pen_pressure) * jitter;
            self.pen.set(fc, 2.0 + 2.5 * self.pen_pressure, sr);
            self.pen_wob = target;
        }
    }

    #[inline]
    pub fn process(&mut self) -> SfxOut {
        let mut l = 0.0;
        let mut r = 0.0;
        let mut send = 0.0;
        let mut mask = self.tone_mask;
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let t = &mut self.tones[i];
            let a = t.env.next();
            if !t.env.active() {
                t.active = false;
                self.tone_mask &= !(1u64 << i);
                continue;
            }
            if t.glide_left > 0 {
                t.glide_left -= 1;
                t.inc *= t.glide;
            }
            t.ph += t.inc;
            t.ph -= t.ph.floor();
            let m = if t.fm_index > 1.0e-3 {
                t.fm_index *= t.fm_mul;
                t.fm_ph += t.inc * t.fm_ratio;
                t.fm_ph -= t.fm_ph.floor();
                fast_sin(t.fm_ph) * t.fm_index
            } else {
                0.0
            };
            let mut s = fast_sin(t.ph + m) * a * t.gain;
            if t.trem_depth > 0.0 {
                t.trem_ph += t.trem_inc;
                t.trem_ph -= t.trem_ph.floor();
                s *= 1.0 - t.trem_depth + t.trem_depth * (0.5 + 0.5 * fast_sin(t.trem_ph));
            }
            l += s * t.gl;
            r += s * t.gr;
            send += s * t.send;
        }
        let mut mask = self.nv_mask;
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let v = &mut self.nvoices[i];
            let a = v.env.next();
            if !v.env.active() {
                v.active = false;
                self.nv_mask &= !(1u16 << i);
                continue;
            }
            let x = match v.source {
                Source::White => self.noise.white(),
                Source::Pink => self.noise.pink(),
                Source::Brown => self.noise.brown(),
                Source::Creak => {
                    // Stick-slip: irregular impulses that excite the resonance.
                    v.creak_ph += v.creak_inc * (1.0 + 0.35 * self.noise.white());
                    if v.creak_ph >= 1.0 {
                        v.creak_ph -= 1.0;
                        0.6 + 0.8 * self.noise.unit()
                    } else {
                        0.0
                    }
                }
            };
            let mut s = if v.lowpass {
                v.svf.low(x)
            } else {
                v.svf.band(x)
            };
            if v.am_depth > 0.0 {
                v.am_ph += v.am_inc;
                v.am_ph -= v.am_ph.floor();
                s *= 1.0 - v.am_depth + v.am_depth * (0.5 + 0.5 * fast_sin(v.am_ph));
            }
            s *= a * v.gain;
            l += s * v.gl;
            r += s * v.gr;
            send += s * v.send;
        }
        let mut mask = self.cr_mask;
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let c = &mut self.creatures[i];
            let a = c.env.next();
            if !c.env.active() {
                c.active = false;
                self.cr_mask &= !(1u8 << i);
                continue;
            }
            let mut src = c.src.next(c.inc, c.width);
            src += self.noise.white() * c.breath;
            if c.trem_depth > 0.0 {
                c.trem_ph += c.trem_inc;
                c.trem_ph -= c.trem_ph.floor();
                src *= 1.0 - c.trem_depth + c.trem_depth * (0.5 + 0.5 * fast_sin(c.trem_ph));
            }
            let y = c.f1.band(src) + 0.6 * c.f2.band(src);
            let s = c.lp.low(y) * a * c.gain;
            l += s * c.gl;
            r += s * c.gr;
            send += s * c.send;
        }
        let (gl, gr) = self.cloud.process(&mut self.noise);
        l += gl;
        r += gr;
        // Pen.
        self.pen_level += 0.004 * (self.pen_wob - self.pen_level);
        if self.pen_level > 1.0e-4 {
            let w = self.noise.white();
            // Scratchy: amplitude is irregular, as if the nib catches on paper fibres.
            let grit = self.noise.white();
            let x = self.pen_hp.process(w).hp
                * (0.35 + 0.65 * grit * grit * grit * grit * 6.0).min(1.6);
            let s = self.pen.band(x) * self.pen_level * 0.2 * (self.sr * 0.5 / 3000.0).sqrt();
            l += s * 0.7;
            r += s * 0.7;
        }
        SfxOut { l, r, send }
    }

    pub fn active_voices(&self) -> usize {
        self.tones.iter().filter(|t| t.active).count()
            + self.nvoices.iter().filter(|t| t.active).count()
            + self.creatures.iter().filter(|t| t.active).count()
    }
}
