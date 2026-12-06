//! Seeded noise. Inputs are f32 coordinates plus a u32 seed. Only exactly rounded float
//! operations are used, so a chunk generated natively matches the same chunk in wasm.
//!
//! `value*`, `simplex*` return roughly `[-1, 1]`; `worley*` return distances in cell units;
//! `Fbm::ridged2` returns `[0, 1]`.

use crate::hash::{hash2, hash3, hash_unit};

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Value noise in 2D, `[-1, 1]`.
pub fn value2(x: f32, y: f32, seed: u32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let (u, v) = (fade(x - fx), fade(y - fy));
    let c = |dx, dy| hash_unit(hash2(ix + dx, iy + dy, seed));
    let a = lerp(c(0, 0), c(1, 0), u);
    let b = lerp(c(0, 1), c(1, 1), u);
    lerp(a, b, v) * 2.0 - 1.0
}

/// Value noise in 3D, `[-1, 1]`.
pub fn value3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let (u, v, w) = (fade(x - fx), fade(y - fy), fade(z - fz));
    let c = |dx, dy, dz| hash_unit(hash3(ix + dx, iy + dy, iz + dz, seed));
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), u);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), u);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), u);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), u);
    lerp(lerp(x00, x10, v), lerp(x01, x11, v), w) * 2.0 - 1.0
}

const GRAD2: [(f32, f32); 8] = {
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (D, D),
        (-D, D),
        (D, -D),
        (-D, -D),
    ]
};

const GRAD3: [(f32, f32, f32); 12] = [
    (1.0, 1.0, 0.0),
    (-1.0, 1.0, 0.0),
    (1.0, -1.0, 0.0),
    (-1.0, -1.0, 0.0),
    (1.0, 0.0, 1.0),
    (-1.0, 0.0, 1.0),
    (1.0, 0.0, -1.0),
    (-1.0, 0.0, -1.0),
    (0.0, 1.0, 1.0),
    (0.0, -1.0, 1.0),
    (0.0, 1.0, -1.0),
    (0.0, -1.0, -1.0),
];

/// Simplex noise in 2D, `[-1, 1]`.
pub fn simplex2(x: f32, y: f32, seed: u32) -> f32 {
    const F2: f32 = 0.366_025_4;
    const G2: f32 = 0.211_324_87;
    let s = (x + y) * F2;
    let (i, j) = ((x + s).floor(), (y + s).floor());
    let t = (i + j) * G2;
    let (x0, y0) = (x - (i - t), y - (j - t));
    let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
    let (x1, y1) = (x0 - i1 as f32 + G2, y0 - j1 as f32 + G2);
    let (x2, y2) = (x0 - 1.0 + 2.0 * G2, y0 - 1.0 + 2.0 * G2);
    let (ii, jj) = (i as i32, j as i32);
    let corner = |dx: i32, dy: i32, px: f32, py: f32| {
        let t = 0.5 - px * px - py * py;
        if t <= 0.0 {
            return 0.0;
        }
        let g = GRAD2[(hash2(ii + dx, jj + dy, seed) & 7) as usize];
        let t2 = t * t;
        t2 * t2 * (g.0 * px + g.1 * py)
    };
    // Scale chosen so the extremes of the 8-gradient set touch +-1 (checked in tests).
    70.0 * (corner(0, 0, x0, y0) + corner(i1, j1, x1, y1) + corner(1, 1, x2, y2))
}

/// Simplex noise in 3D, `[-1, 1]`.
pub fn simplex3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    const F3: f32 = 1.0 / 3.0;
    const G3: f32 = 1.0 / 6.0;
    let s = (x + y + z) * F3;
    let (i, j, k) = ((x + s).floor(), (y + s).floor(), (z + s).floor());
    let t = (i + j + k) * G3;
    let (x0, y0, z0) = (x - (i - t), y - (j - t), z - (k - t));
    let ((i1, j1, k1), (i2, j2, k2)) = if x0 >= y0 {
        if y0 >= z0 {
            ((1, 0, 0), (1, 1, 0))
        } else if x0 >= z0 {
            ((1, 0, 0), (1, 0, 1))
        } else {
            ((0, 0, 1), (1, 0, 1))
        }
    } else if y0 < z0 {
        ((0, 0, 1), (0, 1, 1))
    } else if x0 < z0 {
        ((0, 1, 0), (0, 1, 1))
    } else {
        ((0, 1, 0), (1, 1, 0))
    };
    let (ii, jj, kk) = (i as i32, j as i32, k as i32);
    let corner = |di: i32, dj: i32, dk: i32, px: f32, py: f32, pz: f32| {
        let t = 0.6 - px * px - py * py - pz * pz;
        if t <= 0.0 {
            return 0.0;
        }
        let g = GRAD3[(hash3(ii + di, jj + dj, kk + dk, seed) % 12) as usize];
        let t2 = t * t;
        t2 * t2 * (g.0 * px + g.1 * py + g.2 * pz)
    };
    let n0 = corner(0, 0, 0, x0, y0, z0);
    let n1 = corner(
        i1,
        j1,
        k1,
        x0 - i1 as f32 + G3,
        y0 - j1 as f32 + G3,
        z0 - k1 as f32 + G3,
    );
    let n2 = corner(
        i2,
        j2,
        k2,
        x0 - i2 as f32 + 2.0 * G3,
        y0 - j2 as f32 + 2.0 * G3,
        z0 - k2 as f32 + 2.0 * G3,
    );
    let n3 = corner(
        1,
        1,
        1,
        x0 - 1.0 + 3.0 * G3,
        y0 - 1.0 + 3.0 * G3,
        z0 - 1.0 + 3.0 * G3,
    );
    32.0 * (n0 + n1 + n2 + n3)
}

