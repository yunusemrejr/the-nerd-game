//! Small numeric helpers shared by every DSP block.

pub const PI: f32 = std::f32::consts::PI;
pub const TAU: f32 = std::f32::consts::TAU;

/// Block size of the control rate: parameters that are not audible per sample update every `CTRL` samples.
pub const CTRL: usize = 32;

/// Zero values too small to matter so that feedback state never reaches denormal range (wasm cannot flush them).
#[inline(always)]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1.0e-20 {
        0.0
    } else {
        x
    }
}

/// `sin(2 pi p)` for a phase in cycles, any range. Error below 4e-6.
#[inline(always)]
pub fn fast_sin(p: f32) -> f32 {
    let mut t = p - (p + 0.5).floor(); // [-0.5, 0.5)
    if t > 0.25 {
        t = 0.5 - t;
    } else if t < -0.25 {
        t = -0.5 - t;
    }
    let x = t * TAU;
    let x2 = x * x;
    x * (1.0
        + x2 * (-0.166_666_67
            + x2 * (0.008_333_333 + x2 * (-0.000_198_412_7 + x2 * 2.755_731_9e-6))))
}

#[inline(always)]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline(always)]
pub fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline(always)]
pub fn saturate(v: f32) -> f32 {
    clamp(v, 0.0, 1.0)
}

/// Replace NaN and infinities from untrusted input with `default`.
#[inline]
pub fn finite_or(v: f32, default: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        default
    }
}

/// Frequency of a MIDI note number (A4 = 69 = 440 Hz).
pub fn midi_hz(note: f32) -> f32 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

/// One-pole coefficient for a time constant in seconds: `y += k * (x - y)`.
pub fn tau_coef(seconds: f32, sr: f32) -> f32 {
    if seconds <= 0.0 {
        1.0
    } else {
        1.0 - (-1.0 / (seconds * sr)).exp()
    }
}

/// Per-sample multiplier that decays to -60 dB in `seconds`.
pub fn decay_mul(seconds: f32, sr: f32) -> f32 {
    if seconds <= 0.0 {
        0.0
    } else {
        (-6.907_755 / (seconds * sr)).exp()
    }
}

/// Equal-power pan gains for `pan` in -1..1.
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let p = (clamp(pan, -1.0, 1.0) + 1.0) * 0.25; // 0..0.5 cycle fraction of a quarter wave
    (fast_sin(0.25 - p), fast_sin(p))
}
