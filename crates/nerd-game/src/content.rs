//! The embedded curriculum, parsed once at startup and cross-checked.
//!
//! [`Content::load`] reads the files that `build.rs` compiled into the binary,
//! parses them with `nerd-json`, and validates every link between concepts,
//! Eureka cards and encounters. A broken document is rejected as a whole and
//! the error names the file and the id that caused it, so the game never runs
//! on half-valid content.
//!
//! Content is the [`EncounterCatalog`] the director asks: an authored encounter
//! for a concept when one exists, and a generated `discovery` find when it does
//! not, so the island always has something to offer.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use nerd_brain::speech::Grammar;
use nerd_json::Value;
use nerd_tutor::graph::{ConceptGraph, Field, GraphError};

use crate::device_model::DeviceModel;
use crate::director::{EncounterCatalog, EncounterKind, EncounterRef};
use crate::pack;
use crate::world::ZONES;

include!(concat!(env!("OUT_DIR"), "/content_files.rs"));

/// One explanatory note shown in the Notebook, matching the Eureka card
/// schema in `docs/CONTENT.md`.
///
/// `field` is not stored in the content file; it is copied from the card's
/// concept so a card can never claim the wrong field.
#[derive(Clone, Debug, PartialEq)]
pub struct EurekaCard {
    pub id: String,
    pub concept: String,
    pub field: Field,
    pub title: String,
    pub scene: String,
    pub intuition: String,
    pub terms: Vec<CardTerm>,
    pub formal: String,
    pub worked: String,
    pub deeper: String,
    pub next: Vec<String>,
    pub mistake: String,
}

/// One word and its plain-language meaning, shown with a card.
#[derive(Clone, Debug, PartialEq)]
pub struct CardTerm {
    pub word: String,
    pub meaning: String,
}

/// The dialogue ids an encounter can use, from `docs/CONTENT.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncounterScript {
    pub intro: String,
    pub success: String,
    pub fail: String,
}

/// One authored encounter, exactly the JSON shape in `docs/CONTENT.md`.
#[derive(Clone, Debug, PartialEq)]
pub struct Encounter {
    pub id: String,
    pub kind: EncounterKind,
    pub teaches: String,
    pub reinforces: Vec<String>,
    /// Curriculum tier of the encounter, 0 to 9.
    pub difficulty: u8,
    /// Zone names the encounter may appear in.
    pub zones: Vec<String>,
    /// Named parameters, each in the shape the encounter kind expects.
    pub params: Vec<(String, Param)>,
    pub setup: String,
    /// The conversation of an `npc` encounter, from `dialogue/talks.json`.
    pub talk: Option<std::sync::Arc<crate::talk::Talk>>,
    /// A goal id from `docs/GOALS.md`.
    pub goal: String,
    pub hints: Vec<String>,
    pub script: EncounterScript,
    /// The law and controls of a `device` encounter, from `devices*.json`.
    pub device: Option<Arc<DeviceModel>>,
}

impl Encounter {
    /// The parameter with this name, `None` when the encounter has none.
    pub fn param(&self, name: &str) -> Option<&Param> {
        self.params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, param)| param)
    }

    /// The `[low, high]` bounds of a range parameter.
    pub fn range(&self, name: &str) -> Option<(f32, f32)> {
        match self.param(name) {
            Some(Param::Range(low, high)) => Some((*low, *high)),
            _ => None,
        }
    }

    /// The waypoints of a points parameter.
    pub fn points(&self, name: &str) -> Option<&[[f32; 2]]> {
        match self.param(name) {
            Some(Param::Points(points)) => Some(points),
            _ => None,
        }
    }

    /// The value of a single-number parameter.
    pub fn number(&self, name: &str) -> Option<f32> {
        match self.param(name) {
            Some(Param::Number(value)) => Some(*value),
            _ => None,
        }
    }
}

/// One named encounter parameter, kept in the shape the content file used.
///
/// A two-number array is a [`Param::Range`]; `[]` is [`Param::Empty`]; an array
/// of two-number arrays is [`Param::Points`]; any other all-number array is
/// [`Param::Numbers`]; a bare number is [`Param::Number`].
#[derive(Clone, Debug, PartialEq)]
pub enum Param {
    Range(f32, f32),
    Number(f32),
    Numbers(Vec<f32>),
    Points(Vec<[f32; 2]>),
    Empty,
}