/// Worley (cellular) noise in 2D: distances to the nearest and second nearest feature point.
pub fn worley2(x: f32, y: f32, seed: u32) -> (f32, f32) {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let (mut f1, mut f2) = (f32::MAX, f32::MAX);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let h = hash2(ix + dx, iy + dy, seed);
            let px = dx as f32 + hash_unit(h) - (x - fx);
            let py = dy as f32 + hash_unit(h.rotate_left(16) ^ 0x68E3_1DA4) - (y - fy);
            let d = px * px + py * py;
            if d < f1 {
                f2 = f1;
                f1 = d;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f1.sqrt(), f2.sqrt())
}

/// Worley noise in 3D, see [`worley2`].
pub fn worley3(x: f32, y: f32, z: f32, seed: u32) -> (f32, f32) {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let (mut f1, mut f2) = (f32::MAX, f32::MAX);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let h = hash3(ix + dx, iy + dy, iz + dz, seed);
                let px = dx as f32 + hash_unit(h) - (x - fx);
                let py = dy as f32 + hash_unit(h.rotate_left(11) ^ 0x68E3_1DA4) - (y - fy);
                let pz = dz as f32 + hash_unit(h.rotate_left(22) ^ 0x2F6B_A0D5) - (z - fz);
                let d = px * px + py * py + pz * pz;
                if d < f1 {
                    f2 = f1;
                    f1 = d;
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
    }
    (f1.sqrt(), f2.sqrt())
}

/// Offset a 2D position by two decorrelated simplex fields (domain warping).
pub fn warp2(x: f32, y: f32, seed: u32, amount: f32, freq: f32) -> (f32, f32) {
    let wx = simplex2(x * freq, y * freq, seed ^ 0x51ED_270B);
    let wy = simplex2(x * freq + 31.7, y * freq - 17.3, seed ^ 0xA136_AAAD);
    (x + wx * amount, y + wy * amount)
}

/// Fractal sum of simplex octaves.
#[derive(Clone, Copy, Debug)]
pub struct Fbm {
    pub octaves: u32,
    pub lacunarity: f32,
    pub gain: f32,
}

impl Default for Fbm {
    fn default() -> Self {
        Fbm {
            octaves: 5,
            lacunarity: 2.0,
            gain: 0.5,
        }
    }
}

impl Fbm {
    /// Standard fBm with the given octave count.
    pub fn new(octaves: u32) -> Fbm {
        Fbm {
            octaves,
            ..Fbm::default()
        }
    }

    /// 2D fBm normalised to roughly `[-1, 1]`.
    pub fn sample2(&self, x: f32, y: f32, seed: u32) -> f32 {
        let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
        for o in 0..self.octaves {
            sum += amp
                * simplex2(
                    x * freq,
                    y * freq,
                    seed.wrapping_add(o.wrapping_mul(0x9E37)),
                );
            norm += amp;
            amp *= self.gain;
            freq *= self.lacunarity;
        }
        if norm > 0.0 {
            sum / norm
        } else {
            0.0
        }
    }

    /// 3D fBm normalised to roughly `[-1, 1]`.
    pub fn sample3(&self, x: f32, y: f32, z: f32, seed: u32) -> f32 {
        let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
        for o in 0..self.octaves {
            sum += amp
                * simplex3(
                    x * freq,
                    y * freq,
                    z * freq,
                    seed.wrapping_add(o.wrapping_mul(0x9E37)),
                );
            norm += amp;
            amp *= self.gain;
            freq *= self.lacunarity;
        }
        if norm > 0.0 {
            sum / norm
        } else {
            0.0
        }
    }

