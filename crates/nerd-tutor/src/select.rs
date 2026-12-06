//! Per-candidate curriculum features and neural policy.
use nerd_brain::blob::BlobError;
use nerd_brain::nn::{Activation, Mlp};
use nerd_brain::rng::Rng;

pub const FEATURES: usize = 16;

/// Raw candidate and recent-player state. Missing observations use `None`.
#[derive(Clone, Copy, Debug, Default)]
pub struct CandidateView {
    pub mastery: Option<f32>,
    pub mean_prerequisite_mastery: f32,
    pub tier: u8,
    pub ladder_tier: u8,
    pub days_since_seen: Option<f32>,
    pub retention: f32,
    pub attempts: u32,
    pub hints: u32,
    pub recent_field_success: Option<f32>,
    pub recent_success: Option<f32>,
    pub least_recent_field: bool,
    pub field_share: f32,
    /// 1 for current zone, 0.5 for a neighbour, 0 otherwise.
    pub zone_fit: f32,
    pub never_offered: bool,
    pub hour: f32,
    pub same_field_streak: u32,
}

fn unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl CandidateView {
    /// Normalised features, in the order documented by the curriculum policy.
    pub fn features(&self) -> [f32; FEATURES] {
        [
            unit(self.mastery.unwrap_or(0.0)),
            unit(self.mean_prerequisite_mastery),
            unit(self.tier as f32 / 9.0),
            unit((self.tier as f32 - self.ladder_tier as f32 + 3.0) / 6.0),
            unit(self.days_since_seen.unwrap_or(0.0) / 14.0),
            if self.days_since_seen.is_some() {
                1.0 - unit(self.retention)
            } else {
                0.0
            },
            unit(self.attempts as f32 / 5.0),
            if self.attempts == 0 {
                0.0
            } else {
                unit(self.hints as f32 / self.attempts as f32)
            },
            unit(self.recent_field_success.unwrap_or(0.5)),
            unit(self.recent_success.unwrap_or(0.5)),
            u8::from(self.least_recent_field) as f32,
            unit(1.0 - 3.0 * self.field_share),
            unit(self.zone_fit),
            u8::from(self.never_offered) as f32,
            unit(self.hour / 24.0),
            unit(self.same_field_streak as f32 / 4.0),
        ]
    }
}

/// Baseline used for evaluation, not for selecting live encounters.
pub fn rule_score(f: &[f32; FEATURES]) -> f32 {
    let success = (f[8] + f[9]) * 0.5;
    1.2 * (1.0 - (success - 0.7).abs())
        + if f[0] > 0.0 { 0.8 * f[5] } else { 0.0 }
        + 0.6 * f[13]
        + 0.6 * f[11]
        + 0.4 * f[12]
        - 0.8 * f[15]
        - 0.5 * (f[3] - 0.5).abs()
}

/// A 16 → 16 → 1 network. Inference and selection allocate no memory.
#[derive(Clone, Debug)]
pub struct CurriculumNet {
    pub mlp: Mlp,
}

impl CurriculumNet {
    pub fn new(seed: u64) -> Self {
        Self {
            mlp: Mlp::new(
                &[FEATURES, 16, 1],
                &[Activation::Tanh, Activation::Linear],
                &mut Rng::new(seed),
            ),
        }
    }

    pub fn from_blob(bytes: &[u8]) -> Result<Self, BlobError> {
        // Validate the exact layer metadata before loading an arbitrary network.
        const META: [u8; 18] = [16, 0, 0, 0, 16, 0, 0, 0, 1, 16, 0, 0, 0, 1, 0, 0, 0, 0];
        if bytes.len() < 30 {
            return Err(BlobError::Truncated);
        }
        if bytes.get(8..12) != Some(&2u32.to_le_bytes()) || bytes.get(12..30) != Some(&META) {
            return Err(BlobError::Shape);
        }
        Ok(Self {
            mlp: Mlp::from_blob(bytes)?,
        })
    }

    pub fn to_blob(&self) -> Vec<u8> {
        self.mlp.to_blob()
    }

    pub fn score(&mut self, features: &[f32; FEATURES]) -> f32 {
        let mut output = [0.0];
        self.mlp.forward(features, &mut output);
        output[0]
    }

    pub fn pick(
        &mut self,
        candidates: &[[f32; FEATURES]],
        temperature: f32,
        rng: &mut Rng,
    ) -> Option<usize> {
        if candidates.is_empty() {
            return None;
        }
        let mut best = 0;
        let mut max = f32::NEG_INFINITY;
        for (i, candidate) in candidates.iter().enumerate() {
            let score = self.score(candidate);
            if score > max {
                best = i;
                max = score;
            }
        }
        if temperature <= 0.05 {
            return Some(best);
        }
        let temp = if temperature.is_finite() {
            temperature
        } else {
            1.0
        };
        let sum: f32 = candidates
            .iter()
            .map(|c| ((self.score(c) - max) / temp).clamp(-80.0, 0.0).exp())
            .sum();
        let target = rng.next_f32() * sum;
        let mut cumulative = 0.0;
        for (i, candidate) in candidates.iter().enumerate() {
            cumulative += ((self.score(candidate) - max) / temp)
                .clamp(-80.0, 0.0)
                .exp();
            if target < cumulative {
                return Some(i);
            }
        }
        Some(best)
    }
}