/// The authored lines one speaker owns in `content/dialogue/cast.json`.
///
/// The file is a bank of lines grouped by speech act, not a profile list, so a
/// member is the speaker tag those lines carry, with the act kept for the
/// speech system.
#[derive(Clone, Debug, PartialEq)]
pub struct CastMember {
    pub id: String,
    pub lines: Vec<CastLine>,
}

/// One authored line and the act it may be used under.
#[derive(Clone, Debug, PartialEq)]
pub struct CastLine {
    pub act: String,
    pub text: String,
}

/// Why content could not be loaded. Every variant names its source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContentError {
    /// The file is not valid JSON.
    Parse { file: String, message: String },
    /// The document has the wrong top-level shape.
    Shape { file: String, message: String },
    /// A required field is absent.
    Missing {
        file: String,
        id: String,
        field: &'static str,
    },
    /// A field has the wrong JSON type or value.
    WrongType {
        file: String,
        id: String,
        field: &'static str,
    },
    /// Two documents share an id.
    Duplicate {
        file: String,
        id: String,
        what: &'static str,
    },
    /// An id refers to something that does not exist.
    UnknownReference {
        file: String,
        id: String,
        field: &'static str,
        value: String,
    },
    /// A zone name is not one of the ten zones in `docs/WORLD.md`.
    UnknownZone {
        file: String,
        id: String,
        zone: String,
    },
    /// A user-visible string holds a control character.
    ControlCharacter { file: String, id: String },
    /// A lab device has a broken law, control or reading.
    Device {
        file: String,
        id: String,
        message: String,
    },
    /// The concept graph itself is invalid.
    Graph { file: String, message: String },
    /// The dialogue grammar is invalid.
    Grammar { files: String, message: String },
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContentError::Parse { file, message } => write!(f, "{file}: {message}"),
            ContentError::Shape { file, message } => write!(f, "{file}: {message}"),
            ContentError::Missing { file, id, field } => {
                write!(f, "{file}: id {id}: missing field {field}")
            }
            ContentError::WrongType { file, id, field } => {
                write!(
                    f,
                    "{file}: id {id}: field {field} has the wrong type or value"
                )
            }
            ContentError::Duplicate { file, id, what } => {
                write!(f, "{file}: duplicate {what} id {id}")
            }
            ContentError::UnknownReference {
                file,
                id,
                field,
                value,
            } => write!(f, "{file}: id {id}: unknown {field} {value}"),
            ContentError::UnknownZone { file, id, zone } => {
                write!(f, "{file}: id {id}: unknown zone {zone}")
            }
            ContentError::ControlCharacter { file, id } => {
                write!(f, "{file}: id {id}: text holds a control character")
            }
            ContentError::Device { file, id, message } => {
                write!(f, "{file}: device {id}: {message}")
            }
            ContentError::Graph { file, message } => write!(f, "{file}: {message}"),
            ContentError::Grammar { files, message } => {
                write!(f, "dialogue files ({files}): {message}")
            }
        }
    }
}

impl std::error::Error for ContentError {}

/// Parsed, validated content shared by the gameplay systems.
pub struct Content {
    /// The concept graph, merged from every `concepts*.json`.
    pub graph: ConceptGraph,
    /// Every Eureka card, in content file order.
    pub eureka: Vec<EurekaCard>,
    /// Every authored encounter, in content file order.
    pub encounters: Vec<Encounter>,
    /// Authored cast lines grouped by speaker.
    pub cast: Vec<CastMember>,
    /// The dialogue grammar, merged from every `dialogue/*.json`.
    pub grammar: Grammar,
    /// Concept id to that concept's card.
    card_for_concept: HashMap<String, usize>,
    /// Concept id to the encounters that teach it.
    encounters_for: HashMap<String, Vec<usize>>,
    /// Cast member id to its entry.
    cast_index: HashMap<String, usize>,
    /// Zone id per concept, in graph order.
    zones: Vec<Option<u8>>,
    /// Scene sentence per concept, in graph order.
    scenes: Vec<Option<String>>,
}

