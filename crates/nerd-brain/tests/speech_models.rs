//! The shipped speech models (`models/speech_*.nnw`) against the runtime and the
//! shipped dialogue grammar.
//!
//! The teacher rules live in `nerd-train` (it depends on this crate, so this
//! test cannot depend on it); the file is included by path, so the model is
//! judged by the very rules that trained it.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use nerd_brain::speech::{Grammar, SpeechNet, MAX_LINE};
use nerd_brain::{argmax, Rng};

#[allow(dead_code)]
#[path = "../../nerd-train/src/teacher.rs"]
mod teacher;

const POLICY_BLOB: &[u8] = include_bytes!("../models/speech_policy.nnw");
const RANK_BLOB: &[u8] = include_bytes!("../models/speech_rank.nnw");

fn shipped_net() -> SpeechNet {
    SpeechNet::from_blobs(POLICY_BLOB, RANK_BLOB).expect("the shipped speech models load")
}

fn dialogue_file(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../content/dialogue")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn shipped_grammar() -> Grammar {
    let grammar = dialogue_file("grammar.json");
    let cast = dialogue_file("cast.json");
    Grammar::from_json_files(&[&grammar, &cast]).expect("the shipped dialogue grammar parses")
}

#[test]
fn shipped_models_load_and_survive_a_round_trip() {
    let net = shipped_net();
    let (policy, ranker) = net.to_blobs();
    assert_eq!(policy, POLICY_BLOB);
    assert_eq!(ranker, RANK_BLOB);
}

#[test]
fn shipped_models_choose_the_same_intent_for_the_same_seed() {
    let mut rng = Rng::new(4242);
    let contexts: Vec<_> = (0..50).map(|_| teacher::sample_context(&mut rng)).collect();
    let run = |seed: u64| {
        let mut net = shipped_net();
        let mut rng = Rng::new(seed);
        contexts
            .iter()
            .map(|context| net.intent(context, 1.0, &mut rng))
            .collect::<Vec<_>>()
    };
    assert_eq!(run(9), run(9));
}

#[test]
fn shipped_policy_agrees_with_the_teacher_on_fresh_contexts() {
    let mut net = shipped_net();
    let mut rng = Rng::new(0xFEED_5EED);
    let total = 500;
    let hits = (0..total)
        .filter(|_| {
            let context = teacher::sample_context(&mut rng);
            let chosen = argmax(&net.act_probabilities(&context, 1.0));
            chosen == teacher::teacher_act(&context) as usize
        })
        .count();
    let share = hits as f32 / total as f32;
    println!("policy act agreement {hits}/{total}");
    assert!(share >= 0.80, "act agreement {hits}/{total} = {share:.3}");
}

#[test]
fn shipped_ranker_picks_the_teachers_candidate() {
    let mut net = shipped_net();
    let mut rng = Rng::new(0xC0DE_5EED);
    let total = 500;
    let hits = (0..total)
        .filter(|_| {
            let group = teacher::sample_rank_group(&mut rng);
            let scores: Vec<f32> = group.features.iter().map(|f| net.score(f)).collect();
            argmax(&scores) == group.best()
        })
        .count();
    let share = hits as f32 / total as f32;
    println!("ranker agreement {hits}/{total}");
    assert!(
        share >= 0.80,
        "ranker agreement {hits}/{total} = {share:.3}"
    );
}

#[test]
fn a_real_speaker_talks_in_varied_clean_lines() {
    let grammar = shipped_grammar();
    let mut net = shipped_net();
    let mut rng = Rng::new(77);
    let mut lines = HashSet::new();
    for _ in 0..100 {
        let context = teacher::sample_context(&mut rng);
        let spoken = net
            .respond(&grammar, "kenji", &context, 1.0, &[], &mut rng)
            .expect("the grammar expands")
            .expect("kenji always has a line to say");
        assert!(
            spoken.text.chars().count() <= MAX_LINE.min(140),
            "too long: {}",
            spoken.text
        );
        assert!(
            !spoken.text.contains('{') && !spoken.text.contains('}'),
            "unfilled slot: {}",
            spoken.text
        );
        lines.insert(spoken.text);
    }
    println!("distinct lines {}", lines.len());
    assert!(lines.len() >= 20, "only {} distinct lines", lines.len());
}
