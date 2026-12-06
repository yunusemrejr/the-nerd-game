//! Just-intonation modes and the harmonic identity of each zone.

/// A scale as frequency ratios over the root within one octave.
pub struct Mode {
    pub name: &'static str,
    pub ratios: &'static [f32],
    /// Index of the perfect fourth (raised to the lydian fourth when wonder is high), if the mode has one.
    pub fourth: Option<usize>,
    /// Scale-step offsets of a triad built on any degree.
    pub triad: [i32; 3],
}

pub const R_9_8: f32 = 9.0 / 8.0;
pub const R_6_5: f32 = 6.0 / 5.0;
pub const R_5_4: f32 = 5.0 / 4.0;
pub const R_4_3: f32 = 4.0 / 3.0;
pub const R_45_32: f32 = 45.0 / 32.0;
pub const R_3_2: f32 = 3.0 / 2.0;
pub const R_8_5: f32 = 8.0 / 5.0;
pub const R_5_3: f32 = 5.0 / 3.0;
pub const R_9_5: f32 = 9.0 / 5.0;
pub const R_16_15: f32 = 16.0 / 15.0;
pub const R_15_8: f32 = 15.0 / 8.0;

pub static IONIAN: Mode = Mode {
    name: "ionian",
    ratios: &[1.0, R_9_8, R_5_4, R_4_3, R_3_2, R_5_3, R_15_8],
    fourth: Some(3),
    triad: [0, 2, 4],
};
pub static DORIAN: Mode = Mode {
    name: "dorian",
    ratios: &[1.0, R_9_8, R_6_5, R_4_3, R_3_2, R_5_3, R_9_5],
    fourth: Some(3),
    triad: [0, 2, 4],
};
pub static PHRYGIAN: Mode = Mode {
    name: "phrygian",
    ratios: &[1.0, R_16_15, R_6_5, R_4_3, R_3_2, R_8_5, R_9_5],
    fourth: Some(3),
    triad: [0, 2, 4],
};
pub static LYDIAN: Mode = Mode {
    name: "lydian",
    ratios: &[1.0, R_9_8, R_5_4, R_45_32, R_3_2, R_5_3, R_15_8],
    fourth: None,
    triad: [0, 2, 4],
};
pub static MIXOLYDIAN: Mode = Mode {
    name: "mixolydian",
    ratios: &[1.0, R_9_8, R_5_4, R_4_3, R_3_2, R_5_3, R_9_5],
    fourth: Some(3),
    triad: [0, 2, 4],
};
pub static AEOLIAN: Mode = Mode {
    name: "aeolian",
    ratios: &[1.0, R_9_8, R_6_5, R_4_3, R_3_2, R_8_5, R_9_5],
    fourth: Some(3),
    triad: [0, 2, 4],
};
pub static PENTATONIC_MAJOR: Mode = Mode {
    name: "pentatonic major",
    ratios: &[1.0, R_9_8, R_5_4, R_3_2, R_5_3],
    fourth: None,
    triad: [0, 2, 3],
};
pub static PENTATONIC_MINOR: Mode = Mode {
    name: "pentatonic minor",
    ratios: &[1.0, R_6_5, R_4_3, R_3_2, R_9_5],
    fourth: None,
    triad: [0, 1, 3],
};
pub static WHOLE_TONE: Mode = Mode {
    name: "whole-tone",
    ratios: &[1.0, R_9_8, R_5_4, R_45_32, R_8_5, R_9_5],
    fourth: None,
    triad: [0, 2, 4],
};

/// Root note (Hz, an octave below the melody's home register) and mode of each zone, in the order of docs/WORLD.md.
pub struct ZoneHarmony {
    pub root_hz: f32,
    pub mode: &'static Mode,
}

pub const ZONE_COUNT: usize = 10;

pub fn zone_harmony(zone: usize) -> ZoneHarmony {
    match zone {
        0 => ZoneHarmony {
            root_hz: 146.83,
            mode: &PENTATONIC_MAJOR,
        }, // Landing Cove, D
        1 => ZoneHarmony {
            root_hz: 196.00,
            mode: &MIXOLYDIAN,
        }, // Basecamp Bernoulli, G
        2 => ZoneHarmony {
            root_hz: 164.81,
            mode: &DORIAN,
        }, // Pendulum Hall, E
        3 => ZoneHarmony {
            root_hz: 123.47,
            mode: &AEOLIAN,
        }, // Turing Annex, B
        4 => ZoneHarmony {
            root_hz: 174.61,
            mode: &LYDIAN,
        }, // Euler Observatory, F
        5 => ZoneHarmony {
            root_hz: 110.00,
            mode: &PENTATONIC_MINOR,
        }, // Kepler Reserve, A
        6 => ZoneHarmony {
            root_hz: 220.00,
            mode: &WHOLE_TONE,
        }, // Fourier Greenhouses, A
        7 => ZoneHarmony {
            root_hz: 116.54,
            mode: &IONIAN,
        }, // Carnot Springs, B flat
        8 => ZoneHarmony {
            root_hz: 82.41,
            mode: &PHRYGIAN,
        }, // The Archive, E
        _ => ZoneHarmony {
            root_hz: 130.81,
            mode: &DORIAN,
        }, // The Floe Sea, C
    }
}

/// Frequency of scale degree `deg` (may be negative or beyond the octave) over `root`.
pub fn degree_hz(root: f32, mode: &Mode, deg: i32, lydian_fourth: bool) -> f32 {
    let n = mode.ratios.len() as i32;
    let oct = deg.div_euclid(n);
    let idx = deg.rem_euclid(n) as usize;
    let mut ratio = mode.ratios[idx];
    if lydian_fourth && mode.fourth == Some(idx) {
        ratio = R_45_32;
    }
    root * ratio * (oct as f32).exp2()
}
