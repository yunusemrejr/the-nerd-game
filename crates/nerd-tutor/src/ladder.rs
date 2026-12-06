//! The Genius Ladder: progress per curriculum tier.
//!
//! A tier's score is the fraction of its concepts whose effective mastery has
//! reached 0.8. A tier unlocks once every lower tier has reached 0.6. The
//! ladder is feedback only; it never blocks play.

/// Effective mastery at or above this counts a concept as mastered.
pub const MASTERY_THRESHOLD: f32 = 0.8;
/// A tier must reach this fraction before the next tier unlocks.
pub const TIER_UNLOCK_THRESHOLD: f32 = 0.6;

/// Fraction of mastered concepts for each of the ten curriculum tiers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LadderProgress {
    pub per_tier: [f32; 10],
}

/// Computes the mastered fraction of each tier from per-concept mastery.
///
/// `mastery_by_tier[tier][concept]` holds effective mastery in `0..=1`.
/// Tiers beyond 9 and missing tiers score zero; an empty tier scores zero.
pub fn genius_ladder(mastery_by_tier: &[Vec<f32>]) -> LadderProgress {
    let mut per_tier = [0.0f32; 10];
    for (tier, scores) in mastery_by_tier.iter().take(10).enumerate() {
        if scores.is_empty() {
            continue;
        }
        let mastered = scores
            .iter()
            .filter(|score| score.is_finite() && **score >= MASTERY_THRESHOLD)
            .count();
        per_tier[tier] = mastered as f32 / scores.len() as f32;
    }
    LadderProgress { per_tier }
}

/// Highest tier whose every lower tier has reached the unlock threshold.
///
/// Tier 0 is always available. Tier `t` is available only when tiers
/// `0..t` all score at least 0.6, so progress past a gap in the ladder does
/// not count.
pub fn current_tier(progress: &LadderProgress) -> u8 {
    let mut current = 0u8;
    for next in 1..10u8 {
        if progress.per_tier[usize::from(next - 1)] >= TIER_UNLOCK_THRESHOLD {
            current = next;
        } else {
            break;
        }
    }
    current
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(scores: [f32; 10]) -> LadderProgress {
        LadderProgress { per_tier: scores }
    }

    #[test]
    fn ladder_counts_only_mastered_concepts() {
        let by_tier = vec![
            vec![0.9, 0.85, 0.5, 0.79],
            vec![0.8, 0.8, 0.8, 0.8, 0.8],
            vec![0.6, 0.9, 0.9, 0.9, 0.9],
            vec![],
        ];
        let ladder = genius_ladder(&by_tier);
        assert!((ladder.per_tier[0] - 0.5).abs() < 1e-6);
        assert!((ladder.per_tier[1] - 1.0).abs() < 1e-6);
        assert!((ladder.per_tier[2] - 0.8).abs() < 1e-6);
        assert_eq!(ladder.per_tier[3], 0.0);
    }

    #[test]
    fn ladder_ignores_tiers_past_nine() {
        let mut by_tier = vec![vec![0.9]; 11];
        by_tier[9] = vec![0.9, 0.9];
        by_tier[10] = vec![0.0];
        let ladder = genius_ladder(&by_tier);
        assert!((ladder.per_tier[9] - 1.0).abs() < 1e-6);
        assert_eq!(ladder.per_tier.len(), 10);
    }

    #[test]
    fn current_tier_stops_at_the_first_gap() {
        assert_eq!(current_tier(&progress([0.0; 10])), 0);
        assert_eq!(current_tier(&progress([0.59; 10])), 0);
        assert_eq!(current_tier(&progress([0.6; 10])), 9);
        let scores = [0.9, 0.9, 0.2, 0.9, 0.9, 0.9, 0.9, 0.9, 0.9, 0.9];
        assert_eq!(current_tier(&progress(scores)), 2);
    }

    #[test]
    fn nan_scores_do_not_master_a_concept() {
        let ladder = genius_ladder(&[vec![f32::NAN, 0.95]]);
        assert!((ladder.per_tier[0] - 0.5).abs() < 1e-6);
    }
}
