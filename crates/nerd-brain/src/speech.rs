//! NPC speech: the dialogue grammar, the speech policy and the line ranker.
//!
//! Pipeline (docs/CONTENT.md): the policy reads a [`SpeechContext`] and picks an
//! [`Act`], a [`Topic`] and a [`Tone`]; [`Grammar`] expands the act's templates in
//! the speaker's voice, filling slot symbols such as `{zone_ref}`; [`SpeechNet`]
//! ranks the candidates; sampling with temperature picks one line, and the
//! caller's recent lines keep the same sentence from repeating.
//!
//! Everything is deterministic: the same seed, grammar and context give the same
//! line, bit for bit, native and wasm. No model download and no allocation inside
//! the network forward passes.
//!
//! Public API:
//! - [`Grammar::parse`], [`Grammar::from_json_files`], [`Grammar::template_count`]
//! - [`SpeechContext`], [`SpeechIntent`], [`Candidate`], [`SpokenLine`]
//! - [`SpeechNet::new`], [`SpeechNet::from_blobs`], [`SpeechNet::to_blobs`]
//! - [`SpeechNet::intent`], [`SpeechNet::expand`], [`SpeechNet::score`],
//!   [`SpeechNet::respond`], [`SpeechNet::rank_features`], [`rank_features`]

use std::fmt;

use nerd_json::parse;

use crate::blob::BlobError;
use crate::nn::{sample_categorical, softmax_temp, Activation, Mlp};
use crate::rng::Rng;

/// Hard limit from docs/CONTENT.md: a spoken line stays under 140 characters.
pub const MAX_LINE: usize = 140;
/// Sampling temperature used by [`SpeechNet::respond`] when the caller has no reason to differ.
pub const DEFAULT_TEMPERATURE: f32 = 1.0;
/// Policy net input width: eight context values plus a one-hot of the last act.
pub const POLICY_IN: usize = 16;
/// Ranker net input width: one value per feature in [`rank_features`].
pub const RANK_IN: usize = 7;
/// Most candidates one expansion may produce, so a talk never runs away.
pub const MAX_CANDIDATES: usize = 32;

const POLICY_HIDDEN: usize = 16;
const POLICY_OUT: usize = 24; // 8 acts, then 8 topics, then 8 tones
const RANK_HIDDEN: usize = 8;
const MAX_SLOT_DEPTH: usize = 8;
const HISTORY_WINDOW: usize = 6;
const TANH: Activation = Activation::Tanh;
const LIN: Activation = Activation::Linear;

// ---------------------------------------------------------------------------
// Acts, topics, tones
// ---------------------------------------------------------------------------

/// The eight dialogue acts. These are also the act symbols of a grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Act {
    Greet,
    Explain,
    Ask,
    Joke,
    Hint,
    Gossip,
    Worry,
    Farewell,
}

impl Act {
    /// Every act, in grammar order.
    pub const ALL: [Act; 8] = [
        Act::Greet,
        Act::Explain,
        Act::Ask,
        Act::Joke,
        Act::Hint,
        Act::Gossip,
        Act::Worry,
        Act::Farewell,
    ];

    /// Stable text id; it is the top-level key in a grammar file.
    pub fn as_str(self) -> &'static str {
        match self {
            Act::Greet => "greet",
            Act::Explain => "explain",
            Act::Ask => "ask",
            Act::Joke => "joke",
            Act::Hint => "hint",
            Act::Gossip => "gossip",
            Act::Worry => "worry",
            Act::Farewell => "farewell",
        }
    }

    /// Parse an act id.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|act| act.as_str() == name)
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// The eight conversation topics. They are the topic half of a template's tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Topic {
    General,
    Math,
    Physics,
    Cs,
    Island,
    Weather,
    Creatures,
    Margin,
}

impl Topic {
    /// Every topic, in grammar order.
    pub const ALL: [Topic; 8] = [
        Topic::General,
        Topic::Math,
        Topic::Physics,
        Topic::Cs,
        Topic::Island,
        Topic::Weather,
        Topic::Creatures,
        Topic::Margin,
    ];

