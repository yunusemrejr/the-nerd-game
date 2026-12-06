use nerd_tutor::graph::ConceptGraph;
use nerd_tutor::player::{Outcome, PlayerError, PlayerModel, RECENT_CAPACITY};

const VALID_MATH: &str = include_str!("data/valid_math.json");
const VALID_PHYSICS: &str = include_str!("data/valid_physics.json");
const VALID_CS: &str = include_str!("data/valid_cs.json");

fn graph() -> ConceptGraph {
    ConceptGraph::from_json_files(&[VALID_MATH, VALID_PHYSICS, VALID_CS])
        .expect("fixtures should form a valid graph")
}

fn concept(graph: &ConceptGraph, id: &str) -> usize {
    graph.index_of(id).unwrap()
}

#[test]
fn fresh_model_serialises_and_reloads_exactly() {
    let graph = graph();
    let player = PlayerModel::new(&graph);
    let saved = player.to_json();
    let loaded = PlayerModel::from_json(&saved, &graph).unwrap();
    assert_eq!(saved, loaded.to_json());
    assert_eq!(loaded.len(), graph.len());
    assert_eq!(loaded.recent_outcomes(), Vec::<Outcome>::new());
}

#[test]
fn save_and_load_round_trip_exactly() {
    let graph = graph();
    let add = concept(&graph, "math.arith.add");
    let linear = concept(&graph, "math.alg.linear");
    let projectile = concept(&graph, "phys.kin.projectile");

    let mut player = PlayerModel::new(&graph);
    player.record(add, true, false, 3.5, 0.0);
    player.record(add, true, true, 7.25, 0.5);
    player.record(linear, false, false, 41.0, 1.0);
    player.record(linear, true, false, 18.5, 2.0);
    player.record(projectile, false, true, 90.0, 3.0);

    let saved = player.to_json();
    let loaded = PlayerModel::from_json(&saved, &graph).unwrap();

    assert_eq!(saved, loaded.to_json());
    for index in 0..graph.len() {
        assert!(
            (player.mastery(index, 30.0) - loaded.mastery(index, 30.0)).abs() <= 1e-6,
            "mastery differs for concept {index}"
        );
        assert_eq!(player.attempts(index), loaded.attempts(index));
        assert_eq!(player.successes(index), loaded.successes(index));
        assert_eq!(player.hints_used(index), loaded.hints_used(index));
    }
    assert!((player.frustration - loaded.frustration).abs() <= 1e-6);
    assert!((player.engagement - loaded.engagement).abs() <= 1e-6);
    assert_eq!(player.recent_outcomes(), loaded.recent_outcomes());
}

#[test]
fn correct_answers_raise_knowledge_and_wrong_ones_lower_it() {
    let graph = graph();
    let add = concept(&graph, "math.arith.add");
    let mut player = PlayerModel::new(&graph);
    let start = player.p_known(add);
    player.record(add, true, false, 4.0, 0.0);
    let after_success = player.p_known(add);
    assert!(after_success > start);
    player.record(add, false, false, 4.0, 1.0);
    assert!(player.p_known(add) < after_success);
    assert_eq!(player.attempts(add), 2);
    assert_eq!(player.successes(add), 1);
}

#[test]
fn hinted_success_teaches_less_than_a_clean_one() {
    let graph = graph();
    let add = concept(&graph, "math.arith.add");
    let mut clean = PlayerModel::new(&graph);
    let mut hinted = PlayerModel::new(&graph);
    clean.record(add, true, false, 5.0, 0.0);
    hinted.record(add, true, true, 5.0, 0.0);
    assert!(hinted.p_known(add) > PlayerModel::new(&graph).p_known(add));
    assert!(hinted.p_known(add) < clean.p_known(add));
    assert_eq!(hinted.hints_used(add), 1);
}

#[test]
fn mastery_decays_between_reviews() {
    let graph = graph();
    let add = concept(&graph, "math.arith.add");
    let mut player = PlayerModel::new(&graph);
    player.record(add, true, false, 4.0, 0.0);
    let fresh = player.mastery(add, 0.0);
    let later = player.mastery(add, 60.0);
    assert!(later < fresh);
    assert!(later > 0.0);
}

#[test]
fn recent_history_keeps_only_the_last_thirty_two_outcomes() {
    let graph = graph();
    let add = concept(&graph, "math.arith.add");
    let mut player = PlayerModel::new(&graph);
    for step in 0..40 {
        player.record(add, step % 2 == 0, false, 1.0, step as f32);
    }
    let recent = player.recent_outcomes();
    assert_eq!(recent.len(), RECENT_CAPACITY);
    assert_eq!(recent.first().unwrap().response_secs, 1.0);
    let last = recent.last().unwrap();
    assert_eq!(last.concept, add);
    assert!(!last.correct);
    assert_eq!(last.response_secs, 1.0);
}

#[test]
fn full_ring_round_trips() {
    let graph = graph();
    let add = concept(&graph, "math.arith.add");
    let mut player = PlayerModel::new(&graph);
    for step in 0..40 {
        player.record(add, step % 2 == 0, step % 3 == 0, 2.5, step as f32);
    }
    let saved = player.to_json();
    let loaded = PlayerModel::from_json(&saved, &graph).unwrap();
    assert_eq!(saved, loaded.to_json());
    assert_eq!(player.recent_outcomes(), loaded.recent_outcomes());
}

#[test]
fn rejects_saves_that_do_not_match_the_graph() {
    let graph = graph();
    let empty =
        "{\"version\":1,\"concepts\":[],\"frustration\":0,\"engagement\":0.5,\"recent\":[]}";
    assert!(matches!(
        PlayerModel::from_json(empty, &graph),
        Err(PlayerError::Shape(_))
    ));
    assert!(matches!(
        PlayerModel::from_json("{", &graph),
        Err(PlayerError::Json(_))
    ));
}

#[test]
fn ignores_out_of_range_concepts() {
    let graph = graph();
    let mut player = PlayerModel::new(&graph);
    player.record(graph.len() + 10, true, false, 1.0, 0.0);
    assert!(player.recent_outcomes().is_empty());
    assert_eq!(player.attempts(0), 0);
}
