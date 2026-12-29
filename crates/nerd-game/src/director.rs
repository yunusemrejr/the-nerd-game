//! The director: which idea the island offers next.
//!
//! It owns the concept graph, the player model, the forgetting-aware Genius
//! Ladder, the recent field history and the RNG. An offer policy implements
//! [`Selector`]; [`RuleSelector`] is the hand-written policy used now and a
//! trained net can replace it behind the same trait. Content supplies the
//! encounters keyed by concept; a concept without one gets a generated
//! `discovery` fallback so the game never stalls.
//!
//! The offer policy sees only plain floats: each candidate becomes one
//! [`CandidateFeatures`] row whose [`CandidateFeatures::features`] returns the
//! 16 floats documented there. A net selector scores every row and returns the
//! index it picks.

use nerd_json::{JsonWriter, Value};
use nerd_math::Pcg32;
use nerd_tutor::bkt::{update, BktParams};
use nerd_tutor::forgetting::retention;
use nerd_tutor::graph::{ConceptGraph, Field};
use nerd_tutor::ladder::{current_tier, genius_ladder, LadderProgress};
use nerd_tutor::player::PlayerModel;

use crate::content::Content;
use crate::net_selector::NetSelector;

/// Landing Cove's zone id, where onboarding happens (see `crate::world::ZONES`).
pub const ONBOARDING_ZONE: u8 = 0;

/// Number of floats in one candidate feature row.
pub const FEATURE_COUNT: usize = 16;

/// Default softmax temperature for [`RuleSelector`], in score units.
pub const DEFAULT_TEMPERATURE: f32 = 0.7;

/// A prerequisite counts as met above this effective mastery.
pub const UNLOCK_MASTERY: f32 = 0.6;

/// Retention below this makes a practised concept a due review.
pub const REVIEW_RETENTION: f32 = 0.7;

/// Offers served in one zone before the island may send the player elsewhere.
pub const ZONE_STAY: u32 = 4;

/// New things between two reviews, when there are both.
pub const REVIEW_SPACING: u32 = 2;

/// A field with a balance bonus above this, a fifth of the recent offers or less, goes next.
const FIELD_STARVED: f32 = 0.4;

/// How many tiers above the player's ladder a new concept may lie.
pub const TIER_REACH: u8 = 3;

/// Offers kept for the field-balance window.
const FIELD_WINDOW: usize = 20;

/// Outcomes used for the recent success and difficulty estimate.
const RECENT_SAMPLE: usize = 8;

/// Quest lines spoken by the first three offers, in order.
pub const ONBOARDING_ACTIONS: [&str; 3] = [
    "Walk to the pier",
    "Sketch a straight line",
    "Sketch an arc",
];

/// The concept each onboarding step teaches and the encounter kind its quest
/// line promises: a walk, a sketch that accepts a straight line, a sketch that
/// accepts an arc. A catalog that lacks one of them (a test fixture, a graph
/// without these ids) falls back to the tier scan in `onboarding_offer`.
pub const ONBOARDING_SCRIPT: [(&str, EncounterKind); 3] = [
    ("math.arith.counting", EncounterKind::Explore),
    ("math.arith.number_line", EncounterKind::Margin),
    ("phys.kin.projectile", EncounterKind::Margin),
];

/// The six encounter surfaces from docs/CONTENT.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncounterKind {
    Margin,
    Npc,
    Device,
    Creature,
    Discovery,
    Explore,
}

impl EncounterKind {
    /// Name used by content and the bridge.
    pub fn as_str(self) -> &'static str {
        match self {
            EncounterKind::Margin => "margin",
            EncounterKind::Npc => "npc",
            EncounterKind::Device => "device",
            EncounterKind::Creature => "creature",
            EncounterKind::Discovery => "discovery",
            EncounterKind::Explore => "explore",
        }
    }

    /// Parses a content kind name, `None` for an unknown one.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "margin" => Some(EncounterKind::Margin),
            "npc" => Some(EncounterKind::Npc),
            "device" => Some(EncounterKind::Device),
            "creature" => Some(EncounterKind::Creature),
            "discovery" => Some(EncounterKind::Discovery),
            "explore" => Some(EncounterKind::Explore),
            _ => None,
        }
    }
}

/// One authored encounter, copied out of the content store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncounterRef {
    pub id: String,
    pub kind: EncounterKind,
}

/// What content knows about a concept. The content lane implements this.
pub trait EncounterCatalog {
    /// The encounter that teaches `concept`, `None` when content has none yet.
    fn encounter(&self, concept: usize) -> Option<EncounterRef>;

    /// The encounter for the `visit`-th time (from 0) the concept comes up. A
    /// concept with several encounters takes turns, so a review is not a rerun.
    fn encounter_on_visit(&self, concept: usize, _visit: u32) -> Option<EncounterRef> {
        self.encounter(concept)
    }

    /// Zone id the concept belongs to, `None` when content does not say.
    fn zone(&self, _concept: usize) -> Option<u8> {
        None
    }
}

/// Why an offer was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferReason {
    Onboarding,
    NewConcept,
    Review,
}

/// One thing the island asks the player to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// Index into the concept graph.
    pub concept: usize,
    pub encounter: EncounterRef,
    pub reason: OfferReason,
    /// Quest-card line: the scripted onboarding action, else the concept title.
    pub title: String,
    /// Seed for the encounter's generated numbers.
    pub seed: u64,
}