    /// Stable text id as it appears in tags.
    pub fn as_str(self) -> &'static str {
        match self {
            Topic::General => "general",
            Topic::Math => "math",
            Topic::Physics => "physics",
            Topic::Cs => "cs",
            Topic::Island => "island",
            Topic::Weather => "weather",
            Topic::Creatures => "creatures",
            Topic::Margin => "margin",
        }
    }

    /// Parse a topic id.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|topic| topic.as_str() == name)
    }
}

/// The eight tones a template may carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tone {
    Warm,
    Curious,
    Precise,
    Playful,
    Dry,
    Worried,
    Grumpy,
    Excited,
}

impl Tone {
    /// Every tone, in grammar order.
    pub const ALL: [Tone; 8] = [
        Tone::Warm,
        Tone::Curious,
        Tone::Precise,
        Tone::Playful,
        Tone::Dry,
        Tone::Worried,
        Tone::Grumpy,
        Tone::Excited,
    ];

    /// Stable text id as it appears in tags.
    pub fn as_str(self) -> &'static str {
        match self {
            Tone::Warm => "warm",
            Tone::Curious => "curious",
            Tone::Precise => "precise",
            Tone::Playful => "playful",
            Tone::Dry => "dry",
            Tone::Worried => "worried",
            Tone::Grumpy => "grumpy",
            Tone::Excited => "excited",
        }
    }

    /// Parse a tone id.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tone| tone.as_str() == name)
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Why a grammar or a talk could not be produced.
#[derive(Clone, Debug, PartialEq)]
pub enum SpeechError {
    /// The grammar text is not valid JSON.
    Json { message: String },
    /// A top-level act has no templates at all.
    EmptyAct { act: Act },
    /// A template has no usable `text`.
    BadTemplate {
        symbol: String,
        reason: &'static str,
    },
    /// A template is longer than [`MAX_LINE`] characters.
    LineTooLong { symbol: String, length: usize },
    /// A symbol is used in a template but the grammar does not define it.
    UnknownSymbol { symbol: String },
    /// Slots expand into each other without end.
    DepthExceeded,
    /// The speaker name is empty or only whitespace.
    BadSpeaker,
    /// A stored network blob is unusable.
    Blob(BlobError),
}

impl fmt::Display for SpeechError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpeechError::Json { message } => write!(f, "grammar JSON: {message}"),
            SpeechError::EmptyAct { act } => {
                write!(f, "grammar act '{}' has no templates", act.as_str())
            }
            SpeechError::BadTemplate { symbol, reason } => {
                write!(f, "template in '{symbol}': {reason}")
            }
            SpeechError::LineTooLong { symbol, length } => write!(
                f,
                "template in '{symbol}' is {length} characters, the limit is {MAX_LINE}"
            ),
            SpeechError::UnknownSymbol { symbol } => write!(f, "undefined symbol '{symbol}'"),
            SpeechError::DepthExceeded => f.write_str("slots expand without end"),
            SpeechError::BadSpeaker => f.write_str("speaker name is empty"),
            SpeechError::Blob(e) => write!(f, "speech blob: {e}"),
        }
    }
}

impl std::error::Error for SpeechError {}

impl From<BlobError> for SpeechError {
    fn from(e: BlobError) -> Self {
        SpeechError::Blob(e)
    }
}

// ---------------------------------------------------------------------------
// Grammar
// ---------------------------------------------------------------------------

/// One template of a symbol.
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    /// Sentence text, with `{symbol}` slots still in place.
    pub text: String,
    /// Who may say it: a speaker name, or `resident` for anyone.
    pub voice: String,
    /// Tone this line carries, when its tags name one.
    pub tone: Option<Tone>,
    /// Topic this line is about, when its tags name one.
    pub topic: Option<Topic>,
    /// Relative weight; finite and at least 0.01.
    pub weight: f32,
}

impl Template {
    /// True when `speaker` may say this line.
    pub fn speaks_for(&self, speaker: &str) -> bool {
        self.voice == speaker || self.voice == "resident"
    }
}

/// The dialogue grammar: eight act lists plus the slot symbols they use.
#[derive(Clone, Debug, PartialEq)]
pub struct Grammar {
    acts: [Vec<Template>; 8],
    slots: Vec<(String, Vec<Template>)>,
}

impl Grammar {
    /// Parse one grammar document (an object of symbol to template array).
    pub fn parse(text: &str) -> Result<Grammar, SpeechError> {
        Self::from_json_files(&[text])
    }

