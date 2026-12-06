//! Checks the real embedded curriculum and the director that serves it.
//!
//! These run against `content/` as it is in the repository, so a broken link
//! introduced by any content writer fails here before it reaches the game.

use nerd_game::content::{Content, Encounter, EurekaCard, Param};
use nerd_game::director::Director;
use nerd_math::Pcg32;

fn content() -> Content {
    Content::load().unwrap_or_else(|error| panic!("content: {error}"))
}

#[test]
fn real_content_has_concepts_and_cards_for_every_concept() {
    let content = content();
    assert!(
        content.graph.len() >= 190,
        "only {} concepts",
        content.graph.len()
    );
    assert!(
        content.eureka.len() >= 190,
        "only {} eureka cards",
        content.eureka.len()
    );
    assert!(content.grammar.template_count() > 0);
    assert!(!content.cast.is_empty(), "no cast lines were read");

    for concept in content.graph.concepts() {
        let card = content
            .eureka_for_concept(&concept.id)
            .unwrap_or_else(|| panic!("concept {} has no card", concept.id));
        assert_eq!(card.id, concept.eureka, "concept {} card id", concept.id);
        assert_eq!(
            card.concept, concept.id,
            "card {} names the wrong concept",
            card.id
        );
        assert_eq!(card.field, concept.field, "card {} field", card.id);
    }
}

#[test]
fn encounter_links_are_valid() {
    let content = content();
    let teaching: Vec<&Encounter> = content.encounters.iter().collect();
    assert_eq!(teaching.len(), content.encounters.len());

    for encounter in &content.encounters {
        assert!(
            content.concept_index(&encounter.teaches).is_some(),
            "encounter {} teaches unknown concept {}",
            encounter.id,
            encounter.teaches
        );
        for reinforce in &encounter.reinforces {
            assert!(
                content.concept_index(reinforce).is_some(),
                "encounter {} reinforces unknown concept {reinforce}",
                encounter.id
            );
        }
    }

    for concept in content.graph.concepts() {
        for teacher in &concept.teachers {
            if let Some(encounter) = content.encounters.iter().find(|item| &item.id == teacher) {
                assert_eq!(
                    encounter.teaches, concept.id,
                    "encounter {teacher} is a teacher of {} but teaches {}",
                    concept.id, encounter.teaches
                );
            }
        }
    }
}

#[test]
fn every_concept_can_be_offered_with_an_encounter() {
    let content = content();
    for concept in content.graph.concepts() {
        let encounter = content.encounter_for_concept(&concept.id);
        assert_eq!(encounter.teaches, concept.id);
        if content.encounters_for_concept(&concept.id).next().is_none() {
            assert_eq!(encounter.kind.as_str(), "discovery");
            assert_eq!(encounter.id, format!("fallback.discovery.{}", concept.id));
            assert!(!encounter.setup.is_empty());
        }
    }
}

#[test]
fn card_and_encounter_text_has_no_control_characters() {
    let content = content();
    for card in &content.eureka {
        check_card(card);
    }
    for encounter in &content.encounters {
        check_encounter(encounter);
    }
}

#[test]
fn cast_members_and_grammar_are_present() {
    let content = content();
    for name in [
        "mika", "dara", "gauss", "amara", "kenji", "leyla", "sofia", "tobias",
    ] {
        let member = content
            .cast_member(name)
            .unwrap_or_else(|| panic!("cast member {name} is missing"));
        assert!(!member.lines.is_empty(), "cast member {name} has no lines");
        assert!(member.lines.iter().all(|line| !line.act.is_empty()));
    }
}

