//! Per-player learning state across the whole concept graph.
//!
//! Each concept carries a BKT knowledge estimate, a forgetting stability and
//! counters. Global frustration and engagement summarise the recent mood,
//! and a ring buffer keeps the last 32 outcomes for the offer policy.
//! Saves are read and written with `nerd-json`.

use std::fmt;

use nerd_json::{JsonWriter, Value};

use crate::bkt::{hinted_update, update, BktParams, PROB_MAX, PROB_MIN};
use crate::forgetting::{effective_mastery, grow_stability, retention, MIN_STABILITY_DAYS};
use crate::graph::ConceptGraph;

/// Number of outcomes kept in the recent-history ring.
pub const RECENT_CAPACITY: usize = 32;

/// One answered attempt, as kept in the recent-history ring.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    pub concept: usize,
    pub correct: bool,
    pub hinted: bool,
    pub response_secs: f32,
}

/// A save file that cannot be read.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerError {
    /// The text is not valid JSON.
    Json(String),
    /// The JSON is valid but does not describe a player for this graph.
    Shape(String),
}

impl fmt::Display for PlayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlayerError::Json(message) => write!(f, "invalid player JSON: {message}"),
            PlayerError::Shape(message) => write!(f, "invalid player save: {message}"),
        }
    }
}

impl std::error::Error for PlayerError {}

/// Everything the learner model knows about one player.
#[derive(Clone, Debug)]
pub struct PlayerModel {
    p_known: Vec<f32>,
    stability: Vec<f32>,
    last_seen_day: Vec<Option<f32>>,
    attempts: Vec<u32>,
    successes: Vec<u32>,
    hints_used: Vec<u32>,
    tiers: Vec<u8>,
    /// Frustration in `0..=1`.
    pub frustration: f32,
    /// Engagement in `0..=1`.
    pub engagement: f32,
    recent: [Outcome; RECENT_CAPACITY],
    recent_len: usize,
    recent_next: usize,
}

impl PlayerModel {
    /// Creates a fresh player with priors from each concept's tier.
    pub fn new(graph: &ConceptGraph) -> Self {
        let count = graph.len();
        let mut p_known = Vec::with_capacity(count);
        let mut tiers = Vec::with_capacity(count);
        for concept in graph.concepts() {
            tiers.push(concept.tier);
            p_known.push(BktParams::for_tier(concept.tier).p_init);
        }
        Self {
            p_known,
            stability: vec![1.0; count],
            last_seen_day: vec![None; count],
            attempts: vec![0; count],
            successes: vec![0; count],
            hints_used: vec![0; count],
            tiers,
            frustration: 0.0,
            engagement: 0.5,
            recent: [Outcome::default(); RECENT_CAPACITY],
            recent_len: 0,
            recent_next: 0,
        }
    }

    /// Number of concepts tracked.
    pub fn len(&self) -> usize {
        self.p_known.len()
    }

    /// True when the model tracks no concepts.
    pub fn is_empty(&self) -> bool {
        self.p_known.is_empty()
    }

    /// Current knowledge estimate for a concept, before forgetting.
    pub fn p_known(&self, concept: usize) -> f32 {
        self.p_known.get(concept).copied().unwrap_or(PROB_MIN)
    }

    /// Forgetting stability in days, or the floor for an unknown concept.
    pub fn stability(&self, concept: usize) -> f32 {
        self.stability
            .get(concept)
            .copied()
            .unwrap_or(MIN_STABILITY_DAYS)
    }

    /// Day the concept was last practised, if it ever was.
    pub fn last_seen_day(&self, concept: usize) -> Option<f32> {
        self.last_seen_day.get(concept).copied().flatten()
    }

    /// Attempts recorded on a concept.
    pub fn attempts(&self, concept: usize) -> u32 {
        self.attempts.get(concept).copied().unwrap_or(0)
    }

    /// Correct attempts recorded on a concept.
    pub fn successes(&self, concept: usize) -> u32 {
        self.successes.get(concept).copied().unwrap_or(0)
    }

    /// Attempts on a concept that used a hint.
    pub fn hints_used(&self, concept: usize) -> u32 {
        self.hints_used.get(concept).copied().unwrap_or(0)
    }

