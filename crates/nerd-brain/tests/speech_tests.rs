//! Integration tests for the speech pipeline: grammar, policy, ranker, sampling.

use std::collections::HashSet;

use nerd_brain::speech::{
    max_similarity, rank_features, similarity, Act, Candidate, Grammar, SpeechContext, SpeechError,
    SpeechIntent, SpeechNet, Tone, Topic, MAX_LINE, RANK_IN,
};
use nerd_brain::Rng;

const GRAMMAR: &str = include_str!("../../../content/dialogue/grammar.json");
const CAST: &str = include_str!("../../../content/dialogue/cast.json");

fn real_grammar() -> Grammar {
    Grammar::from_json_files(&[GRAMMAR, CAST]).expect("the shipped dialogue grammar parses")
}

fn intent(act: Act) -> SpeechIntent {
    SpeechIntent {
        act,
        topic: Topic::General,
        tone: Tone::Warm,
    }
}

/// One act list per act, every line spoken by `voice`.
fn solo_grammar(voice: &str) -> String {
    let mut out = String::from("{");
    for (i, act) in Act::ALL.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "\"{}\":[{{\"text\":\"Only {voice} says this.\",\"tags\":[\"{voice}\",\"warm\",\"general\"],\"weight\":1}}]",
            act.as_str()
        ));
    }
    out.push('}');
    out
}

#[test]
fn shipped_grammar_has_every_act_and_its_slots() {
    let grammar = real_grammar();
    for act in Act::ALL {
        assert!(
            grammar.act_len(act) > 0,
            "act '{}' has no templates",
            act.as_str()
        );
    }
    assert!(
        grammar.template_count() > 100,
        "{}",
        grammar.template_count()
    );
    let slots: Vec<&str> = grammar.slot_names().collect();
    for expected in ["weather_obs", "zone_ref", "creature_obs", "floor_remark"] {
        assert!(slots.contains(&expected), "missing slot {expected}");
    }
    for act in Act::ALL {
        for template in grammar.act_templates(act) {
            assert!(
                template.text.chars().count() <= MAX_LINE,
                "{}: {} chars",
                template.text,
                template.text.chars().count()
            );
        }
    }
}

#[test]
fn expansion_fills_every_slot_and_respects_limits() {
    let grammar = real_grammar();
    let mut rng = Rng::new(11);
    for act in Act::ALL {
        let candidates = grammar.expand(intent(act), "resident", &mut rng).unwrap();
        assert!(
            !candidates.is_empty(),
            "act '{}' expanded empty",
            act.as_str()
        );
        for candidate in &candidates {
            assert!(!candidate.text.contains('{'), "{}", candidate.text);
            assert!(!candidate.text.contains('}'), "{}", candidate.text);
            assert!(!candidate.text.trim().is_empty());
            assert!(candidate.length <= MAX_LINE);
            assert_eq!(candidate.length, candidate.text.chars().count());
            assert_eq!(candidate.act, act);
        }
    }
}

#[test]
fn expansion_keeps_the_speaker_voice() {
    let grammar = real_grammar();
    let mut rng = Rng::new(3);
    let candidates = grammar
        .expand(intent(Act::Explain), "gauss", &mut rng)
        .unwrap();
    assert!(!candidates.is_empty());
    for candidate in &candidates {
        assert!(
            candidate.voice == "gauss" || candidate.voice == "resident",
            "gauss got a line voiced by {}",
            candidate.voice
        );
    }
    // A speaker absent from the grammar gets resident lines only, and an unknown
    // name is still allowed because `resident` lines are for anyone.
    let stranger = grammar
        .expand(intent(Act::Hint), "nobody", &mut rng)
        .unwrap();
    assert!(stranger.iter().all(|c| c.voice == "resident"));
}

#[test]
fn expansion_is_deterministic_and_varied() {
    let grammar = real_grammar();
    let mut a = Rng::new(42);
    let mut b = Rng::new(42);
    let first = grammar
        .expand(intent(Act::Greet), "resident", &mut a)
        .unwrap();
    let second = grammar
        .expand(intent(Act::Greet), "resident", &mut b)
        .unwrap();
    assert_eq!(first, second, "same seed must give the same candidates");

    let mut seen = HashSet::new();
    for seed in 0..300u64 {
        let mut rng = Rng::new(seed);
        for candidate in grammar
            .expand(intent(Act::Greet), "resident", &mut rng)
            .unwrap()
        {
            seen.insert(candidate.text);
        }
    }
    assert!(
        seen.len() >= 8,
        "only {} distinct greetings over 300 seeds",
        seen.len()
    );
}

