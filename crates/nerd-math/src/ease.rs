//! Easing curves mapping `[0, 1]` to `[0, 1]` (polynomial only, so identical on every target).

macro_rules! ease_triplet {
    ($pin:ident, $pout:ident, $pio:ident, $n:expr) => {
        /// Ease-in of the given power.
        #[inline]
        pub fn $pin(t: f32) -> f32 {
            t.powi($n)
        }
        /// Ease-out of the given power.
        #[inline]
        pub fn $pout(t: f32) -> f32 {
            1.0 - (1.0 - t).powi($n)
        }
        /// Ease-in-out of the given power.
        #[inline]
        pub fn $pio(t: f32) -> f32 {
            if t < 0.5 {
                0.5 * (2.0 * t).powi($n)
            } else {
                1.0 - 0.5 * (2.0 - 2.0 * t).powi($n)
            }
        }
    };
}

ease_triplet!(quad_in, quad_out, quad_in_out, 2);
ease_triplet!(cubic_in, cubic_out, cubic_in_out, 3);
ease_triplet!(quart_in, quart_out, quart_in_out, 4);

/// Overshoots slightly past 1 then settles.
#[inline]
pub fn back_out(t: f32) -> f32 {
    const C1: f32 = 1.70158;
    let u = t - 1.0;
    1.0 + (C1 + 1.0) * u * u * u + C1 * u * u
}

/// Bounces against the end value.
pub fn bounce_out(t: f32) -> f32 {
    const N: f32 = 7.5625;
    const D: f32 = 2.75;
    if t < 1.0 / D {
        N * t * t
    } else if t < 2.0 / D {
        let u = t - 1.5 / D;
        N * u * u + 0.75
    } else if t < 2.5 / D {
        let u = t - 2.25 / D;
        N * u * u + 0.9375
    } else {
        let u = t - 2.625 / D;
        N * u * u + 0.984_375
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_and_monotone() {
        let fs: [fn(f32) -> f32; 9] = [
            quad_in,
            quad_out,
            quad_in_out,
            cubic_in,
            cubic_out,
            cubic_in_out,
            quart_in,
            quart_out,
            quart_in_out,
        ];
        for f in fs {
            assert!(f(0.0).abs() < 1e-6 && (f(1.0) - 1.0).abs() < 1e-6);
            let mut prev = 0.0;
            for i in 0..=100 {
                let v = f(i as f32 / 100.0);
                assert!(v >= prev - 1e-6);
                prev = v;
            }
        }
        assert!((back_out(1.0) - 1.0).abs() < 1e-5 && back_out(0.7) > 1.0);
        assert!((bounce_out(1.0) - 1.0).abs() < 1e-5 && bounce_out(0.0) == 0.0);
    }
}
