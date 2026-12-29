//! Scripted-player integration test of the gameplay loop: offer, POI, encounter,
//! outcome, next offer, through the same public API the host and page use.

use nerd_game::content::Content;
use nerd_game::interact::ABANDON_RADIUS;
use nerd_game::Game;
use nerd_json::Value;

const DT_MS: f32 = 16.667;
const FRAME_BUDGET: u32 = 900;

fn new_running(seed: u64) -> Game {
    let mut g = Game::new(seed, 2);
    g.resize(1280, 720, 1000);
    g.new_game(seed);
    g
}

/// Poll every queued message, returning them as text.
fn drain(g: &mut Game) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        if g.ui_poll() == 0 {
            return out;
        }
        let bytes = g.ui.current_bytes();
        out.push(
            String::from_utf8(bytes.to_vec())
                .unwrap_or_else(|error| panic!("UI message is not UTF-8: {error}")),
        );
    }
}

fn step(g: &mut Game, frame: &mut u32) -> Vec<String> {
    g.frame(f64::from(*frame) * f64::from(DT_MS), DT_MS);
    *frame = frame.wrapping_add(1);
    drain(g)
}

/// Advance until the director offers something; returns the POI id and position.
fn wait_for_offer(g: &mut Game, frame: &mut u32, ui: &mut Vec<String>) -> (u32, f64, f64) {
    for _ in 0..FRAME_BUDGET {
        if let Some((id, pos)) = g.active_poi() {
            return (id, pos.x, pos.z);
        }
        ui.extend(step(g, frame));
    }
    panic!(
        "no offer within {FRAME_BUDGET} frames (offers served: {},
         open: {})",
        g.offers_served(),
        g.encounter_open()
    );
}

