//! Whatever an encounter opened on the page is closed when the encounter ends,
//! however it ends, and quitting leaves a clean title behind.

use nerd_game::Game;
use nerd_json::{parse, Value};

const DT_MS: f32 = 16.667;

fn drain(g: &mut Game) -> Vec<Value> {
    let mut out = Vec::new();
    while g.ui_poll() > 0 {
        let text = std::str::from_utf8(g.ui.current_bytes()).expect("UTF-8 message");
        out.push(parse(text).expect("JSON message"));
    }
    out
}

fn frames(g: &mut Game, count: u32) -> Vec<Value> {
    let mut out = Vec::new();
    for _ in 0..count {
        g.frame(0.0, DT_MS);
        out.extend(drain(g));
    }
    out
}

/// Stand on the next offer and open it; returns its kind.
fn open_next(g: &mut Game) -> &'static str {
    for _ in 0..600 {
        if let Some((id, pos)) = g.active_poi() {
            let kind = g.offered_kind().expect("an offer has a kind");
            g.teleport(pos.x, pos.z);
            g.ui_command(format!(r#"{{"c":"interact","id":{id}}}"#).as_bytes());
            assert!(g.encounter_open(), "{kind} opens");
            return kind;
        }
        frames(g, 1);
    }
    panic!("no offer");
}

fn closes(kind: &str, message: &Value) -> bool {
    let t = message.get("t").and_then(Value::as_str);
    match kind {
        "margin" | "creature" => {
            t == Some("margin") && message.get("open").and_then(Value::as_bool) == Some(false)
        }
        "device" => {
            t == Some("device") && message.get("open").and_then(Value::as_bool) == Some(false)
        }
        "npc" => {
            t == Some("dialogue")
                && message
                    .get("lines")
                    .and_then(Value::as_array)
                    .is_some_and(<[Value]>::is_empty)
        }
        // A walk or a find opens nothing.
        _ => true,
    }
}

#[test]
fn walking_away_closes_what_the_encounter_opened() {
    let mut g = Game::new(21, 1);
    g.new_game(21);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..40 {
        let kind = open_next(&mut g);
        drain(&mut g);
        let at = g.player_pos();
        g.teleport(at.x + 400.0, at.z);
        let messages = frames(&mut g, 2);
        assert!(!g.encounter_open());
        assert!(
            messages.iter().any(|m| closes(kind, m)),
            "nothing closed the {kind} surface"
        );
        seen.insert(kind);
        if ["margin", "device", "npc"].iter().all(|k| seen.contains(k)) {
            return;
        }
    }
    panic!("only saw {seen:?}");
}

#[test]
fn quitting_returns_to_the_title_and_play_starts_over() {
    let mut g = Game::new(5, 1);
    g.new_game(5);
    // Skip the walk, then quit in the middle of the first sketch.
    open_next(&mut g);
    g.ui_command(br#"{"c":"close"}"#);
    assert_eq!(open_next(&mut g), "margin");
    drain(&mut g);
    g.ui_command(br#"{"c":"quit"}"#);
    let messages = frames(&mut g, 2);
    assert!(messages.iter().any(|m| closes("margin", m)));
    let hud = messages
        .iter()
        .find(|m| m.get("t").and_then(Value::as_str) == Some("hud"))
        .expect("the title keeps sending HUD frames");
    assert_eq!(hud.get("mode").and_then(Value::as_str), Some("title"));
    assert!(!g.encounter_open() && g.active_poi().is_none());

    g.ui_command(br#"{"c":"new_game"}"#);
    open_next(&mut g);
    assert_eq!(g.offers_served(), 1);
}

/// A game with the bolt counter open: ten bolts to a bundle, 27 wanted.
fn at_the_bolt_counter() -> Game {
    let mut g = Game::new(7, 2);
    g.new_game(7);
    let at = g.player_pos();
    frames(&mut g, 5);
    let mut save = parse(std::str::from_utf8(g.save_bytes()).unwrap()).unwrap();
    let offer = format!(
        r#"{{"concept":"math.arith.place_value","encounter":"enc.device.place_value","title":"Bolts","seed_lo":5,"seed_hi":0,"x":{},"z":{}}}"#,
        at.x, at.z
    );
    let Value::Obj(fields) = &mut save else {
        panic!("a save is an object");
    };
    fields.retain(|(key, _)| key != "offer");
    fields.push(("offer".to_owned(), parse(&offer).unwrap()));
    let mut writer = nerd_json::JsonWriter::new();
    save.write(&mut writer);
    assert_eq!(g.load_blob(writer.into_string().as_bytes()), 0);
    frames(&mut g, 60);
    let (id, _) = g.active_poi().expect("the saved offer stands");
    g.ui_command(format!(r#"{{"c":"interact","id":{id}}}"#).as_bytes());
    assert!(g.encounter_open());
    g
}

#[test]
fn closing_a_solved_device_keeps_the_success() {
    let mut g = at_the_bolt_counter();
    g.ui_command(br#"{"c":"device_set","id":"tens","value":2}"#);
    g.ui_command(br#"{"c":"device_set","id":"ones","value":7}"#);
    frames(&mut g, 75); // held for a second: it says that it works, and stays open to be looked at
    assert!(g.encounter_open());
    g.ui_command(br#"{"c":"close"}"#);
    assert_eq!(g.unlocked_cards(), 1, "the note is earned");

    let mut g = at_the_bolt_counter();
    g.ui_command(br#"{"c":"device_set","id":"tens","value":2}"#);
    frames(&mut g, 75);
    g.ui_command(br#"{"c":"close"}"#);
    assert_eq!(
        g.unlocked_cards(),
        0,
        "leaving an unsolved one earns nothing"
    );
}
