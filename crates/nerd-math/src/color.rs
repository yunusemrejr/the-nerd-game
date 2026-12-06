//! Colour helpers. RGB triples are `Vec3` in 0..1. Unless a function says "linear", values
//! are sRGB-encoded, the same space as the hex palette in docs/DESIGN.md.

use crate::rng::Pcg32;
use crate::vec::Vec3;

/// sRGB-encoded channel to linear light.
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light to sRGB-encoded channel.
pub fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// `0xRRGGBB` to an sRGB-encoded triple.
pub fn hex_rgb(hex: u32) -> Vec3 {
    Vec3::new(
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
    )
}

/// Round to bytes, clamping to 0..255.
pub fn rgb_to_u8(c: Vec3) -> [u8; 3] {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    [q(c.x), q(c.y), q(c.z)]
}

/// Blend two colours in linear light and return the sRGB-encoded result (no muddy midtones).
pub fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    let la = Vec3::new(
        srgb_to_linear(a.x),
        srgb_to_linear(a.y),
        srgb_to_linear(a.z),
    );
    let lb = Vec3::new(
        srgb_to_linear(b.x),
        srgb_to_linear(b.y),
        srgb_to_linear(b.z),
    );
    let m = la.lerp(lb, t);
    Vec3::new(
        linear_to_srgb(m.x),
        linear_to_srgb(m.y),
        linear_to_srgb(m.z),
    )
}

/// HSL with hue in turns (`[0, 1)`), saturation and lightness in `[0, 1]`; result sRGB-encoded.
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Vec3 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h - h.floor()) * 6.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    Vec3::new(r + m, g + m, b + m)
}

/// OKLCH (lightness 0..1, chroma ~0..0.4, hue in degrees) to sRGB-encoded, gamut-clamped.
pub fn oklch_to_rgb(l: f32, c: f32, h_deg: f32) -> Vec3 {
    let h = h_deg.to_radians();
    let (a, b) = (c * h.cos(), c * h.sin());
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let r = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3;
    let g = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_4 * s3;
    let bl = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    let enc = |v: f32| linear_to_srgb(v.clamp(0.0, 1.0));
    Vec3::new(enc(r), enc(g), enc(bl))
}

/// Scale brightness by a random factor in `1 +- amount` (per-face colour variation).
pub fn jitter(c: Vec3, rng: &mut Pcg32, amount: f32) -> Vec3 {
    let k = 1.0 + (rng.next_f32() * 2.0 - 1.0) * amount;
    Vec3::new(
        (c.x * k).clamp(0.0, 1.0),
        (c.y * k).clamp(0.0, 1.0),
        (c.z * k).clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_round_trip() {
        for i in 0..=255 {
            let c = i as f32 / 255.0;
            assert!((linear_to_srgb(srgb_to_linear(c)) - c).abs() < 1e-4);
        }
        assert!((srgb_to_linear(0.5) - 0.2140).abs() < 1e-3);
    }

    #[test]
    fn hex_and_bytes() {
        let c = hex_rgb(0x2457E6);
        assert_eq!(rgb_to_u8(c), [0x24, 0x57, 0xE6]);
        assert_eq!(rgb_to_u8(Vec3::new(2.0, -1.0, 0.5)), [255, 0, 128]);
    }

    #[test]
    fn hsl_primaries() {
        assert!((hsl_to_rgb(0.0, 1.0, 0.5) - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-5);
        assert!((hsl_to_rgb(1.0 / 3.0, 1.0, 0.5) - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-4);
        assert!((hsl_to_rgb(0.5, 0.0, 0.25) - Vec3::splat(0.25)).length() < 1e-5);
    }

    #[test]
    fn oklch_known_points() {
        let w = oklch_to_rgb(1.0, 0.0, 0.0);
        assert!((w - Vec3::ONE).length() < 2e-3);
        let k = oklch_to_rgb(0.0, 0.0, 0.0);
        assert!(k.length() < 1e-4);
        // Pure red in OKLCH is about l 0.628, c 0.258, h 29.2.
        let r = oklch_to_rgb(0.628, 0.258, 29.2);
        assert!(r.x > 0.97 && r.y < 0.05 && r.z < 0.05, "{r:?}");
    }

    #[test]
    fn mix_endpoints_and_jitter_bounds() {
        let a = hex_rgb(0xE9EEF5);
        let b = hex_rgb(0x1E4A47);
        assert!((mix(a, b, 0.0) - a).length() < 1e-4);
        assert!((mix(a, b, 1.0) - b).length() < 1e-4);
        let mut r = Pcg32::from_seed(1);
        for _ in 0..100 {
            let j = jitter(a, &mut r, 0.1);
            assert!(j.x <= 1.0 && j.x >= a.x * 0.9 - 1e-5);
        }
    }
}