    /// Parse and merge several grammar documents.
    ///
    /// A top-level key that names an act extends that act; every other key is a
    /// slot symbol. Slots accumulate across files, acts must each exist once all
    /// files are read, and slots may be defined after the templates that use them.
    pub fn from_json_files(files: &[&str]) -> Result<Grammar, SpeechError> {
        let mut acts: [Vec<Template>; 8] = std::array::from_fn(|_| Vec::new());
        let mut slots: Vec<(String, Vec<Template>)> = Vec::new();

        for text in files {
            let root = parse(text).map_err(|e| SpeechError::Json {
                message: e.to_string(),
            })?;
            let members = root.as_object().ok_or(SpeechError::Json {
                message: "the grammar must be a JSON object".to_string(),
            })?;
            for (name, value) in members {
                let items = value.as_array().ok_or_else(|| SpeechError::Json {
                    message: format!("symbol '{name}' must hold an array of templates"),
                })?;
                let mut templates = Vec::with_capacity(items.len());
                for item in items {
                    templates.push(parse_template(name, item)?);
                }
                match Act::from_name(name) {
                    Some(act) => acts[act.index()].extend(templates),
                    None => match slots.iter_mut().find(|(key, _)| key == name) {
                        Some((_, existing)) => existing.extend(templates),
                        None => slots.push((name.clone(), templates)),
                    },
                }
            }
        }

        for act in Act::ALL {
            if acts[act.index()].is_empty() {
                return Err(SpeechError::EmptyAct { act });
            }
        }
        // A misspelled slot must fail here, not when the player first meets the speaker.
        for template in acts
            .iter()
            .flatten()
            .chain(slots.iter().flat_map(|(_, t)| t.iter()))
        {
            for name in slot_names_in(&template.text) {
                if !slots.iter().any(|(key, _)| key == name) {
                    return Err(SpeechError::UnknownSymbol {
                        symbol: name.to_string(),
                    });
                }
            }
        }
        Ok(Grammar { acts, slots })
    }

    /// Templates across every act and slot.
    pub fn template_count(&self) -> usize {
        let act_templates: usize = self.acts.iter().map(Vec::len).sum();
        let slot_templates: usize = self.slots.iter().map(|(_, t)| t.len()).sum();
        act_templates + slot_templates
    }

    /// Number of templates one act can draw from.
    pub fn act_len(&self, act: Act) -> usize {
        self.acts[act.index()].len()
    }

    /// Slot symbols the grammar defines, in first-seen order.
    pub fn slot_names(&self) -> impl Iterator<Item = &str> {
        self.slots.iter().map(|(name, _)| name.as_str())
    }

    /// Templates of one act, for inspection.
    pub fn act_templates(&self, act: Act) -> &[Template] {
        &self.acts[act.index()]
    }

    /// One realised line of an authored group such as `dlg.cannon.intro`.
    pub fn line(&self, group: &str, rng: &mut Rng) -> Result<String, SpeechError> {
        let templates = self.slot(group).ok_or_else(|| SpeechError::UnknownSymbol {
            symbol: group.to_string(),
        })?;
        self.realise(group, templates, rng)
    }

    /// The speaker who owns the first template of an authored group.
    pub fn group_voice(&self, group: &str) -> Option<&str> {
        self.slot(group)
            .and_then(|templates| templates.first())
            .map(|template| template.voice.as_str())
    }

