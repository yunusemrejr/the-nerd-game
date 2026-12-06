//! Deterministic pseudo-random numbers (PCG32).

/// PCG32 generator: same seed, same sequence, bit for bit, native and wasm.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
    inc: u64,
}

const MULT: u64 = 6364136223846793005;
const INV_F32: f32 = 1.0 / 16_777_216.0;

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut rng = Self {
            state: 0,
            inc: (seed << 1) | 1,
        };
        rng.next_u32();
        rng.state = rng.state.wrapping_add(seed);
        rng.next_u32();
        rng
    }

    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old.wrapping_mul(MULT).wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// Uniform in `[0, 1)`, using the top 24 bits so every value is exact in f32.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * INV_F32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }

    /// Standard normal via Box-Muller. `u1` is drawn from `(0, 1]`, so no NaN.
    pub fn gauss(&mut self) -> f32 {
        let u1 = 1.0 - self.next_f32();
        let u2 = self.next_f32();
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }

    pub fn below(&mut self, n: usize) -> usize {
        assert!(n > 0, "Rng::below needs n > 0");
        if n == 1 {
            return 0;
        }
        let n64 = n as u64;
        let zone = u64::MAX - (u64::MAX % n64);
        loop {
            let r = ((self.next_u32() as u64) << 32) | self.next_u32() as u64;
            if r < zone {
                return (r % n64) as usize;
            }
        }
    }

    /// A child generator with an independent stream. This one advances.
    pub fn fork(&mut self) -> Rng {
        let seed = ((self.next_u32() as u64) << 32) | self.next_u32() as u64;
        Rng::new(seed)
    }
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Rng::new(0xDEAD_BEEF);
        let mut b = Rng::new(0xDEAD_BEEF);
        for _ in 0..1000 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..1000 {
            assert_eq!(a.next_f32().to_bits(), b.next_f32().to_bits());
        }
        let mut c = Rng::new(8);
        let mut d = Rng::new(7);
        assert_ne!(c.next_u32(), d.next_u32());
    }

    #[test]
    fn uniform_ranges() {
        let mut rng = Rng::new(42);
        for _ in 0..10_000 {
            let v = rng.next_f32();
            assert!((0.0..1.0).contains(&v));
            let r = rng.range(-2.5, 3.5);
            assert!((-2.5..3.5).contains(&r));
            assert!(rng.below(7) < 7);
        }
    }

    #[test]
    fn gauss_is_standard_normal() {
        let mut rng = Rng::new(2024);
        let n = 100_000;
        let mut sum = 0.0f64;
        let mut sum_sq = 0.0f64;
        for _ in 0..n {
            let v = rng.gauss() as f64;
            assert!(v.is_finite());
            sum += v;
            sum_sq += v * v;
        }
        let n = n as f64;
        let mean = sum / n;
        let var = sum_sq / n - mean * mean;
        assert!(mean.abs() < 0.03, "mean {mean}");
        assert!((var.sqrt() - 1.0).abs() < 0.03, "std {}", var.sqrt());
    }

    #[test]
    fn forks_are_independent() {
        let mut rng = Rng::new(11);
        let mut a = rng.fork();
        let mut b = rng.fork();
        assert_ne!(a.next_u32(), b.next_u32());
    }
}
