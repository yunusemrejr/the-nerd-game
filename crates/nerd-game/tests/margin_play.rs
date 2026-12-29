use std::collections::BTreeSet;

use nerd_game::content::{Content, Encounter};
use nerd_game::encounters::margin::MarginRuntime;
use nerd_game::interact::{EncounterRuntime, RuntimeCtx};
use nerd_game::ui::UiBridge;
use nerd_json::Value;
use nerd_math::DVec3;

fn encounter(goal: &str) -> Encounter {
    let content = Content::load().expect("content");
    let mut enc = content.encounters.first().expect("encounter").clone();
    enc.goal = goal.to_owned();
    enc.difficulty = 1;
    enc
}

fn ctx(ui: &mut UiBridge) -> RuntimeCtx<'_> {
    RuntimeCtx {
        ui,
        player: DVec3::new(0.0, 0.0, 0.0),
        grammar: None,
    }
}

fn message(ui: &mut UiBridge) -> Value {
    assert!(ui.poll() > 0);
    nerd_json::parse(std::str::from_utf8(ui.current_bytes()).unwrap()).unwrap()
}

fn command(
    runtime: &mut MarginRuntime,
    ui: &mut UiBridge,
    name: &str,
    value: &Value,
) -> Option<nerd_game::interact::Outcome> {
    runtime.command(name, value, &mut ctx(ui))
}

fn points_command(points: &[nerd_margin::Vec2]) -> Value {
    Value::Obj(vec![(
        "pts".into(),
        Value::Arr(
            points
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    Value::Arr(vec![Value::Num(p.x), Value::Num(p.y), Value::Num(i as f64)])
                })
                .collect(),
        ),
    )])
}

#[test]
fn every_content_goal_opens_a_puzzle() {
    let content = Content::load().expect("content");
    let mut seen = BTreeSet::new();
    for enc in &content.encounters {
        if !seen.insert(&enc.goal) {
            continue;
        }
        let mut runtime = MarginRuntime::new(0);
        let mut ui = UiBridge::default();
        runtime.start(enc, &mut ctx(&mut ui));
        let msg = message(&mut ui);
        assert_eq!(
            msg.get("t").and_then(Value::as_str),
            Some("margin"),
            "{}",
            enc.goal
        );
        assert_eq!(msg.get("open").and_then(Value::as_bool), Some(true));
        assert!(msg.get("view").and_then(Value::as_object).is_some());
        assert!(msg.get("points").and_then(Value::as_array).is_some());
        assert!(!msg.get("title").and_then(Value::as_str).unwrap().is_empty());
    }
    assert!(!seen.is_empty());
}

#[test]
fn solutions_succeed_after_feedback_delay() {
    for goal in [
        "linear_classify",
        "target_hit",
        "orbit_stable",
        "wave_cancel",
    ] {
        let enc = encounter(goal);
        let puzzle = nerd_margin::generate_puzzle(goal, 0, enc.difficulty).unwrap();
        let points = puzzle.sample_solution().sample_points(100);
        let mut runtime = MarginRuntime::new(0);
        let mut ui = UiBridge::default();
        runtime.start(&enc, &mut ctx(&mut ui));
        message(&mut ui);
        assert!(command(
            &mut runtime,
            &mut ui,
            "margin_stroke",
            &points_command(&points)
        )
        .is_none());
        message(&mut ui);
        assert!(runtime.earned().is_none());
        assert!(command(&mut runtime, &mut ui, "margin_submit", &Value::Null).is_none());
        let result = message(&mut ui);
        assert_eq!(
            result.get("verified").and_then(Value::as_bool),
            Some(true),
            "{goal}"
        );
        assert!(runtime.earned().is_some_and(|outcome| outcome.success));
        assert!(runtime.update(1.0, &mut ctx(&mut ui)).is_none());
        let out = runtime.update(0.21, &mut ctx(&mut ui)).expect("success");
        assert!(out.success);
        assert!(!out.abandoned);
        assert_eq!(
            message(&mut ui).get("open").and_then(Value::as_bool),
            Some(false)
        );
    }
}

#[test]
fn misses_stay_open_and_offer_hints() {
    let enc = encounter("orbit_stable");
    let mut runtime = MarginRuntime::new(0);
    let mut ui = UiBridge::default();
    runtime.start(&enc, &mut ctx(&mut ui));
    message(&mut ui);
    let points = nerd_margin::FittedCurve::Circle {
        center: nerd_margin::Vec2::new(0.0, 0.0),
        radius: 8.0,
        start_angle: 0.0,
        end_angle: std::f64::consts::TAU,
        closed: true,
    }
    .sample_points(100);
    command(
        &mut runtime,
        &mut ui,
        "margin_stroke",
        &points_command(&points),
    );
    message(&mut ui);
    for i in 1..=3 {
        assert!(command(&mut runtime, &mut ui, "margin_submit", &Value::Null).is_none());
        let msg = message(&mut ui);
        assert_eq!(msg.get("verified").and_then(Value::as_bool), Some(false));
        assert_eq!(
            msg.get("hint_level").and_then(Value::as_i64),
            Some(if i == 3 { 1 } else { 0 })
        );
        assert!(runtime.update(2.0, &mut ctx(&mut ui)).is_none());
    }
    assert!(
        command(&mut runtime, &mut ui, "margin_close", &Value::Null)
            .unwrap()
            .abandoned
    );
    assert_eq!(
        message(&mut ui).get("open").and_then(Value::as_bool),
        Some(false)
    );
}

#[test]
fn malformed_strokes_are_ignored() {
    let mut runtime = MarginRuntime::new(0);
    let mut ui = UiBridge::default();
    runtime.start(&encounter("target_hit"), &mut ctx(&mut ui));
    message(&mut ui);
    let bad_point = |n| {
        Value::Obj(vec![(
            "pts".into(),
            Value::Arr(vec![
                Value::Arr(vec![
                    Value::Num(n),
                    Value::Num(0.0),
                    Value::Num(0.0)
                ]);
                3
            ]),
        )])
    };
    let too_many = Value::Obj(vec![("pts".into(), Value::Arr(vec![Value::Null; 1501]))]);
    for value in [
        Value::Null,
        bad_point(f64::NAN),
        bad_point(f64::INFINITY),
        bad_point(1_000_001.0),
        too_many,
    ] {
        assert!(command(&mut runtime, &mut ui, "margin_stroke", &value).is_none());
        assert_eq!(ui.poll(), 0);
    }
    assert!(command(&mut runtime, &mut ui, "unknown", &Value::Null).is_none());
}