fn damaged_block() -> ContentError {
    ContentError::Shape {
        file: "embedded content".to_owned(),
        message: "the block does not unpack".to_owned(),
    }
}

/// Every content file compiled into the executable, unpacked into one text.
pub fn embedded_text() -> Result<String, ContentError> {
    pack::unpack(CONTENT_BLOCK, CONTENT_SIZE)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .ok_or_else(damaged_block)
}

/// The `(path, document)` pairs in [`embedded_text`], sorted by path.
pub fn embedded_files(text: &str) -> Result<Vec<(&str, &str)>, ContentError> {
    pack::files(text).ok_or_else(damaged_block)
}

impl Content {
    /// Parse the content compiled into the executable.
    pub fn load() -> Result<Self, ContentError> {
        let text = embedded_text()?;
        Self::from_files(&embedded_files(&text)?)
    }

    /// Parse content documents and check every link between them.
    ///
    /// `files` holds `(relative path, document)` pairs as generated by
    /// `build.rs`: field documents live under `math/`, `physics/` or `cs/`,
    /// dialogue documents under `dialogue/`.
    pub fn from_files(files: &[(&str, &str)]) -> Result<Self, ContentError> {
        let mut concept_files: Vec<(&str, &str)> = Vec::new();
        let mut card_files: Vec<(&str, &str)> = Vec::new();
        let mut encounter_files: Vec<(&str, &str)> = Vec::new();
        let mut device_files: Vec<(&str, &str)> = Vec::new();
        let mut dialogue_files: Vec<(&str, &str)> = Vec::new();
        let mut cast_source: Option<(&str, &str)> = None;

        for &(path, source) in files {
            let name = file_name(path);
            if crate::talk::is_talks(path) {
                continue; // read by `parse_talks` below; it is not part of the line grammar
            } else if path.starts_with("dialogue/") || path.contains("/dialogue/") {
                dialogue_files.push((path, source));
                if name == "cast.json" {
                    cast_source = Some((path, source));
                }
            } else if name.starts_with("concepts") {
                concept_files.push((path, source));
            } else if name.starts_with("eureka") {
                card_files.push((path, source));
            } else if name.starts_with("encounters") {
                encounter_files.push((path, source));
            } else if name.starts_with("devices") {
                device_files.push((path, source));
            }
        }

        let mut talks = crate::talk::parse_talks(files).map_err(|message| ContentError::Shape {
            file: "dialogue/talks.json".to_owned(),
            message,
        })?;
        let graph = ConceptGraph::from_json_files(
            &concept_files
                .iter()
                .map(|(_, source)| *source)
                .collect::<Vec<_>>(),
        )
        .map_err(|error| graph_error(&error, &concept_files))?;

        let mut concept_of = HashMap::with_capacity(graph.len());
        for (index, concept) in graph.concepts().iter().enumerate() {
            concept_of.insert(concept.id.as_str(), index);
        }

        let (zones, scenes, concept_files_by_id) = concept_zones(&concept_files, &concept_of)?;

        let mut eureka = Vec::new();
        let mut card_ids: HashMap<String, ()> = HashMap::new();
        let mut card_for_concept = HashMap::new();
        for &(path, source) in &card_files {
            let root = parse_root(path, source)?;
            for entry in entries(&root, path)? {
                let id = string_field(entry, path, "<unknown>", "id")?;
                if card_ids.insert(id.clone(), ()).is_some() {
                    return Err(ContentError::Duplicate {
                        file: path.to_owned(),
                        id,
                        what: "eureka card",
                    });
                }
                let concept_id = string_field(entry, path, &id, "concept")?;
                let Some(&concept_index) = concept_of.get(concept_id.as_str()) else {
                    return Err(ContentError::UnknownReference {
                        file: path.to_owned(),
                        id,
                        field: "concept",
                        value: concept_id,
                    });
                };
                let concept = &graph.concepts()[concept_index];
                let card = EurekaCard {
                    id: id.clone(),
                    concept: concept_id.clone(),
                    field: concept.field,
                    title: string_field(entry, path, &id, "title")?,
                    scene: string_field(entry, path, &id, "scene")?,
                    intuition: string_field(entry, path, &id, "intuition")?,
                    terms: parse_terms(entry, path, &id)?,
                    formal: string_field(entry, path, &id, "formal")?,
                    worked: string_field(entry, path, &id, "worked")?,
                    deeper: string_field(entry, path, &id, "deeper")?,
                    next: string_list(entry, path, &id, "next")?,
                    mistake: string_field(entry, path, &id, "mistake")?,
                };
                check_card_text(path, &card)?;
                if card_for_concept
                    .insert(concept_id.clone(), eureka.len())
                    .is_some()
                {
                    return Err(ContentError::Duplicate {
                        file: path.to_owned(),
                        id: concept_id,
                        what: "eureka card for concept",
                    });
                }
                eureka.push(card);
            }
        }

        // Every concept must have the card its `eureka` id names, and that
        // card must claim the concept, or the Notebook would show nothing.
        for concept in graph.concepts() {
            let file = concept_files_by_id
                .get(&concept.id)
                .cloned()
                .unwrap_or_else(|| "<unknown>".to_owned());
            let Some(&card_index) = card_for_concept.get(&concept.id) else {
                return Err(ContentError::UnknownReference {
                    file,
                    id: concept.id.clone(),
                    field: "eureka",
                    value: concept.eureka.clone(),
                });
            };
            if eureka[card_index].id != concept.eureka {
                return Err(ContentError::UnknownReference {
                    file,
                    id: concept.id.clone(),
                    field: "eureka",
                    value: concept.eureka.clone(),
                });
            }
        }

        let mut devices = parse_devices(&device_files)?;
        let mut encounters = Vec::new();
        let mut encounter_ids: HashMap<String, ()> = HashMap::new();
        let mut encounters_for: HashMap<String, Vec<usize>> = HashMap::new();
        for &(path, source) in &encounter_files {
            let root = parse_root(path, source)?;
            for entry in entries(&root, path)? {
                let id = string_field(entry, path, "<unknown>", "id")?;
                if encounter_ids.insert(id.clone(), ()).is_some() {
                    return Err(ContentError::Duplicate {
                        file: path.to_owned(),
                        id,
                        what: "encounter",
                    });
                }
                let kind_name = string_field(entry, path, &id, "kind")?;
                let Some(kind) = EncounterKind::from_name(&kind_name) else {
                    return Err(ContentError::WrongType {
                        file: path.to_owned(),
                        id,
                        field: "kind",
                    });
                };
                let teaches = string_field(entry, path, &id, "teaches")?;
                if !concept_of.contains_key(teaches.as_str()) {
                    return Err(ContentError::UnknownReference {
                        file: path.to_owned(),
                        id,
                        field: "teaches",
                        value: teaches,
                    });
                }
                let reinforces = string_list(entry, path, &id, "reinforces")?;
                for reinforce in &reinforces {
                    if !concept_of.contains_key(reinforce.as_str()) {
                        return Err(ContentError::UnknownReference {
                            file: path.to_owned(),
                            id,
                            field: "reinforces",
                            value: reinforce.clone(),
                        });
                    }
                }
                let difficulty = integer_field(entry, path, &id, "difficulty")?;
                let difficulty = u8::try_from(difficulty)
                    .ok()
                    .filter(|tier| *tier <= 9)
                    .ok_or_else(|| ContentError::WrongType {
                        file: path.to_owned(),
                        id: id.clone(),
                        field: "difficulty",
                    })?;
                let zones = string_list(entry, path, &id, "zones")?;
                for zone in &zones {
                    if !ZONES.contains(&zone.as_str()) {
                        return Err(ContentError::UnknownZone {
                            file: path.to_owned(),
                            id,
                            zone: zone.clone(),
                        });
                    }
                }
                let talk = talks.remove(&id);
                if (kind == EncounterKind::Npc) != talk.is_some() {
                    return Err(ContentError::Shape {
                        file: path.to_owned(),
                        message: format!(
                            "{id}: an npc encounter, and only an npc encounter, needs a talk in talks.json"
                        ),
                    });
                }
                let encounter = Encounter {
                    id: id.clone(),
                    kind,
                    teaches: teaches.clone(),
                    reinforces,
                    difficulty,
                    zones,
                    params: parse_params(entry, path, &id)?,
                    setup: string_field(entry, path, &id, "setup")?,
                    talk,
                    goal: string_field(entry, path, &id, "goal")?,
                    hints: string_list(entry, path, &id, "hints")?,
                    script: parse_script(entry, path, &id)?,
                    device: devices.remove(&id).map(|(_, model)| model),
                };
                if (kind == EncounterKind::Device) != encounter.device.is_some() {
                    return Err(ContentError::Device {
                        file: path.to_owned(),
                        id,
                        message: "a device encounter needs exactly one model in devices*.json, \
                                  and only a device encounter has one"
                            .to_owned(),
                    });
                }
                check_encounter_text(path, &encounter)?;
                encounters_for
                    .entry(teaches)
                    .or_default()
                    .push(encounters.len());
                encounters.push(encounter);
            }
        }

        if let Some((id, (file, _))) = devices.into_iter().next() {
            return Err(ContentError::UnknownReference {
                file,
                id: id.clone(),
                field: "encounter",
                value: id,
            });
        }

        let cast = match cast_source {
            Some((path, source)) => parse_cast(path, source)?,
            None => Vec::new(),
        };
        let mut cast_index = HashMap::with_capacity(cast.len());
        for (index, member) in cast.iter().enumerate() {
            cast_index.insert(member.id.clone(), index);
        }

        if let Some(id) = talks.into_keys().next() {
            return Err(ContentError::UnknownReference {
                file: "dialogue/talks.json".to_owned(),
                id: id.clone(),
                field: "encounter",
                value: id,
            });
        }

        let grammar = Grammar::from_json_files(
            &dialogue_files
                .iter()
                .map(|(_, source)| *source)
                .collect::<Vec<_>>(),
        )
        .map_err(|error| ContentError::Grammar {
            files: dialogue_files
                .iter()
                .map(|(path, _)| *path)
                .collect::<Vec<_>>()
                .join(", "),
            message: error.to_string(),
        })?;

        Ok(Self {
            graph,
            eureka,
            encounters,
            cast,
            grammar,
            card_for_concept,
            encounters_for,
            cast_index,
            zones,
            scenes,
        })
    }

