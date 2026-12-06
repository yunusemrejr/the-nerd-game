use nerd_game::content::Content;
use nerd_game::encounters::{device, npc};
use nerd_game::interact::RuntimeCtx;
use nerd_game::ui::UiBridge;
use nerd_json::{parse, Value};
use nerd_math::DVec3;

fn next(ui: &mut UiBridge) -> Value {
    assert!(ui.poll() > 0, "missing UI message");
    let message = std::str::from_utf8(ui.current_bytes()).unwrap();
    let value = parse(message).unwrap();
    fn check(v: &Value) {
        match v {
            Value::Str(s) => assert!(!s.chars().any(|c| c.is_control() || c == '{' || c == '}')),
            Value::Arr(a) => a.iter().for_each(check),
            Value::Obj(a) => a.iter().for_each(|(_, v)| check(v)),
            _ => {}
        }
    }
    check(&value);
    value
}

#[test]
fn real_devices_can_be_calibrated() {
    let content = Content::load().unwrap();
    let mut count = 0;
    for enc in content
        .encounters
        .iter()
        .filter(|e| e.goal == "device_calibrate")
    {
        count += 1;
        let mut runtime = device::make(enc, 31);
        let mut ui = UiBridge::default();
        runtime.start(
            enc,
            &mut RuntimeCtx {
                ui: &mut ui,
                player: DVec3::ZERO,
                grammar: None,
            },
        );
        let message = next(&mut ui);
        assert_eq!(message.get("t").and_then(Value::as_str), Some("device"));
        let controls = message.get("controls").and_then(Value::as_array).unwrap();
        assert!(!controls.is_empty());
        let mut ctx = RuntimeCtx {
            ui: &mut ui,
            player: DVec3::ZERO,
            grammar: None,
        };
        assert!(runtime
            .command("device_set", &Value::Null, &mut ctx)
            .is_none());
        for control in controls {
            let id = control.get("id").unwrap().as_str().unwrap();
            let min = control.get("min").unwrap().as_f64().unwrap();
            let max = control.get("max").unwrap().as_f64().unwrap();
            let command = Value::Obj(vec![
                ("id".into(), Value::Str(id.into())),
                ("value".into(), Value::Num((min + max) / 2.0)),
            ]);
            assert!(runtime.command("device_set", &command, &mut ctx).is_none());
            next(ctx.ui);
        }
        assert!(runtime.update(0.5, &mut ctx).is_none());
        assert!(runtime.update(0.5, &mut ctx).unwrap().success, "{}", enc.id);
    }
    assert!(count > 0);
}

#[test]
fn real_npcs_open_dialogue() {
    let content = Content::load().unwrap();
    let mut count = 0;
    for enc in content
        .encounters
        .iter()
        .filter(|e| e.goal == "dialogue_resolve")
    {
        count += 1;
        let mut runtime = npc::make(enc, 31);
        let mut ui = UiBridge::default();
        runtime.start(
            enc,
            &mut RuntimeCtx {
                ui: &mut ui,
                player: DVec3::ZERO,
                grammar: Some(&content.grammar),
            },
        );
        let message = next(&mut ui);
        assert_eq!(
            message.get("t").and_then(Value::as_str),
            Some("dialogue"),
            "{}",
            enc.id
        );
        let choices = message.get("choices").and_then(Value::as_array).unwrap();
        assert_eq!(choices.len(), 3);
        let correct = choices
            .iter()
            .position(|c| c.as_str() == Some("Let us look at it together."))
            .unwrap();
        let wrong = (correct + 1) % choices.len();
        let mut ctx = RuntimeCtx {
            ui: &mut ui,
            player: DVec3::ZERO,
            grammar: Some(&content.grammar),
        };
        assert!(runtime.command("choose", &Value::Null, &mut ctx).is_none());
        let choice = |i: usize| Value::Obj(vec![("index".into(), Value::Num(i as f64))]);
        assert!(runtime
            .command("choose", &choice(wrong), &mut ctx)
            .is_none());
        next(ctx.ui);
        if let Some(outcome) = runtime.update(1.0, &mut ctx) {
            assert!(!outcome.success);
        }
        let mut runtime = npc::make(enc, 31);
        runtime.start(enc, &mut ctx);
        next(ctx.ui);
        assert!(runtime
            .command("choose", &choice(correct), &mut ctx)
            .is_none());
        next(ctx.ui);
        assert!(runtime.update(1.0, &mut ctx).unwrap().success, "{}", enc.id);
    }
    assert!(count > 0);
}
