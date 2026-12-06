//! The trained net really picks the concepts the director offers.
//!
//! Every test drives the public director with real content: 300 consecutive
//! offers, no stalls, onboarding untouched, balanced fields, enough distinct
//! concepts, seed determinism, and a corrupt blob falling back to the rule
//! policy. One test times the offer path and prints the measured mean.

use std::time::Instant;

use nerd_game::director::{Director, ONBOARDING_ACTIONS};
use nerd_game::net_selector::NetSelector;
use nerd_game::Content;

const SEED: u64 = 2026;

fn run(seed: u64) -> (Vec<usize>, [u32; 3]) {
    let content = Content::load().expect("real content loads");
    let catalog = content;
    let mut director = Director::from_content(&catalog, seed);
    let mut concepts = Vec::with_capacity(300);
    let mut counts = [0u32; 3];
    for step in 0..300 {
        let offer = director.next_offer(&catalog).expect("offer");
        assert!(offer.concept < director.graph().len());
        if let Some(action) = ONBOARDING_ACTIONS.get(step) {
            assert_eq!(offer.reason, nerd_game::director::OfferReason::Onboarding);
            assert_eq!(&offer.title, action);
        }
        concepts.push(offer.concept);
        let field = director.graph().concept(offer.concept).unwrap().field;
        counts[field.index()] += 1;
        let success = step % 10 != 0;
        director.record(offer.concept, success, false, 3.0);
        director.set_day(director.day() + 0.3);
    }
    assert_eq!(director.offers_made(), 300);
    (concepts, counts)
}

#[test]
fn three_hundred_net_offers_are_stable_and_balanced() {
    let (concepts, counts) = run(SEED);
    for pair in concepts.windows(2) {
        assert_ne!(pair[0], pair[1], "the net repeated a concept in a row");
    }
    let total: u32 = counts.iter().sum();
    assert_eq!(total, 300);
    for (field, count) in counts.iter().enumerate() {
        let share = *count as f32 / total as f32;
        assert!(
            (0.2..=0.47).contains(&share),
            "field {field} served {count} of {total} ({share})"
        );
    }
    let distinct = concepts
        .iter()
        .collect::<std::collections::HashSet<_>>()
        .len();
    assert!(distinct >= 60, "only {distinct} distinct concepts");
    println!(
        "field shares math {:.3} physics {:.3} cs {:.3}, {distinct} distinct concepts",
        counts[0] as f32 / total as f32,
        counts[1] as f32 / total as f32,
        counts[2] as f32 / total as f32
    );
}

#[test]
fn net_is_deterministic_and_seed_changes_the_order() {
    let (first, _) = run(SEED);
    let (second, _) = run(SEED);
    let (other, _) = run(SEED + 1);
    assert_eq!(first, second, "same seed must replay the same offers");
    assert_ne!(first, other, "another seed must give another order");
}

#[test]
fn corrupt_blob_falls_back_to_the_rule_selector() {
    let content = Content::load().expect("real content loads");
    let catalog = content;
    let selector = NetSelector::with_blob(SEED, b"not a trained network");
    assert!(!selector.is_net_loaded());
    let mut director = Director::with_selector(
        catalog.graph.clone(),
        nerd_tutor::player::PlayerModel::new(&catalog.graph),
        SEED,
        Box::new(selector),
    );
    for step in 0..50 {
        let offer = director.next_offer(&catalog).expect("rule fallback offer");
        assert!(offer.concept < director.graph().len());
        director.record(offer.concept, step % 5 != 0, false, 3.0);
    }
    assert_eq!(director.offers_made(), 50);
}

#[test]
fn mean_offer_time_is_under_two_milliseconds() {
    let content = Content::load().expect("real content loads");
    let catalog = content;
    let mut director = Director::from_content(&catalog, SEED);
    let mut durations = Vec::with_capacity(300);
    for step in 0..300 {
        let started = Instant::now();
        let offer = director.next_offer(&catalog).expect("offer");
        durations.push(started.elapsed().as_secs_f64() * 1e6);
        director.record(offer.concept, step % 10 != 0, false, 3.0);
        director.set_day(director.day() + 0.3);
    }
    let mean = durations.iter().sum::<f64>() / durations.len() as f64;
    println!(
        "mean offer time: {mean:.1} µs over {} offers",
        durations.len()
    );
    assert!(mean < 2000.0, "mean offer time {mean} µs exceeded 2 ms");
}

#[test]
fn onboarding_stays_in_landing_cove() {
    let content = Content::load().expect("real content loads");
    let catalog = content;
    let mut director = Director::from_content(&catalog, SEED);
    for action in ONBOARDING_ACTIONS {
        let offer = director.next_offer(&catalog).expect("onboarding offer");
        assert_eq!(&offer.title, action);
        let concept = director.graph().concept(offer.concept).unwrap();
        assert!(concept.tier <= 1);
        assert_eq!(catalog.concept_zone(offer.concept), Some(0));
    }
}