/// One candidate as plain numbers; a net selector scores these rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CandidateFeatures {
    /// Index into the concept graph.
    pub concept: usize,
    /// Effective mastery, 0..=1.
    pub mastery: f32,
    /// Fraction of the concept still retained, 0..=1.
    pub retention: f32,
    /// Expected mastery change from one more attempt, 0..=1.
    pub expected_gain: f32,
    /// Tier divided by 9, 0..=1.
    pub difficulty: f32,
    /// Attempts on the concept, from 0 to 1 (10 attempts and more is 1).
    pub attempts: f32,
    /// Fraction of attempts that used a hint, 0..=1.
    pub hint_rate: f32,
    /// True when retention fell under the review threshold.
    pub due_review: bool,
    /// Mean effective mastery of the prerequisites, 1 when there are none.
    pub prereq_readiness: f32,
    /// Bonus for a field that has been served least recently, 0..=1.
    pub field_balance: f32,
    pub field: Field,
    /// Fit between the player's zone and the concept's, 0..=1.
    pub zone_fit: f32,
    /// 1 for a never-practised concept, lower after attempts.
    pub novelty: f32,
    /// Predicted chance of success on this concept, 0..=1.
    pub predicted_success: f32,
    /// Candidate tier minus the unlocked ladder tier, divided by 9, -1..=1.
    pub tier_gap: f32,
}

impl CandidateFeatures {
    /// The 16 floats a net selector consumes, in this order:
    ///
    /// 0 mastery, 1 retention, 2 expected gain, 3 difficulty, 4 attempts,
    /// 5 hint rate, 6 due review, 7 prerequisite readiness, 8 field balance,
    /// 9 field is math, 10 field is physics, 11 field is cs, 12 zone fit,
    /// 13 novelty, 14 predicted success, 15 tier gap.
    ///
    /// Every value is finite and inside the range documented per field.
    pub fn features(&self) -> [f32; FEATURE_COUNT] {
        let (math, physics, cs) = match self.field {
            Field::Math => (1.0, 0.0, 0.0),
            Field::Physics => (0.0, 1.0, 0.0),
            Field::Cs => (0.0, 0.0, 1.0),
        };
        [
            self.mastery,
            self.retention,
            self.expected_gain,
            self.difficulty,
            self.attempts,
            self.hint_rate,
            if self.due_review { 1.0 } else { 0.0 },
            self.prereq_readiness,
            self.field_balance,
            math,
            physics,
            cs,
            self.zone_fit,
            self.novelty,
            self.predicted_success,
            self.tier_gap,
        ]
    }
}

/// The candidates for one decision.
pub struct SelectorView<'a> {
    pub candidates: &'a [CandidateFeatures],
    /// The concept offered last; a selector should not pick it again.
    pub last_concept: Option<usize>,
    /// Softmax temperature in score units.
    pub temperature: f32,
}

impl SelectorView<'_> {
    /// The 16-float row for `index`, `None` when out of range.
    pub fn candidate_features(&self, index: usize) -> Option<[f32; FEATURE_COUNT]> {
        self.candidates.get(index).map(CandidateFeatures::features)
    }
}

/// Picks a candidate index, or `None` when there is nothing to offer.
pub trait Selector {
    fn choose(&mut self, view: &SelectorView<'_>) -> Option<usize>;

    /// Told when the world clock moves, for policies that use time of day.
    fn set_day(&mut self, _day: f32) {}

    /// Told which field was just offered, for policies that track a streak.
    fn note_field(&mut self, _field: usize) {}
}

/// The hand-written policy: the five-term score from docs/GAMEPLAY.md,
/// sampled with a temperature.
pub struct RuleSelector {
    rng: Pcg32,
}

impl RuleSelector {
    /// A selector whose sampling sequence starts at `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Pcg32::new(seed, 0x5E1E_2701),
        }
    }

    /// Score of one candidate: expected gain + half the field balance +
    /// difficulty fit + zone fit + novelty.
    pub fn score(candidate: &CandidateFeatures) -> f32 {
        let difficulty_fit = (1.0 - (candidate.predicted_success - 0.7).abs()).clamp(0.0, 1.0);
        candidate.expected_gain
            + 0.5 * candidate.field_balance
            + difficulty_fit
            + candidate.zone_fit
            + candidate.novelty
    }
}

impl Selector for RuleSelector {
    fn choose(&mut self, view: &SelectorView<'_>) -> Option<usize> {
        if view.candidates.is_empty() {
            return None;
        }
        let forbidden = view.last_concept;
        let eligible: Vec<usize> = if view.candidates.len() > 1 {
            (0..view.candidates.len())
                .filter(|&index| Some(view.candidates[index].concept) != forbidden)
                .collect()
        } else {
            vec![0]
        };
        let pool: Vec<usize> = if eligible.is_empty() {
            (0..view.candidates.len()).collect()
        } else {
            eligible
        };

        let temperature = if view.temperature.is_finite() && view.temperature > 0.0 {
            view.temperature
        } else {
            DEFAULT_TEMPERATURE
        };
        // Equal prior mass per field: a field with fewer unlocked candidates
        // must not lose offers merely because it has fewer rows in the pool.
        let mut per_field = [0usize; 3];
        for candidate in view.candidates {
            per_field[candidate.field.index()] += 1;
        }
        let total = view.candidates.len() as f32;
        let mut total_weight = 0.0f32;
        let mut weights = Vec::with_capacity(pool.len());
        for &index in &pool {
            let field = view.candidates[index].field.index();
            let share = total / (3.0 * per_field[field] as f32);
            let weight = (Self::score(&view.candidates[index]) / temperature).exp() * share;
            let weight = if weight.is_finite() { weight } else { 0.0 };
            total_weight += weight;
            weights.push(weight);
        }
        if !(total_weight.is_finite() && total_weight > 0.0) {
            return Some(pool[self.rng.below(pool.len() as u32) as usize]);
        }

        let mut point = self.rng.next_f32() * total_weight;
        for (position, &index) in pool.iter().enumerate() {
            point -= weights[position];
            if point <= 0.0 {
                return Some(index);
            }
        }
        Some(*pool.last().expect("pool is not empty"))
    }
}

/// Fixed facts for one candidate sweep.
struct OfferContext<'a> {
    unlocked_tier: u8,
    recent_success: f32,
    recent_difficulty: f32,
    catalog: &'a dyn EncounterCatalog,
}