    /// The card for `concept`, `None` when the concept is unknown.
    pub fn eureka_for_concept(&self, concept: &str) -> Option<&EurekaCard> {
        self.card_for_concept
            .get(concept)
            .map(|&index| &self.eureka[index])
    }

    /// Every authored encounter that teaches `concept`, in content order.
    pub fn encounters_for_concept<'a>(
        &'a self,
        concept: &'a str,
    ) -> impl Iterator<Item = &'a Encounter> + 'a {
        self.encounters_for
            .get(concept)
            .map(|indices| indices.iter().map(|&index| &self.encounters[index]))
            .into_iter()
            .flatten()
    }

    /// The cast member with this id, `None` when the speaker has no authored lines.
    pub fn cast_member(&self, id: &str) -> Option<&CastMember> {
        self.cast_index.get(id).map(|&index| &self.cast[index])
    }

    /// The authored encounter for `concept`, or the generated `discovery` find.
    pub fn encounter_for_concept(&self, concept: &str) -> Encounter {
        if let Some(indices) = self.encounters_for.get(concept) {
            if let Some(&index) = indices.first() {
                return self.encounters[index].clone();
            }
        }
        self.fallback_encounter(concept)
    }

    /// The encounter an offer names, or the concept's first one when the offer
    /// was generated without content.
    pub fn encounter_for_offer(&self, offer: &EncounterRef, concept: &str) -> Encounter {
        self.encounters_for_concept(concept)
            .find(|encounter| encounter.id == offer.id)
            .cloned()
            .unwrap_or_else(|| self.encounter_for_concept(concept))
    }

    /// A find the player can walk up to when content has no encounter yet.
    ///
    /// The card unlocks directly, so a concept with no authored encounter
    /// never stalls the island.
    pub fn fallback_encounter(&self, concept: &str) -> Encounter {
        let index = self.graph.index_of(concept);
        let detail = index.and_then(|index| self.graph.concept(index));
        let zones = index
            .and_then(|index| self.zones.get(index).copied().flatten())
            .map(|zone| vec![ZONES[usize::from(zone)].to_owned()])
            .unwrap_or_default();
        Encounter {
            id: format!("fallback.discovery.{concept}"),
            kind: EncounterKind::Discovery,
            teaches: concept.to_owned(),
            reinforces: Vec::new(),
            difficulty: detail.map_or(0, |item| item.tier),
            zones,
            params: Vec::new(),
            talk: None,
            setup: index
                .and_then(|index| self.scenes.get(index).cloned().flatten())
                .unwrap_or_else(|| "Something half-buried in the snow catches the eye.".to_owned()),
            goal: "discovery".to_owned(),
            hints: Vec::new(),
            script: EncounterScript {
                intro: String::new(),
                success: String::new(),
                fail: String::new(),
            },
            device: None,
        }
    }

    /// Zone id of a concept, `None` when the concept or its zone is unknown.
    pub fn concept_zone(&self, concept: usize) -> Option<u8> {
        self.zones.get(concept).copied().flatten()
    }

    /// Index of a concept id in the graph.
    pub fn concept_index(&self, id: &str) -> Option<usize> {
        self.graph.index_of(id)
    }
}