    /// Records one attempt and updates knowledge, stability and mood.
    ///
    /// Out-of-range concept indices are ignored; non-finite times fall back
    /// to zero so the model stays finite.
    pub fn record(
        &mut self,
        concept: usize,
        correct: bool,
        hinted: bool,
        response_secs: f32,
        now_day: f32,
    ) {
        let Some(tier) = self.tiers.get(concept).copied() else {
            return;
        };
        let now = if now_day.is_finite() { now_day } else { 0.0 };
        let response = if response_secs.is_finite() {
            response_secs.max(0.0)
        } else {
            0.0
        };

        let params = BktParams::for_tier(tier);
        let prior = self.p_known[concept];
        self.p_known[concept] = if hinted {
            hinted_update(prior, correct, &params)
        } else {
            update(prior, correct, &params)
        };

        let difficulty = f32::from(tier) / 9.0;
        self.stability[concept] = grow_stability(self.stability[concept], correct, difficulty);
        self.last_seen_day[concept] = Some(now);
        self.attempts[concept] = self.attempts[concept].saturating_add(1);
        if correct {
            self.successes[concept] = self.successes[concept].saturating_add(1);
        }
        if hinted {
            self.hints_used[concept] = self.hints_used[concept].saturating_add(1);
        }

        self.update_mood(correct, hinted, response, difficulty);
        self.push_recent(Outcome {
            concept,
            correct,
            hinted,
            response_secs: response,
        });
    }

    /// Mastery after forgetting, as used by the ladder and the offer policy.
    pub fn mastery(&self, concept: usize, now_day: f32) -> f32 {
        let Some(&p_known) = self.p_known.get(concept) else {
            return 0.0;
        };
        match self.last_seen_day.get(concept).copied().flatten() {
            Some(last_seen) => {
                let now = if now_day.is_finite() { now_day } else { 0.0 };
                let elapsed = (now - last_seen).max(0.0);
                effective_mastery(p_known, retention(self.stability[concept], elapsed))
            }
            None => p_known.clamp(0.0, 1.0),
        }
    }

    /// The last outcomes, oldest first, at most `RECENT_CAPACITY`.
    pub fn recent_outcomes(&self) -> Vec<Outcome> {
        let start = if self.recent_len < RECENT_CAPACITY {
            0
        } else {
            self.recent_next
        };
        (0..self.recent_len)
            .map(|offset| self.recent[(start + offset) % RECENT_CAPACITY])
            .collect()
    }

    /// Serialises the model as one JSON object with a fixed field order.
    pub fn to_json(&self) -> String {
        let mut writer = JsonWriter::with_capacity(128 + self.len() * 96);
        writer.begin_object();
        writer.key("version").u64(1);
        writer.key("concepts").begin_array();
        for index in 0..self.len() {
            writer.begin_object();
            writer.key("p_known").f32(self.p_known[index]);
            writer.key("stability").f32(self.stability[index]);
            writer.key("last_seen_day");
            match self.last_seen_day[index] {
                Some(day) => {
                    writer.f32(day);
                }
                None => {
                    writer.null();
                }
            }
            writer.key("attempts").u64(u64::from(self.attempts[index]));
            writer
                .key("successes")
                .u64(u64::from(self.successes[index]));
            writer
                .key("hints_used")
                .u64(u64::from(self.hints_used[index]));
            writer.end_object();
        }
        writer.end_array();
        writer.key("frustration").f32(self.frustration);
        writer.key("engagement").f32(self.engagement);
        writer.key("recent").begin_array();
        for outcome in self.recent_outcomes() {
            writer.begin_object();
            writer.key("concept").u64(outcome.concept as u64);
            writer.key("correct").bool(outcome.correct);
            writer.key("hinted").bool(outcome.hinted);
            writer.key("response_secs").f32(outcome.response_secs);
            writer.end_object();
        }
        writer.end_array();
        writer.end_object();
        writer.into_string()
    }