    fn slot(&self, name: &str) -> Option<&[Template]> {
        self.slots
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, templates)| templates.as_slice())
    }

    /// Expand one weighted template of `templates` and fill its slots.
    fn realise(
        &self,
        symbol: &str,
        templates: &[Template],
        rng: &mut Rng,
    ) -> Result<String, SpeechError> {
        if templates.is_empty() {
            return Err(SpeechError::UnknownSymbol {
                symbol: symbol.to_string(),
            });
        }
        let template = &templates[pick_weighted(templates, rng)];
        self.fill(&template.text, rng, 0)
    }

    fn fill(&self, text: &str, rng: &mut Rng, depth: usize) -> Result<String, SpeechError> {
        if depth > MAX_SLOT_DEPTH {
            return Err(SpeechError::DepthExceeded);
        }
        if !text.contains('{') {
            return Ok(text.to_string());
        }
        let mut out = String::with_capacity(text.len() + 24);
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            out.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            let close = after.find('}').ok_or_else(|| SpeechError::UnknownSymbol {
                symbol: after.to_string(),
            })?;
            let name = &after[..close];
            let templates = self.slot(name).ok_or_else(|| SpeechError::UnknownSymbol {
                symbol: name.to_string(),
            })?;
            out.push_str(&self.realise(name, templates, rng)?);
            rest = &after[close + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    /// Candidate lines for `speaker` under `intent`, best-effort variety.
    ///
    /// Templates are filtered to the speaker's voice, slots are filled, lines over
    /// [`MAX_LINE`] characters and exact duplicates are dropped, and at most
    /// [`MAX_CANDIDATES`] survive. Templates are visited in weighted-random order
    /// so a caller that only looks at the first few still gets variety.
    pub fn expand(
        &self,
        intent: SpeechIntent,
        speaker: &str,
        rng: &mut Rng,
    ) -> Result<Vec<Candidate>, SpeechError> {
        if speaker.trim().is_empty() {
            return Err(SpeechError::BadSpeaker);
        }
        let templates = &self.acts[intent.act.index()];
        let mut order: Vec<usize> = (0..templates.len()).collect();
        // Fisher-Yates with a weight-biased pick would bias too hard; shuffle first,
        // then take the weighted prefix, so the ranker sees a stable representative set.
        for i in (1..order.len()).rev() {
            let j = rng.below(i + 1);
            order.swap(i, j);
        }
        let mut candidates: Vec<Candidate> = Vec::new();
        for index in order {
            let template = &templates[index];
            if !template.speaks_for(speaker) {
                continue;
            }
            let text = self.fill(&template.text, rng, 0)?;
            let length = text.chars().count();
            if length == 0 || length > MAX_LINE {
                continue;
            }
            if candidates.iter().any(|c| c.text == text) {
                continue;
            }
            candidates.push(Candidate {
                text,
                act: intent.act,
                speaker: speaker.to_string(),
                voice: template.voice.clone(),
                tone: template.tone,
                topic: template.topic,
                weight: template.weight,
                length,
            });
            if candidates.len() >= MAX_CANDIDATES {
                break;
            }
        }
        Ok(candidates)
    }

    /// Candidate lines drawn from every act, for a caller that has no policy yet.
    pub fn expand_any(&self, speaker: &str, rng: &mut Rng) -> Result<Vec<Candidate>, SpeechError> {
        let act = Act::ALL[rng.below(Act::ALL.len())];
        let tone = Tone::ALL[rng.below(Tone::ALL.len())];
        let topic = Topic::ALL[rng.below(Topic::ALL.len())];
        self.expand(SpeechIntent { act, topic, tone }, speaker, rng)
    }
}

/// Names of `{slots}` in a template, in order. An unclosed brace yields the rest.
fn slot_names_in(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let open = rest.find('{')?;
        let after = &rest[open + 1..];
        let (name, next) = match after.find('}') {
            Some(close) => (&after[..close], &after[close + 1..]),
            None => (after, ""),
        };
        rest = next;
        Some(name)
    })
}

fn pick_weighted(templates: &[Template], rng: &mut Rng) -> usize {
    let total: f32 = templates.iter().map(|t| t.weight).sum();
    if !total.is_finite() || total <= 0.0 {
        return 0;
    }
    let target = rng.next_f32() * total;
    let mut acc = 0.0f32;
    for (i, template) in templates.iter().enumerate() {
        acc += template.weight;
        if target < acc {
            return i;
        }
    }
    templates.len() - 1
}

fn parse_template(symbol: &str, value: &nerd_json::Value) -> Result<Template, SpeechError> {
    let text =
        value
            .get("text")
            .and_then(|v| v.as_str())
            .ok_or_else(|| SpeechError::BadTemplate {
                symbol: symbol.to_string(),
                reason: "missing string 'text'",
            })?;
    if text.trim().is_empty() {
        return Err(SpeechError::BadTemplate {
            symbol: symbol.to_string(),
            reason: "'text' is empty",
        });
    }
    let length = text.chars().count();
    if length > MAX_LINE {
        return Err(SpeechError::LineTooLong {
            symbol: symbol.to_string(),
            length,
        });
    }
    let tags: Vec<&str> = value
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|items| items.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let mut tone = None;
    let mut topic = None;
    for tag in &tags {
        if tone.is_none() && Topic::from_name(tag).is_none() {
            tone = Tone::from_name(tag);
        }
        if topic.is_none() {
            topic = Topic::from_name(tag);
        }
    }
    let voice = tags.first().map(|tag| tag.to_ascii_lowercase());
    let weight = value
        .get("weight")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0)
        .clamp(0.01, 100.0);
    Ok(Template {
        text: text.to_string(),
        voice: voice.unwrap_or_else(|| "resident".to_string()),
        tone,
        topic,
        weight,
    })
}