impl EncounterCatalog for Content {
    fn encounter(&self, concept: usize) -> Option<EncounterRef> {
        let id = &self.graph.concept(concept)?.id;
        let encounter = self.encounters_for_concept(id).next()?;
        Some(EncounterRef {
            id: encounter.id.clone(),
            kind: encounter.kind,
        })
    }

    fn encounter_on_visit(&self, concept: usize, visit: u32) -> Option<EncounterRef> {
        let id = &self.graph.concept(concept)?.id;
        let all = self.encounters_for_concept(id).count();
        let turn = visit as usize % all.max(1);
        let encounter = self.encounters_for_concept(id).nth(turn)?;
        Some(EncounterRef {
            id: encounter.id.clone(),
            kind: encounter.kind,
        })
    }

    fn zone(&self, concept: usize) -> Option<u8> {
        self.concept_zone(concept)
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn parse_root(path: &str, source: &str) -> Result<Value, ContentError> {
    nerd_json::parse(source).map_err(|error| ContentError::Parse {
        file: path.to_owned(),
        message: error.to_string(),
    })
}

fn entries<'a>(root: &'a Value, path: &str) -> Result<&'a [Value], ContentError> {
    root.as_array().ok_or_else(|| ContentError::Shape {
        file: path.to_owned(),
        message: "top level must be an array".to_owned(),
    })
}

