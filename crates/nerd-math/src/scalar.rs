//! Scalar helpers.

/// Linear interpolation from `a` to `b`.
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// `t` such that `lerp(a, b, t) == v`; 0 when `a == b`.
#[inline]
pub fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    if (b - a).abs() < f32::EPSILON {
        0.0
    } else {
        (v - a) / (b - a)
    }
}

/// Clamp `v` into `[lo, hi]`.
#[inline]
pub fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

/// Clamp into `[0, 1]`.
#[inline]
pub fn saturate(v: f32) -> f32 {
    clamp(v, 0.0, 1.0)
}

/// Map `v` from range `[a, b]` to `[c, d]` (unclamped).
#[inline]
pub fn remap(v: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    lerp(c, d, inverse_lerp(a, b, v))
}

/// Cubic Hermite step between two edges (GLSL `smoothstep`).
#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = saturate(inverse_lerp(e0, e1, x));
    t * t * (3.0 - 2.0 * t)
}

/// Quintic step with zero first and second derivative at both edges.
#[inline]
pub fn smootherstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = saturate(inverse_lerp(e0, e1, x));
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Wrap `v` into `[0, period)`.
#[inline]
pub fn wrap(v: f32, period: f32) -> f32 {
    let r = v - (v / period).floor() * period;
    // Rounding can land exactly on `period` for tiny negative inputs.
    if r >= period {
        0.0
    } else {
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        assert_eq!(lerp(2.0, 4.0, 0.5), 3.0);
        assert_eq!(remap(5.0, 0.0, 10.0, 0.0, 100.0), 50.0);
        assert_eq!(inverse_lerp(1.0, 1.0, 5.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 0.5), 0.5);
        assert_eq!(smoothstep(0.0, 1.0, -3.0), 0.0);
        assert_eq!(smootherstep(0.0, 1.0, 9.0), 1.0);
        assert!((wrap(-0.25, 1.0) - 0.75).abs() < 1e-6);
        assert!(wrap(-1e-9, 1.0) < 1.0);
    }
}
