//! The Notebook: the Eureka cards a player has unlocked and the Genius Ladder
//! shown for each curriculum field.
//!
//! `content.rs` builds [`EurekaCard`] values from the embedded eureka JSON and
//! hands them to [`Notebook::new`], which checks every card against the concept
//! graph. The notebook stores only the unlocked flags: mastery and ladder
//! progress are derived from [`PlayerModel`] on demand, so there is one source
//! of truth for progress and the notebook never drifts from the tutor.
//!
//! The outbound shape is the `notebook` message in `docs/BRIDGE.md`:
//! `{"t":"notebook","cards":[...],"ladder":{"math":{"tier":0,"progress":0.5}}}`.
//! Cards carry every field from `docs/CONTENT.md` plus `field`; only unlocked
//! cards are listed and the ladder always speaks for all three fields.

use std::collections::HashMap;
use std::fmt;

use nerd_json::{JsonWriter, Value};
use nerd_tutor::graph::{ConceptGraph, Field};
use nerd_tutor::ladder::{current_tier, genius_ladder};
use nerd_tutor::player::PlayerModel;

pub use crate::content::{CardTerm, EurekaCard};

/// A card set or unlock list that cannot be used.
#[derive(Clone, Debug, PartialEq)]
pub enum NotebookError {
    /// A card has no id.
    EmptyCardId,
    /// Two cards share an id.
    DuplicateCard(String),
    /// A card names a concept the graph does not hold.
    UnknownConcept { card: String, concept: String },
    /// A card's field disagrees with its concept's field.
    FieldMismatch {
        card: String,
        concept: String,
        card_field: Field,
        concept_field: Field,
    },
    /// A save names a card this build does not have.
    UnknownCard(String),
    /// A concept has no card with its `eureka` id.
    MissingCard { concept: String, card: String },
    /// A card field is missing, has the wrong type, or contradicts the concept.
    MalformedCard { card: String, field: &'static str },
}

impl fmt::Display for NotebookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotebookError::EmptyCardId => f.write_str("eureka card has an empty id"),
            NotebookError::DuplicateCard(id) => write!(f, "duplicate eureka card id {id}"),
            NotebookError::UnknownConcept { card, concept } => {
                write!(f, "card {card}: unknown concept {concept}")
            }
            NotebookError::FieldMismatch {
                card,
                concept,
                card_field,
                concept_field,
            } => write!(
                f,
                "card {card}: field {} does not match concept {concept} ({})",
                card_field.as_str(),
                concept_field.as_str()
            ),
            NotebookError::UnknownCard(id) => write!(f, "unknown eureka card id {id}"),
            NotebookError::MissingCard { concept, card } => {
                write!(f, "concept {concept}: missing eureka card {card}")
            }
            NotebookError::MalformedCard { card, field } => {
                write!(f, "card {card}: {field} is missing or invalid")
            }
        }
    }
}

impl std::error::Error for NotebookError {}

/// Tier and in-tier progress for one field, as sent in the bridge message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldLadder {
    /// Highest unlocked tier, 0 to 9.
    pub tier: u8,
    /// Fraction of that tier's concepts mastered (effective mastery at or
    /// above 0.8), 0 to 1.
    pub progress: f32,
}

/// The unlocked subset of a loaded card set.
#[derive(Clone, Debug)]
pub struct Notebook {
    cards: Vec<EurekaCard>,
    by_id: HashMap<String, usize>,
    unlocked: Vec<bool>,
    unlocked_count: usize,
}

