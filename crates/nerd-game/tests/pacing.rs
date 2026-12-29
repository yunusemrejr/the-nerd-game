//! How a long game unfolds: a simulated player takes 300 offers from the real
//! curriculum, a tenth of a day each, and the sequence has to make sense.

use std::collections::HashSet;

use nerd_game::content::Content;
use nerd_game::director::{Director, OfferReason, UNLOCK_MASTERY, ZONE_STAY};
use nerd_math::Pcg32;

const OFFERS: usize = 300;
const DAYS_PER_OFFER: f32 = 0.1;

struct Game {
    concepts_at: Vec<usize>,
    tier_at: Vec<u8>,
    reviews: usize,
    zone_changes: usize,
    encounters: usize,
}

fn play(content: &Content, seed: u64, success: f32) -> Game {
    let mut director = Director::from_content(content, seed);
    let mut rng = Pcg32::new(seed, 5);
    let (mut concepts, mut encounters) = (HashSet::new(), HashSet::new());
    let mut game = Game {
        concepts_at: Vec::new(),
        tier_at: Vec::new(),
        reviews: 0,
        zone_changes: 0,
        encounters: 0,
    };
    let mut zone = None;
    let mut since_review = 0;
    for step in 0..OFFERS {
        let known = director.model().clone();
        let offer = director
            .next_offer(content)
            .unwrap_or_else(|| panic!("nothing on offer at step {step}"));
        match offer.reason {
            OfferReason::Review => {
                // Only when nothing new is left may reviews follow each other.
                assert!(
                    since_review >= 2 || concepts.len() > 150,
                    "two reviews too close at step {step}"
                );
                since_review = 0;
                game.reviews += 1;
            }
            _ => since_review += 1,
        }
        if offer.reason == OfferReason::NewConcept && concepts.len() < 100 {
            assert!(
                known.p_known(offer.concept) <= UNLOCK_MASTERY,
                "step {step} asks for something just shown to be known"
            );
        }
        concepts.insert(offer.concept);
        encounters.insert(offer.encounter.id.clone());
        let next = content.concept_zone(offer.concept);
        game.zone_changes += usize::from(next != zone);
        zone = next;
        director.set_player_zone(next.unwrap_or(0));
        director.record(offer.concept, rng.next_f32() < success, false, 60.0);
        director.set_day(director.day() + DAYS_PER_OFFER);
        game.concepts_at.push(concepts.len());
        game.tier_at.push(director.unlocked_tier());
    }
    game.encounters = encounters.len();
    game
}

#[test]
fn a_steady_player_meets_the_whole_curriculum() {
    let content = Content::load().expect("embedded content");
    for seed in [1, 7, 42] {
        let game = play(&content, seed, 1.0);
        assert!(
            game.concepts_at[99] >= 60,
            "{} in 100",
            game.concepts_at[99]
        );
        assert!(
            game.concepts_at[199] >= 125,
            "{} in 200",
            game.concepts_at[199]
        );
        assert!(
            game.concepts_at[299] >= 175,
            "{} in 300",
            game.concepts_at[299]
        );
        // Coming back means a different scene where there is one.
        assert!(
            game.encounters >= game.concepts_at[299] + 20,
            "{} encounters",
            game.encounters
        );
        // The ladder is climbed step by step, not looked at from below.
        assert!(game.tier_at[119] >= 1 && game.tier_at[299] >= 2);
        let share = game.reviews as f32 / OFFERS as f32;
        assert!((0.2..=0.36).contains(&share), "{share} reviews");
    }
}

#[test]
fn a_struggling_player_keeps_moving() {
    let content = Content::load().expect("embedded content");
    for seed in [1, 7, 42] {
        let game = play(&content, seed, 0.6);
        assert!(
            game.concepts_at[99] >= 35,
            "{} in 100",
            game.concepts_at[99]
        );
        assert!(game.concepts_at[299] > game.concepts_at[99] + 10);
    }
}

#[test]
fn offers_stay_in_one_place_for_a_while() {
    let content = Content::load().expect("embedded content");
    for seed in [1, 7, 42] {
        let game = play(&content, seed, 1.0);
        let stay = OFFERS as f32 / game.zone_changes as f32;
        assert!(
            stay > 2.2,
            "{stay:.1} offers for each walk across the island"
        );
        assert!(
            stay <= ZONE_STAY as f32 + 1.0,
            "stuck in one zone: {stay:.1}"
        );
    }
}

#[test]
fn a_long_break_fades_what_was_learned_but_closes_no_doors() {
    let content = Content::load().expect("embedded content");
    let mut director = Director::from_content(&content, 3);
    for _ in 0..40 {
        let offer = director.next_offer(&content).expect("an offer");
        director.record(offer.concept, true, false, 30.0);
        director.set_day(director.day() + DAYS_PER_OFFER);
    }
    let tier = director.unlocked_tier();
    let ladder = director.ladder();
    director.set_day(director.day() + 60.0);
    assert_eq!(
        director.unlocked_tier(),
        tier,
        "the ladder keeps its height"
    );
    assert_eq!(director.ladder(), ladder);
    let reasons: Vec<OfferReason> = (0..6)
        .map(|_| director.next_offer(&content).expect("an offer").reason)
        .collect();
    assert!(reasons.contains(&OfferReason::Review), "{reasons:?}");
    assert!(reasons.contains(&OfferReason::NewConcept), "{reasons:?}");
}

#[test]
fn several_encounters_for_one_concept_take_turns() {
    use nerd_game::director::EncounterCatalog;
    let content = Content::load().expect("embedded content");
    let mut shared = 0;
    for (index, concept) in content.graph.concepts().iter().enumerate() {
        let all: Vec<_> = content.encounters_for_concept(&concept.id).collect();
        for visit in 0..4u32 {
            let offered = content
                .encounter_on_visit(index, visit)
                .expect("every concept has an encounter");
            assert_eq!(offered.id, all[visit as usize % all.len()].id);
            assert_eq!(
                content.encounter_for_offer(&offered, &concept.id).id,
                offered.id
            );
        }
        shared += usize::from(all.len() > 1);
    }
    assert!(shared > 60, "{shared}");
}