#[test]
fn policy_is_deterministic_and_reaches_every_act() {
    let mut a = SpeechNet::new(7);
    let mut b = SpeechNet::new(7);
    let context = SpeechContext::default();
    let mut rng_a = Rng::new(5);
    let mut rng_b = Rng::new(5);
    assert_eq!(
        a.intent(&context, 1.0, &mut rng_a),
        b.intent(&context, 1.0, &mut rng_b)
    );

    let mut acts = HashSet::new();
    let mut rng = Rng::new(9);
    for _ in 0..400 {
        acts.insert(a.intent(&context, 1.0, &mut rng).act);
        if acts.len() == Act::ALL.len() {
            break;
        }
    }
    assert_eq!(acts.len(), Act::ALL.len(), "policy never picked {acts:?}");

    let greedy = a.intent(&context, 0.0, &mut Rng::new(1));
    let again = a.intent(&context, 0.0, &mut Rng::new(2));
    assert_eq!(greedy, again, "temperature 0 must be deterministic");
}

#[test]
fn ranker_features_are_bounded_and_reward_novelty() {
    let candidate = Candidate {
        text: "Snow is collecting on the railings.".to_string(),
        act: Act::Greet,
        speaker: "resident".to_string(),
        voice: "resident".to_string(),
        tone: Some(Tone::Curious),
        topic: Some(Topic::Weather),
        weight: 2.0,
        length: 37,
    };
    let features = rank_features(
        &candidate,
        SpeechIntent {
            act: Act::Greet,
            topic: Topic::Weather,
            tone: Tone::Curious,
        },
        Some(Act::Worry),
        &[],
    );
    assert_eq!(features.len(), RANK_IN);
    assert!(
        features.iter().all(|v| (0.0..=1.0).contains(v)),
        "{features:?}"
    );
    assert_eq!(features[1], 1.0, "tone match");
    assert_eq!(features[2], 1.0, "topic match");
    assert_eq!(features[5], 1.0, "nothing recent is fully novel");

    let repeated = rank_features(
        &candidate,
        SpeechIntent::default(),
        None,
        &[&candidate.text],
    );
    assert_eq!(repeated[5], 0.0, "an exact repeat has no novelty");
    assert_eq!(repeated[6], 0.0);

    assert_eq!(similarity("abc", "abc"), 1.0);
    assert_eq!(max_similarity("abc", &[]), 0.0);
}

#[test]
fn respond_is_deterministic_and_never_repeats_recent_lines() {
    let grammar = real_grammar();
    let context = SpeechContext::default();
    let mut a = SpeechNet::new(21);
    let mut b = SpeechNet::new(21);
    let mut rng_a = Rng::new(77);
    let mut rng_b = Rng::new(77);
    let first = a
        .respond(&grammar, "amara", &context, 1.0, &[], &mut rng_a)
        .unwrap()
        .expect("amara can talk");
    let second = b
        .respond(&grammar, "amara", &context, 1.0, &[], &mut rng_b)
        .unwrap()
        .expect("amara can talk");
    assert_eq!(first, second);
    assert!(first.probability > 0.0 && first.probability <= 1.0);
    assert!(!first.text.contains('{'));
    assert!(first.text.chars().count() <= MAX_LINE);

    let mut said = Vec::new();
    for _ in 0..12 {
        let recent: Vec<&str> = said.iter().map(|s: &String| s.as_str()).collect();
        if let Some(line) = a
            .respond(&grammar, "amara", &context, 0.3, &recent, &mut rng_a)
            .unwrap()
        {
            assert!(
                !said.contains(&line.text),
                "repeated a line already said: {}",
                line.text
            );
            said.push(line.text);
        }
    }
    assert!(said.len() >= 2, "amara said only {}", said.len());
}

#[test]
fn respond_returns_none_for_a_speaker_with_no_lines() {
    let grammar = Grammar::parse(&solo_grammar("amara")).unwrap();
    let mut net = SpeechNet::new(1);
    let mut rng = Rng::new(1);
    let said = net
        .respond(
            &grammar,
            "mika",
            &SpeechContext::default(),
            1.0,
            &[],
            &mut rng,
        )
        .unwrap();
    assert!(said.is_none());
    match net.respond(
        &grammar,
        "  ",
        &SpeechContext::default(),
        1.0,
        &[],
        &mut rng,
    ) {
        Err(SpeechError::BadSpeaker) => {}
        other => panic!("expected BadSpeaker, got {other:?}"),
    }
}

