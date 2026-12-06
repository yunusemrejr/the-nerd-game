//! Every Margin-opening encounter in the shipped content can be solved.
//!
//! The Margin runtime builds its puzzle from the encounter's goal and
//! difficulty plus the offer seed (`generate_puzzle`); the encounter's `params`
//! are not read, so seeds stand in for the parameter range here. For each
//! encounter and several seeds the reference solution must be accepted both as
//! a curve and as a sampled stroke that goes through the fitter, the way a
//! drawn stroke does.

use nerd_game::content::Content;
use nerd_game::director::EncounterKind;
use nerd_margin::{generate_puzzle, MarginState};

const SEEDS: [u64; 12] = [0, 1, 2, 3, 5, 8, 13, 21, 34, 55, 89, 2026];

#[test]
fn every_margin_encounter_has_an_accepted_reference_solution() {
    let content = Content::load().expect("content");
    let mut checked = 0;
    let mut failures = Vec::new();
    for encounter in &content.encounters {
        if !matches!(
            encounter.kind,
            EncounterKind::Margin | EncounterKind::Creature
        ) {
            continue;
        }
        for seed in SEEDS {
            let label = format!("{} goal {} seed {seed}", encounter.id, encounter.goal);
            let Some(puzzle) = generate_puzzle(&encounter.goal, seed, encounter.difficulty) else {
                failures.push(format!("{label}: no puzzle for this goal"));
                break;
            };
            checked += 1;
            if !puzzle.evaluate_curve(&puzzle.sample_solution()).solved {
                failures.push(format!("{label}: reference curve rejected"));
                continue;
            }
            let stroke = puzzle.sample_solution().sample_points(100);
            let mut state = MarginState::new(puzzle);
            if !state.add_stroke(&stroke) {
                failures.push(format!("{label}: reference stroke not fitted"));
            } else if !state.submit().is_some_and(|result| result.solved) {
                failures.push(format!("{label}: reference stroke rejected after fitting"));
            }
        }
    }
    assert!(checked > 0, "no margin encounter was checked");
    assert!(failures.is_empty(), "unsolvable:\n{}", failures.join("\n"));
}
