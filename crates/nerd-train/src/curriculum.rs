//! Offline curriculum evaluation against seeded simulated learners.
use nerd_brain::rng::Rng;
use nerd_tutor::bkt::{self, BktParams};
use nerd_tutor::forgetting::retention;
use nerd_tutor::graph::ConceptGraph;
use nerd_tutor::select::{rule_score, CandidateView, CurriculumNet};
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

const ZONES: [&str; 10] = [
    "Landing Cove",
    "Basecamp Bernoulli",
    "Pendulum Hall",
    "Turing Annex",
    "Euler Observatory",
    "Kepler Reserve",
    "Fourier Greenhouses",
    "Carnot Springs",
    "The Archive",
    "The Floe Sea",
];

fn zone_index(name: &str) -> Result<usize, String> {
    ZONES
        .iter()
        .position(|&z| z == name)
        .ok_or_else(|| format!("unknown zone: {name}"))
}

fn load_zones() -> Result<HashMap<String, u16>, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut concepts = HashMap::new();
    let mut encounters = HashMap::<String, u16>::new();
    for field in ["math", "physics", "cs"] {
        for entry in std::fs::read_dir(root.join(field))? {
            let path = entry?.path();
            let name = path.file_name().and_then(|v| v.to_str()).unwrap_or("");
            let is_concept = name.starts_with("concepts") && name.ends_with(".json");
            let is_encounter = name.starts_with("encounters") && name.ends_with(".json");
            if !is_concept && !is_encounter {
                continue;
            }
            let text = std::fs::read_to_string(&path)?;
            let doc = nerd_json::parse(&text)?;
            let rows = doc.as_array().ok_or("content must be an array")?;
            for row in rows {
                if is_concept {
                    let id = row
                        .get("id")
                        .and_then(|v| v.as_str())
                        .ok_or("concept missing id")?;
                    let zone = row
                        .get("zone")
                        .and_then(|v| v.as_str())
                        .ok_or("concept missing zone")?;
                    concepts.insert(id.to_owned(), 1u16 << zone_index(zone)?);
                } else {
                    let id = row
                        .get("teaches")
                        .and_then(|v| v.as_str())
                        .ok_or("encounter missing teaches")?;
                    let zones = row
                        .get("zones")
                        .and_then(|v| v.as_array())
                        .ok_or("encounter missing zones")?;
                    for zone in zones {
                        let name = zone.as_str().ok_or("zone must be a string")?;
                        *encounters.entry(id.to_owned()).or_default() |= 1u16 << zone_index(name)?;
                    }
                }
            }
        }
    }
    concepts.extend(encounters.into_iter().filter(|(_, mask)| *mask != 0));
    Ok(concepts)
}

fn zone_fit(mask: u16, current: usize) -> f32 {
    if mask & (1 << current) != 0 {
        1.0
    } else if (current > 0 && mask & (1 << (current - 1)) != 0)
        || (current + 1 < ZONES.len() && mask & (1 << (current + 1)) != 0)
    {
        0.5
    } else {
        0.0
    }
}

/// Load the same concept files as the game, in stable order.
pub fn graph() -> Result<ConceptGraph, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut paths = Vec::new();
    for field in ["math", "physics", "cs"] {
        for entry in std::fs::read_dir(root.join(field))? {
            let path = entry?.path();
            if path
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("concepts") && s.ends_with(".json"))
            {
                paths.push(path);
            }
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err("no concept files found".into());
    }
    let texts: Vec<String> = paths
        .iter()
        .map(std::fs::read_to_string)
        .collect::<Result<_, _>>()?;
    Ok(ConceptGraph::from_json_files(
        &texts.iter().map(String::as_str).collect::<Vec<_>>(),
    )?)
}

#[derive(Clone, Copy)]
pub enum Policy {
    Net(f32),
    Rule,
    Random,
}
#[derive(Default, Clone, Copy)]
pub struct ResultStats {
    pub reward: f32,
    pub offers: [usize; 3],
    pub successes: usize,
    pub quit: bool,
}