/// Owns the learner state and answers what to offer next.
pub struct Director {
    graph: ConceptGraph,
    model: PlayerModel,
    selector: Box<dyn Selector>,
    rng: Pcg32,
    day: f32,
    player_zone: u8,
    onboarding: u8,
    onboarding_taken: [Option<usize>; 3],
    last_concept: Option<usize>,
    recent_fields: [u8; FIELD_WINDOW],
    recent_fields_len: usize,
    recent_fields_next: usize,
    offers: u64,
    /// Zone of the last offers and how many of them it has had in a row.
    zone_run: (u8, u32),
    /// Offers since the last review.
    since_review: u32,
}

impl Director {
    /// A director for `model` over `graph`; `seed` fixes the offer sequence.
    ///
    /// The trained curriculum net picks concepts by default; the rule policy
    /// remains available through [`Director::with_rule_selector`].
    pub fn new(graph: ConceptGraph, model: PlayerModel, seed: u64) -> Self {
        let selector = Box::new(NetSelector::new(seed ^ 0x9E37_79B9_7F4A_7C15));
        Self::with_selector(graph, model, seed, selector)
    }

    /// A director driven by the hand-written rule policy, as before the net.
    pub fn with_rule_selector(graph: ConceptGraph, model: PlayerModel, seed: u64) -> Self {
        let selector = Box::new(RuleSelector::new(seed ^ 0x9E37_79B9_7F4A_7C15));
        Self::with_selector(graph, model, seed, selector)
    }

    /// A director over the concepts `content` carries, with a fresh learner.
    ///
    /// Pass the same content to [`Director::next_offer`]: it is the
    /// [`EncounterCatalog`] that answers with encounters and zones.
    pub fn from_content(content: &Content, seed: u64) -> Self {
        Self::new(
            content.graph.clone(),
            PlayerModel::new(&content.graph),
            seed,
        )
    }

    /// A director driven by another [`Selector`], such as a trained net.
    pub fn with_selector(
        graph: ConceptGraph,
        model: PlayerModel,
        seed: u64,
        selector: Box<dyn Selector>,
    ) -> Self {
        Self {
            graph,
            model,
            selector,
            rng: Pcg32::new(seed, 0xD1EC_7A11),
            day: 0.0,
            player_zone: ONBOARDING_ZONE,
            onboarding: 0,
            onboarding_taken: [None; 3],
            last_concept: None,
            recent_fields: [0; FIELD_WINDOW],
            recent_fields_len: 0,
            recent_fields_next: 0,
            offers: 0,
            zone_run: (ONBOARDING_ZONE, 0),
            since_review: 0,
        }
    }

    /// Everything about the offer sequence that a save must keep, by concept id.
    pub fn write_save(&self, writer: &mut JsonWriter) {
        let id = |concept: usize| self.graph.concept(concept).map(|item| item.id.as_str());
        writer.begin_object().key("day").f32(self.day);
        writer.key("offers").u64(self.offers);
        writer.key("onboarding").u64(u64::from(self.onboarding));
        writer.key("onboarding_taken").begin_array();
        for taken in self.onboarding_taken.iter().flatten().copied() {
            if let Some(id) = id(taken) {
                writer.str(id);
            }
        }
        writer.end_array();
        if let Some(last) = self.last_concept.and_then(id) {
            writer.key("last").str(last);
        }
        writer.key("recent_fields").begin_array();
        let start = if self.recent_fields_len < FIELD_WINDOW {
            0
        } else {
            self.recent_fields_next
        };
        for offset in 0..self.recent_fields_len {
            let field = self.recent_fields[(start + offset) % FIELD_WINDOW];
            writer.u64(u64::from(field));
        }
        writer.end_array().end_object();
    }

    /// A director resumed from [`Director::write_save`] and a restored learner.
    ///
    /// The generators are re-seeded from the world seed and the number of
    /// offers already made, so a loaded game goes on instead of replaying its
    /// first draws. `None` when the document has the wrong shape.
    pub fn from_save(
        content: &Content,
        seed: u64,
        model: PlayerModel,
        saved: &Value,
    ) -> Option<Self> {
        let count = |key: &str| {
            saved
                .get(key)
                .and_then(Value::as_f64)
                .filter(|n| (0.0..9.0e15).contains(n))
        };
        let offers = count("offers")? as u64;
        let mixed = seed ^ offers.wrapping_mul(0xA24B_AED4_963E_E407);
        let mut director = Self::new(content.graph.clone(), model, mixed);
        director.offers = offers;
        director.onboarding = count("onboarding")?.min(ONBOARDING_ACTIONS.len() as f64) as u8;
        let taken = saved.get("onboarding_taken")?.as_array()?;
        for (slot, id) in director.onboarding_taken.iter_mut().zip(taken) {
            *slot = director.graph.index_of(id.as_str()?);
        }
        for field in saved.get("recent_fields")?.as_array()? {
            let field = field.as_f64().filter(|n| (0.0..3.0).contains(n))? as u8;
            director.push_recent_field(field);
        }
        director.last_concept = saved
            .get("last")
            .and_then(Value::as_str)
            .and_then(|id| director.graph.index_of(id));
        director.set_day(count("day")? as f32);
        Some(director)
    }

    /// The concept graph every offer refers to.
    pub fn graph(&self) -> &ConceptGraph {
        &self.graph
    }

    /// The learner state; save code serialises this.
    pub fn model(&self) -> &PlayerModel {
        &self.model
    }

    /// Mutable learner state for load and for systems that record outside `record`.
    pub fn model_mut(&mut self) -> &mut PlayerModel {
        &mut self.model
    }

    /// In-game day used for forgetting; finite and non-negative.
    pub fn day(&self) -> f32 {
        self.day
    }

    /// Moves the clock; negative or non-finite values are ignored.
    pub fn set_day(&mut self, day: f32) {
        if day.is_finite() && day >= 0.0 {
            self.day = day;
            self.selector.set_day(day);
        }
    }

    /// Zone the player stands in, used for zone fit.
    pub fn player_zone(&self) -> u8 {
        self.player_zone
    }

    /// Updates the player's zone for the next offer.
    pub fn set_player_zone(&mut self, zone: u8) {
        self.player_zone = zone;
    }