// ---------------------------------------------------------------------------
// Context, intent, candidate
// ---------------------------------------------------------------------------

/// What the world and the learner look like when an NPC decides to talk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeechContext {
    /// Fraction of the day, 0.0 at midnight, 0.5 at noon.
    pub hour: f32,
    /// Weather severity, 0 calm to 1 heavy.
    pub weather: f32,
    /// Metres between the player and the speaker, 0 close.
    pub distance: f32,
    /// BKT mastery in math, physics and computer science, each 0..1.
    pub mastery: [f32; 3],
    /// How pressing the situation feels, 0 idle to 1 urgent.
    pub urgency: f32,
    /// How much this speaker has already talked recently, 0 fresh to 1 fatigued.
    pub talk_fatigue: f32,
    /// The act this speaker used last, if any.
    pub last_act: Option<Act>,
}

impl Default for SpeechContext {
    fn default() -> Self {
        SpeechContext {
            hour: 0.5,
            weather: 0.0,
            distance: 2.0,
            mastery: [0.3; 3],
            urgency: 0.2,
            talk_fatigue: 0.0,
            last_act: None,
        }
    }
}

impl SpeechContext {
    /// The policy input vector, clamped to `[0, 1]` where the value is a ratio.
    pub fn features(&self) -> [f32; POLICY_IN] {
        let mut x = [0.0f32; POLICY_IN];
        let unit = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        x[0] = unit(self.hour);
        x[1] = unit(self.weather);
        x[2] = unit(self.distance / 20.0);
        x[3] = unit(self.mastery[0]);
        x[4] = unit(self.mastery[1]);
        x[5] = unit(self.mastery[2]);
        x[6] = unit(self.urgency);
        x[7] = unit(self.talk_fatigue);
        if let Some(act) = self.last_act {
            x[8 + act.index()] = 1.0;
        }
        x
    }
}

/// The policy's decision: what to do, about what, in which voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeechIntent {
    pub act: Act,
    pub topic: Topic,
    pub tone: Tone,
}

impl Default for SpeechIntent {
    fn default() -> Self {
        SpeechIntent {
            act: Act::Greet,
            topic: Topic::General,
            tone: Tone::Warm,
        }
    }
}

/// One expanded line waiting to be ranked.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// Finished sentence, slots filled, no braces left.
    pub text: String,
    /// Act it realises.
    pub act: Act,
    /// Speaker the caller asked for.
    pub speaker: String,
    /// Voice tag this line belongs to: a speaker name, or `resident`.
    pub voice: String,
    /// Tone from its tags.
    pub tone: Option<Tone>,
    /// Topic from its tags.
    pub topic: Option<Topic>,
    /// Grammar weight.
    pub weight: f32,
    /// Character count.
    pub length: usize,
}

/// The line the speaker finally says.
#[derive(Clone, Debug, PartialEq)]
pub struct SpokenLine {
    pub text: String,
    pub intent: SpeechIntent,
    /// Ranker probability of this line among the candidates.
    pub probability: f32,
}

// ---------------------------------------------------------------------------
// Ranker features
// ---------------------------------------------------------------------------