/// Every device model by its encounter id, with the file it came from.
#[allow(clippy::type_complexity)]
fn parse_devices(
    files: &[(&str, &str)],
) -> Result<HashMap<String, (String, Arc<DeviceModel>)>, ContentError> {
    let mut devices = HashMap::new();
    for &(path, source) in files {
        let root = parse_root(path, source)?;
        for entry in entries(&root, path)? {
            let id = string_field(entry, path, "<unknown>", "encounter")?;
            let model = DeviceModel::parse(entry).map_err(|message| ContentError::Device {
                file: path.to_owned(),
                id: id.clone(),
                message,
            })?;
            let model = (path.to_owned(), Arc::new(model));
            if devices.insert(id.clone(), model).is_some() {
                return Err(ContentError::Duplicate {
                    file: path.to_owned(),
                    id,
                    what: "device model",
                });
            }
        }
    }
    Ok(devices)
}

/// Zone id, scene sentence and source file for every concept, in graph order.
#[allow(clippy::type_complexity)]
fn concept_zones(
    files: &[(&str, &str)],
    concept_of: &HashMap<&str, usize>,
) -> Result<
    (
        Vec<Option<u8>>,
        Vec<Option<String>>,
        HashMap<String, String>,
    ),
    ContentError,
> {
    let mut zones = vec![None; concept_of.len()];
    let mut scenes = vec![None; concept_of.len()];
    let mut file_of = HashMap::with_capacity(concept_of.len());
    for &(path, source) in files {
        let root = nerd_json::parse(source).map_err(|error| ContentError::Parse {
            file: path.to_owned(),
            message: error.to_string(),
        })?;
        let entries = root.as_array().ok_or_else(|| ContentError::Shape {
            file: path.to_owned(),
            message: "top level must be an array".to_owned(),
        })?;
        for entry in entries {
            let id = string_field(entry, path, "<unknown>", "id")?;
            let Some(&index) = concept_of.get(id.as_str()) else {
                continue;
            };
            let zone = string_field(entry, path, &id, "zone")?;
            let zone_id = ZONES.iter().position(|name| *name == zone).ok_or_else(|| {
                ContentError::UnknownZone {
                    file: path.to_owned(),
                    id: id.clone(),
                    zone: zone.clone(),
                }
            })?;
            zones[index] = Some(zone_id as u8);
            scenes[index] = Some(string_field(entry, path, &id, "scene")?);
            file_of.insert(id, path.to_owned());
        }
    }
    Ok((zones, scenes, file_of))
}