    /// Offers made so far, onboarding included.
    pub fn offers_made(&self) -> u64 {
        self.offers
    }

    /// The concept offered last, if any.
    pub fn last_concept(&self) -> Option<usize> {
        self.last_concept
    }

    /// Records one attempt at `day`, updating mastery, forgetting and mood.
    pub fn record(&mut self, concept: usize, correct: bool, hinted: bool, response_secs: f32) {
        self.model
            .record(concept, correct, hinted, response_secs, self.day);
    }

    /// Fraction of each curriculum tier whose concepts are mastered.
    pub fn ladder(&self) -> LadderProgress {
        let mut by_tier: Vec<Vec<f32>> = vec![Vec::new(); 10];
        for (index, concept) in self.graph.concepts().iter().enumerate() {
            by_tier[usize::from(concept.tier)].push(self.model.p_known(index));
        }
        genius_ladder(&by_tier)
    }

    /// Highest tier opened by the ladder rules.
    pub fn unlocked_tier(&self) -> u8 {
        current_tier(&self.ladder())
    }

    /// The next offer: the three scripted onboarding steps, then the policy.
    pub fn next_offer(&mut self, catalog: &dyn EncounterCatalog) -> Option<Offer> {
        if self.graph.is_empty() {
            return None;
        }
        let offer = if (self.onboarding as usize) < ONBOARDING_ACTIONS.len() {
            self.onboarding_offer(catalog)
        } else {
            self.policy_offer(catalog)
        }?;
        self.note_offer(offer.concept);
        self.note_pace(&offer, catalog);
        self.offers += 1;
        Some(offer)
    }

    fn onboarding_offer(&mut self, catalog: &dyn EncounterCatalog) -> Option<Offer> {
        let step = usize::from(self.onboarding);
        let preferences: &[EncounterKind] = if step == 0 {
            &[EncounterKind::Explore, EncounterKind::Margin]
        } else {
            &[EncounterKind::Margin, EncounterKind::Explore]
        };
        let order = self.onboarding_order();
        let taken = self.onboarding_taken;

        let scripted = self.scripted_concept(step, catalog);
        let mut chosen = scripted;
        let mut chosen_kind = scripted.map(|_| ONBOARDING_SCRIPT[step].1);
        if scripted.is_none() {
            'preference: for &kind in preferences {
                for &concept in &order {
                    if taken.contains(&Some(concept)) || !self.in_landing_cove(catalog, concept) {
                        continue;
                    }
                    if catalog.encounter(concept).map(|e| e.kind) == Some(kind) {
                        chosen = Some(concept);
                        chosen_kind = Some(kind);
                        break 'preference;
                    }
                }
            }
        }
        let concept = chosen
            .or_else(|| {
                order.iter().copied().find(|&concept| {
                    !taken.contains(&Some(concept)) && self.in_landing_cove(catalog, concept)
                })
            })
            .or_else(|| {
                order
                    .iter()
                    .copied()
                    .find(|&concept| !taken.contains(&Some(concept)))
            })
            .or_else(|| order.first().copied())
            .or(Some(0))?;