impl Notebook {
    /// Builds a notebook from the content's cards and checks their ids and
    /// concepts against `graph`.
    ///
    /// A broken card set is rejected as a whole, naming the first problem, so
    /// the caller never runs with a half-valid set.
    pub fn new(cards: Vec<EurekaCard>, graph: &ConceptGraph) -> Result<Self, NotebookError> {
        let mut by_id = HashMap::with_capacity(cards.len());
        for (index, card) in cards.iter().enumerate() {
            if card.id.is_empty() {
                return Err(NotebookError::EmptyCardId);
            }
            if by_id.insert(card.id.clone(), index).is_some() {
                return Err(NotebookError::DuplicateCard(card.id.clone()));
            }
            let concept_index =
                graph
                    .index_of(&card.concept)
                    .ok_or_else(|| NotebookError::UnknownConcept {
                        card: card.id.clone(),
                        concept: card.concept.clone(),
                    })?;
            let concept_field = graph
                .concept(concept_index)
                .map(|concept| concept.field)
                .unwrap_or(card.field);
            if concept_field != card.field {
                return Err(NotebookError::FieldMismatch {
                    card: card.id.clone(),
                    concept: card.concept.clone(),
                    card_field: card.field,
                    concept_field,
                });
            }
        }
        let unlocked = vec![false; cards.len()];
        Ok(Self {
            cards,
            by_id,
            unlocked,
            unlocked_count: 0,
        })
    }

    /// Builds a notebook from the raw eureka documents that `content.rs`
    /// keeps, in concept-graph order.
    ///
    /// Cards are looked up by each concept's `eureka` id and their `field`
    /// comes from the concept, so a card cannot claim the wrong field. Every
    /// concept must have its card, and the first missing or broken card
    /// rejects the whole set.
    pub fn from_cards(
        cards: &HashMap<String, Value>,
        graph: &ConceptGraph,
    ) -> Result<Self, NotebookError> {
        let mut parsed = Vec::with_capacity(graph.len());
        for concept in graph.concepts() {
            let value = cards
                .get(&concept.eureka)
                .ok_or_else(|| NotebookError::MissingCard {
                    concept: concept.id.clone(),
                    card: concept.eureka.clone(),
                })?;
            parsed.push(parse_card(
                value,
                &concept.id,
                concept.field,
                &concept.eureka,
            )?);
        }
        Self::new(parsed, graph)
    }

    /// All cards the build knows, in content order.
    pub fn cards(&self) -> &[EurekaCard] {
        &self.cards
    }

    /// Number of unlocked cards.
    pub fn unlocked_count(&self) -> usize {
        self.unlocked_count
    }

    /// True when `card_id` names a known card.
    pub fn knows(&self, card_id: &str) -> bool {
        self.by_id.contains_key(card_id)
    }

    /// True when `card_id` is a known card and has been unlocked.
    pub fn is_unlocked(&self, card_id: &str) -> bool {
        self.by_id
            .get(card_id)
            .map(|&index| self.unlocked[index])
            .unwrap_or(false)
    }

    /// Unlocks a card by id. Returns whether it was unlocked by this call;
    /// unknown ids and already unlocked cards return `false`.
    pub fn unlock(&mut self, card_id: &str) -> bool {
        let Some(&index) = self.by_id.get(card_id) else {
            return false;
        };
        if self.unlocked[index] {
            return false;
        }
        self.unlocked[index] = true;
        self.unlocked_count += 1;
        true
    }

    /// Unlocks the card for a concept index, as an encounter reports success.
    ///
    /// Returns the card and whether this call unlocked it; a concept without a
    /// card returns `None`.
    pub fn unlock_concept(
        &mut self,
        graph: &ConceptGraph,
        concept: usize,
    ) -> Option<(&EurekaCard, bool)> {
        let concept_id = graph.concept(concept)?.id.as_str();
        let index = self
            .cards
            .iter()
            .position(|card| card.concept == concept_id)?;
        let newly = !self.unlocked[index];
        if newly {
            self.unlocked[index] = true;
            self.unlocked_count += 1;
        }
        Some((&self.cards[index], newly))
    }

    /// Replaces the unlocked set from a save's card ids.
    ///
    /// Every id is checked before anything changes, so an unknown id leaves
    /// the current unlocks untouched instead of half applying a save.
    pub fn restore(&mut self, card_ids: &[String]) -> Result<(), NotebookError> {
        for id in card_ids {
            if !self.by_id.contains_key(id) {
                return Err(NotebookError::UnknownCard(id.clone()));
            }
        }
        self.unlocked.fill(false);
        self.unlocked_count = 0;
        for id in card_ids {
            if let Some(&index) = self.by_id.get(id) {
                if !self.unlocked[index] {
                    self.unlocked[index] = true;
                    self.unlocked_count += 1;
                }
            }
        }
        Ok(())
    }

