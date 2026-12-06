//! The concept graph, parsed from the concept JSON arrays described in
//! `docs/CONTENT.md`.
//!
//! Several files are merged into one graph, prerequisites are resolved from
//! ids to indices, and the result is validated: unique ids, known
//! prerequisites, valid tiers and subfields, and no cycles. Parsing uses
//! `nerd-json`.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fmt;

use nerd_json::Value;

/// Curriculum field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Math,
    Physics,
    Cs,
}

impl Field {
    /// Short id used in concept ids and content files.
    pub fn as_str(self) -> &'static str {
        match self {
            Field::Math => "math",
            Field::Physics => "physics",
            Field::Cs => "cs",
        }
    }

    /// Stable index for `by_field_tier`: math 0, physics 1, cs 2.
    pub fn index(self) -> usize {
        match self {
            Field::Math => 0,
            Field::Physics => 1,
            Field::Cs => 2,
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        match name {
            "math" => Some(Field::Math),
            "physics" => Some(Field::Physics),
            "cs" => Some(Field::Cs),
            _ => None,
        }
    }

    fn subfields(self) -> &'static [&'static str] {
        match self {
            Field::Math => &[
                "arith", "alg", "geo", "trig", "calc", "linalg", "prob", "stat", "comb", "graph",
                "nt", "logic", "proof", "topo", "fractal",
            ],
            Field::Physics => &[
                "kin", "dyn", "energy", "rot", "grav", "osc", "wave", "optics", "thermo", "fluid",
                "elec", "mag", "rel", "quantum",
            ],
            Field::Cs => &[
                "bits",
                "logic",
                "algo",
                "ds",
                "recur",
                "complexity",
                "auto",
                "lang",
                "crypto",
                "ml",
                "info",
                "os",
                "net",
                "graphics",
            ],
        }
    }
}

/// One teachable idea and the concepts that must come before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Concept {
    pub id: String,
    pub field: Field,
    pub sub: String,
    pub tier: u8,
    pub title: String,
    pub prereq: Vec<usize>,
    pub tags: Vec<String>,
    pub teachers: Vec<String>,
    pub eureka: String,
}

/// A content problem, reported instead of loading a broken graph.
#[derive(Clone, Debug, PartialEq)]
pub enum GraphError {
    /// A file is not valid JSON or not an array of concepts.
    Parse { file: usize, message: String },
    /// A required field is absent.
    MissingField {
        concept: String,
        field: &'static str,
    },
    /// A field has the wrong JSON type.
    WrongType {
        concept: String,
        field: &'static str,
    },
    /// A concept id is empty.
    EmptyId,
    /// `field` is not one of math, physics, cs.
    UnknownField { concept: String, field: String },
    /// `sub` is not listed for the concept's field.
    UnknownSubfield {
        concept: String,
        field: String,
        sub: String,
    },
    /// Two concepts share an id.
    DuplicateId(String),
    /// A prerequisite id does not name a concept.
    UnknownPrereq { concept: String, prereq: String },
    /// `tier` is outside 0..=9 or not a whole number.
    TierOutOfRange { concept: String, tier: f64 },
    /// Prerequisites form a cycle; the path starts and ends with the same id.
    Cycle(Vec<String>),
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GraphError::Parse { file, message } => {
                write!(f, "file {file}: {message}")
            }
            GraphError::MissingField { concept, field } => {
                write!(f, "concept {concept}: missing field {field}")
            }
            GraphError::WrongType { concept, field } => {
                write!(f, "concept {concept}: field {field} has the wrong type")
            }
            GraphError::EmptyId => f.write_str("concept id is empty"),
            GraphError::UnknownField { concept, field } => {
                write!(f, "concept {concept}: unknown field {field}")
            }
            GraphError::UnknownSubfield {
                concept,
                field,
                sub,
            } => write!(f, "concept {concept}: unknown subfield {sub} for {field}"),
            GraphError::DuplicateId(id) => write!(f, "duplicate concept id {id}"),
            GraphError::UnknownPrereq { concept, prereq } => {
                write!(f, "concept {concept}: unknown prerequisite {prereq}")
            }
            GraphError::TierOutOfRange { concept, tier } => {
                write!(f, "concept {concept}: tier {tier} is outside 0..=9")
            }
            GraphError::Cycle(path) => {
                write!(f, "prerequisite cycle: {}", path.join(" -> "))
            }
        }
    }
}

