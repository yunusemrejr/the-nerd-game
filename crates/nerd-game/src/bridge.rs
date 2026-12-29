//! Every message from the simulation to the page, built from game state and cleaned.
//!
//! The shapes are the ones in `docs/BRIDGE.md`. Nothing here invents state: a
//! builder reads the live objects it is given and writes one JSON object.
//! Every string crosses [`clean_text`] first, which removes control characters
//! and braces (math markup is unwrapped to its plain expression) so a page can
//! never receive a template placeholder or a malformed fragment.

use crate::content::EurekaCard;
use crate::director::REVIEW_RETENTION;
use crate::notebook::{field_ladders, Notebook};
use crate::ui::UiBridge;
use nerd_json::JsonWriter;
use nerd_tutor::forgetting::retention;
use nerd_tutor::graph::{ConceptGraph, Field};
use nerd_tutor::player::PlayerModel;

/// Longest string a bridge message carries, in characters.
pub const TEXT_LIMIT: usize = 600;

/// Plain, page-safe text: math markup `{{m: x}}` becomes `x`, control
/// characters become whitespace, braces are dropped, whitespace is collapsed
/// and the result is capped at [`TEXT_LIMIT`] characters.
pub fn clean_text(input: &str) -> String {
    let mut raw = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        if let Some(start) = rest.find("{{m:") {
            push_plain(&mut raw, &rest[..start]);
            let after = &rest[start + 4..];
            if let Some(end) = after.find("}}") {
                push_plain(&mut raw, &after[..end]);
                rest = &after[end + 2..];
            } else {
                rest = after;
            }
        } else {
            push_plain(&mut raw, rest);
            break;
        }
    }
    let mut text = String::with_capacity(raw.len());
    let mut pending_space = false;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            pending_space = true;
        } else {
            if pending_space && !text.is_empty() {
                text.push(' ');
            }
            pending_space = false;
            text.push(ch);
        }
    }
    if let Some((index, _)) = text.char_indices().nth(TEXT_LIMIT) {
        text.truncate(index);
        text.push('…');
    }
    text
}

fn push_plain(out: &mut String, text: &str) {
    for ch in text.chars() {
        if ch.is_control() {
            out.push(' ');
        } else if ch != '{' && ch != '}' {
            out.push(ch);
        }
    }
}

fn text<'a>(w: &'a mut JsonWriter, value: &str) -> &'a mut JsonWriter {
    w.str(&clean_text(value))
}

/// Clean a Eureka card field: control characters and length only. The card
/// keeps `{{m: …}}` markup, which the page renders as math.
pub fn clean_card(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut pending_space = false;
    for ch in value.chars() {
        if ch.is_control() {
            if ch == '\n' || ch == '\r' || ch == '\t' {
                pending_space = true;
            }
        } else {
            if pending_space && !text.is_empty() {
                text.push(' ');
            }
            pending_space = false;
            text.push(ch);
        }
    }
    if let Some((index, _)) = text.char_indices().nth(TEXT_LIMIT) {
        text.truncate(index);
    }
    text.trim().to_owned()
}

fn card_text<'a>(w: &'a mut JsonWriter, value: &str) -> &'a mut JsonWriter {
    w.str(&clean_card(value))
}

/// `{"t":"loading","step":1,"of":4,"label":"..."}`
pub fn send_loading(ui: &mut UiBridge, step: u32, of: u32, label: &str) {
    ui.send(|w| {
        w.begin_object()
            .key("t")
            .str("loading")
            .key("step")
            .u64(u64::from(step))
            .key("of")
            .u64(u64::from(of));
        w.key("label");
        text(w, label);
        w.end_object();
    });
}

/// Everything the per-second HUD line carries.
pub struct Hud<'a> {
    pub mode: &'a str,
    pub heading: f32,
    /// Where the camera looks, like `heading`: what the compass shows.
    pub view: f32,
    pub zone: &'a str,
    pub hour: f32,
    pub weather: &'a str,
    pub fps: f32,
    pub frame_ms: f32,
    pub x: f64,
    pub y: f32,
    pub z: f64,
    pub load: Option<f32>,
}