    /// Unlocked cards, in content order.
    pub fn unlocked_cards(&self) -> impl Iterator<Item = &EurekaCard> + '_ {
        self.cards
            .iter()
            .zip(self.unlocked.iter())
            .filter_map(|(card, &unlocked)| unlocked.then_some(card))
    }

    /// Unlocked cards of one field, in content order.
    pub fn unlocked_in(&self, field: Field) -> impl Iterator<Item = &EurekaCard> + '_ {
        self.unlocked_cards()
            .filter(move |card| card.field == field)
    }

    /// Writes the complete bridge `notebook` message.
    ///
    /// The caller owns change detection (send only when unlocks change) and
    /// string validation; this writer only escapes JSON.
    pub fn write_message(
        &self,
        graph: &ConceptGraph,
        player: &PlayerModel,
        now_day: f32,
        writer: &mut JsonWriter,
    ) {
        let ladders = field_ladders(graph, player, now_day);
        writer
            .begin_object()
            .key("t")
            .str("notebook")
            .key("cards")
            .begin_array();
        for card in self.unlocked_cards() {
            write_card(writer, card);
        }
        writer.end_array().key("ladder").begin_object();
        for field in [Field::Math, Field::Physics, Field::Cs] {
            let ladder = ladders[field.index()];
            writer
                .key(field.as_str())
                .begin_object()
                .key("tier")
                .u64(u64::from(ladder.tier))
                .key("progress")
                .f32(ladder.progress)
                .end_object();
        }
        writer.end_object().end_object();
    }

    /// Convenience for tests and non-streaming callers.
    pub fn message_json(&self, graph: &ConceptGraph, player: &PlayerModel, now_day: f32) -> String {
        let mut writer = JsonWriter::with_capacity(256 + self.unlocked_count * 1024);
        self.write_message(graph, player, now_day, &mut writer);
        writer.into_string()
    }
}

/// Tier and progress for math, physics and cs, in [`Field::index`] order.
///
/// A concept counts as mastered at effective mastery 0.8 or above. A tier
/// unlocks once every lower tier has reached 0.6 of its concepts mastered,
/// mirroring the tutor's ladder (`nerd_tutor::ladder`); the ladder is feedback
/// only and never blocks play.
pub fn field_ladders(graph: &ConceptGraph, player: &PlayerModel, now_day: f32) -> [FieldLadder; 3] {
    let mut mastery = Vec::with_capacity(graph.len());
    for concept in 0..graph.len() {
        mastery.push(player.mastery(concept, now_day));
    }

    let grouped = graph.by_field_tier();
    let mut ladders = [FieldLadder {
        tier: 0,
        progress: 0.0,
    }; 3];
    for (field_index, field_concepts) in grouped.iter().enumerate() {
        let by_tier: Vec<Vec<f32>> = field_concepts
            .iter()
            .map(|tier_concepts| {
                tier_concepts
                    .iter()
                    .map(|&concept| mastery[concept])
                    .collect()
            })
            .collect();
        let progress = genius_ladder(&by_tier);
        let tier = current_tier(&progress);
        ladders[field_index] = FieldLadder {
            tier,
            progress: progress.per_tier[usize::from(tier)],
        };
    }
    ladders
}

fn parse_card(
    value: &Value,
    concept_id: &str,
    field: Field,
    card_id: &str,
) -> Result<EurekaCard, NotebookError> {
    let id = text_field(value, "id", card_id)?;
    let concept = text_field(value, "concept", card_id)?;
    if id != card_id {
        return Err(malformed(card_id, "id"));
    }
    if concept != concept_id {
        return Err(malformed(card_id, "concept"));
    }
    Ok(EurekaCard {
        id,
        concept,
        field,
        title: text_field(value, "title", card_id)?,
        scene: text_field(value, "scene", card_id)?,
        intuition: text_field(value, "intuition", card_id)?,
        terms: terms_field(value, card_id)?,
        formal: text_field(value, "formal", card_id)?,
        worked: text_field(value, "worked", card_id)?,
        deeper: text_field(value, "deeper", card_id)?,
        next: string_list(value, "next", card_id)?,
        mistake: text_field(value, "mistake", card_id)?,
    })
}