fn graph_error(error: &GraphError, files: &[(&str, &str)]) -> ContentError {
    match error {
        GraphError::Parse { file, .. } => ContentError::Graph {
            file: files
                .get(*file)
                .map_or_else(|| "<unknown>".to_owned(), |(path, _)| (*path).to_owned()),
            message: error.to_string(),
        },
        _ => ContentError::Graph {
            file: files
                .iter()
                .map(|(path, _)| *path)
                .collect::<Vec<_>>()
                .join(", "),
            message: error.to_string(),
        },
    }
}

fn string_field(
    value: &Value,
    file: &str,
    id: &str,
    field: &'static str,
) -> Result<String, ContentError> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| ContentError::Missing {
            file: file.to_owned(),
            id: id.to_owned(),
            field,
        })
}

fn integer_field(
    value: &Value,
    file: &str,
    id: &str,
    field: &'static str,
) -> Result<i64, ContentError> {
    value
        .get(field)
        .and_then(Value::as_i64)
        .ok_or_else(|| ContentError::WrongType {
            file: file.to_owned(),
            id: id.to_owned(),
            field,
        })
}

fn string_list(
    value: &Value,
    file: &str,
    id: &str,
    field: &'static str,
) -> Result<Vec<String>, ContentError> {
    let items =
        value
            .get(field)
            .and_then(Value::as_array)
            .ok_or_else(|| ContentError::WrongType {
                file: file.to_owned(),
                id: id.to_owned(),
                field,
            })?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let text = item.as_str().ok_or_else(|| ContentError::WrongType {
            file: file.to_owned(),
            id: id.to_owned(),
            field,
        })?;
        out.push(text.to_owned());
    }
    Ok(out)
}

fn parse_terms(value: &Value, file: &str, id: &str) -> Result<Vec<CardTerm>, ContentError> {
    let items = value
        .get("terms")
        .and_then(Value::as_array)
        .ok_or_else(|| ContentError::WrongType {
            file: file.to_owned(),
            id: id.to_owned(),
            field: "terms",
        })?;
    let mut terms = Vec::with_capacity(items.len());
    for item in items {
        terms.push(CardTerm {
            word: string_field(item, file, id, "word")?,
            meaning: string_field(item, file, id, "meaning")?,
        });
    }
    Ok(terms)
}

fn parse_params(value: &Value, file: &str, id: &str) -> Result<Vec<(String, Param)>, ContentError> {
    let Some(params) = value.get("params") else {
        return Ok(Vec::new());
    };
    let members = params.as_object().ok_or_else(|| ContentError::WrongType {
        file: file.to_owned(),
        id: id.to_owned(),
        field: "params",
    })?;
    let mut out = Vec::with_capacity(members.len());
    for (name, value) in members {
        let param = parse_param(value).ok_or_else(|| ContentError::WrongType {
            file: file.to_owned(),
            id: id.to_owned(),
            field: "params",
        })?;
        out.push((name.clone(), param));
    }
    Ok(out)
}

/// Read one parameter value, `None` when its shape or a number is invalid.
fn parse_param(value: &Value) -> Option<Param> {
    if let Some(number) = value.as_f64() {
        return finite(number).map(Param::Number);
    }
    let items = value.as_array()?;
    if items.is_empty() {
        return Some(Param::Empty);
    }
    if items.iter().all(|item| item.as_array().is_some()) {
        let mut points = Vec::with_capacity(items.len());
        for item in items {
            let pair = item.as_array()?;
            let [x, y] = pair else {
                return None;
            };
            points.push([finite(x.as_f64()?)?, finite(y.as_f64()?)?]);
        }
        return Some(Param::Points(points));
    }
    let mut numbers = Vec::with_capacity(items.len());
    for item in items {
        numbers.push(finite(item.as_f64()?)?);
    }
    if let [low, high] = numbers[..] {
        Some(Param::Range(low, high))
    } else {
        Some(Param::Numbers(numbers))
    }
}