    /// Reads a model written by `to_json` and checks it against the graph.
    ///
    /// Values are clamped to their valid ranges, and a save whose concept
    /// count does not match the graph is rejected rather than half-loaded.
    pub fn from_json(text: &str, graph: &ConceptGraph) -> Result<Self, PlayerError> {
        let root = nerd_json::parse(text).map_err(|error| PlayerError::Json(error.to_string()))?;
        if let Some(version) = root.get("version").and_then(Value::as_f64) {
            if version != 1.0 {
                return Err(PlayerError::Shape(format!(
                    "unsupported save version {version}"
                )));
            }
        }
        let records = root
            .get("concepts")
            .and_then(Value::as_array)
            .ok_or_else(|| PlayerError::Shape("missing concepts array".to_string()))?;
        if records.len() != graph.len() {
            return Err(PlayerError::Shape(format!(
                "expected {} concept records, found {}",
                graph.len(),
                records.len()
            )));
        }

        let mut model = Self::new(graph);
        for (index, record) in records.iter().enumerate() {
            let context = format!("concepts[{index}]");
            model.p_known[index] =
                float_field(record, "p_known", &context)?.clamp(PROB_MIN, PROB_MAX);
            model.stability[index] =
                float_field(record, "stability", &context)?.max(MIN_STABILITY_DAYS);
            model.last_seen_day[index] = match record.get("last_seen_day") {
                Some(Value::Null) | None => None,
                Some(Value::Num(day)) if day.is_finite() => Some(*day as f32),
                Some(_) => {
                    return Err(PlayerError::Shape(format!(
                        "{context}: last_seen_day is not a number or null"
                    )))
                }
            };
            model.attempts[index] = count_field(record, "attempts", &context)?;
            model.successes[index] = count_field(record, "successes", &context)?;
            model.hints_used[index] = count_field(record, "hints_used", &context)?;
        }
        model.frustration = float_field(&root, "frustration", "save")?.clamp(0.0, 1.0);
        model.engagement = float_field(&root, "engagement", "save")?.clamp(0.0, 1.0);

        let recent = root
            .get("recent")
            .and_then(Value::as_array)
            .ok_or_else(|| PlayerError::Shape("missing recent array".to_string()))?;
        for (position, record) in recent.iter().enumerate() {
            let context = format!("recent[{position}]");
            let raw_concept = count_field(record, "concept", &context)?;
            let concept = usize::try_from(raw_concept)
                .map_err(|_| PlayerError::Shape(format!("{context}: concept is out of range")))?;
            if concept >= graph.len() {
                return Err(PlayerError::Shape(format!(
                    "{context}: concept {concept} is not in the graph"
                )));
            }
            let outcome = Outcome {
                concept,
                correct: bool_field(record, "correct", &context)?,
                hinted: bool_field(record, "hinted", &context)?,
                response_secs: float_field(record, "response_secs", &context)?.max(0.0),
            };
            model.push_recent(outcome);
        }
        Ok(model)
    }

    /// Writes the learner keyed by concept id, listing only practised concepts.
    ///
    /// [`PlayerModel::to_json`] is positional: one added concept shifts every
    /// record. A save game outlives the content it was made with, so it uses
    /// this form, where a new, moved or removed concept leaves the rest intact.
    pub fn write_save(&self, graph: &ConceptGraph, writer: &mut JsonWriter) {
        let id = |index: usize| graph.concept(index).map(|concept| concept.id.as_str());
        writer.begin_object().key("concepts").begin_array();
        for index in 0..self.len() {
            let Some(id) = id(index).filter(|_| self.attempts[index] > 0) else {
                continue;
            };
            writer.begin_object().key("id").str(id);
            writer.key("p_known").f32(self.p_known[index]);
            writer.key("stability").f32(self.stability[index]);
            if let Some(day) = self.last_seen_day[index] {
                writer.key("last_seen_day").f32(day);
            }
            writer.key("attempts").u64(u64::from(self.attempts[index]));
            writer
                .key("successes")
                .u64(u64::from(self.successes[index]));
            writer
                .key("hints_used")
                .u64(u64::from(self.hints_used[index]));
            writer.end_object();
        }
        writer.end_array();
        writer.key("frustration").f32(self.frustration);
        writer.key("engagement").f32(self.engagement);
        writer.key("recent").begin_array();
        for outcome in self.recent_outcomes() {
            let Some(id) = id(outcome.concept) else {
                continue;
            };
            writer.begin_object().key("id").str(id);
            writer.key("correct").bool(outcome.correct);
            writer.key("hinted").bool(outcome.hinted);
            writer.key("response_secs").f32(outcome.response_secs);
            writer.end_object();
        }
        writer.end_array().end_object();
    }