impl std::error::Error for GraphError {}

/// A validated concept graph.
#[derive(Clone, Debug)]
pub struct ConceptGraph {
    concepts: Vec<Concept>,
    index: HashMap<String, usize>,
}

impl ConceptGraph {
    /// Merges concept arrays from several files and validates the result.
    ///
    /// Concepts keep file order; prerequisite ids become indices into that
    /// order. The first problem in file order wins.
    pub fn from_json_files(texts: &[&str]) -> Result<Self, GraphError> {
        let mut concepts = Vec::new();
        let mut prereq_ids: Vec<Vec<String>> = Vec::new();
        let mut index = HashMap::new();

        for (file, text) in texts.iter().enumerate() {
            let document = nerd_json::parse(text).map_err(|error| GraphError::Parse {
                file,
                message: error.to_string(),
            })?;
            let entries = document.as_array().ok_or_else(|| GraphError::Parse {
                file,
                message: "top level must be an array of concepts".to_string(),
            })?;
            for entry in entries {
                let (concept, prereqs) = parse_concept(entry)?;
                if index.contains_key(&concept.id) {
                    return Err(GraphError::DuplicateId(concept.id));
                }
                index.insert(concept.id.clone(), concepts.len());
                concepts.push(concept);
                prereq_ids.push(prereqs);
            }
        }

        for (concept_index, ids) in prereq_ids.iter().enumerate() {
            let mut resolved = Vec::with_capacity(ids.len());
            for id in ids {
                let &prerequisite = index.get(id).ok_or_else(|| GraphError::UnknownPrereq {
                    concept: concepts[concept_index].id.clone(),
                    prereq: id.clone(),
                })?;
                if !resolved.contains(&prerequisite) {
                    resolved.push(prerequisite);
                }
            }
            concepts[concept_index].prereq = resolved;
        }

        check_acyclic(&concepts)?;
        Ok(Self { concepts, index })
    }

    /// Number of concepts in the graph.
    pub fn len(&self) -> usize {
        self.concepts.len()
    }

    /// True when the graph holds no concepts.
    pub fn is_empty(&self) -> bool {
        self.concepts.is_empty()
    }

    /// All concepts, in file order.
    pub fn concepts(&self) -> &[Concept] {
        &self.concepts
    }

    /// The concept at `index`, if it exists.
    pub fn concept(&self, index: usize) -> Option<&Concept> {
        self.concepts.get(index)
    }

    /// Index of the concept with `id`, if it exists.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    /// Prerequisites before their dependents, ties broken by index.
    ///
    /// The graph is acyclic by construction, so this always returns every
    /// concept exactly once.
    pub fn topo_order(&self) -> Vec<usize> {
        let count = self.concepts.len();
        let mut indegree = vec![0usize; count];
        let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (index, concept) in self.concepts.iter().enumerate() {
            indegree[index] = concept.prereq.len();
            for &prerequisite in &concept.prereq {
                dependents[prerequisite].push(index);
            }
        }

        let mut ready: BinaryHeap<Reverse<usize>> = (0..count)
            .filter(|&index| indegree[index] == 0)
            .map(Reverse)
            .collect();
        let mut order = Vec::with_capacity(count);
        while let Some(Reverse(index)) = ready.pop() {
            order.push(index);
            for &dependent in &dependents[index] {
                indegree[dependent] -= 1;
                if indegree[dependent] == 0 {
                    ready.push(Reverse(dependent));
                }
            }
        }
        order
    }

    /// Concepts whose prerequisites are all mastered.
    ///
    /// Already-mastered concepts are included; mastery of the concept itself
    /// does not affect availability.
    pub fn unlocked(&self, mastered: &dyn Fn(usize) -> bool) -> Vec<usize> {
        self.concepts
            .iter()
            .enumerate()
            .filter(|(_, concept)| concept.prereq.iter().all(|&item| mastered(item)))
            .map(|(index, _)| index)
            .collect()
    }

    /// Concept indices grouped by field and tier, both in ascending order.
    pub fn by_field_tier(&self) -> [[Vec<usize>; 10]; 3] {
        let mut grouped: [[Vec<usize>; 10]; 3] = Default::default();
        for (index, concept) in self.concepts.iter().enumerate() {
            grouped[concept.field.index()][usize::from(concept.tier)].push(index);
        }
        grouped
    }
}