#[test]
fn every_encounter_parses_and_params_keep_their_shapes() {
    let content = content();
    assert!(!content.encounters.is_empty(), "no encounter was parsed");
    let (mut numbers, mut ranges, mut lists, mut points, mut empty) =
        (0u32, 0u32, 0u32, 0u32, 0u32);
    for encounter in &content.encounters {
        for (name, param) in &encounter.params {
            assert!(
                !name.is_empty(),
                "encounter {} has an unnamed parameter",
                encounter.id
            );
            match param {
                Param::Number(value) => {
                    assert!(value.is_finite(), "encounter {} param {name}", encounter.id);
                    numbers += 1;
                }
                Param::Range(low, high) => {
                    assert!(
                        low.is_finite() && high.is_finite(),
                        "encounter {} param {name}",
                        encounter.id
                    );
                    ranges += 1;
                }
                Param::Numbers(values) => {
                    assert!(
                        !values.is_empty() && values.iter().all(|value| value.is_finite()),
                        "encounter {} param {name}",
                        encounter.id
                    );
                    lists += 1;
                }
                Param::Points(values) => {
                    assert!(
                        !values.is_empty()
                            && values.iter().all(|[x, y]| x.is_finite() && y.is_finite()),
                        "encounter {} param {name}",
                        encounter.id
                    );
                    points += 1;
                }
                Param::Empty => empty += 1,
            }
        }
    }
    let total: u32 = content
        .encounters
        .iter()
        .map(|encounter| encounter.params.len() as u32)
        .sum();
    assert_eq!(numbers + ranges + lists + points + empty, total);
    assert!(
        points > 0,
        "no encounter has waypoints: {numbers} numbers, {ranges} ranges, {lists} lists, {empty} empty"
    );
}

#[test]
fn director_serves_three_hundred_offers_over_real_content() {
    let content = content();
    let mut director = Director::from_content(&content, 2026);
    let mut rng = Pcg32::new(2026, 0xD1EC);
    let mut fields = [0u32; 3];
    let mut last: Option<usize> = None;

    for step in 0..300 {
        let offer = director
            .next_offer(&content)
            .unwrap_or_else(|| panic!("no offer at step {step}"));
        assert!(offer.concept < content.graph.len());
        if let Some(previous) = last {
            assert_ne!(
                previous, offer.concept,
                "the same concept was offered twice in a row at step {step}"
            );
        }
        last = Some(offer.concept);

        let field = content.graph.concept(offer.concept).unwrap().field;
        fields[field.index()] += 1;

        let rate = rng.range(0.35, 0.95);
        let correct = rng.chance(rate);
        let hinted = rng.chance(0.1);
        director.record(offer.concept, correct, hinted, 4.0);
        if step % 2 == 0 {
            director.set_day(director.day() + 0.25);
        }
    }

    assert_eq!(director.offers_made(), 300);
    let total: u32 = fields.iter().sum();
    assert_eq!(total, 300);
    for (field, count) in fields.iter().enumerate() {
        let share = *count as f32 / total as f32;
        assert!(
            (0.20..=0.47).contains(&share),
            "field {field} served {count} of {total} offers ({share:.3})"
        );
    }
}

fn check_card(card: &EurekaCard) {
    for text in [
        card.id.as_str(),
        card.concept.as_str(),
        card.title.as_str(),
        card.scene.as_str(),
        card.intuition.as_str(),
        card.formal.as_str(),
        card.worked.as_str(),
        card.deeper.as_str(),
        card.mistake.as_str(),
    ] {
        assert!(
            !text.chars().any(char::is_control),
            "card {} holds a control character",
            card.id
        );
    }
    for term in &card.terms {
        assert!(
            !term.word.chars().any(char::is_control) && !term.meaning.chars().any(char::is_control),
            "card {} term holds a control character",
            card.id
        );
    }
    for next in &card.next {
        assert!(
            !next.chars().any(char::is_control),
            "card {} next id holds a control character",
            card.id
        );
    }
}

fn check_encounter(encounter: &Encounter) {
    let mut texts = vec![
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
    for text in texts {
        assert!(
            !text.chars().any(char::is_control),
            "encounter {} holds a control character",
            encounter.id
        );
    }
}