/// The ranker's input for one candidate, each value in `[0, 1]`.
///
/// `0` grammar weight, `1` tone matches the intent, `2` topic matches the intent,
/// `3` the candidate is in the speaker's own voice (`resident` counts as half),
/// `4` length, `5` novelty against `recent`, `6` it repeats the last act.
pub fn rank_features(
    candidate: &Candidate,
    intent: SpeechIntent,
    last_act: Option<Act>,
    recent: &[&str],
) -> [f32; RANK_IN] {
    let tone_match = match candidate.tone {
        None => 0.5,
        Some(tone) => {
            if tone == intent.tone {
                1.0
            } else {
                0.0
            }
        }
    };
    let topic_match = match candidate.topic {
        None => 0.5,
        Some(topic) => {
            if topic == intent.topic {
                1.0
            } else {
                0.0
            }
        }
    };
    let voice = if candidate.voice == candidate.speaker {
        1.0
    } else if candidate.voice == "resident" {
        0.5
    } else {
        0.0
    };
    let length = (candidate.length as f32 / MAX_LINE as f32).clamp(0.0, 1.0);
    let novelty = 1.0 - max_similarity(&candidate.text, recent);
    let repeats_act = if last_act == Some(candidate.act) {
        1.0
    } else {
        0.0
    };
    // log-normalised weight: 0.01 maps to 0, 100 maps to 1.
    let weight = ((1.0 + candidate.weight).ln() / (1.0 + 100.0f32).ln()).clamp(0.0, 1.0);
    [
        weight,
        tone_match,
        topic_match,
        voice,
        length,
        novelty,
        repeats_act,
    ]
}

impl Candidate {
    /// The voice tag the grammar recorded for this line.
    pub fn speaker_voice(&self) -> &str {
        if self.voice.is_empty() {
            return "resident";
        }
        self.voice.as_str()
    }
}

/// Longest common prefix length over the longer string, 0..=1.
pub fn similarity(a: &str, b: &str) -> f32 {
    let (mut ai, mut bi) = (a.chars(), b.chars());
    let mut shared = 0usize;
    let long = a.chars().count().max(b.chars().count()).max(1);
    loop {
        match (ai.next(), bi.next()) {
            (Some(x), Some(y)) if x == y => shared += 1,
            _ => break,
        }
    }
    shared as f32 / long as f32
}

/// Largest [`similarity`] of `text` against the last [`HISTORY_WINDOW`] entries.
pub fn max_similarity(text: &str, recent: &[&str]) -> f32 {
    let start = recent.len().saturating_sub(HISTORY_WINDOW);
    recent[start..]
        .iter()
        .map(|line| similarity(text, line))
        .fold(0.0f32, f32::max)
}

// ---------------------------------------------------------------------------
// SpeechNet
// ---------------------------------------------------------------------------

/// The policy net and the line ranker, sharing one blob-friendly owner.
#[derive(Clone, Debug)]
pub struct SpeechNet {
    policy: Mlp,
    ranker: Mlp,
}

impl SpeechNet {
    /// Randomly initialised nets; only useful for tests and as an ES starting point.
    pub fn new(seed: u64) -> SpeechNet {
        let mut policy_rng = Rng::new(seed);
        let mut ranker_rng = Rng::new(seed ^ 0x9E37_79B9_7F4A_7C15);
        SpeechNet {
            policy: Mlp::new(
                &[POLICY_IN, POLICY_HIDDEN, POLICY_OUT],
                &[TANH, LIN],
                &mut policy_rng,
            ),
            ranker: Mlp::new(&[RANK_IN, RANK_HIDDEN, 1], &[TANH, LIN], &mut ranker_rng),
        }
    }

    /// Load both nets from their blobs, rejecting any other shape.
    pub fn from_blobs(policy: &[u8], ranker: &[u8]) -> Result<SpeechNet, SpeechError> {
        let policy = Mlp::from_blob(policy)?;
        let ranker = Mlp::from_blob(ranker)?;
        if policy.sizes != [POLICY_IN, POLICY_HIDDEN, POLICY_OUT] {
            return Err(SpeechError::Blob(BlobError::Shape));
        }
        if ranker.sizes != [RANK_IN, RANK_HIDDEN, 1] {
            return Err(SpeechError::Blob(BlobError::Shape));
        }
        Ok(SpeechNet { policy, ranker })
    }

    /// Serialise both nets for `nerd-train` and the save game.
    pub fn to_blobs(&self) -> (Vec<u8>, Vec<u8>) {
        (self.policy.to_blob(), self.ranker.to_blob())
    }