        self.onboarding_taken[step] = Some(concept);
        self.onboarding += 1;
        // A preferred margin or explore encounter is authored content; any
        // other fallback is the generated discovery find.
        let encounter = if chosen_kind.is_some() {
            self.encounter_for(concept, catalog)
        } else {
            self.fallback_encounter(concept)
        };
        Some(Offer {
            concept,
            encounter,
            reason: OfferReason::Onboarding,
            title: ONBOARDING_ACTIONS[step].to_string(),
            seed: self.next_seed(),
        })
    }

    fn policy_offer(&mut self, catalog: &dyn EncounterCatalog) -> Option<Offer> {
        let unlocked = {
            // What was learned once keeps its doors open: forgetting asks for
            // a review, it never takes a place away again.
            let model = &self.model;
            let mut flags = vec![false; self.graph.len()];
            for index in self
                .graph
                .unlocked(&|prereq| model.p_known(prereq) > UNLOCK_MASTERY)
            {
                flags[index] = true;
            }
            flags
        };
        let (recent_success, recent_difficulty) = self.recent_stats();
        let context = OfferContext {
            unlocked_tier: self.unlocked_tier(),
            recent_success,
            recent_difficulty,
            catalog,
        };
        let mut candidates = Vec::new();
        for (concept, detail) in self.graph.concepts().iter().enumerate() {
            let attempts = self.model.attempts(concept);
            let elapsed = match self.model.last_seen_day(concept) {
                Some(seen) => (self.day - seen).max(0.0),
                None => 0.0,
            };
            let freshness = retention(self.model.stability(concept), elapsed);
            let due = attempts > 0 && freshness < REVIEW_RETENTION;
            if !unlocked[concept] && !due {
                continue;
            }
            candidates.push(self.candidate_features(concept, detail, freshness, due, &context));
        }
        if candidates.is_empty() {
            return None;
        }
        self.pace(&mut candidates, context.unlocked_tier, catalog);

        let view = SelectorView {
            candidates: &candidates,
            last_concept: self.last_concept,
            temperature: DEFAULT_TEMPERATURE,
        };
        let choice = self.selector.choose(&view)?;
        let candidate = candidates.get(choice)?;
        let due = self.is_review(candidate);
        let concept = candidate.concept;
        let title = self
            .graph
            .concept(concept)
            .map(|item| item.title.clone())
            .unwrap_or_default();
        Some(Offer {
            concept,
            encounter: self.encounter_for(concept, catalog),
            reason: if due {
                OfferReason::Review
            } else {
                OfferReason::NewConcept
            },
            title,
            seed: self.next_seed(),
        })
    }

    fn candidate_features(
        &self,
        concept: usize,
        detail: &nerd_tutor::graph::Concept,
        freshness: f32,
        due: bool,
        context: &OfferContext<'_>,
    ) -> CandidateFeatures {
        let unlocked_tier = context.unlocked_tier;
        let recent_success = context.recent_success;
        let recent_difficulty = context.recent_difficulty;
        let catalog = context.catalog;
        let mastery = self.model.mastery(concept, self.day);
        let attempts = self.model.attempts(concept);
        let hint_rate = if attempts == 0 {
            0.0
        } else {
            self.model.hints_used(concept) as f32 / attempts as f32
        };
        let prereq_readiness = if detail.prereq.is_empty() {
            1.0
        } else {
            let sum: f32 = detail
                .prereq
                .iter()
                .map(|&prereq| self.model.mastery(prereq, self.day))
                .sum();
            sum / detail.prereq.len() as f32
        };

        let difficulty = f32::from(detail.tier) / 9.0;
        let predicted_success = (0.7 + 0.5 * (recent_success - 0.7)
            - 0.6 * (difficulty - recent_difficulty))
            .clamp(0.05, 0.99);

        let (p_known, tier) = (self.model.p_known(concept), detail.tier);
        let params = BktParams::for_tier(tier);
        let gain_ok = (update(p_known, true, &params) - p_known).max(0.0);
        let gain_miss = (update(p_known, false, &params) - p_known).min(0.0);
        let expected_gain =
            (predicted_success * gain_ok + (1.0 - predicted_success) * gain_miss).clamp(0.0, 1.0);

        let novelty = if attempts == 0 {
            1.0
        } else if due {
            0.6
        } else {
            1.0 / (1.0 + attempts as f32)
        };
        let tier_gap = ((f32::from(detail.tier) - f32::from(unlocked_tier)) / 9.0).clamp(-1.0, 1.0);
        let zone_fit = match catalog.zone(concept) {
            Some(zone) if zone == self.player_zone => 1.0,
            Some(_) => 0.25,
            None => 0.5,
        };

        CandidateFeatures {
            concept,
            mastery,
            retention: freshness,
            expected_gain,
            difficulty,
            attempts: (attempts as f32 / 10.0).min(1.0),
            hint_rate: hint_rate.clamp(0.0, 1.0),
            due_review: due,
            prereq_readiness: prereq_readiness.clamp(0.0, 1.0),
            field_balance: self.field_balance(detail.field),
            field: detail.field,
            zone_fit,
            novelty,
            predicted_success,
            tier_gap,
        }
    }

    /// The scripted concept for onboarding `step`, when the graph has it and
    /// the catalog serves the encounter kind the step's title promises.
    fn scripted_concept(&self, step: usize, catalog: &dyn EncounterCatalog) -> Option<usize> {
        let (id, kind) = ONBOARDING_SCRIPT[step];
        let concept = self.graph.index_of(id)?;
        let served = catalog.encounter(concept).map(|encounter| encounter.kind);
        (served == Some(kind) && !self.onboarding_taken.contains(&Some(concept))).then_some(concept)
    }

    fn onboarding_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.graph.len())
            .filter(|&index| self.graph.concepts()[index].tier <= 1)
            .collect();
        order.sort_by_key(|&index| (self.graph.concepts()[index].tier, index));
        order
    }

    fn in_landing_cove(&self, catalog: &dyn EncounterCatalog, concept: usize) -> bool {
        match catalog.zone(concept) {
            Some(zone) => zone == ONBOARDING_ZONE,
            None => true,
        }
    }

    fn encounter_for(&self, concept: usize, catalog: &dyn EncounterCatalog) -> EncounterRef {
        let visit = self.model.attempts(concept);
        if let Some(encounter) = catalog.encounter_on_visit(concept, visit) {
            if !encounter.id.trim().is_empty() {
                return encounter;
            }
        }
        self.fallback_encounter(concept)
    }

    fn fallback_encounter(&self, concept: usize) -> EncounterRef {
        let id = self
            .graph
            .concept(concept)
            .map(|item| item.id.as_str())
            .unwrap_or("unknown");
        EncounterRef {
            id: format!("fallback.discovery.{id}"),
            kind: EncounterKind::Discovery,
        }
    }

    fn next_seed(&mut self) -> u64 {
        (u64::from(self.rng.next_u32()) << 32) | u64::from(self.rng.next_u32())
    }

    /// Narrows the candidates to what makes a good next step before the policy
    /// picks among them. Each rule applies only while it leaves a choice, so
    /// there is always something to offer.
    fn pace(
        &self,
        candidates: &mut Vec<CandidateFeatures>,
        unlocked_tier: u8,
        catalog: &dyn EncounterCatalog,
    ) {
        let mut keep = |rule: &dyn Fn(&CandidateFeatures) -> bool| {
            let fits = |c: &CandidateFeatures| rule(c) && Some(c.concept) != self.last_concept;
            if candidates.iter().any(fits) {
                candidates.retain(fits);
            }
        };
        // Something new, something not yet understood, or something fading:
        // never what the player has just shown to know.
        keep(&|c| c.due_review || !self.is_known(c.concept));
        let review = |c: &CandidateFeatures| self.is_review(c);
        let tier = |c: &CandidateFeatures| (c.difficulty * 9.0).round() as u8;
        if self.since_review < REVIEW_SPACING {
            keep(&|c| !review(c));
        } else {
            // A review pays most on the step of the ladder the player stands on.
            keep(&review);
            keep(&|c| review(c) && tier(c) <= unlocked_tier);
        }
        keep(&|c| review(c) || tier(c) <= unlocked_tier + TIER_REACH);
        // No subject falls behind because its places are far away.
        for field in [Field::Math, Field::Physics, Field::Cs] {
            if self.field_balance(field) > FIELD_STARVED {
                keep(&|c| c.field == field);
            }
        }
        // Stay around: first where the player went on their own, then where the
        // last offers were, until that zone has had its share.
        let (zone, served) = self.zone_run;
        let here = |zone: u8| move |c: &CandidateFeatures| catalog.zone(c.concept) == Some(zone);
        if self.player_zone != zone {
            keep(&here(self.player_zone));
        } else if served < ZONE_STAY {
            keep(&here(zone));
        } else {
            keep(&|c| catalog.zone(c.concept) != Some(zone));
        }
    }

    fn is_known(&self, concept: usize) -> bool {
        self.model.p_known(concept) > UNLOCK_MASTERY
    }

    /// Something known that is fading. A concept that did not work out last
    /// time is due again too, but that is another try, not a review.
    fn is_review(&self, candidate: &CandidateFeatures) -> bool {
        candidate.due_review && self.is_known(candidate.concept)
    }

    fn note_pace(&mut self, offer: &Offer, catalog: &dyn EncounterCatalog) {
        self.since_review = if offer.reason == OfferReason::Review {
            0
        } else {
            self.since_review.saturating_add(1)
        };
        let zone = catalog.zone(offer.concept).unwrap_or(self.zone_run.0);
        self.zone_run = if zone == self.zone_run.0 {
            (zone, self.zone_run.1.saturating_add(1))
        } else {
            (zone, 1)
        };
    }

    fn note_offer(&mut self, concept: usize) {
        if let Some(detail) = self.graph.concept(concept) {
            let field = detail.field.index();
            self.push_recent_field(field as u8);
        }
        self.last_concept = Some(concept);
    }

    fn push_recent_field(&mut self, field: u8) {
        self.selector.note_field(usize::from(field));
        self.recent_fields[self.recent_fields_next] = field;
        self.recent_fields_next = (self.recent_fields_next + 1) % FIELD_WINDOW;
        if self.recent_fields_len < FIELD_WINDOW {
            self.recent_fields_len += 1;
        }
    }

    /// 1 for a field absent from the recent window, 0 once it holds the
    /// uniform third or more.
    fn field_balance(&self, field: Field) -> f32 {
        if self.recent_fields_len == 0 {
            return 0.0;
        }
        let field = field.index() as u8;
        let served = self.recent_fields[..self.recent_fields_len]
            .iter()
            .filter(|&&item| item == field)
            .count();
        let share = served as f32 / self.recent_fields_len as f32;
        (1.0 - 3.0 * share).clamp(0.0, 1.0)
    }

    /// Recent success rate and mean difficulty from the model's last outcomes.
    fn recent_stats(&self) -> (f32, f32) {
        let recent = self.model.recent_outcomes();
        let sample: &[nerd_tutor::player::Outcome] = if recent.len() > RECENT_SAMPLE {
            &recent[recent.len() - RECENT_SAMPLE..]
        } else {
            &recent
        };
        if sample.is_empty() {
            return (0.7, 0.1);
        }
        let correct = sample.iter().filter(|outcome| outcome.correct).count();
        let difficulty: f32 = sample
            .iter()
            .map(|outcome| {
                self.graph
                    .concept(outcome.concept)
                    .map(|detail| f32::from(detail.tier) / 9.0)
                    .unwrap_or(0.0)
            })
            .sum();
        (
            correct as f32 / sample.len() as f32,
            difficulty / sample.len() as f32,
        )
    }
}