#[test]
fn blobs_round_trip_and_reject_a_wrong_shape() {
    let net = SpeechNet::new(33);
    let (policy, ranker) = net.to_blobs();

    let mut loaded = SpeechNet::from_blobs(&policy, &ranker).unwrap();
    let mut original = SpeechNet::new(33);
    let context = SpeechContext::default();
    assert_eq!(
        original.act_probabilities(&context, 1.0),
        loaded.act_probabilities(&context, 1.0)
    );
    let grammar = real_grammar();
    assert_eq!(
        original
            .respond(&grammar, "resident", &context, 1.0, &[], &mut Rng::new(4))
            .unwrap(),
        loaded
            .respond(&grammar, "resident", &context, 1.0, &[], &mut Rng::new(4))
            .unwrap()
    );

    // A steering-shaped blob is not a speech net.
    let mut rng = Rng::new(2);
    let steer = nerd_brain::Mlp::new(
        &[16, 12, 8, 4],
        &[
            nerd_brain::Activation::Tanh,
            nerd_brain::Activation::Tanh,
            nerd_brain::Activation::Tanh,
        ],
        &mut rng,
    );
    match SpeechNet::from_blobs(&steer.to_blob(), &ranker) {
        Err(SpeechError::Blob(nerd_brain::BlobError::Shape)) => {}
        other => panic!("expected a shape error, got {other:?}"),
    }
    match SpeechNet::from_blobs(&[1, 2, 3], &ranker) {
        Err(SpeechError::Blob(_)) => {}
        other => panic!("expected a blob error, got {other:?}"),
    }
}

#[test]
fn grammar_rejects_bad_input_and_names_the_fault() {
    match Grammar::parse("{\"greet\":[]}") {
        Err(SpeechError::EmptyAct { .. }) => {}
        other => panic!("expected EmptyAct, got {other:?}"),
    }
    let mut missing_act =
        String::from("{\"greet\":[{\"text\":\"{ghost}\",\"tags\":[\"resident\"]}]");
    for act in &Act::ALL[1..] {
        missing_act.push_str(&format!(
            ",\"{}\":[{{\"text\":\"x\",\"tags\":[\"resident\"]}}]",
            act.as_str()
        ));
    }
    missing_act.push('}');
    match Grammar::parse(&missing_act) {
        Err(SpeechError::UnknownSymbol { symbol }) => assert_eq!(symbol, "ghost"),
        other => panic!("expected UnknownSymbol, got {other:?}"),
    }
    let too_long = "x".repeat(MAX_LINE + 1);
    assert!(matches!(
        Grammar::parse(&format!("{{\"greet\":[{{\"text\":\"{too_long}\"}}]}}")),
        Err(SpeechError::LineTooLong { .. })
    ));
    assert!(matches!(
        Grammar::parse("[1,2]"),
        Err(SpeechError::Json { .. })
    ));
    assert!(matches!(
        Grammar::parse("{\"greet\":[{\"tags\":[]}]}"),
        Err(SpeechError::BadTemplate { .. })
    ));
}

#[test]
fn merged_grammars_accumulate_and_expand_any_speaker() {
    // Slot definitions may come after the templates that use them.
    let file_a =
        "{\"greet\":[{\"text\":\"Hello {who}.\",\"tags\":[\"resident\",\"warm\",\"general\"]}],\
\"explain\":[{\"text\":\"e\",\"tags\":[\"resident\"]}],\
\"ask\":[{\"text\":\"a\",\"tags\":[\"resident\"]}],\
\"joke\":[{\"text\":\"j\",\"tags\":[\"resident\"]}],\
\"hint\":[{\"text\":\"h\",\"tags\":[\"resident\"]}],\
\"gossip\":[{\"text\":\"g\",\"tags\":[\"resident\"]}],\
\"worry\":[{\"text\":\"w\",\"tags\":[\"resident\"]}],\
\"farewell\":[{\"text\":\"f\",\"tags\":[\"resident\"]}]}";
    let file_b =
        "{\"greet\":[{\"text\":\"Hi {who}.\",\"tags\":[\"mika\",\"excited\",\"general\"]}],\
\"who\":[{\"text\":\"traveller\",\"tags\":[\"resident\"]}]}";
    let grammar = Grammar::from_json_files(&[file_a, file_b]).unwrap();
    assert_eq!(grammar.act_len(Act::Greet), 2);
    assert!(grammar.template_count() > 0);
    let mut rng = Rng::new(8);
    let candidates = grammar
        .expand(intent(Act::Greet), "mika", &mut rng)
        .unwrap();
    assert_eq!(candidates.len(), 2);
    for candidate in candidates {
        assert!(candidate.text.ends_with("traveller."), "{}", candidate.text);
    }
    let any = grammar.expand_any("mika", &mut rng).unwrap();
    assert!(!any.is_empty());
}
