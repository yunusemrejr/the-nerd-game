//! Every authored lab device, on many seeds: it can be solved, it is not solved
//! by standing still or by putting every slider in the middle, and the way to
//! solve it is a small part of what the controls can do.

use std::collections::BTreeMap;

use nerd_game::content::Content;
use nerd_game::device_model::DeviceState;
use nerd_game::encounters::device;
use nerd_game::interact::RuntimeCtx;
use nerd_game::ui::UiBridge;
use nerd_json::{parse, Value};
use nerd_math::DVec3;

const SEEDS: u64 = 24;

/// Every position of every control, in order.
fn positions(state: &DeviceState) -> Vec<(String, Vec<f64>)> {
    state
        .controls()
        .map(|(control, _)| {
            let count = ((control.max - control.min) / control.step).round() as usize;
            let all = (0..=count)
                .map(|step| control.min + step as f64 * control.step)
                .collect();
            (control.id.clone(), all)
        })
        .collect()
}

/// Settings that work, out of all settings; the first one found is left set.
fn solve(state: &mut DeviceState) -> (Option<Vec<(String, f64)>>, u64, u64) {
    let axes = positions(state);
    let mut at = vec![0usize; axes.len()];
    let (mut found, mut works, mut total) = (None, 0u64, 0u64);
    for ((id, all), &index) in axes.iter().zip(&at) {
        state.set(id, all[index]);
    }
    loop {
        total += 1;
        if state.works() {
            works += 1;
            found.get_or_insert_with(|| {
                state
                    .controls()
                    .map(|(control, value)| (control.id.clone(), value))
                    .collect()
            });
        }
        // Count up like an odometer, moving only the controls that change.
        let mut axis = 0;
        loop {
            if axis == axes.len() {
                return (found, works, total);
            }
            at[axis] += 1;
            let turned = at[axis] == axes[axis].1.len();
            if turned {
                at[axis] = 0;
            }
            state.set(&axes[axis].0, axes[axis].1[at[axis]]);
            if !turned {
                break;
            }
            axis += 1;
        }
    }
}

#[test]
fn every_device_has_a_real_answer() {
    let content = Content::load().expect("embedded content");
    let mut broken = Vec::new();
    let mut loose = BTreeMap::new();
    let mut middle = Vec::new();
    let mut count = 0;
    for encounter in &content.encounters {
        let Some(model) = &encounter.device else {
            continue;
        };
        count += 1;
        for seed in 0..SEEDS {
            let name = format!("{} (seed {seed})", encounter.id);
            let mut state = model.start(seed);
            if state.works() {
                broken.push(format!("{name} is solved before it is touched"));
            }
            assert!(!state.brief().contains(['{', '}']), "{name}");
            // The bench that asks to try every setting is about the trying; a switch has no middle.
            let explores = encounter.id == "enc.device.test_bench";
            let sliders = positions(&state).iter().any(|(_, all)| all.len() > 3);
            if !explores && sliders {
                let mut centred = model.start(seed);
                for (id, all) in positions(&centred) {
                    centred.set(&id, (all[0] + all[all.len() - 1]) / 2.0);
                }
                if centred.works() {
                    middle.push(name.clone());
                }
            }
            let (found, works, total) = solve(&mut state);
            if found.is_none() {
                broken.push(format!("{name} cannot be solved: {}", state.brief()));
            }
            let share = works as f64 / total as f64;
            if !explores && share > 0.26 {
                loose.insert(name, share);
            }
        }
    }
    assert_eq!(count, 99);
    assert!(broken.is_empty(), "{broken:#?}");
    assert!(loose.is_empty(), "too easy to hit by luck: {loose:?}");
    // A drawn answer may land in the middle now and then; a device where it always does is the old bug.
    assert!(
        middle.len() * 20 < count * SEEDS as usize,
        "{} of {} are solved by the middle: {middle:?}",
        middle.len(),
        count * SEEDS as usize
    );
}

fn poll(ui: &mut UiBridge) -> Vec<Value> {
    let mut out = Vec::new();
    while ui.poll() > 0 {
        let text = std::str::from_utf8(ui.current_bytes()).expect("UTF-8");
        out.push(parse(text).unwrap_or_else(|e| panic!("{text}: {e}")));
    }
    out
}

#[test]
fn a_solved_device_holds_shows_and_closes() {
    let content = Content::load().expect("embedded content");
    for encounter in content.encounters.iter().filter(|e| e.device.is_some()) {
        let seed = 31;
        let answer = solve(&mut encounter.device.as_ref().unwrap().start(seed))
            .0
            .expect("solvable");
        let mut ui = UiBridge::default();
        let mut runtime = device::make(encounter, seed);
        let mut ctx = RuntimeCtx {
            ui: &mut ui,
            player: DVec3::ZERO,
            grammar: None,
        };
        runtime.start(encounter, &mut ctx);
        assert!(runtime
            .command("device_set", &Value::Null, &mut ctx)
            .is_none());
        assert!(runtime
            .command("device_hint", &Value::Null, &mut ctx)
            .is_none());
        for (id, value) in answer {
            let set = Value::Obj(vec![
                ("id".into(), Value::Str(id)),
                ("value".into(), Value::Num(value)),
            ]);
            assert!(runtime.command("device_set", &set, &mut ctx).is_none());
        }
        if encounter.id == "enc.device.test_bench" {
            continue; // the runtime walked one path, not all eight rows
        }
        assert!(runtime.update(0.5, &mut ctx).is_none());
        assert!(runtime.earned().is_none(), "not held long enough yet");
        assert!(
            runtime.update(0.6, &mut ctx).is_none(),
            "shows the result first"
        );
        assert!(runtime.earned().is_some_and(|outcome| outcome.success));
        let outcome = runtime.update(1.5, &mut ctx).expect("then ends");
        assert!(
            outcome.success && outcome.hints_used == 1,
            "{}",
            encounter.id
        );
        let messages = poll(&mut ui);
        let last = messages.last().unwrap();
        assert_eq!(last.get("open").and_then(Value::as_bool), Some(false));
        let shown = &messages[messages.len() - 2];
        assert_eq!(shown.get("solved").and_then(Value::as_bool), Some(true));
        for reading in shown.get("readings").and_then(Value::as_array).unwrap() {
            assert_ne!(reading.get("met").and_then(Value::as_bool), Some(false));
        }
    }
}