fn text_field(value: &Value, field: &'static str, card: &str) -> Result<String, NotebookError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| malformed(card, field))
}

fn terms_field(value: &Value, card: &str) -> Result<Vec<CardTerm>, NotebookError> {
    let items = value
        .get("terms")
        .and_then(Value::as_array)
        .ok_or_else(|| malformed(card, "terms"))?;
    items
        .iter()
        .map(|item| {
            Ok(CardTerm {
                word: text_field(item, "word", card)?,
                meaning: text_field(item, "meaning", card)?,
            })
        })
        .collect()
}

fn string_list(
    value: &Value,
    field: &'static str,
    card: &str,
) -> Result<Vec<String>, NotebookError> {
    let items = value
        .get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| malformed(card, field))?;
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| malformed(card, field))
        })
        .collect()
}

fn malformed(card: &str, field: &'static str) -> NotebookError {
    NotebookError::MalformedCard {
        card: card.to_string(),
        field,
    }
}

fn write_card(writer: &mut JsonWriter, card: &EurekaCard) {
    writer
        .begin_object()
        .key("id")
        .str(&card.id)
        .key("concept")
        .str(&card.concept)
        .key("field")
        .str(card.field.as_str())
        .key("title")
        .str(&card.title)
        .key("scene")
        .str(&card.scene)
        .key("intuition")
        .str(&card.intuition)
        .key("terms")
        .begin_array();
    for term in &card.terms {
        writer
            .begin_object()
            .key("word")
            .str(&term.word)
            .key("meaning")
            .str(&term.meaning)
            .end_object();
    }
    writer
        .end_array()
        .key("formal")
        .str(&card.formal)
        .key("worked")
        .str(&card.worked)
        .key("deeper")
        .str(&card.deeper)
        .key("next")
        .begin_array();
    for next in &card.next {
        writer.str(next);
    }
    writer
        .end_array()
        .key("mistake")
        .str(&card.mistake)
        .end_object();
}

#[cfg(test)]
mod tests {
    use super::*;
    use nerd_json::Value;