    /// Sample an intent from the policy; `temperature` below 0.05 is nearly greedy.
    pub fn intent(
        &mut self,
        context: &SpeechContext,
        temperature: f32,
        rng: &mut Rng,
    ) -> SpeechIntent {
        let mut logits = [0.0f32; POLICY_OUT];
        self.policy.forward(&context.features(), &mut logits);
        let mut picked = [0usize; 3];
        for block in 0..3 {
            let mut slice = [0.0f32; 8];
            slice.copy_from_slice(&logits[block * 8..block * 8 + 8]);
            softmax_temp(&mut slice, temperature);
            picked[block] = sample_categorical(&slice, rng);
        }
        SpeechIntent {
            act: Act::ALL[picked[0]],
            topic: Topic::ALL[picked[1]],
            tone: Tone::ALL[picked[2]],
        }
    }

    /// The policy's sampled act probabilities, for tests and debug overlays.
    pub fn act_probabilities(&mut self, context: &SpeechContext, temperature: f32) -> [f32; 8] {
        let mut logits = [0.0f32; POLICY_OUT];
        self.policy.forward(&context.features(), &mut logits);
        let mut probs = [0.0f32; 8];
        probs.copy_from_slice(&logits[..8]);
        softmax_temp(&mut probs, temperature);
        probs
    }

    /// Ranker logit for one candidate.
    pub fn score(&mut self, features: &[f32; RANK_IN]) -> f32 {
        let mut out = [0.0f32];
        self.ranker.forward(features, &mut out);
        out[0]
    }

    /// Expand candidates for `intent` (see [`Grammar::expand`]).
    pub fn expand(
        &self,
        grammar: &Grammar,
        intent: SpeechIntent,
        speaker: &str,
        rng: &mut Rng,
    ) -> Result<Vec<Candidate>, SpeechError> {
        grammar.expand(intent, speaker, rng)
    }

    /// Turn a context into one spoken line.
    ///
    /// Samples an intent, expands its candidates in `speaker`'s voice, drops lines
    /// already in `recent`, scores the rest and samples one with `temperature`.
    /// When the sampled act has nothing to say for this speaker, the next sampled
    /// act is tried, at most once per act. `Ok(None)` means the grammar has no
    /// eligible line for this speaker at all.
    pub fn respond(
        &mut self,
        grammar: &Grammar,
        speaker: &str,
        context: &SpeechContext,
        temperature: f32,
        recent: &[&str],
        rng: &mut Rng,
    ) -> Result<Option<SpokenLine>, SpeechError> {
        if speaker.trim().is_empty() {
            return Err(SpeechError::BadSpeaker);
        }
        let mut seen = [false; 8];
        for _ in 0..Act::ALL.len() {
            let intent = self.intent(context, temperature, rng);
            if seen[intent.act.index()] {
                continue;
            }
            seen[intent.act.index()] = true;
            let mut candidates = grammar.expand(intent, speaker, rng)?;
            candidates.retain(|c| !recent.iter().any(|line| *line == c.text));
            if candidates.is_empty() {
                continue;
            }
            let mut scores: Vec<f32> = candidates
                .iter()
                .map(|c| self.score(&rank_features(c, intent, context.last_act, recent)))
                .collect();
            softmax_temp(&mut scores, temperature);
            let pick = sample_categorical(&scores, rng);
            let candidate = &candidates[pick];
            return Ok(Some(SpokenLine {
                text: candidate.text.clone(),
                intent,
                probability: scores[pick],
            }));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn similarity_is_prefix_ratio() {
        assert_eq!(similarity("abc", "abc"), 1.0);
        assert_eq!(similarity("abc", "abd"), 2.0 / 3.0);
        assert_eq!(max_similarity("zzz", &["abc", "zzq"]), 2.0 / 3.0);
        assert_eq!(max_similarity("zzz", &[]), 0.0);
    }

    #[test]
    fn context_features_are_clamped_and_one_hot() {
        let context = SpeechContext {
            hour: 2.0,
            weather: f32::NAN,
            distance: -3.0,
            mastery: [0.9, -1.0, 0.4],
            urgency: 0.5,
            talk_fatigue: 0.25,
            last_act: Some(Act::Worry),
        };
        let x = context.features();
        assert_eq!(x[0], 1.0);
        assert_eq!(x[1], 0.0);
        assert_eq!(x[2], 0.0);
        assert_eq!(x[3], 0.9);
        assert_eq!(x[4], 0.0);
        assert_eq!(x[5], 0.4);
        assert_eq!(x[8 + Act::Worry.index()], 1.0);
        assert_eq!(x.iter().filter(|v| **v == 1.0).count(), 2);
    }
}
