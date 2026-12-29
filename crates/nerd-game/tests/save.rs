//! A save keeps what the player learned, not only where they stood.

use nerd_game::content::Content;
use nerd_game::Game;
use nerd_json::{parse, Value};
use nerd_tutor::player::PlayerModel;

const DT_MS: f32 = 16.667;
const DAY_SECONDS: f64 = 1200.0;

fn started(seed: u64) -> Game {
    let mut g = Game::new(seed, 2);
    g.resize(1280, 720, 1000);
    g.new_game(seed);
    g
}

fn drain(g: &mut Game) -> Vec<Value> {
    let mut out = Vec::new();
    while g.ui_poll() > 0 {
        let text = std::str::from_utf8(g.ui.current_bytes()).expect("UTF-8 message");
        out.push(parse(text).expect("JSON message"));
    }
    out
}

fn is(message: &Value, kind: &str) -> bool {
    message.get("t").and_then(Value::as_str) == Some(kind)
}

fn frames(g: &mut Game, count: u32) -> Vec<Value> {
    let mut out = Vec::new();
    for _ in 0..count {
        g.frame(0.0, DT_MS);
        out.extend(drain(g));
    }
    out
}

/// Finish the walking encounter that opens every game, and return its messages.
fn finish_first_walk(g: &mut Game) -> Vec<Value> {
    let mut out = frames(g, 60);
    let (id, pos) = g.active_poi().expect("the first offer stands");
    g.teleport(pos.x, pos.z);
    g.ui_command(format!(r#"{{"c":"interact","id":{id}}}"#).as_bytes());
    assert!(g.encounter_open());
    let (ring, _) = g
        .encounter_marker()
        .expect("the first walk has a destination");
    g.teleport(ring.x, ring.z);
    out.extend(frames(g, 5));
    assert!(!g.encounter_open());
    out
}

#[test]
fn learning_cards_and_onboarding_survive_a_round_trip() {
    let mut g = started(7);
    finish_first_walk(&mut g);
    let (cards, attempts) = (g.unlocked_cards(), g.attempts_total());
    assert!(
        cards >= 1 && attempts >= 1,
        "{cards} cards, {attempts} attempts"
    );
    // The second onboarding offer stands: a straight line in the Margin.
    frames(&mut g, 120);
    let (_, poi) = g.active_poi().expect("the second offer stands");
    let (kind, concept, served) = (g.offered_kind(), g.last_offer_concept(), g.offers_served());
    assert_eq!(kind, Some("margin"));

    let blob = g.save_bytes().to_vec();
    let mut h = Game::new(1, 2);
    assert_eq!(h.load_blob(&blob), 0);
    assert_eq!(h.unlocked_cards(), cards);
    assert_eq!(h.attempts_total(), attempts);
    assert_eq!(h.offers_served(), served);
    assert_eq!(h.last_offer_concept(), concept);
    assert_eq!(h.offered_kind(), kind);
    let (_, back) = h.active_poi().expect("the saved offer stands again");
    assert!((back.x - poi.x).hypot(back.z - poi.z) < 1e-6);
    let notebook = drain(&mut h)
        .into_iter()
        .rfind(|m| is(m, "notebook"))
        .expect("the page gets the restored notebook");
    let listed = notebook.get("cards").and_then(Value::as_array).unwrap();
    assert_eq!(listed.len(), cards);
    // Saving the loaded game writes the same progress again.
    let again = parse(std::str::from_utf8(h.save_bytes()).unwrap()).unwrap();
    let first = parse(std::str::from_utf8(&blob).unwrap()).unwrap();
    for key in ["cards", "learner", "director", "offer", "zone"] {
        assert_eq!(again.get(key), first.get(key), "{key}");
    }
}

#[test]
fn an_open_encounter_comes_back_as_its_offer() {
    let mut g = started(11);
    frames(&mut g, 60);
    let (id, pos) = g.active_poi().expect("the first offer stands");
    g.teleport(pos.x, pos.z);
    g.ui_command(format!(r#"{{"c":"interact","id":{id}}}"#).as_bytes());
    assert!(g.encounter_open());
    let concept = g.last_offer_concept();
    let blob = g.save_bytes().to_vec();

    let mut h = Game::new(1, 2);
    assert_eq!(h.load_blob(&blob), 0);
    assert!(!h.encounter_open(), "an encounter resumes from its start");
    assert!(h.active_poi().is_some(), "and is not skipped");
    assert_eq!(h.last_offer_concept(), concept);
    assert_eq!(h.offers_served(), 1);
}

#[test]
fn progress_asks_the_page_to_autosave() {
    let mut g = started(7);
    assert!(
        !frames(&mut g, 60).iter().any(|m| is(m, "autosave")),
        "arriving is not progress"
    );
    assert!(finish_first_walk(&mut g).iter().any(|m| is(m, "autosave")));
}

#[test]
fn version_one_saves_still_load() {
    let mut g = Game::new(1, 2);
    let v1 =
        br#"{"v":1,"seed_lo":9,"seed_hi":0,"time":30,"x":4,"z":-200,"heading":1,"invert_y":true}"#;
    assert_eq!(g.load_blob(v1), 0);
    assert_eq!(g.player_pos().x, 4.0);
    assert_eq!(g.unlocked_cards(), 0);
}

#[test]
fn a_broken_save_changes_nothing() {
    let mut g = started(7);
    finish_first_walk(&mut g);
    let good = String::from_utf8(g.save_bytes().to_vec()).unwrap();
    let (cards, at) = (g.unlocked_cards(), g.player_pos());
    for bad in [
        good.replace("\"v\":2", "\"v\":3"),
        good.replace("\"learner\":", "\"learned\":"),
        good.replace("\"director\":", "\"producer\":"),
        good.replace("\"attempts\":1", "\"attempts\":-1"),
        good.replace("\"cards\":[\"", "\"cards\":[7,\""),
    ] {
        assert_ne!(bad, good);
        assert_eq!(g.load_blob(bad.as_bytes()), 2, "{bad}");
        assert_eq!(g.unlocked_cards(), cards);
        assert_eq!(g.player_pos(), at);
    }
}

#[test]
fn a_save_outlives_the_concepts_it_was_made_with() {
    let mut g = started(7);
    finish_first_walk(&mut g);
    let text = String::from_utf8(g.save_bytes().to_vec()).unwrap();
    let old = text
        .replace("math.arith.counting", "math.arith.retired")
        .replace("\"cards\":[\"", "\"cards\":[\"eur.retired\",\"");
    let cards = g.unlocked_cards();
    let mut h = Game::new(1, 2);
    assert_eq!(h.load_blob(old.as_bytes()), 0);
    assert_eq!(h.unlocked_cards(), cards, "known cards stay");
}

#[test]
fn learner_save_round_trips_exactly() {
    let content = Content::load().expect("embedded content");
    let mut model = PlayerModel::new(&content.graph);
    for step in 0..60usize {
        model.record(
            step * 7 % content.graph.len(),
            step % 3 != 0,
            step % 4 == 0,
            12.5,
            step as f32 * 0.1,
        );
    }
    let write = |model: &PlayerModel| {
        let mut w = nerd_json::JsonWriter::with_capacity(1024);
        model.write_save(&content.graph, &mut w);
        w.into_string()
    };
    let text = write(&model);
    let back = PlayerModel::from_save(&parse(&text).unwrap(), &content.graph).expect("restores");
    assert_eq!(write(&back), text);
    assert_eq!(back.to_json(), model.to_json());
}

/// The save with the world's clock, and with it the tutor's, at `time` seconds.
fn at_time(blob: &[u8], time: f64) -> Vec<u8> {
    fn set(value: &mut Value, key: &str, to: f64) {
        let Value::Obj(fields) = value else {
            panic!("no object around {key}");
        };
        let field = fields.iter_mut().find(|(name, _)| name == key).unwrap();
        field.1 = Value::Num(to);
    }
    let mut value = parse(std::str::from_utf8(blob).unwrap()).unwrap();
    set(&mut value, "time", time);
    let Value::Obj(fields) = &mut value else {
        panic!("a save is an object");
    };
    let director = fields.iter_mut().find(|(name, _)| name == "director");
    set(&mut director.unwrap().1, "day", time / DAY_SECONDS);
    let mut writer = nerd_json::JsonWriter::new();
    value.write(&mut writer);
    writer.into_string().into_bytes()
}

/// Whether the last notebook in `messages` marks its first card as fading.
fn fading(messages: &[Value]) -> Option<bool> {
    let notebook = messages.iter().rfind(|m| is(m, "notebook"))?;
    notebook
        .get("cards")?
        .as_array()?
        .first()?
        .get("fading")?
        .as_bool()
}

#[test]
fn opening_the_notebook_shows_what_has_faded_since() {
    let mut g = started(7);
    finish_first_walk(&mut g);
    let blob = g.save_bytes().to_vec();
    let mut h = Game::new(1, 2);
    // The last ten seconds in which the first note is still fresh.
    let fresh = (1..400)
        .map(|n| f64::from(n) * 10.0)
        .find(|time| {
            assert_eq!(h.load_blob(&at_time(&blob, time + 10.0)), 0);
            fading(&drain(&mut h)) == Some(true)
        })
        .expect("a note fades in the end");
    assert_eq!(h.load_blob(&at_time(&blob, fresh)), 0);
    assert_eq!(fading(&drain(&mut h)), Some(false));

    for _ in 0..200 {
        h.frame(0.0, 100.0);
        assert_eq!(
            fading(&drain(&mut h)),
            None,
            "nothing is sent while walking"
        );
    }
    h.ui_command(br#"{"c":"pause"}"#);
    assert_eq!(fading(&drain(&mut h)), Some(true));
}
