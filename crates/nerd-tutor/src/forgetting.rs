//! Forgetting: retention decays with time, and reviews grow the stability
//! that slows the decay.
//!
//! Stability is the number of days after which retention has fallen to
//! `1/e` (about 37%). A successful review multiplies it, a failed one
//! resets it towards the floor.

/// Lowest stability a concept may have, in days.
pub const MIN_STABILITY_DAYS: f32 = 0.2;

/// Fraction retained after `elapsed_days` with the given stability.
///
/// Uses the exponential curve `exp(-t / s)`: one stability period leaves
/// about 37% of the knowledge, two leave about 14%. A non-positive elapsed
/// time keeps everything; a non-positive stability keeps nothing.
pub fn retention(stability_days: f32, elapsed_days: f32) -> f32 {
    if !stability_days.is_finite() || !elapsed_days.is_finite() {
        return 0.0;
    }
    if elapsed_days <= 0.0 {
        return 1.0;
    }
    if stability_days <= 0.0 {
        return 0.0;
    }
    (-elapsed_days / stability_days).exp().clamp(0.0, 1.0)
}

/// Stability after a review.
///
/// A success multiplies stability by 2.5 on easy material down to 1.5 on
/// hard material (`difficulty` runs from 0 to 1); a failure halves it. The
/// result never drops below `MIN_STABILITY_DAYS`.
pub fn grow_stability(stability: f32, success: bool, difficulty: f32) -> f32 {
    let base = if stability.is_finite() {
        stability.max(0.0)
    } else {
        MIN_STABILITY_DAYS
    };
    if success {
        let difficulty = if difficulty.is_finite() {
            difficulty.clamp(0.0, 1.0)
        } else {
            0.5
        };
        (base * (2.5 - difficulty)).max(MIN_STABILITY_DAYS)
    } else {
        (base * 0.5).max(MIN_STABILITY_DAYS)
    }
}

/// Mastery that accounts for forgetting: knowledge probability times the
/// fraction still retained.
pub fn effective_mastery(p_known: f32, retention: f32) -> f32 {
    if !p_known.is_finite() || !retention.is_finite() {
        return 0.0;
    }
    (p_known.clamp(0.0, 1.0) * retention.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retention_decays_over_time() {
        assert!((retention(10.0, 0.0) - 1.0).abs() < 1e-6);
        let one_period = retention(10.0, 10.0);
        assert!((one_period - (-1.0f32).exp()).abs() < 1e-6);
        assert!(retention(10.0, 20.0) < one_period);
        assert!(retention(10.0, 1000.0) < 0.001);
    }

    #[test]
    fn retention_handles_bad_input() {
        assert_eq!(retention(0.0, 5.0), 0.0);
        assert_eq!(retention(10.0, -3.0), 1.0);
        assert_eq!(retention(f32::NAN, 5.0), 0.0);
        assert_eq!(retention(5.0, f32::INFINITY), 0.0);
    }

    #[test]
    fn success_grows_stability_and_failure_shrinks_it() {
        let stability = 2.0;
        assert!(grow_stability(stability, true, 0.0) > stability);
        assert!(grow_stability(stability, true, 1.0) > stability);
        assert!(grow_stability(stability, true, 0.0) > grow_stability(stability, true, 1.0));
        assert!((grow_stability(stability, false, 0.5) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn stability_never_falls_below_the_floor() {
        assert_eq!(grow_stability(0.2, false, 0.5), MIN_STABILITY_DAYS);
        assert_eq!(grow_stability(0.1, true, 0.5), MIN_STABILITY_DAYS);
        assert_eq!(grow_stability(f32::NAN, false, 0.5), MIN_STABILITY_DAYS);
    }

    #[test]
    fn effective_mastery_multiplies_and_clamps() {
        assert!((effective_mastery(0.8, 0.5) - 0.4).abs() < 1e-6);
        assert_eq!(effective_mastery(1.5, 0.5), 0.5);
        assert_eq!(effective_mastery(0.5, 2.0), 0.5);
        assert_eq!(effective_mastery(f32::NAN, 0.5), 0.0);
    }
}
