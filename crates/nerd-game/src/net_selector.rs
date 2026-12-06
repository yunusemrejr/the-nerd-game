//! The trained curriculum net as an offer policy.
//!
//! [`NetSelector`] implements the director's [`Selector`] with the same
//! candidate rows the rule policy sees. Each [`CandidateFeatures`] row already
//! carries the learner state that the net was trained on, normalised into the
//! same ranges; the few observations that are not in the row (hour, field
//! streak) come from the selector's own offer history. The blob is loaded
//! once when the selector is built; an invalid blob or a failed pick falls
//! back to [`RuleSelector`] so the game never stalls.

use nerd_brain::rng::Rng;
use nerd_tutor::select::{CandidateView, CurriculumNet, FEATURES};

use crate::director::{
    CandidateFeatures, RuleSelector, Selector, SelectorView, DEFAULT_TEMPERATURE,
};

/// The trained policy, with a hand-written policy as its safety net.
pub struct NetSelector {
    net: Option<CurriculumNet>,
    rules: RuleSelector,
    rng: Rng,
    /// In-game hour used for the trained time-of-day observation.
    day: f32,
    /// Last field served, kept for the streak observation.
    last_field: Option<usize>,
    /// Number of consecutive offers in `last_field`.
    field_streak: u32,
    /// Concepts offered in the last turns, for a short recency filter.
    recent: std::collections::VecDeque<usize>,
}

impl NetSelector {
    /// The shipped trained net, with `seed` driving the sampling stream.
    pub fn new(seed: u64) -> Self {
        Self::with_blob(
            seed,
            include_bytes!("../../nerd-tutor/models/curriculum.nnw"),
        )
    }

    /// A selector that loads its policy from `blob`.
    ///
    /// An invalid blob leaves the net absent; offers come from
    /// [`RuleSelector`] until a valid policy is supplied.
    pub fn with_blob(seed: u64, blob: &[u8]) -> Self {
        let net = CurriculumNet::from_blob(blob).ok();
        Self {
            net,
            rules: RuleSelector::new(seed),
            rng: Rng::new(seed ^ 0x35A4_18EB),
            day: 0.0,
            last_field: None,
            field_streak: 0,
            recent: std::collections::VecDeque::with_capacity(24),
        }
    }

    /// True when the trained policy loaded successfully.
    pub fn is_net_loaded(&self) -> bool {
        self.net.is_some()
    }

    /// The 16 trained observations for one director candidate.
    fn view(
        candidate: &CandidateFeatures,
        day: f32,
        last_field: Option<usize>,
        field_streak: u32,
    ) -> CandidateView {
        let tier = (candidate.difficulty * 9.0).round() as u8;
        let ladder_tier = (tier as f32 - candidate.tier_gap * 9.0).round().max(0.0) as u8;
        // The director's `attempts` is normalised to 0..1 over ten attempts.
        // `novelty` is 1 for a concept never offered; use it rather than the
        // normalised attempt count so the net's exploration bonus is exact.
        let attempts = if candidate.novelty >= 1.0 {
            0
        } else {
            (candidate.attempts * 10.0).round() as u32
        };
        let hint_rate = if attempts == 0 {
            0.0
        } else {
            candidate.hint_rate
        };
        // The simulation counts days in ten-turn units; the director's clock
        // already runs in days, so keep the same scale at the net boundary.
        let days_since_seen = if attempts == 0 {
            None
        } else {
            Some((1.0 - candidate.retention).max(0.0) * 14.0 / 10.0)
        };
        let field = candidate.field.index();
        CandidateView {
            mastery: Some(candidate.mastery),
            mean_prerequisite_mastery: candidate.prereq_readiness,
            tier,
            ladder_tier,
            days_since_seen,
            retention: candidate.retention,
            attempts,
            hints: (hint_rate * attempts as f32).round() as u32,
            // The rule selector sees a per-field outcome rate; the net's
            // candidate row carries the latest predicted success for the
            // field's current offers.
            recent_field_success: Some(candidate.predicted_success),
            recent_success: Some(candidate.predicted_success),
            least_recent_field: candidate.field_balance >= 0.99,
            field_share: (1.0 - candidate.field_balance) / 3.0,
            zone_fit: candidate.zone_fit,
            never_offered: attempts == 0,
            // The trained net's time-of-day observation is uniform over
            // turns; the director's clock moves too slowly to distinguish
            // candidates, so spread the pool across the same 24 slots.
            hour: ((day * 24.0) + (candidate.concept % 24) as f32) % 24.0,
            same_field_streak: if last_field == Some(field) {
                field_streak
            } else {
                0
            },
        }
    }

    /// Excludes concepts offered in the last turns, as the training
    /// simulation's boredom rule does. Returns all candidates when that would
    /// empty the pool.
    fn fresh_pool_static(
        view: &SelectorView<'_>,
        recent: &std::collections::VecDeque<usize>,
    ) -> Vec<usize> {
        let mut pool: Vec<usize> = (0..view.candidates.len())
            .filter(|&index| {
                view.candidates[index].concept != view.last_concept.unwrap_or(usize::MAX)
                    && !recent.contains(&view.candidates[index].concept)
            })
            .collect();
        if pool.is_empty() {
            pool = (0..view.candidates.len())
                .filter(|&index| Some(view.candidates[index].concept) != view.last_concept)
                .collect();
        }
        if pool.is_empty() {
            pool.push(0);
        }
        pool
    }
}

impl Selector for NetSelector {
    fn set_day(&mut self, day: f32) {
        self.day = day;
    }

    fn note_field(&mut self, field: usize) {
        if self.last_field == Some(field) {
            self.field_streak = self.field_streak.saturating_add(1);
        } else {
            self.last_field = Some(field);
            self.field_streak = 1;
        }
    }

    fn choose(&mut self, view: &SelectorView<'_>) -> Option<usize> {
        if self.net.is_none() || view.candidates.is_empty() {
            return self.rules.choose(view);
        }
        let day = self.day;
        let last_field = self.last_field;
        let field_streak = self.field_streak;
        let net = self.net.as_mut().expect("net is present");

        let temperature = if view.temperature.is_finite() && view.temperature > 0.0 {
            view.temperature
        } else {
            DEFAULT_TEMPERATURE
        };
        // Skip the last concept exactly as RuleSelector does, but keep the
        // row indices so fallback still has the original candidate set.
        let eligible = Self::fresh_pool_static(view, &self.recent);
        let mut rows: Vec<[f32; FEATURES]> = Vec::with_capacity(eligible.len());
        for &index in &eligible {
            rows.push(
                Self::view(&view.candidates[index], day, last_field, field_streak).features(),
            );
        }
        let picked = match net.pick(&rows, temperature, &mut self.rng) {
            Some(picked) => picked,
            None => return self.rules.choose(view),
        };
        match eligible.get(picked) {
            Some(&index) => {
                let concept = view.candidates[index].concept;
                if self.recent.len() == 24 {
                    self.recent.pop_front();
                }
                self.recent.push_back(concept);
                Some(index)
            }
            None => self.rules.choose(view),
        }
    }
}