fn parse_concept(entry: &Value) -> Result<(Concept, Vec<String>), GraphError> {
    let id = match entry.get("id") {
        Some(Value::Str(id)) if !id.is_empty() => id.clone(),
        Some(Value::Str(_)) => return Err(GraphError::EmptyId),
        Some(_) => {
            return Err(GraphError::WrongType {
                concept: "<unknown>".to_string(),
                field: "id",
            })
        }
        None => {
            return Err(GraphError::MissingField {
                concept: "<unknown>".to_string(),
                field: "id",
            })
        }
    };

    let field_name = string_field(entry, "field", &id)?;
    let field = Field::from_name(&field_name).ok_or_else(|| GraphError::UnknownField {
        concept: id.clone(),
        field: field_name,
    })?;

    let sub = string_field(entry, "sub", &id)?;
    if !field.subfields().contains(&sub.as_str()) {
        return Err(GraphError::UnknownSubfield {
            concept: id,
            field: field.as_str().to_string(),
            sub,
        });
    }

    let tier_number = match entry.get("tier") {
        Some(Value::Num(number)) => *number,
        Some(_) => {
            return Err(GraphError::WrongType {
                concept: id,
                field: "tier",
            })
        }
        None => {
            return Err(GraphError::MissingField {
                concept: id,
                field: "tier",
            })
        }
    };
    if !(0.0..=9.0).contains(&tier_number) || tier_number.fract() != 0.0 {
        return Err(GraphError::TierOutOfRange {
            concept: id,
            tier: tier_number,
        });
    }
    let tier = tier_number as u8;

    let title = string_field(entry, "title", &id)?;
    let prereq = string_array(entry, "prereq", &id)?;
    let tags = string_array(entry, "tags", &id)?;
    let teachers = string_array(entry, "teachers", &id)?;
    let eureka = match entry.get("eureka") {
        Some(Value::Str(eureka)) => eureka.clone(),
        Some(_) => {
            return Err(GraphError::WrongType {
                concept: id,
                field: "eureka",
            })
        }
        None => String::new(),
    };

    let concept = Concept {
        id,
        field,
        sub,
        tier,
        title,
        prereq: Vec::new(),
        tags,
        teachers,
        eureka,
    };
    Ok((concept, prereq))
}

fn string_field(value: &Value, key: &'static str, concept: &str) -> Result<String, GraphError> {
    match value.get(key) {
        Some(Value::Str(text)) => Ok(text.clone()),
        Some(_) => Err(GraphError::WrongType {
            concept: concept.to_string(),
            field: key,
        }),
        None => Err(GraphError::MissingField {
            concept: concept.to_string(),
            field: key,
        }),
    }
}

fn string_array(
    value: &Value,
    key: &'static str,
    concept: &str,
) -> Result<Vec<String>, GraphError> {
    match value.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Arr(items)) => {
            let mut strings = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Value::Str(text) => strings.push(text.clone()),
                    _ => {
                        return Err(GraphError::WrongType {
                            concept: concept.to_string(),
                            field: key,
                        })
                    }
                }
            }
            Ok(strings)
        }
        Some(_) => Err(GraphError::WrongType {
            concept: concept.to_string(),
            field: key,
        }),
    }
}

fn check_acyclic(concepts: &[Concept]) -> Result<(), GraphError> {
    let mut state = vec![0u8; concepts.len()];
    let mut stack = Vec::new();
    let mut start = 0;
    while start < concepts.len() {
        if state[start] == 0 {
            if let Some(path) = visit(start, concepts, &mut state, &mut stack) {
                return Err(GraphError::Cycle(path));
            }
        }
        start += 1;
    }
    Ok(())
}

fn visit(
    node: usize,
    concepts: &[Concept],
    state: &mut [u8],
    stack: &mut Vec<usize>,
) -> Option<Vec<String>> {
    state[node] = 1;
    stack.push(node);
    for &next in &concepts[node].prereq {
        match state[next] {
            0 => {
                if let Some(path) = visit(next, concepts, state, stack) {
                    return Some(path);
                }
            }
            1 => {
                let start = stack.iter().position(|&item| item == next).unwrap_or(0);
                let mut path: Vec<String> = stack[start..]
                    .iter()
                    .map(|&item| concepts[item].id.clone())
                    .collect();
                path.push(concepts[next].id.clone());
                return Some(path);
            }
            _ => {}
        }
    }
    stack.pop();
    state[node] = 2;
    None
}
