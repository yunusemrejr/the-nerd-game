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
        let talk = enc.talk.as_ref().expect("every npc encounter has a talk");
        assert_eq!(
            message.get("name").and_then(Value::as_str),
            Some(talk.introduction().0)
        );
        let mut ctx = RuntimeCtx {
            ui: &mut ui,
            player: DVec3::ZERO,
            grammar: Some(&content.grammar),
        };
        assert!(runtime.command("choose", &Value::Null, &mut ctx).is_none());
        let choice = |i: usize| Value::Obj(vec![("index".into(), Value::Num(i as f64))]);
        let mut message = message;
        // Take every wrong turn on the way: each gets its reply and leaves the list.
        for beat in &talk.beats {
            for wrong in &beat.answers[1..] {
                let at = position(&message, &wrong.say);
                assert!(runtime.command("choose", &choice(at), &mut ctx).is_none());
                message = next(ctx.ui);
                let lines = message.get("lines").and_then(Value::as_array).unwrap();
                assert_eq!(lines[0].as_str(), Some(wrong.reply.as_str()));
                assert!(!says(&message, &wrong.say));
            }
            let at = position(&message, &beat.answers[0].say);
            assert!(runtime.command("choose", &choice(at), &mut ctx).is_none());
            message = next(ctx.ui);
        }
        assert!(runtime.leash().is_infinite(), "the talk is over");
        assert!(runtime.update(1.0, &mut ctx).is_none(), "time to read");
        let outcome = runtime.command("choose", &choice(0), &mut ctx).unwrap();
        let turns: usize = talk.beats.iter().map(|b| b.answers.len() - 1).sum();
        assert!(outcome.success, "{}", enc.id);
        assert_eq!(usize::from(outcome.hints_used), turns);
        let closed = next(ctx.ui);
        assert_eq!(
            closed.get("lines").and_then(Value::as_array).unwrap().len(),
            0
        );
    }
    assert_eq!(count, 49);
}

fn choices(message: &Value) -> &[Value] {
    message.get("choices").and_then(Value::as_array).unwrap()
}

fn says(message: &Value, text: &str) -> bool {
    choices(message).iter().any(|c| c.as_str() == Some(text))
}

fn position(message: &Value, text: &str) -> usize {
    choices(message)
        .iter()
        .position(|c| c.as_str() == Some(text))
        .unwrap_or_else(|| panic!("{text} is not on offer"))
}

/// Nobody should be able to win by always taking the first line or the longest one.
#[test]
fn answers_give_nothing_away() {
    let content = Content::load().unwrap();
    let (mut beats, mut longest, mut first, mut seed) = (0, 0, 0, 0u64);
    for enc in &content.encounters {
        let Some(talk) = &enc.talk else { continue };
        for beat in &talk.beats {
            beats += 1;
            let length = |i: usize| beat.answers[i].say.chars().count();
            longest += usize::from((1..beat.answers.len()).all(|i| length(i) < length(0)));
        }
        for _ in 0..12 {
            // Seeds as spread out as the ones the director draws.
            seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut runtime = npc::make(enc, seed);
            let mut ui = UiBridge::default();
            let mut ctx = RuntimeCtx {
                ui: &mut ui,
                player: DVec3::ZERO,
                grammar: None,
            };
            runtime.start(enc, &mut ctx);
            let message = next(ctx.ui);
            first += usize::from(position(&message, &talk.beats[0].answers[0].say) == 0);
            // The last choice always leaves, as a soft failure.
            let leave = choices(&message).len() - 1;
            let command = Value::Obj(vec![("index".into(), Value::Num(leave as f64))]);
            let outcome = runtime.command("choose", &command, &mut ctx).unwrap();
            assert!(outcome.abandoned && !outcome.success);
        }
    }
    assert!(
        longest * 3 < beats,
        "the right answer is the longest in {longest} of {beats}"
    );
    let share = first as f64 / (49.0 * 12.0);
    assert!(
        (0.25..0.42).contains(&share),
        "the right answer comes first in {share:.2}"
    );
}
