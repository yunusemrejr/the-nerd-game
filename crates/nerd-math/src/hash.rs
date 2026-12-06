//! Integer hashes: cheap, stateless, identical on every target.

#[inline]
fn fmix32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^ (h >> 16)
}

/// Hash of a 2D integer cell and a seed.
#[inline]
pub fn hash2(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = seed ^ 0x9E37_79B9;
    h = fmix32(h ^ (x as u32).wrapping_mul(0x27D4_EB2F));
    fmix32(h ^ (y as u32).wrapping_mul(0x1656_67B1))
}

/// Hash of a 3D integer cell and a seed.
#[inline]
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let h = hash2(x, y, seed);
    fmix32(h ^ (z as u32).wrapping_mul(0x85EB_CA77))
}

/// SplitMix64 finaliser: a strong 64-bit mixer, also good for combining seeds.
#[inline]
pub fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Map a hash to `[0, 1)` using its top 24 bits.
#[inline]
pub fn hash_unit(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_and_distinct() {
        assert_eq!(hash2(3, -7, 1), hash2(3, -7, 1));
        assert_ne!(hash2(3, -7, 1), hash2(-7, 3, 1));
        assert_ne!(hash2(3, -7, 1), hash2(3, -7, 2));
        assert_ne!(hash3(1, 2, 3, 0), hash3(1, 2, 4, 0));
        assert_eq!(mix64(0), 0);
        assert_ne!(mix64(1), mix64(2));
    }

    #[test]
    fn unit_range_and_spread() {
        let mut sum = 0.0f64;
        let n = 20_000;
        for i in 0..n {
            let u = hash_unit(hash2(i, i * 3, 9));
            assert!((0.0..1.0).contains(&u));
            sum += u as f64;
        }
        let mean = sum / n as f64;
        assert!((mean - 0.5).abs() < 0.02, "mean {mean}");
    }

    #[test]
    fn low_bits_are_balanced() {
        let ones: u32 = (0..4096).map(|i| hash2(i, 0, 5) & 1).sum();
        assert!((1900..2200).contains(&ones), "ones {ones}");
    }
}