/// Convert a finite JSON number to `f32`, `None` when it overflows or is not finite.
fn finite(number: f64) -> Option<f32> {
    if !number.is_finite() {
        return None;
    }
    let number = number as f32;
    number.is_finite().then_some(number)
}

fn parse_script(value: &Value, file: &str, id: &str) -> Result<EncounterScript, ContentError> {
    let script = value.get("script").ok_or_else(|| ContentError::Missing {
        file: file.to_owned(),
        id: id.to_owned(),
        field: "script",
    })?;
    Ok(EncounterScript {
        intro: string_field(script, file, id, "intro")?,
        success: string_field(script, file, id, "success")?,
        fail: string_field(script, file, id, "fail")?,
    })
}

fn parse_cast(path: &str, source: &str) -> Result<Vec<CastMember>, ContentError> {
    let root = nerd_json::parse(source).map_err(|error| ContentError::Parse {
        file: path.to_owned(),
        message: error.to_string(),
    })?;
    let acts = root.as_object().ok_or_else(|| ContentError::Shape {
        file: path.to_owned(),
        message: "top level must be an object of speech acts".to_owned(),
    })?;
    let mut members: Vec<CastMember> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for (act, lines) in acts {
        let lines = lines.as_array().ok_or_else(|| ContentError::Shape {
            file: path.to_owned(),
            message: format!("act {act} must hold an array of lines"),
        })?;
        for line in lines {
            let text = string_field(line, path, act, "text")?;
            if text.chars().any(char::is_control) {
                return Err(ContentError::ControlCharacter {
                    file: path.to_owned(),
                    id: act.clone(),
                });
            }
            let speaker = line
                .get("tags")
                .and_then(Value::as_array)
                .and_then(|tags| tags.first())
                .and_then(Value::as_str)
                .unwrap_or("resident")
                .to_owned();
            let position = *index.entry(speaker.clone()).or_insert_with(|| {
                members.push(CastMember {
                    id: speaker.clone(),
                    lines: Vec::new(),
                });
                members.len() - 1
            });
            members[position].lines.push(CastLine {
                act: act.clone(),
                text,
            });
        }
    }
    Ok(members)
}

fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

fn check_card_text(file: &str, card: &EurekaCard) -> Result<(), ContentError> {
    let bad = [
        card.title.as_str(),
        card.scene.as_str(),
        card.intuition.as_str(),
        card.formal.as_str(),
        card.worked.as_str(),
        card.deeper.as_str(),
        card.mistake.as_str(),
    ]
    .iter()
    .any(|text| has_control(text))
        || card
            .terms
            .iter()
            .any(|term| has_control(&term.word) || has_control(&term.meaning));
    if bad {
        return Err(ContentError::ControlCharacter {
            file: file.to_owned(),
            id: card.id.clone(),
        });
    }
    Ok(())
}

fn check_encounter_text(file: &str, encounter: &Encounter) -> Result<(), ContentError> {
    let mut texts: Vec<&str> = vec![
        encounter.id.as_str(),
        encounter.teaches.as_str(),
        encounter.setup.as_str(),
        encounter.goal.as_str(),
        encounter.script.intro.as_str(),
        encounter.script.success.as_str(),
        encounter.script.fail.as_str(),
    ];
    texts.extend(encounter.reinforces.iter().map(String::as_str));
    texts.extend(encounter.zones.iter().map(String::as_str));
    texts.extend(encounter.params.iter().map(|(name, _)| name.as_str()));
    texts.extend(encounter.hints.iter().map(String::as_str));
    if texts.iter().any(|text| has_control(text)) {
        return Err(ContentError::ControlCharacter {
            file: file.to_owned(),
            id: encounter.id.clone(),
        });
    }
    Ok(())
}
