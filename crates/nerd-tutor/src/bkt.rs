//! Bayesian Knowledge Tracing for one concept.
//!
//! The model tracks the probability that the learner knows a concept. An
//! observation is folded in with Bayes' rule, and a correct attempt is
//! followed by the learning transition. A failed attempt only lowers the
//! posterior: the estimate never rises because the learner happened to miss.

/// Lowest probability the model reports, so a single miss is never fatal.
pub const PROB_MIN: f32 = 0.001;
/// Highest probability the model reports, so mastery is never absolute.
pub const PROB_MAX: f32 = 0.999;

/// The four parameters of a Bayesian Knowledge Tracing model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BktParams {
    /// Probability the concept is already known before any evidence.
    pub p_init: f32,
    /// Probability an attempt teaches the concept.
    pub p_learn: f32,
    /// Probability a known learner answers wrongly.
    pub p_slip: f32,
    /// Probability an unknown learner answers correctly.
    pub p_guess: f32,
}

impl BktParams {
    /// Parameters for a curriculum tier: 0 is the easiest, 9 the hardest.
    ///
    /// Harder tiers start lower, learn more slowly and slip more often.
    pub fn for_tier(tier: u8) -> Self {
        let t = f32::from(tier.min(9));
        Self {
            p_init: 0.35 - 0.02 * t,
            p_learn: 0.25 - 0.015 * t,
            p_slip: 0.06 + 0.012 * t,
            p_guess: 0.20,
        }
    }
}

/// Folds one observation into `p_known` and returns the next estimate.
///
/// A correct answer raises the estimate and also applies the learning
/// transition; a wrong answer only applies the observation and therefore
/// lowers it. The result is always inside `[PROB_MIN, PROB_MAX]`.
pub fn update(p_known: f32, correct: bool, params: &BktParams) -> f32 {
    let prior = probability(p_known);
    let posterior = posterior(prior, correct, params);
    let next = if correct {
        learn(posterior, params)
    } else {
        posterior
    };
    next.clamp(PROB_MIN, PROB_MAX)
}

/// Folds a hinted attempt into `p_known`.
///
/// A hinted success is weaker evidence than an unaided one: the posterior is
/// blended halfway back towards the prior, so the estimate rises less. A
/// hinted failure is treated exactly like a plain failure; a hint does not
/// make a wrong answer right.
pub fn hinted_update(p_known: f32, correct: bool, params: &BktParams) -> f32 {
    let prior = probability(p_known);
    if !correct {
        return update(prior, false, params);
    }
    let posterior = posterior(prior, true, params);
    let blended = 0.5 * posterior + 0.5 * prior;
    learn(blended, params).clamp(PROB_MIN, PROB_MAX)
}

fn probability(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(PROB_MIN, PROB_MAX)
    } else {
        0.5
    }
}

fn fraction(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn posterior(prior: f32, correct: bool, params: &BktParams) -> f32 {
    let slip = fraction(params.p_slip);
    let guess = fraction(params.p_guess);
    let (numerator, denominator) = if correct {
        let hit = prior * (1.0 - slip);
        (hit, hit + (1.0 - prior) * guess)
    } else {
        let miss = prior * slip;
        (miss, miss + (1.0 - prior) * (1.0 - guess))
    };
    if denominator <= f32::EPSILON {
        prior
    } else {
        (numerator / denominator).clamp(PROB_MIN, PROB_MAX)
    }
}

fn learn(posterior: f32, params: &BktParams) -> f32 {
    let p = probability(posterior);
    let p_learn = fraction(params.p_learn);
    (p + (1.0 - p) * p_learn).clamp(PROB_MIN, PROB_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correct_answers_raise_and_wrong_answers_lower() {
        for tier in 0..=9 {
            let params = BktParams::for_tier(tier);
            for step in 1..20 {
                let p = step as f32 / 20.0;
                assert!(
                    update(p, true, &params) > p,
                    "tier {tier}, correct answer lowered p={p}"
                );
                assert!(
                    update(p, false, &params) < p,
                    "tier {tier}, wrong answer raised p={p}"
                );
            }
        }
    }

    #[test]
    fn estimate_stays_inside_bounds() {
        let params = BktParams::for_tier(4);
        for p in [
            -5.0,
            0.0,
            0.001,
            0.5,
            0.999,
            1.0,
            7.0,
            f32::NAN,
            f32::INFINITY,
        ] {
            for correct in [true, false] {
                for hinted in [false, true] {
                    let next = if hinted {
                        hinted_update(p, correct, &params)
                    } else {
                        update(p, correct, &params)
                    };
                    assert!(next.is_finite(), "p={p} produced a non-finite estimate");
                    assert!(
                        (PROB_MIN..=PROB_MAX).contains(&next),
                        "p={p} produced {next} outside the bounds"
                    );
                }
            }
        }
    }

    #[test]
    fn harder_tiers_start_lower_and_learn_more_slowly() {
        let easy = BktParams::for_tier(0);
        let hard = BktParams::for_tier(9);
        assert!(hard.p_init < easy.p_init);
        assert!(hard.p_learn < easy.p_learn);
        assert!(hard.p_slip > easy.p_slip);
        assert_eq!(BktParams::for_tier(200), hard);
    }

    #[test]
    fn a_hint_is_weaker_evidence_than_a_clean_success() {
        let params = BktParams::for_tier(2);
        let p = 0.4;
        let clean = update(p, true, &params);
        let hinted = hinted_update(p, true, &params);
        assert!(hinted > p);
        assert!(hinted < clean);
        assert_eq!(hinted_update(p, false, &params), update(p, false, &params));
    }
}