    /// Reads a learner written by [`PlayerModel::write_save`].
    ///
    /// Ids this build does not know are skipped, so a save survives a content
    /// update; a record with a missing or mistyped number rejects the save.
    pub fn from_save(root: &Value, graph: &ConceptGraph) -> Result<Self, PlayerError> {
        let list = |key: &str| {
            root.get(key)
                .and_then(Value::as_array)
                .ok_or_else(|| PlayerError::Shape(format!("missing {key} array")))
        };
        let mut model = Self::new(graph);
        for record in list("concepts")? {
            let id = record
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| PlayerError::Shape("concept record has no id".to_string()))?;
            let Some(index) = graph.index_of(id) else {
                continue;
            };
            model.p_known[index] = float_field(record, "p_known", id)?.clamp(PROB_MIN, PROB_MAX);
            model.stability[index] = float_field(record, "stability", id)?.max(MIN_STABILITY_DAYS);
            model.last_seen_day[index] = match record.get("last_seen_day") {
                None | Some(Value::Null) => None,
                Some(_) => Some(float_field(record, "last_seen_day", id)?.max(0.0)),
            };
            model.attempts[index] = count_field(record, "attempts", id)?;
            model.successes[index] = count_field(record, "successes", id)?;
            model.hints_used[index] = count_field(record, "hints_used", id)?;
        }
        model.frustration = float_field(root, "frustration", "learner")?.clamp(0.0, 1.0);
        model.engagement = float_field(root, "engagement", "learner")?.clamp(0.0, 1.0);
        for record in list("recent")? {
            let id = record
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| PlayerError::Shape("recent record has no id".to_string()))?;
            let Some(concept) = graph.index_of(id) else {
                continue;
            };
            model.push_recent(Outcome {
                concept,
                correct: bool_field(record, "correct", id)?,
                hinted: bool_field(record, "hinted", id)?,
                response_secs: float_field(record, "response_secs", id)?.max(0.0),
            });
        }
        Ok(model)
    }

    fn update_mood(&mut self, correct: bool, hinted: bool, response_secs: f32, difficulty: f32) {
        if correct {
            self.frustration *= 0.8;
            let gain = if hinted { 0.05 } else { 0.12 };
            self.engagement += (1.0 - self.engagement) * gain;
        } else {
            let struggle = (response_secs / 60.0).min(1.0);
            self.frustration += 0.06 + 0.06 * struggle + 0.02 * difficulty;
            self.engagement *= 0.97;
        }
        if hinted {
            self.frustration += 0.02;
        }
        self.frustration = self.frustration.clamp(0.0, 1.0);
        self.engagement = self.engagement.clamp(0.0, 1.0);
    }

    fn push_recent(&mut self, outcome: Outcome) {
        self.recent[self.recent_next] = outcome;
        self.recent_next = (self.recent_next + 1) % RECENT_CAPACITY;
        if self.recent_len < RECENT_CAPACITY {
            self.recent_len += 1;
        }
    }
}

fn number_field(value: &Value, key: &str, context: &str) -> Result<f64, PlayerError> {
    match value.get(key) {
        Some(Value::Num(number)) if number.is_finite() => Ok(*number),
        Some(_) => Err(PlayerError::Shape(format!(
            "{context}: {key} is not a number"
        ))),
        None => Err(PlayerError::Shape(format!("{context}: missing {key}"))),
    }
}

fn float_field(value: &Value, key: &str, context: &str) -> Result<f32, PlayerError> {
    let number = number_field(value, key, context)?;
    if number.abs() > f64::from(f32::MAX) {
        return Err(PlayerError::Shape(format!(
            "{context}: {key} is out of range"
        )));
    }
    Ok(number as f32)
}

fn count_field(value: &Value, key: &str, context: &str) -> Result<u32, PlayerError> {
    let number = number_field(value, key, context)?;
    if number < 0.0 || number.fract() != 0.0 || number > f64::from(u32::MAX) {
        return Err(PlayerError::Shape(format!(
            "{context}: {key} is not a count"
        )));
    }
    Ok(number as u32)
}

fn bool_field(value: &Value, key: &str, context: &str) -> Result<bool, PlayerError> {
    match value.get(key) {
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(_) => Err(PlayerError::Shape(format!(
            "{context}: {key} is not a boolean"
        ))),
        None => Err(PlayerError::Shape(format!("{context}: missing {key}"))),
    }
}
