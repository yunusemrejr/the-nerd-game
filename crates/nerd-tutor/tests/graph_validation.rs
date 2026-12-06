use nerd_tutor::graph::{ConceptGraph, Field, GraphError};

const VALID_MATH: &str = include_str!("data/valid_math.json");
const VALID_PHYSICS: &str = include_str!("data/valid_physics.json");
const VALID_CS: &str = include_str!("data/valid_cs.json");
const DUPLICATE: &str = include_str!("data/duplicate.json");
const MISSING_PREREQ: &str = include_str!("data/missing_prereq.json");
const CYCLE: &str = include_str!("data/cycle.json");
const BAD_TIER: &str = include_str!("data/bad_tier.json");
const BAD_SUB: &str = include_str!("data/bad_sub.json");
const BAD_FIELD: &str = include_str!("data/bad_field.json");
const MALFORMED: &str = include_str!("data/malformed.json");

fn load_all() -> ConceptGraph {
    ConceptGraph::from_json_files(&[VALID_MATH, VALID_PHYSICS, VALID_CS])
        .expect("fixtures should form a valid graph")
}

#[test]
fn merges_files_and_resolves_prerequisites() {
    let graph = load_all();
    assert_eq!(graph.len(), 5);
    let projectile = graph.index_of("phys.kin.projectile").unwrap();
    let velocity = graph.index_of("phys.kin.velocity").unwrap();
    let linear = graph.index_of("math.alg.linear").unwrap();
    let concept = graph.concept(projectile).unwrap();
    assert_eq!(concept.prereq, vec![linear, velocity]);
    assert_eq!(concept.field, Field::Physics);
    assert_eq!(concept.sub, "kin");
    assert_eq!(concept.tier, 2);
    assert_eq!(concept.tags, vec!["parabola", "gravity"]);
    assert_eq!(concept.teachers.len(), 2);
    assert_eq!(concept.eureka, "eur.phys.projectile");
    assert_eq!(graph.index_of("missing.concept"), None);
}

#[test]
fn topo_order_puts_prerequisites_first() {
    let graph = load_all();
    let order = graph.topo_order();
    assert_eq!(order.len(), graph.len());
    let mut position = vec![0usize; graph.len()];
    for (at, &concept) in order.iter().enumerate() {
        position[concept] = at;
    }
    for (index, concept) in graph.concepts().iter().enumerate() {
        for &prerequisite in &concept.prereq {
            assert!(
                position[prerequisite] < position[index],
                "{} must come after {}",
                concept.id,
                graph.concept(prerequisite).unwrap().id
            );
        }
    }
}

#[test]
fn unlocked_requires_every_prerequisite() {
    let graph = load_all();
    let add = graph.index_of("math.arith.add").unwrap();
    let linear = graph.index_of("math.alg.linear").unwrap();
    let velocity = graph.index_of("phys.kin.velocity").unwrap();
    let projectile = graph.index_of("phys.kin.projectile").unwrap();
    let search = graph.index_of("cs.algo.binary_search").unwrap();

    assert_eq!(graph.unlocked(&|_| false), vec![add]);
    assert_eq!(
        graph.unlocked(&|index| index == add),
        vec![add, linear, search]
    );

    let add_and_linear = graph.unlocked(&|index| index == add || index == linear);
    assert!(add_and_linear.contains(&velocity));
    assert!(!add_and_linear.contains(&projectile));
}

#[test]
fn groups_concepts_by_field_and_tier() {
    let graph = load_all();
    let by_field_tier = graph.by_field_tier();
    assert_eq!(
        by_field_tier[0][0],
        vec![graph.index_of("math.arith.add").unwrap()]
    );
    assert_eq!(
        by_field_tier[0][1],
        vec![graph.index_of("math.alg.linear").unwrap()]
    );
    assert_eq!(
        by_field_tier[1][2],
        vec![graph.index_of("phys.kin.projectile").unwrap()]
    );
    assert_eq!(
        by_field_tier[2][2],
        vec![graph.index_of("cs.algo.binary_search").unwrap()]
    );
    assert!(by_field_tier[1][9].is_empty());
}

#[test]
fn rejects_duplicate_ids() {
    match ConceptGraph::from_json_files(&[DUPLICATE]) {
        Err(GraphError::DuplicateId(id)) => assert_eq!(id, "math.alg.linear"),
        other => panic!("expected DuplicateId, got {other:?}"),
    }
}

#[test]
fn rejects_unknown_prerequisites() {
    match ConceptGraph::from_json_files(&[MISSING_PREREQ]) {
        Err(GraphError::UnknownPrereq { concept, prereq }) => {
            assert_eq!(concept, "math.alg.orphan");
            assert_eq!(prereq, "math.alg.absent");
        }
        other => panic!("expected UnknownPrereq, got {other:?}"),
    }
}

#[test]
fn rejects_cycles_and_names_the_path() {
    match ConceptGraph::from_json_files(&[CYCLE]) {
        Err(GraphError::Cycle(path)) => {
            assert!(path.len() >= 3, "path should contain the loop: {path:?}");
            assert_eq!(path.first(), path.last());
            assert!(path.contains(&"math.logic.cycle_a".to_string()));
            assert!(path.contains(&"math.logic.cycle_b".to_string()));
        }
        other => panic!("expected Cycle, got {other:?}"),
    }
}

#[test]
fn rejects_tiers_outside_zero_to_nine() {
    match ConceptGraph::from_json_files(&[BAD_TIER]) {
        Err(GraphError::TierOutOfRange { concept, tier }) => {
            assert_eq!(concept, "math.alg.too_high");
            assert_eq!(tier, 10.0);
        }
        other => panic!("expected TierOutOfRange, got {other:?}"),
    }
}

#[test]
fn rejects_unknown_subfields() {
    match ConceptGraph::from_json_files(&[BAD_SUB]) {
        Err(GraphError::UnknownSubfield {
            concept,
            field,
            sub,
        }) => {
            assert_eq!(concept, "math.alg.bad_sub");
            assert_eq!(field, "math");
            assert_eq!(sub, "quantum");
        }
        other => panic!("expected UnknownSubfield, got {other:?}"),
    }
}

#[test]
fn rejects_unknown_fields() {
    match ConceptGraph::from_json_files(&[BAD_FIELD]) {
        Err(GraphError::UnknownField { concept, field }) => {
            assert_eq!(concept, "chem.elem.hydrogen");
            assert_eq!(field, "chemistry");
        }
        other => panic!("expected UnknownField, got {other:?}"),
    }
}

#[test]
fn rejects_malformed_json() {
    match ConceptGraph::from_json_files(&[MALFORMED]) {
        Err(GraphError::Parse { file: 0, .. }) => {}
        other => panic!("expected Parse, got {other:?}"),
    }
}