    /// Ridged multifractal in `[0, 1]`: sharp crests where the base noise crosses zero.
    pub fn ridged2(&self, x: f32, y: f32, seed: u32) -> f32 {
        let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
        for o in 0..self.octaves {
            let n = 1.0
                - simplex2(
                    x * freq,
                    y * freq,
                    seed.wrapping_add(o.wrapping_mul(0x9E37)),
                )
                .abs();
            sum += amp * n * n;
            norm += amp;
            amp *= self.gain;
            freq *= self.lacunarity;
        }
        if norm > 0.0 {
            (sum / norm).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan2(f: impl Fn(f32, f32) -> f32) -> (f32, f32, f64) {
        let (mut lo, mut hi, mut sum) = (f32::MAX, f32::MIN, 0.0f64);
        let n = 300;
        for i in 0..n {
            for j in 0..n {
                let v = f(i as f32 * 0.137 + 0.31, j as f32 * 0.119 - 7.7);
                lo = lo.min(v);
                hi = hi.max(v);
                sum += v as f64;
            }
        }
        (lo, hi, sum / (n * n) as f64)
    }

    #[test]
    fn simplex2_range_and_mean() {
        let (lo, hi, mean) = scan2(|x, y| simplex2(x, y, 3));
        assert!(lo >= -1.0 && hi <= 1.0, "{lo} {hi}");
        assert!(lo < -0.7 && hi > 0.7, "{lo} {hi}");
        assert!(mean.abs() < 0.03, "{mean}");
    }

    #[test]
    fn simplex3_range_and_mean() {
        let (lo, hi, mean) = scan2(|x, y| simplex3(x, y, x * 0.5 + 1.3, 5));
        assert!(lo >= -1.0 && hi <= 1.0, "{lo} {hi}");
        assert!(lo < -0.6 && hi > 0.6, "{lo} {hi}");
        assert!(mean.abs() < 0.05, "{mean}");
    }

    #[test]
    fn value_noise_range_and_continuity() {
        let (lo, hi, _) = scan2(|x, y| value2(x, y, 1));
        assert!(lo >= -1.0 && hi <= 1.0);
        let (lo, hi, _) = scan2(|x, y| value3(x, y, 2.5, 1));
        assert!(lo >= -1.0 && hi <= 1.0);
        // Lipschitz-ish: tiny steps give tiny changes.
        let a = simplex2(10.0, 10.0, 1);
        let b = simplex2(10.0001, 10.0, 1);
        assert!((a - b).abs() < 0.01);
    }

    #[test]
    fn deterministic_and_seed_sensitive() {
        assert_eq!(simplex2(1.5, 2.5, 7), simplex2(1.5, 2.5, 7));
        assert_ne!(simplex2(1.5, 2.5, 7), simplex2(1.5, 2.5, 8));
        assert_eq!(
            Fbm::default().sample2(3.3, 4.4, 1),
            Fbm::default().sample2(3.3, 4.4, 1)
        );
        // Negative coordinates must work (floor, not truncation).
        assert!(simplex2(-3.7, -9.2, 1).is_finite());
        assert!(worley2(-3.7, -9.2, 1).0.is_finite());
    }

    #[test]
    fn worley_distances_ordered_and_bounded() {
        for i in 0..2000 {
            let x = i as f32 * 0.173 - 100.0;
            let (a, b) = worley2(x, x * 0.7, 4);
            assert!(a <= b && a >= 0.0 && b < 2.9);
            let (c, d) = worley3(x, x * 0.7, x * 0.3, 4);
            assert!(c <= d && c >= 0.0 && d < 3.5);
        }
    }

    #[test]
    fn fbm_and_ridged_ranges() {
        let f = Fbm::new(6);
        let (lo, hi, _) = scan2(|x, y| f.sample2(x, y, 2));
        assert!(lo >= -1.0 && hi <= 1.0);
        let (lo, hi, _) = scan2(|x, y| f.sample3(x, y, 1.0, 2));
        assert!(lo >= -1.0 && hi <= 1.0);
        let (lo, hi, _) = scan2(|x, y| f.ridged2(x, y, 2));
        assert!(lo >= 0.0 && hi <= 1.0 && hi > 0.5);
        assert_eq!(Fbm::new(0).sample2(1.0, 1.0, 1), 0.0);
    }

    #[test]
    fn warp_moves_points_a_bounded_amount() {
        let (x, y) = warp2(5.0, 5.0, 1, 2.0, 0.3);
        assert!((x - 5.0).abs() <= 2.0 && (y - 5.0).abs() <= 2.0);
    }
}