    fn graph() -> ConceptGraph {
        let text = r#"[
            {"id":"math.one","field":"math","sub":"arith","tier":0,"title":"One",
             "prereq":[],"tags":[],"teachers":[],"eureka":"eur.math.one"},
            {"id":"math.two","field":"math","sub":"arith","tier":0,"title":"Two",
             "prereq":[],"tags":[],"teachers":[],"eureka":"eur.math.two"},
            {"id":"phys.one","field":"physics","sub":"kin","tier":0,"title":"Three",
             "prereq":[],"tags":[],"teachers":[],"eureka":"eur.phys.one"},
            {"id":"cs.one","field":"cs","sub":"bits","tier":0,"title":"Four",
             "prereq":[],"tags":[],"teachers":[],"eureka":"eur.cs.one"}
        ]"#;
        ConceptGraph::from_json_files(&[text]).expect("test graph is valid")
    }

    fn card(id: &str, concept: &str, field: Field) -> EurekaCard {
        EurekaCard {
            id: id.to_string(),
            concept: concept.to_string(),
            field,
            title: format!("Title {id}"),
            scene: "A scene.".to_string(),
            intuition: "Plain words.".to_string(),
            terms: vec![CardTerm {
                word: "term".to_string(),
                meaning: "meaning".to_string(),
            }],
            formal: "{{m: x^2}}".to_string(),
            worked: "A worked example.".to_string(),
            deeper: "One step further.".to_string(),
            next: vec!["math.two".to_string()],
            mistake: "The usual mistake.".to_string(),
        }
    }

    fn all_cards() -> Vec<EurekaCard> {
        vec![
            card("eur.math.one", "math.one", Field::Math),
            card("eur.math.two", "math.two", Field::Math),
            card("eur.phys.one", "phys.one", Field::Physics),
            card("eur.cs.one", "cs.one", Field::Cs),
        ]
    }

    fn notebook() -> (ConceptGraph, Notebook) {
        let graph = graph();
        let notebook = Notebook::new(all_cards(), &graph).expect("cards match the graph");
        (graph, notebook)
    }

    #[test]
    fn new_accepts_matching_cards_and_rejects_bad_sets() {
        let graph = graph();
        let notebook = Notebook::new(all_cards(), &graph).unwrap();
        assert_eq!(notebook.cards().len(), 4);
        assert_eq!(notebook.unlocked_count(), 0);

        let mut empty = card("", "math.one", Field::Math);
        empty.id.clear();
        assert_eq!(
            Notebook::new(vec![empty], &graph).unwrap_err(),
            NotebookError::EmptyCardId
        );

        let duplicate = vec![
            card("eur.math.one", "math.one", Field::Math),
            card("eur.math.one", "math.two", Field::Math),
        ];
        assert_eq!(
            Notebook::new(duplicate, &graph).unwrap_err(),
            NotebookError::DuplicateCard("eur.math.one".to_string())
        );

        assert_eq!(
            Notebook::new(vec![card("eur.x", "math.missing", Field::Math)], &graph).unwrap_err(),
            NotebookError::UnknownConcept {
                card: "eur.x".to_string(),
                concept: "math.missing".to_string(),
            }
        );

        assert_eq!(
            Notebook::new(
                vec![card("eur.math.one", "math.one", Field::Physics)],
                &graph
            )
            .unwrap_err(),
            NotebookError::FieldMismatch {
                card: "eur.math.one".to_string(),
                concept: "math.one".to_string(),
                card_field: Field::Physics,
                concept_field: Field::Math,
            }
        );
    }

    fn card_json(id: &str, concept: &str) -> String {
        format!(
            r#"{{"id":"{id}","concept":"{concept}","title":"T","scene":"S","intuition":"I","terms":[{{"word":"w","meaning":"m"}}],"formal":"{{{{m: x^2}}}}","worked":"W","deeper":"D","next":["math.two"],"mistake":"M"}}"#
        )
    }

    fn card_values() -> HashMap<String, Value> {
        let text = format!(
            "[{},{},{},{}]",
            card_json("eur.math.one", "math.one"),
            card_json("eur.math.two", "math.two"),
            card_json("eur.phys.one", "phys.one"),
            card_json("eur.cs.one", "cs.one")
        );
        let root = nerd_json::parse(&text).expect("test cards are valid JSON");
        root.as_array()
            .expect("test cards are an array")
            .iter()
            .map(|value| {
                let id = value
                    .get("id")
                    .and_then(Value::as_str)
                    .expect("test card has an id")
                    .to_string();
                (id, value.clone())
            })
            .collect()
    }

    #[test]
    fn from_cards_parses_content_values_in_graph_order() {
        let graph = graph();
        let notebook = Notebook::from_cards(&card_values(), &graph).unwrap();
        assert_eq!(notebook.cards().len(), 4);
        assert_eq!(notebook.cards()[0].id, "eur.math.one");
        assert_eq!(notebook.cards()[0].field, Field::Math);
        assert_eq!(notebook.cards()[1].concept, "math.two");
        assert_eq!(notebook.cards()[2].field, Field::Physics);
        assert_eq!(notebook.cards()[0].terms[0].word, "w");
        assert_eq!(notebook.cards()[0].next, vec!["math.two".to_string()]);
    }

    #[test]
    fn from_cards_names_a_missing_or_malformed_card() {
        let graph = graph();

        let mut values = card_values();
        values.remove("eur.math.two");
        assert_eq!(
            Notebook::from_cards(&values, &graph).unwrap_err(),
            NotebookError::MissingCard {
                concept: "math.two".to_string(),
                card: "eur.math.two".to_string(),
            }
        );

        let mut values = card_values();
        let card = values.get_mut("eur.math.one").expect("card exists");
        if let Value::Obj(members) = card {
            members.retain(|(key, _)| key != "title");
        }
        assert_eq!(
            Notebook::from_cards(&values, &graph).unwrap_err(),
            NotebookError::MalformedCard {
                card: "eur.math.one".to_string(),
                field: "title",
            }
        );
    }

    #[test]
    fn unlock_is_idempotent_and_unknown_ids_are_ignored() {
        let (_graph, mut notebook) = notebook();
        assert!(notebook.unlock("eur.math.one"));
        assert!(!notebook.unlock("eur.math.one"));
        assert!(!notebook.unlock("eur.unknown"));
        assert_eq!(notebook.unlocked_count(), 1);
        assert!(notebook.is_unlocked("eur.math.one"));
        assert!(!notebook.is_unlocked("eur.math.two"));
        assert!(!notebook.knows("eur.unknown"));
    }

    #[test]
    fn unlock_concept_reports_the_card_and_whether_it_was_new() {
        let (graph, mut notebook) = notebook();
        let (card, newly) = notebook
            .unlock_concept(&graph, 0)
            .expect("math.one has a card");
        assert!(newly);
        assert_eq!(card.id, "eur.math.one");
        assert_eq!(card.field, Field::Math);

        let (card, newly) = notebook.unlock_concept(&graph, 0).unwrap();
        assert!(!newly);
        assert_eq!(card.id, "eur.math.one");

        assert!(notebook.unlock_concept(&graph, 99).is_none());
    }

    #[test]
    fn restore_rejects_unknown_ids_without_changing_current_unlocks() {
        let (_graph, mut notebook) = notebook();
        notebook.unlock("eur.math.one");

        let unknown = vec!["eur.nope".to_string()];
        assert_eq!(
            notebook.restore(&unknown),
            Err(NotebookError::UnknownCard("eur.nope".to_string()))
        );
        assert!(notebook.is_unlocked("eur.math.one"));

        notebook
            .restore(&["eur.math.two".to_string(), "eur.cs.one".to_string()])
            .unwrap();
        assert!(!notebook.is_unlocked("eur.math.one"));
        assert!(notebook.is_unlocked("eur.math.two"));
        assert!(notebook.is_unlocked("eur.cs.one"));
        assert_eq!(notebook.unlocked_count(), 2);
    }

    #[test]
    fn message_lists_only_unlocked_cards_with_their_field_and_all_ladders() {
        let (graph, mut notebook) = notebook();
        notebook.unlock("eur.math.two");
        let player = PlayerModel::new(&graph);
        let text = notebook.message_json(&graph, &player, 0.0);
        let document = nerd_json::parse(&text).expect("notebook message is valid JSON");

        assert_eq!(document.get("t").and_then(Value::as_str), Some("notebook"));
        let cards = document
            .get("cards")
            .and_then(Value::as_array)
            .expect("cards array");
        assert_eq!(cards.len(), 1);
        assert_eq!(
            cards[0].get("id").and_then(Value::as_str),
            Some("eur.math.two")
        );
        assert_eq!(cards[0].get("field").and_then(Value::as_str), Some("math"));
        for key in [
            "concept",
            "title",
            "scene",
            "intuition",
            "terms",
            "formal",
            "worked",
            "deeper",
            "next",
            "mistake",
        ] {
            assert!(cards[0].get(key).is_some(), "card is missing {key}");
        }
        let terms = cards[0]
            .get("terms")
            .and_then(Value::as_array)
            .expect("terms array");
        assert_eq!(terms.len(), 1);
        assert_eq!(terms[0].get("word").and_then(Value::as_str), Some("term"));
        assert_eq!(
            terms[0].get("meaning").and_then(Value::as_str),
            Some("meaning")
        );

        let ladder = document
            .get("ladder")
            .and_then(Value::as_object)
            .expect("ladder object");
        assert_eq!(ladder.len(), 3);
        for field in ["math", "physics", "cs"] {
            let entry = document
                .get("ladder")
                .and_then(|value| value.get(field))
                .expect("every field has a ladder");
            assert_eq!(entry.get("tier").and_then(Value::as_f64), Some(0.0));
            assert_eq!(entry.get("progress").and_then(Value::as_f64), Some(0.0));
        }
    }

    #[test]
    fn empty_notebook_still_sends_all_three_ladders() {
        let (graph, notebook) = notebook();
        let player = PlayerModel::new(&graph);
        let text = notebook.message_json(&graph, &player, 0.0);
        let document = nerd_json::parse(&text).unwrap();
        assert_eq!(
            document
                .get("cards")
                .and_then(Value::as_array)
                .map(<[Value]>::len),
            Some(0)
        );
        for field in ["math", "physics", "cs"] {
            assert!(document
                .get("ladder")
                .and_then(|ladder| ladder.get(field))
                .is_some());
        }
    }

    #[test]
    fn ladder_unlocks_after_enough_concepts_of_the_lower_tier_are_mastered() {
        let graph = graph();
        let mut player = PlayerModel::new(&graph);
        let fresh = field_ladders(&graph, &player, 0.0);
        assert_eq!(fresh[Field::Math.index()].tier, 0);
        assert_eq!(fresh[Field::Math.index()].progress, 0.0);

        for _ in 0..8 {
            player.record(0, true, false, 4.0, 0.0);
        }
        let partial = field_ladders(&graph, &player, 0.0);
        assert_eq!(partial[Field::Math.index()].tier, 0);
        assert!((partial[Field::Math.index()].progress - 0.5).abs() < 1e-6);

        for _ in 0..8 {
            player.record(1, true, false, 4.0, 0.0);
        }
        let ladders = field_ladders(&graph, &player, 0.0);
        assert!(
            player.mastery(0, 0.0) >= 0.8,
            "test needs both math concepts mastered"
        );
        assert_eq!(ladders[Field::Math.index()].tier, 1);
        assert_eq!(ladders[Field::Math.index()].progress, 0.0);
        assert_eq!(ladders[Field::Physics.index()].tier, 0);
        assert_eq!(ladders[Field::Cs.index()].tier, 0);
    }

    #[test]
    fn unlocked_in_filters_by_field() {
        let (_graph, mut notebook) = notebook();
        notebook.unlock("eur.math.one");
        notebook.unlock("eur.phys.one");
        let math: Vec<&str> = notebook
            .unlocked_in(Field::Math)
            .map(|card| card.id.as_str())
            .collect();
        let physics: Vec<&str> = notebook
            .unlocked_in(Field::Physics)
            .map(|card| card.id.as_str())
            .collect();
        let cs = notebook.unlocked_in(Field::Cs).count();
        assert_eq!(math, ["eur.math.one"]);
        assert_eq!(physics, ["eur.phys.one"]);
        assert_eq!(cs, 0);
    }

    #[test]
    fn message_escapes_text_and_round_trips_it() {
        let graph = graph();
        let mut unusual = card("eur.math.one", "math.one", Field::Math);
        unusual.title = "Quote \" backslash \\ line \n tab \t ctrl \u{1}".to_string();
        let mut notebook = Notebook::new(vec![unusual], &graph).unwrap();
        notebook.unlock("eur.math.one");
        let player = PlayerModel::new(&graph);
        let text = notebook.message_json(&graph, &player, 0.0);

        assert!(!text.contains('\n'));
        assert!(!text.chars().any(char::is_control));
        let document = nerd_json::parse(&text).unwrap();
        let title = document
            .get("cards")
            .and_then(Value::as_array)
            .and_then(|cards| cards.first())
            .and_then(|card| card.get("title"))
            .and_then(Value::as_str)
            .unwrap();
        assert_eq!(title, "Quote \" backslash \\ line \n tab \t ctrl \u{1}");
    }

    #[test]
    fn same_state_produces_the_same_message() {
        let (graph, mut notebook) = notebook();
        notebook.unlock("eur.cs.one");
        let player = PlayerModel::new(&graph);
        assert_eq!(
            notebook.message_json(&graph, &player, 3.0),
            notebook.message_json(&graph, &player, 3.0)
        );
    }
}
