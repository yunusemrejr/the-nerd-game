//! PCG random number generators (O'Neill): small, fast, reproducible.

use crate::hash::mix64;

const MULT32: u64 = 6_364_136_223_846_793_005;

/// PCG-XSH-RR 64/32 with selectable stream.
#[derive(Clone, Debug)]
pub struct Pcg32 {
    state: u64,
    inc: u64,
}

impl Pcg32 {
    /// Generator for `seed` on `stream`; different streams are independent sequences.
    pub fn new(seed: u64, stream: u64) -> Pcg32 {
        let mut r = Pcg32 {
            state: 0,
            inc: (stream << 1) | 1,
        };
        r.next_u32();
        r.state = r.state.wrapping_add(seed);
        r.next_u32();
        r
    }

    /// Convenience: derive seed and stream from one value.
    pub fn from_seed(seed: u64) -> Pcg32 {
        Pcg32::new(mix64(seed), mix64(seed ^ 0xDA3E_39CB_94B9_5BDB))
    }

    /// Next 32 random bits.
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old.wrapping_mul(MULT32).wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        xorshifted.rotate_right((old >> 59) as u32)
    }

    /// Uniform in `[0, 1)` with 24 bits of resolution.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Uniform in `[lo, hi)`.
    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }

    /// Uniform integer in `[0, n)` without modulo bias; 0 when `n == 0`.
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let mut m = (self.next_u32() as u64) * (n as u64);
        let mut low = m as u32;
        if low < n {
            let t = n.wrapping_neg() % n;
            while low < t {
                m = (self.next_u32() as u64) * (n as u64);
                low = m as u32;
            }
        }
        (m >> 32) as u32
    }

    /// Fair coin with probability `p` of `true`.
    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.next_f32() < p
    }

    /// Approximately standard normal (sum of 12 uniforms minus 6): exact arithmetic only, so it matches on every target.
    pub fn gaussian(&mut self) -> f32 {
        let mut s = 0.0;
        for _ in 0..12 {
            s += self.next_f32();
        }
        s - 6.0
    }

    /// Fisher-Yates shuffle.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i as u32 + 1) as usize;
            items.swap(i, j);
        }
    }
}

const MULT64: u128 = 0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645;

/// PCG-XSL-RR 128/64 with selectable stream.
#[derive(Clone, Debug)]
pub struct Pcg64 {
    state: u128,
    inc: u128,
}

impl Pcg64 {
    /// Generator for `seed` on `stream`.
    pub fn new(seed: u64, stream: u64) -> Pcg64 {
        let mut r = Pcg64 {
            state: 0,
            inc: ((stream as u128) << 1) | 1,
        };
        r.next_u64();
        r.state = r.state.wrapping_add(seed as u128);
        r.next_u64();
        r
    }

    /// Convenience: derive seed and stream from one value.
    pub fn from_seed(seed: u64) -> Pcg64 {
        Pcg64::new(mix64(seed), mix64(seed ^ 0xDA3E_39CB_94B9_5BDB))
    }

    /// Next 64 random bits.
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_mul(MULT64).wrapping_add(self.inc);
        let rot = (self.state >> 122) as u32;
        let xsl = ((self.state >> 64) as u64) ^ (self.state as u64);
        xsl.rotate_right(rot)
    }

    /// Next 32 random bits.
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Uniform in `[0, 1)` with 24 bits of resolution.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Uniform in `[0, 1)` with 53 bits of resolution.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    }

    /// Uniform in `[lo, hi)`.
    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }

    /// Uniform integer in `[0, n)` without modulo bias; 0 when `n == 0`.
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let mut m = (self.next_u32() as u64) * (n as u64);
        let mut low = m as u32;
        if low < n {
            let t = n.wrapping_neg() % n;
            while low < t {
                m = (self.next_u32() as u64) * (n as u64);
                low = m as u32;
            }
        }
        (m >> 32) as u32
    }

    /// Approximately standard normal, see [`Pcg32::gaussian`].
    pub fn gaussian(&mut self) -> f32 {
        let mut s = 0.0;
        for _ in 0..12 {
            s += self.next_f32();
        }
        s - 6.0
    }

    /// Fisher-Yates shuffle.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i as u32 + 1) as usize;
            items.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcg32_reference_vector() {
        // Reference output of pcg32-demo (seed 42, stream 54).
        let mut r = Pcg32::new(42, 54);
        let got: Vec<u32> = (0..6).map(|_| r.next_u32()).collect();
        assert_eq!(
            got,
            [0xa15c02b7, 0x7b47f409, 0xba1d3330, 0x83d2f293, 0xbfa4784b, 0xcbed606e]
        );
    }

    #[test]
    fn streams_and_seeds_differ_and_repeat() {
        let a: Vec<u32> = {
            let mut r = Pcg32::from_seed(7);
            (0..8).map(|_| r.next_u32()).collect()
        };
        let b: Vec<u32> = {
            let mut r = Pcg32::from_seed(7);
            (0..8).map(|_| r.next_u32()).collect()
        };
        assert_eq!(a, b);
        let mut c = Pcg32::from_seed(8);
        assert_ne!(a[0], c.next_u32());
        let mut d = Pcg64::new(1, 1);
        let mut e = Pcg64::new(1, 2);
        assert_ne!(d.next_u64(), e.next_u64());
    }

    #[test]
    fn float_ranges_and_moments() {
        let mut r = Pcg32::from_seed(1);
        let (mut s, mut s2) = (0.0f64, 0.0f64);
        let n = 50_000;
        for _ in 0..n {
            let g = r.gaussian() as f64;
            s += g;
            s2 += g * g;
            let u = r.next_f32();
            assert!((0.0..1.0).contains(&u));
            let v = r.range(-2.0, 3.0);
            assert!((-2.0..3.0).contains(&v));
        }
        let mean = s / n as f64;
        let var = s2 / n as f64 - mean * mean;
        assert!(mean.abs() < 0.03, "mean {mean}");
        assert!((var - 1.0).abs() < 0.05, "var {var}");
        let mut r64 = Pcg64::from_seed(3);
        for _ in 0..1000 {
            assert!((0.0..1.0).contains(&r64.next_f64()));
            assert!((0.0..1.0).contains(&r64.next_f32()));
        }
    }

    #[test]
    fn below_is_uniform_and_in_range() {
        let mut r = Pcg32::from_seed(2);
        let mut counts = [0u32; 6];
        for _ in 0..60_000 {
            counts[r.below(6) as usize] += 1;
        }
        for c in counts {
            assert!((9_000..11_000).contains(&c), "{counts:?}");
        }
        assert_eq!(r.below(0), 0);
        assert_eq!(r.below(1), 0);
    }

    #[test]
    fn shuffle_is_a_permutation() {
        let mut r = Pcg64::from_seed(9);
        let mut v: Vec<u32> = (0..100).collect();
        r.shuffle(&mut v);
        let mut sorted = v.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..100).collect::<Vec<_>>());
        assert_ne!(v, sorted);
        let mut one = [5];
        r.shuffle(&mut one);
        let mut none: [u8; 0] = [];
        r.shuffle(&mut none);
    }
}