fn open_encounter(g: &mut Game, id: u32, x: f64, z: f64) {
    g.teleport(x, z);
    let command = format!(r#"{{"c":"interact","id":{id}}}"#);
    g.ui_command(command.as_bytes());
    assert!(
        g.encounter_open(),
        "interact at POI {id} did not open the {} encounter",
        g.offered_kind().unwrap_or("missing")
    );
}

/// Play an open encounter to an outcome. Explore encounters are won by walking
/// to their marked ring; every other kind resolves through its own runtime.
fn resolve_encounter(g: &mut Game, frame: &mut u32, ui: &mut Vec<String>) {
    // Margin, device, npc and creature encounters need their own play (see
    // `margin_play.rs`, `devices.rs` and `npc_play.rs`); this loop test only checks the
    // director keeps serving, so those are closed, which is a recorded soft failure.
    if !matches!(g.offered_kind(), Some("discovery" | "explore")) {
        g.ui_command(br#"{"c":"close"}"#);
    }
    for _ in 0..FRAME_BUDGET {
        if !g.encounter_open() {
            return;
        }
        if let Some((destination, _)) = g.encounter_marker() {
            g.teleport(destination.x, destination.z);
        }
        ui.extend(step(g, frame));
    }
    panic!(
        "the {} encounter did not finish within {FRAME_BUDGET} frames",
        g.offered_kind().unwrap_or("missing")
    );
}

fn parse_message(raw: &str) -> Value {
    nerd_json::parse(raw)
        .unwrap_or_else(|error| panic!("UI message does not parse: {raw}: {error}"))
}

#[test]
fn first_offer_finishes_and_unlocks_a_card() {
    let mut g = new_running(7);
    let mut frame = 0u32;
    let attempts_before = g.attempts_total();
    let cards_before = g.unlocked_cards();
    let _ = drain(&mut g);

    let mut ui = Vec::new();
    let (id, x, z) = wait_for_offer(&mut g, &mut frame, &mut ui);
    let kind = g.offered_kind().expect("an offer must name its kind");
    let concept = g.last_offer_concept().unwrap_or_default();
    assert!(
        kind == "explore" || kind == "discovery",
        "the first offer should be explore or discovery, got {kind}"
    );
    open_encounter(&mut g, id, x, z);
    let ring = g
        .encounter_marker()
        .map(|(destination, radius)| ((destination.x - x).hypot(destination.z - z), radius));
    resolve_encounter(&mut g, &mut frame, &mut ui);
    ui.extend(drain(&mut g));

    assert!(
        g.attempts_total() > attempts_before,
        "no attempt was recorded after a {kind} encounter"
    );
    assert!(
        g.unlocked_cards() > cards_before,
        "no Eureka card was unlocked after the {kind} encounter for {concept};
         ring {ring:?}, abandon radius {ABANDON_RADIUS}"
    );

    let mut saw_notebook = false;
    let mut saw_toast = false;
    for raw in &ui {
        let value = parse_message(raw);
        match value.get("t").and_then(Value::as_str) {
            Some("notebook") => saw_notebook = true,
            Some("toast") => saw_toast = true,
            _ => {}
        }
    }
    assert!(saw_notebook, "the UI never received a notebook update");
    assert!(saw_toast, "the UI never received a toast");
}

#[test]
fn thirty_offers_never_stall_or_repeat_a_concept() {
    let content = Content::load().unwrap_or_else(|error| panic!("content: {error}"));
    let mut g = new_running(2026);
    let mut frame = 0u32;
    let mut last_concept: Option<String> = None;
    let mut fields = [0u32; 3];
    let mut ui = Vec::new();

    for offer in 0..30u32 {
        let (id, x, z) = wait_for_offer(&mut g, &mut frame, &mut ui);
        let concept = g.last_offer_concept().expect("an offer names its concept");
        if let Some(previous) = &last_concept {
            assert_ne!(
                previous, &concept,
                "the same concept was offered twice in a row at offer {offer}"
            );
        }
        last_concept = Some(concept.clone());

        let index = content
            .concept_index(&concept)
            .unwrap_or_else(|| panic!("offer {offer} names unknown concept {concept}"));
        let field = content
            .graph
            .concept(index)
            .unwrap_or_else(|| panic!("concept {concept} is missing from the graph"))
            .field;
        fields[field.index()] += 1;

        open_encounter(&mut g, id, x, z);
        resolve_encounter(&mut g, &mut frame, &mut ui);

        assert_eq!(
            g.offers_served(),
            u64::from(offer) + 1,
            "offer {offer} did not advance the director"
        );
        assert!(!g.encounter_open(), "offer {offer} left an encounter open");
    }

    assert_eq!(g.offers_served(), 30);
    let total: u32 = fields.iter().sum();
    assert_eq!(total, 30);
    for (index, count) in fields.iter().enumerate() {
        assert!(
            *count * 100 >= total * 15,
            "field {index} served only {count} of {total} offers"
        );
    }
}

#[test]
fn outgoing_messages_parse_and_keep_page_safe_text() {
    let mut g = new_running(11);
    let mut frame = 0u32;
    let mut checked = 0usize;
    let validate = |messages: Vec<String>, checked: &mut usize| {
        for raw in messages {
            let value = parse_message(&raw);
            let notebook = value.get("t").and_then(Value::as_str) == Some("notebook");
            check_value(&value, notebook);
            *checked += 1;
        }
    };

    validate(drain(&mut g), &mut checked);
    let mut ui = Vec::new();
    for _ in 0..6 {
        let (id, x, z) = wait_for_offer(&mut g, &mut frame, &mut ui);
        open_encounter(&mut g, id, x, z);
        resolve_encounter(&mut g, &mut frame, &mut ui);
        validate(std::mem::take(&mut ui), &mut checked);
    }

    assert!(checked > 0, "no UI message was produced");
}

fn check_value(value: &Value, notebook: bool) {
    match value {
        Value::Str(text) => {
            if notebook {
                check_notebook_text(text);
            } else {
                assert!(
                    !text.contains('{') && !text.contains('}'),
                    "a non-notebook message carries a brace: {text:?}"
                );
                assert!(
                    !text.chars().any(char::is_control),
                    "a non-notebook message carries a control character: {text:?}"
                );
            }
        }
        Value::Arr(items) => {
            for item in items {
                check_value(item, notebook);
            }
        }
        Value::Obj(map) => {
            for (key, item) in map {
                assert!(
                    !key.chars().any(char::is_control),
                    "a message key carries a control character: {key:?}"
                );
                check_value(item, notebook);
            }
        }
        _ => {}
    }
}

/// A notebook card keeps math markup; every brace must open a `{{m: ...}}` span.
fn check_notebook_text(text: &str) {
    assert!(
        !text.chars().any(char::is_control),
        "a notebook string carries a control character: {text:?}"
    );
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        assert!(
            rest[at..].starts_with("{{m:"),
            "a notebook string carries a stray brace: {text:?}"
        );
        let after = &rest[at + 4..];
        let end = after
            .find("}}")
            .unwrap_or_else(|| panic!("unterminated math markup: {text:?}"));
        rest = &after[end + 2..];
    }
}

#[test]
fn unknown_and_malformed_commands_do_not_panic() {
    let mut g = new_running(3);
    let mut frame = 0u32;
    let _ = drain(&mut g);

    g.ui_command(br#"{"c":"definitely_not_a_command"}"#);
    assert!(
        drain(&mut g).is_empty(),
        "an unknown command must be ignored"
    );

    for bad in [
        &b""[..],
        b"{",
        b"[]",
        br#"{"c":7}"#,
        br#"{"c":"nope"}"#,
        br#"{"c":"interact"}"#,
        br#"{"c":"margin_stroke","pts":"bad"}"#,
        b"\xff\xfe",
    ] {
        g.ui_command(bad);
        let _ = step(&mut g, &mut frame);
    }

    // The game still runs: the next offer arrives and its encounter opens.
    let mut ui = Vec::new();
    let (id, x, z) = wait_for_offer(&mut g, &mut frame, &mut ui);
    open_encounter(&mut g, id, x, z);
    resolve_encounter(&mut g, &mut frame, &mut ui);
    assert!(!g.encounter_open());
}