/// One learner, with independent random streams for behavior and policy.
pub fn episode(
    graph: &ConceptGraph,
    net: &mut CurriculumNet,
    policy: Policy,
    seed: u64,
) -> ResultStats {
    let mut rng = Rng::new(seed);
    let mut choice_rng = Rng::new(seed ^ 0x7253_9841_a93b_196d);
    let n = graph.len();
    let mut knowledge = vec![0.0; n];
    let mut last = vec![None::<usize>; n];
    let mut attempts = vec![0u32; n];
    let mut hints = vec![0u32; n];
    let learn = rng.range(0.12, 0.32);
    let guess = rng.range(0.12, 0.35);
    let slip = rng.range(0.05, 0.18);
    let prior = rng.range(0.15, 0.4);
    let forgetting = [
        rng.range(0.01, 0.05),
        rng.range(0.01, 0.05),
        rng.range(0.01, 0.05),
    ];
    let threshold = rng.range(5.0, 7.0);
    let boredom_threshold = rng.range(2.0, 3.0);
    let mut boredom = 0.0f32;
    static ZONE_MAP: OnceLock<HashMap<String, u16>> = OnceLock::new();
    let zones = ZONE_MAP.get_or_init(|| load_zones().expect("valid curriculum zone data"));
    let mut zone_rng = Rng::new(seed ^ 0x9a52_81ab_c147_034d);
    let mut zone = zone_rng.below(10);
    let mut next_move = 6 + zone_rng.below(7);
    let mut frustration = 0.0;
    let mut failures = 0u32;
    let mut history: Vec<(usize, bool)> = Vec::with_capacity(150);
    let mut result = ResultStats::default();
    let mut initial = 0.0;
    for (i, c) in graph.concepts().iter().enumerate() {
        knowledge[i] = (prior - c.tier as f32 * 0.015).max(0.01);
        initial += knowledge[i];
    }
    let grouped = graph.by_field_tier();
    for turn in 0..150 {
        if turn == next_move {
            zone = (zone + 1 + zone_rng.below(9)) % 10;
            next_move += 6 + zone_rng.below(7);
        }
        let effective: Vec<f32> = graph
            .concepts()
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let r = last[i].map_or(1.0, |t| {
                    retention(1.0 / forgetting[c.field.index()], (turn - t) as f32 / 10.0)
                });
                knowledge[i] * r
            })
            .collect();
        let ladder: [u8; 3] = std::array::from_fn(|f| {
            let mut scores = [0.0; 10];
            for (tier, indices) in grouped[f].iter().enumerate() {
                if !indices.is_empty() {
                    scores[tier] = indices.iter().filter(|&&i| effective[i] >= 0.8).count() as f32
                        / indices.len() as f32;
                }
            }
            nerd_tutor::ladder::current_tier(&nerd_tutor::ladder::LadderProgress {
                per_tier: scores,
            })
        });
        let mut candidates = Vec::new();
        let mut features = Vec::new();
        let recent = &history[history.len().saturating_sub(8)..];
        let overall = if recent.is_empty() {
            None
        } else {
            Some(recent.iter().filter(|x| x.1).count() as f32 / recent.len() as f32)
        };
        let last30 = &history[history.len().saturating_sub(30)..];
        let counts = std::array::from_fn::<_, 3, _>(|f| last30.iter().filter(|x| x.0 == f).count());
        let last_field = history.last().map(|x| x.0);
        let streak = history
            .iter()
            .rev()
            .take_while(|x| Some(x.0) == last_field)
            .count() as u32;
        let least = (0..3)
            .min_by_key(|&f| history.iter().rposition(|x| x.0 == f))
            .unwrap();
        let field_success: [Option<f32>; 3] = std::array::from_fn(|f| {
            let results: Vec<_> = history.iter().rev().filter(|x| x.0 == f).take(8).collect();
            (!results.is_empty())
                .then(|| results.iter().filter(|x| x.1).count() as f32 / results.len() as f32)
        });
        for (i, c) in graph.concepts().iter().enumerate() {
            let f = c.field.index();
            let elapsed = last[i].map(|t| (turn - t) as f32 / 10.0);
            let ret = elapsed.map_or(1.0, |days| retention(1.0 / forgetting[f], days));
            let unlocked = c.prereq.iter().all(|&p| effective[p] > 0.6);
            if !(unlocked || last[i].is_some() && ret < 0.5) {
                continue;
            }
            let prereq = if c.prereq.is_empty() {
                1.0
            } else {
                c.prereq.iter().map(|&p| effective[p]).sum::<f32>() / c.prereq.len() as f32
            };
            let view = CandidateView {
                mastery: last[i].map(|_| knowledge[i] * ret),
                mean_prerequisite_mastery: prereq,
                tier: c.tier,
                ladder_tier: ladder[f],
                days_since_seen: elapsed,
                retention: ret,
                attempts: attempts[i],
                hints: hints[i],
                recent_field_success: field_success[f],
                recent_success: overall,
                least_recent_field: least == f,
                field_share: if last30.is_empty() {
                    0.0
                } else {
                    counts[f] as f32 / last30.len() as f32
                },
                zone_fit: zone_fit(zones.get(&c.id).copied().unwrap_or(0), zone),
                never_offered: last[i].is_none(),
                hour: (turn % 24) as f32,
                same_field_streak: if last_field == Some(f) { streak } else { 0 },
            };
            candidates.push(i);
            features.push(view.features());
        }
        if candidates.is_empty() {
            break;
        }
        let chosen = match policy {
            Policy::Net(t) => net.pick(&features, t, &mut choice_rng).unwrap(),
            Policy::Rule => {
                features
                    .iter()
                    .enumerate()
                    .max_by(|a, b| rule_score(a.1).total_cmp(&rule_score(b.1)))
                    .unwrap()
                    .0
            }
            Policy::Random => choice_rng.below(candidates.len()),
        };
        let i = candidates[chosen];
        let c = &graph.concepts()[i];
        let f = c.field.index();
        let p = knowledge[i] * features[chosen][5].mul_add(-1.0, 1.0);
        let correct = rng.next_f32()
            < (p * (1.0 - slip)
                + (1.0 - p) * guess
                + if features[chosen][12] == 1.0 {
                    0.03
                } else {
                    0.0
                })
            .min(1.0);
        let params = BktParams {
            p_init: prior,
            p_learn: learn,
            p_guess: guess,
            p_slip: slip,
        };
        knowledge[i] = bkt::update(p, correct, &params);
        last[i] = Some(turn);
        attempts[i] += 1;
        if !correct {
            hints[i] += 1;
            failures += 1;
            frustration += 0.08 * failures as f32;
        } else {
            failures = 0;
            frustration *= 0.6;
            result.successes += 1;
        }
        result.offers[f] += 1;
        history.push((f, correct));
        let window = &history[history.len().saturating_sub(8)..];
        let success = window.iter().filter(|x| x.1).count() as f32 / window.len() as f32;
        if (0.6..=0.8).contains(&success) {
            result.reward += 3.0;
        }
        if window.len() == 8 && success > 0.95 {
            boredom += 0.08;
        } else {
            boredom *= 0.7;
        }
        if frustration > threshold || boredom > boredom_threshold {
            result.quit = true;
            result.reward -= 5.0;
            break;
        }
    }
    result.reward += knowledge.iter().sum::<f32>() - initial;
    let total = result.offers.iter().sum::<usize>();
    if total > 0 {
        result.reward -=
            (result.offers.iter().max().copied().unwrap_or(0) as f32 / total as f32 - 0.4).max(0.0)
                * total as f32;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_fit_uses_world_order_without_wrapping() {
        let mask = 1 << 1;
        assert_eq!(zone_fit(mask, 1), 1.0);
        assert_eq!(zone_fit(mask, 0), 0.5);
        assert_eq!(zone_fit(mask, 2), 0.5);
        assert_eq!(zone_fit(mask, 9), 0.0);
        assert_eq!(zone_fit(0, 0), 0.0);
    }

    #[test]
    fn all_real_concepts_have_zone_mapping() {
        let graph = graph().unwrap();
        let zones = load_zones().unwrap();
        for concept in graph.concepts() {
            assert_ne!(*zones.get(&concept.id).expect("missing concept zone"), 0);
        }
    }
}