/// `{"t":"hud",...}`, at most ten times a second.
pub fn send_hud(ui: &mut UiBridge, hud: &Hud<'_>) {
    ui.send(|w| {
        w.begin_object().key("t").str("hud");
        w.key("mode").str(hud.mode);
        w.key("heading").f32(hud.heading);
        w.key("view").f32(hud.view);
        w.key("zone");
        text(w, hud.zone);
        w.key("hour")
            .f32(hud.hour)
            .key("weather")
            .str(hud.weather)
            .key("fps")
            .f32(hud.fps)
            .key("frame_ms")
            .f32(hud.frame_ms);
        w.key("x")
            .f64(hud.x)
            .key("y")
            .f32(hud.y)
            .key("z")
            .f64(hud.z);
        if let Some(load) = hud.load {
            w.key("load").f32(load);
        }
        w.end_object();
    });
}

/// One map marker, in world metres.
pub struct MapPoi<'a> {
    /// `quest`, `person`, `creature` or `poi` (a place).
    pub kind: &'a str,
    pub x: f64,
    pub z: f64,
    pub label: &'a str,
}

/// `{"t":"map","player":[x,z],"radius":100,"pois":[...]}`
pub fn send_map(ui: &mut UiBridge, player: (f64, f64), radius: f32, pois: &[MapPoi<'_>]) {
    ui.send(|w| {
        w.begin_object().key("t").str("map").key("player");
        w.begin_array().f64(player.0).f64(player.1).end_array();
        w.key("radius").f32(radius).key("pois").begin_array();
        for poi in pois {
            w.begin_object()
                .key("x")
                .f64(poi.x)
                .key("z")
                .f64(poi.z)
                .key("kind")
                .str(poi.kind)
                .key("label");
            text(w, poi.label);
            w.end_object();
        }
        w.end_array().end_object();
    });
}

/// `{"t":"prompt","id":1,"verb":"Talk","label":"Mika"}`, or a null id to close.
pub fn send_prompt(ui: &mut UiBridge, prompt: Option<(u32, &str, &str)>) {
    ui.send(|w| {
        w.begin_object().key("t").str("prompt").key("id");
        match prompt {
            Some((id, verb, label)) => {
                w.u64(u64::from(id)).key("verb").str(verb).key("label");
                text(w, label);
            }
            None => {
                w.null();
            }
        }
        w.end_object();
    });
}

/// `{"t":"quest","title":..,"steps":[..],"current":0}`
pub fn send_quest(ui: &mut UiBridge, title: &str, steps: &[String], current: i64) {
    ui.send(|w| {
        w.begin_object().key("t").str("quest");
        w.key("title");
        text(w, title);
        w.key("steps").begin_array();
        for step in steps {
            text(w, step);
        }
        w.end_array().key("current").i64(current).end_object();
    });
}

/// Closes the quest card (`title` empty, no steps, current -1).
pub fn close_quest(ui: &mut UiBridge) {
    send_quest(ui, "", &[], -1);
}

/// `{"t":"dialogue","npc":1,"name":..,"role":..,"lines":[..],"choices":[..]}`
pub fn send_dialogue(
    ui: &mut UiBridge,
    npc: u32,
    name: &str,
    role: &str,
    lines: &[String],
    choices: &[String],
) {
    ui.send(|w| {
        w.begin_object()
            .key("t")
            .str("dialogue")
            .key("npc")
            .u64(u64::from(npc))
            .key("name");
        text(w, name);
        w.key("role");
        text(w, role);
        w.key("lines").begin_array();
        for line in lines {
            text(w, line);
        }
        w.end_array().key("choices").begin_array();
        for choice in choices {
            text(w, choice);
        }
        w.end_array().end_object();
    });
}

/// Closes the dialogue overlay (empty line list).
pub fn close_dialogue(ui: &mut UiBridge) {
    ui.send(|w| {
        w.begin_object()
            .key("t")
            .str("dialogue")
            .key("npc")
            .u64(0)
            .key("name")
            .str("")
            .key("role")
            .str("")
            .key("lines")
            .begin_array()
            .end_array()
            .key("choices")
            .begin_array()
            .end_array()
            .end_object();
    });
}

/// The complete unlocked notebook: every card with its field, tier and concept
/// tags (a bridge addition so the page can show chips), plus the three ladders.
pub fn send_notebook(
    ui: &mut UiBridge,
    notebook: &Notebook,
    graph: &ConceptGraph,
    player: &PlayerModel,
    now_day: f32,
) {
    let ladders = field_ladders(graph, player);
    ui.send(|w| {
        w.begin_object()
            .key("t")
            .str("notebook")
            .key("cards")
            .begin_array();
        for card in notebook.unlocked_cards() {
            write_card(w, card, graph, player, now_day);
        }
        w.end_array().key("ladder").begin_object();
        for field in [Field::Math, Field::Physics, Field::Cs] {
            let ladder = ladders[field.index()];
            w.key(field.as_str())
                .begin_object()
                .key("tier")
                .u64(u64::from(ladder.tier))
                .key("progress")
                .f32(ladder.progress)
                .end_object();
        }
        w.end_object().end_object();
    });
}

fn write_card(
    w: &mut JsonWriter,
    card: &EurekaCard,
    graph: &ConceptGraph,
    player: &PlayerModel,
    now_day: f32,
) {
    let index = graph.index_of(&card.concept);
    let concept = index.and_then(|i| graph.concept(i));
    w.begin_object().key("id");
    card_text(w, &card.id);
    w.key("concept");
    card_text(w, &card.concept);
    w.key("field").str(card.field.as_str()).key("title");
    card_text(w, &card.title);
    w.key("scene");
    card_text(w, &card.scene);
    w.key("intuition");
    card_text(w, &card.intuition);
    w.key("terms").begin_array();
    for term in &card.terms {
        w.begin_object().key("word");
        card_text(w, &term.word);
        w.key("meaning");
        card_text(w, &term.meaning);
        w.end_object();
    }
    w.end_array().key("formal");
    card_text(w, &card.formal);
    w.key("worked");
    card_text(w, &card.worked);
    w.key("deeper");
    card_text(w, &card.deeper);
    w.key("next").begin_array();
    for next in &card.next {
        card_text(w, next);
    }
    w.end_array().key("mistake");
    card_text(w, &card.mistake);
    w.key("tier").u64(u64::from(concept.map_or(0, |c| c.tier)));
    w.key("fading").bool(index.is_some_and(|i| {
        let elapsed = player.last_seen_day(i).map_or(0.0, |seen| now_day - seen);
        retention(player.stability(i), elapsed) < REVIEW_RETENTION
    }));
    w.key("tags").begin_array();
    if let Some(concept) = concept {
        for tag in &concept.tags {
            card_text(w, tag);
        }
    }
    w.end_array().end_object();
}

/// Send the Margin state with its current hint level and the scene it is about.
pub fn send_margin(ui: &mut UiBridge, state: &nerd_margin::MarginState, brief: &str) {
    if let Ok(mut value) = nerd_json::parse(&state.to_json()) {
        if let nerd_json::Value::Obj(fields) = &mut value {
            fields.push((
                "hint_level".to_owned(),
                nerd_json::Value::Num(f64::from(state.hint_level)),
            ));
            if !brief.is_empty() {
                let brief = nerd_json::Value::Str(clean_text(brief));
                fields.push(("brief".to_owned(), brief));
            }
        }
        ui.send(|writer| value.write(writer));
    }
}

/// The settings message with the fields the page owns defaulted to neutral.
pub fn send_settings(
    ui: &mut UiBridge,
    quality: &str,
    render_scale: f32,
    invert_y: bool,
    text_size: f32,
    reduce_motion: bool,
) {
    ui.send(|w| {
        w.begin_object()
            .key("t")
            .str("settings")
            .key("quality")
            .str(quality)
            .key("render_scale")
            .f32(render_scale)
            .key("master")
            .f32(1.0)
            .key("music")
            .f32(1.0)
            .key("effects")
            .f32(1.0)
            .key("invert_y")
            .bool(invert_y)
            .key("reduce_motion")
            .bool(reduce_motion)
            .key("text_size")
            .f32(text_size)
            .end_object();
    });
}

/// `{"t":"saved","slots":[{"slot":1,"label":..}]}`; no slot when nothing is held.
pub fn send_saved(ui: &mut UiBridge, slot_label: Option<&str>) {
    ui.send(|w| {
        w.begin_object()
            .key("t")
            .str("saved")
            .key("slots")
            .begin_array();
        if let Some(label) = slot_label {
            w.begin_object().key("slot").u64(1).key("label");
            text(w, label);
            w.end_object();
        }
        w.end_array().end_object();
    });
}

/// `{"t":"autosave"}`: progress worth keeping happened; the page reads the blob.
pub fn send_autosave(ui: &mut UiBridge) {
    ui.send(|w| {
        w.begin_object().key("t").str("autosave").end_object();
    });
}

/// `{"t":"toast","text":..}`
pub fn send_toast(ui: &mut UiBridge, message: &str) {
    ui.send_text("toast", message);
}

/// `{"t":"error","message":..}`
pub fn send_error(ui: &mut UiBridge, message: &str) {
    ui.send_text("error", message);
}

#[cfg(test)]
mod tests {
    use super::*;
    use nerd_json::parse;

    #[test]
    fn clean_text_unwraps_math_and_drops_braces_and_controls() {
        assert_eq!(
            clean_text("The rule is {{m: y = x^2}} here."),
            "The rule is y = x^2 here."
        );
        assert_eq!(clean_text("a{b}c\u{0}d\n e"), "abc d e");
        assert!(!clean_text("{{m: x}}").contains('{'));
    }

    #[test]
    fn clean_text_caps_length_on_a_char_boundary() {
        let long = "é".repeat(TEXT_LIMIT + 40);
        let out = clean_text(&long);
        assert_eq!(out.chars().count(), TEXT_LIMIT + 1);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn messages_are_valid_json_with_clean_strings() {
        let mut ui = UiBridge::default();
        send_hud(
            &mut ui,
            &Hud {
                mode: "playing",
                heading: 0.5,
                view: 0.5,
                zone: "Landing Cove",
                hour: 12.0,
                weather: "Snow",
                fps: 60.0,
                frame_ms: 16.6,
                x: 1.0,
                y: 2.0,
                z: 3.0,
                load: None,
            },
        );
        send_prompt(&mut ui, Some((1, "Inspect", "the {find}")));
        send_prompt(&mut ui, None);
        send_quest(&mut ui, "Walk {{m: x}}", &["Do it".to_string()], 0);
        send_map(
            &mut ui,
            (1.0, 2.0),
            100.0,
            &[MapPoi {
                kind: "quest",
                x: 3.0,
                z: 4.0,
                label: "Pier",
            }],
        );
        while ui.poll() > 0 {
            let message = std::str::from_utf8(ui.current_bytes()).unwrap();
            let value = parse(message).expect("bridge message must parse");
            assert_no_bad_strings(&value);
        }
    }

    fn assert_no_bad_strings(value: &nerd_json::Value) {
        match value {
            nerd_json::Value::Str(s) => {
                assert!(!s.contains('{') && !s.contains('}'), "brace in {s:?}");
                assert!(!s.chars().any(char::is_control), "control in {s:?}");
            }
            nerd_json::Value::Arr(items) => items.iter().for_each(assert_no_bad_strings),
            nerd_json::Value::Obj(map) => {
                for (key, item) in map {
                    assert!(!key.chars().any(char::is_control));
                    assert_no_bad_strings(item);
                }
            }
            _ => {}
        }
    }
}