/// A catalog with no encounters yet; every offer falls back to discovery.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoEncounters;

impl EncounterCatalog for NoEncounters {
    fn encounter(&self, _concept: usize) -> Option<EncounterRef> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nerd_math::Pcg32;

    fn graph_from(texts: &[&str]) -> ConceptGraph {
        ConceptGraph::from_json_files(texts).expect("fixture graph parses")
    }

    /// Three fields, three tiers, roots plus prereq chains.
    fn small_graph() -> ConceptGraph {
        let text = r#"[
          {"id":"m0","field":"math","sub":"arith","tier":0,"title":"M root","prereq":[]},
          {"id":"m1","field":"math","sub":"geo","tier":0,"title":"M second","prereq":[]},
          {"id":"m2","field":"math","sub":"alg","tier":1,"title":"M one","prereq":["m0"]},
          {"id":"m3","field":"math","sub":"calc","tier":2,"title":"M two","prereq":["m2"]},
          {"id":"p0","field":"physics","sub":"kin","tier":0,"title":"P root","prereq":[]},
          {"id":"p1","field":"physics","sub":"dyn","tier":0,"title":"P second","prereq":[]},
          {"id":"p2","field":"physics","sub":"energy","tier":1,"title":"P one","prereq":["p0"]},
          {"id":"p3","field":"physics","sub":"osc","tier":2,"title":"P two","prereq":["p2"]},
          {"id":"c0","field":"cs","sub":"bits","tier":0,"title":"C root","prereq":[]},
          {"id":"c1","field":"cs","sub":"logic","tier":0,"title":"C second","prereq":[]},
          {"id":"c2","field":"cs","sub":"algo","tier":1,"title":"C one","prereq":["c0"]},
          {"id":"c3","field":"cs","sub":"ds","tier":2,"title":"C two","prereq":["c2"]}
        ]"#;
        graph_from(&[text])
    }

    struct TestCatalog {
        kinds: Vec<Option<EncounterKind>>,
        zones: Vec<Option<u8>>,
    }

    impl TestCatalog {
        fn empty(graph: &ConceptGraph) -> Self {
            Self {
                kinds: vec![None; graph.len()],
                zones: vec![None; graph.len()],
            }
        }

        fn set(graph: &ConceptGraph, concept: &str, kind: EncounterKind, zone: u8) -> Self {
            let mut catalog = Self::empty(graph);
            if let Some(index) = graph.index_of(concept) {
                catalog.kinds[index] = Some(kind);
                catalog.zones[index] = Some(zone);
            }
            catalog
        }
    }

    impl EncounterCatalog for TestCatalog {
        fn encounter(&self, concept: usize) -> Option<EncounterRef> {
            self.kinds
                .get(concept)
                .copied()
                .flatten()
                .map(|kind| EncounterRef {
                    id: format!("test.{}.{}", kind.as_str(), concept),
                    kind,
                })
        }

        fn zone(&self, concept: usize) -> Option<u8> {
            self.zones.get(concept).copied().flatten()
        }
    }

    fn real_graph() -> ConceptGraph {
        graph_from(&[
            include_str!("../../../content/math/concepts.json"),
            include_str!("../../../content/physics/concepts.json"),
            include_str!("../../../content/cs/concepts.json"),
        ])
    }

    fn master(director: &mut Director, concept: usize) {
        for _ in 0..3 {
            director.record(concept, true, false, 2.0);
        }
    }

    #[test]
    fn features_are_sixteen_finite_floats() {
        let graph = small_graph();
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 7);
        let catalog = TestCatalog::empty(director.graph());
        let offer = director.next_offer(&catalog).expect("onboarding offer");
        assert!(offer.concept < director.graph().len());

        // Drive one policy offer and inspect its rows through the public view.
        let view = SelectorView {
            candidates: &[CandidateFeatures {
                concept: offer.concept,
                mastery: 0.4,
                retention: 1.0,
                expected_gain: 0.3,
                difficulty: 0.2,
                attempts: 0.0,
                hint_rate: 0.0,
                due_review: false,
                prereq_readiness: 1.0,
                field_balance: 0.5,
                field: Field::Math,
                zone_fit: 1.0,
                novelty: 1.0,
                predicted_success: 0.7,
                tier_gap: 0.0,
            }],
            last_concept: None,
            temperature: DEFAULT_TEMPERATURE,
        };
        let row = view.candidate_features(0).expect("row");
        assert_eq!(row.len(), FEATURE_COUNT);
        assert!(row.iter().all(|value| value.is_finite()));
        assert!(view.candidate_features(1).is_none());
    }

    #[test]
    fn onboarding_runs_in_order_with_authored_encounters() {
        let graph = small_graph();
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 11);
        let mut catalog = TestCatalog::empty(director.graph());
        let m0 = director.graph().index_of("m0").unwrap();
        let m1 = director.graph().index_of("m1").unwrap();
        let p0 = director.graph().index_of("p0").unwrap();
        catalog.kinds[m0] = Some(EncounterKind::Explore);
        catalog.kinds[m1] = Some(EncounterKind::Margin);
        catalog.kinds[p0] = Some(EncounterKind::Margin);
        catalog.zones.fill(Some(ONBOARDING_ZONE));

        let first = director.next_offer(&catalog).expect("first offer");
        assert_eq!(first.reason, OfferReason::Onboarding);
        assert_eq!(first.title, ONBOARDING_ACTIONS[0]);
        assert_eq!(first.encounter.kind, EncounterKind::Explore);
        assert_eq!(first.concept, m0);

        let second = director.next_offer(&catalog).expect("second offer");
        assert_eq!(second.title, ONBOARDING_ACTIONS[1]);
        assert_eq!(second.encounter.kind, EncounterKind::Margin);
        assert_eq!(second.concept, m1);

        let third = director.next_offer(&catalog).expect("third offer");
        assert_eq!(third.title, ONBOARDING_ACTIONS[2]);
        assert_eq!(third.encounter.kind, EncounterKind::Margin);
        assert_eq!(third.concept, p0);

        assert_ne!(first.concept, second.concept);
        assert_ne!(second.concept, third.concept);
        for offer in [&first, &second, &third] {
            let concept = director.graph().concept(offer.concept).unwrap();
            assert!(concept.tier <= 1);
            assert_eq!(catalog.zone(offer.concept), Some(ONBOARDING_ZONE));
        }

        let fourth = director.next_offer(&catalog).expect("policy offer");
        assert_ne!(fourth.reason, OfferReason::Onboarding);
        assert_ne!(fourth.concept, third.concept);
    }

    #[test]
    fn onboarding_falls_back_when_content_has_no_encounters() {
        let graph = small_graph();
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 3);
        let mut catalog = TestCatalog::empty(director.graph());
        catalog.zones.fill(Some(ONBOARDING_ZONE));
        let mut concepts = Vec::new();
        for (step, action) in ONBOARDING_ACTIONS.iter().enumerate() {
            let offer = director.next_offer(&catalog).expect("fallback offer");
            assert_eq!(&offer.title, action, "onboarding step {step}");
            assert_eq!(offer.encounter.kind, EncounterKind::Discovery);
            assert!(offer.encounter.id.starts_with("fallback.discovery."));
            assert!(director.graph().concept(offer.concept).unwrap().tier <= 1);
            assert!(!concepts.contains(&offer.concept));
            concepts.push(offer.concept);
        }
    }

    #[test]
    fn onboarding_names_its_concepts_whatever_the_seed_or_the_other_encounters() {
        for seed in 0..8 {
            let graph = real_graph();
            let model = PlayerModel::new(&graph);
            let mut director = Director::new(graph, model, seed);
            let mut catalog = TestCatalog::empty(director.graph());
            // Every low-tier concept offers a margin or explore encounter, so a
            // tier scan would pick them first.
            for index in 0..director.graph().len() {
                if director.graph().concepts()[index].tier <= 1 {
                    catalog.kinds[index] = Some(EncounterKind::Margin);
                    catalog.zones[index] = Some(ONBOARDING_ZONE);
                }
            }
            for (id, kind) in ONBOARDING_SCRIPT {
                let index = director.graph().index_of(id).expect("scripted concept");
                catalog.kinds[index] = Some(kind);
            }
            for (step, (id, kind)) in ONBOARDING_SCRIPT.iter().enumerate() {
                let offer = director.next_offer(&catalog).expect("onboarding offer");
                assert_eq!(offer.reason, OfferReason::Onboarding);
                assert_eq!(offer.title, ONBOARDING_ACTIONS[step]);
                assert_eq!(director.graph().index_of(id), Some(offer.concept));
                assert_eq!(offer.encounter.kind, *kind, "seed {seed} step {step}");
            }
        }
    }

    #[test]
    fn onboarding_scans_when_a_scripted_concept_serves_the_wrong_kind() {
        let graph = real_graph();
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 4);
        let mut catalog = TestCatalog::empty(director.graph());
        catalog.zones.fill(Some(ONBOARDING_ZONE));
        let line = director.graph().index_of(ONBOARDING_SCRIPT[1].0).unwrap();
        catalog.kinds[line] = Some(EncounterKind::Explore);
        let first = director.next_offer(&catalog).expect("first offer");
        let second = director.next_offer(&catalog).expect("second offer");
        assert_eq!(first.title, ONBOARDING_ACTIONS[0]);
        assert_eq!(second.title, ONBOARDING_ACTIONS[1]);
        assert_ne!(first.concept, second.concept);
        assert_ne!(second.encounter.kind, EncounterKind::Margin);
    }

    #[test]
    fn authored_encounters_are_used_and_missing_ones_become_discovery() {
        let graph = small_graph();
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 5);
        let catalog = TestCatalog::set(director.graph(), "m0", EncounterKind::Npc, 0);
        let offer = director.next_offer(&catalog).expect("offer");
        // Step 0 finds no explore or margin encounter, so it falls back to the
        // discovery kind while still being an onboarding offer.
        assert_eq!(offer.reason, OfferReason::Onboarding);
        assert_eq!(offer.encounter.kind, EncounterKind::Discovery);

        let graph = small_graph();
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 5);
        let catalog = TestCatalog::set(director.graph(), "m0", EncounterKind::Margin, 0);
        let offer = director.next_offer(&catalog).expect("offer");
        assert_eq!(offer.encounter.kind, EncounterKind::Margin);
        assert_eq!(offer.encounter.id, "test.margin.0");
    }

    #[test]
    fn ladder_opens_tiers_as_concepts_are_mastered() {
        let graph = small_graph();
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 1);
        assert_eq!(director.unlocked_tier(), 0);
        assert_eq!(director.ladder().per_tier[0], 0.0);

        let tier0 = ["m0", "m1", "p0", "p1", "c0", "c1"];
        for id in tier0 {
            let concept = director.graph().index_of(id).unwrap();
            master(&mut director, concept);
        }
        let ladder = director.ladder();
        assert!((ladder.per_tier[0] - 1.0).abs() < 1e-6);
        assert!(director.unlocked_tier() >= 1);

        let tier1 = ["m2", "p2", "c2"];
        for id in &tier1[..2] {
            let concept = director.graph().index_of(id).unwrap();
            master(&mut director, concept);
        }
        let ladder = director.ladder();
        assert!(ladder.per_tier[1] >= 0.6 && ladder.per_tier[1] < 0.7);
        assert_eq!(director.unlocked_tier(), 2);
    }

    #[test]
    fn selector_never_repeats_the_same_concept_twice_in_a_row() {
        let graph = real_graph();
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 21);
        let catalog = NoEncounters;
        let mut last = None;
        for _ in 0..200 {
            let offer = director.next_offer(&catalog).expect("offer");
            if let Some(previous) = last {
                assert_ne!(previous, offer.concept, "repeated concept in a row");
            }
            last = Some(offer.concept);
            let success = offer.concept.rem_euclid(3) != 0;
            director.record(offer.concept, success, false, 3.0);
            director.set_day(director.day() + 0.2);
        }
    }

    #[test]
    fn director_never_stalls_over_two_thousand_outcomes() {
        let graph = real_graph();
        assert!(
            graph.len() >= 190,
            "real content has {} concepts",
            graph.len()
        );
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 99);
        let mut probability = Pcg32::new(99, 7);
        for step in 0..2000 {
            let offer = director.next_offer(&NoEncounters).expect("offer");
            assert!(offer.concept < director.graph().len());
            let rate = probability.range(0.35, 0.95);
            let success = probability.chance(rate);
            let hinted = probability.chance(0.1);
            director.record(offer.concept, success, hinted, 4.0);
            if step % 2 == 0 {
                director.set_day(director.day() + 0.25);
            }
        }
        assert_eq!(director.offers_made(), 2000);
        assert!(director.ladder().per_tier[0] > 0.0);
    }

    #[test]
    fn field_balance_stays_within_forty_percent_of_uniform() {
        let graph = real_graph();
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 1234);
        let mut counts = [0u32; 3];
        for step in 0..300 {
            let offer = director.next_offer(&NoEncounters).expect("offer");
            let field = director.graph().concept(offer.concept).unwrap().field;
            counts[field.index()] += 1;
            let success = step % 10 != 0;
            director.record(offer.concept, success, false, 3.0);
            director.set_day(director.day() + 0.3);
        }
        let total: u32 = counts.iter().sum();
        assert_eq!(total, 300);
        for (field, count) in counts.iter().enumerate() {
            let share = *count as f32 / total as f32;
            assert!(
                (0.2..=0.4667).contains(&share),
                "field {field} served {count} of {total} offers ({share})"
            );
        }
    }

    #[test]
    fn same_seed_gives_the_same_offers() {
        let first = {
            let graph = real_graph();
            let model = PlayerModel::new(&graph);
            let mut director = Director::new(graph, model, 4242);
            let mut seq = Vec::new();
            for step in 0..80 {
                let offer = director.next_offer(&NoEncounters).unwrap();
                seq.push((offer.concept, offer.seed, offer.reason));
                director.record(offer.concept, step % 4 != 0, false, 2.5);
                director.set_day(director.day() + 0.1);
            }
            seq
        };
        let second = {
            let graph = real_graph();
            let model = PlayerModel::new(&graph);
            let mut director = Director::new(graph, model, 4242);
            let mut seq = Vec::new();
            for step in 0..80 {
                let offer = director.next_offer(&NoEncounters).unwrap();
                seq.push((offer.concept, offer.seed, offer.reason));
                director.record(offer.concept, step % 4 != 0, false, 2.5);
                director.set_day(director.day() + 0.1);
            }
            seq
        };
        assert_eq!(first, second);
    }

    #[test]
    fn empty_graph_has_no_offer() {
        let graph = graph_from(&["[]"]);
        let model = PlayerModel::new(&graph);
        let mut director = Director::new(graph, model, 1);
        assert!(director.next_offer(&NoEncounters).is_none());
        assert_eq!(director.offers_made(), 0);
    }

    #[test]
    fn malformed_content_is_rejected() {
        let error = ConceptGraph::from_json_files(&["not json"]).unwrap_err();
        assert!(error.to_string().contains("file 0"));
    }
}
