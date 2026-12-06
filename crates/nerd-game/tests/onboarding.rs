//! The first three offers of a fresh game, played through the page protocol
//! (`ui_command` in, UI messages out) over the shipped content: a walk, a
//! straight line, an arc. Each sketch must open the Margin, reject a wrong
//! stroke with feedback, and accept a reference stroke computed from the
//! geometry the Margin message shows.

use nerd_game::director::ONBOARDING_ACTIONS;
use nerd_game::Game;
use nerd_json::Value;
use nerd_margin::generate_puzzle;

const DT_MS: f32 = 16.667;
const FRAME_BUDGET: u32 = 900;
const SEEDS: [u64; 8] = [0, 1, 2, 7, 11, 42, 2026, 0xDEAD_BEEF];

struct Play {
    g: Game,
    frame: u32,
    ui: Vec<Value>,
}

impl Play {
    fn new(seed: u64) -> Self {
        let mut g = Game::new(seed, 2);
        g.resize(1280, 720, 1000);
        g.new_game(seed);
        let mut play = Play {
            g,
            frame: 0,
            ui: Vec::new(),
        };
        play.drain();
        play
    }

    fn drain(&mut self) {
        while self.g.ui_poll() != 0 {
            let text = std::str::from_utf8(self.g.ui.current_bytes())
                .expect("UI message is UTF-8")
                .to_owned();
            self.ui
                .push(nerd_json::parse(&text).unwrap_or_else(|e| panic!("{text}: {e}")));
        }
    }

    fn step(&mut self) {
        self.g
            .frame(f64::from(self.frame) * f64::from(DT_MS), DT_MS);
        self.frame = self.frame.wrapping_add(1);
        self.drain();
    }

    fn command(&mut self, text: String) {
        self.ui.clear();
        self.g.ui_command(text.as_bytes());
        self.drain();
    }

    fn latest(&self, kind: &str) -> Option<&Value> {
        self.ui
            .iter()
            .rev()
            .find(|v| v.get("t").and_then(Value::as_str) == Some(kind))
    }

    /// Frames until the director's next offer has a point of interest.
    fn wait_for_offer(&mut self) -> (u32, f64, f64) {
        self.ui.clear();
        for _ in 0..FRAME_BUDGET {
            if let Some((id, pos)) = self.g.active_poi() {
                return (id, pos.x, pos.z);
            }
            self.step();
        }
        panic!("no offer within {FRAME_BUDGET} frames");
    }

    fn open(&mut self, id: u32, x: f64, z: f64) {
        self.g.teleport(x, z);
        self.command(format!(r#"{{"c":"interact","id":{id}}}"#));
        assert!(
            self.g.encounter_open(),
            "interact at POI {id} opened nothing"
        );
    }

    fn quest_title(&self) -> String {
        self.ui
            .iter()
            .rev()
            .filter(|v| v.get("t").and_then(Value::as_str) == Some("quest"))
            .find_map(|v| v.get("title").and_then(Value::as_str))
            .unwrap_or_default()
            .to_owned()
    }

    fn stroke(&mut self, points: &[[f64; 2]]) {
        let list: Vec<String> = points
            .iter()
            .enumerate()
            .map(|(i, p)| format!("[{},{},{}]", p[0], p[1], i * 16))
            .collect();
        self.command(format!(
            r#"{{"c":"margin_stroke","pts":[{}]}}"#,
            list.join(",")
        ));
    }

    /// Submits and returns `(verified, feedback)` from the Margin message.
    fn submit(&mut self) -> (bool, String) {
        self.command(r#"{"c":"margin_submit"}"#.to_owned());
        let margin = self
            .latest("margin")
            .expect("submit answers with a margin message");
        let verified = margin.get("verified").and_then(Value::as_bool).unwrap();
        let feedback = margin
            .get("result")
            .and_then(|r| r.get("feedback"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        (verified, feedback)
    }
}

fn list(margin: &Value, key: &str) -> Vec<Vec<f64>> {
    margin
        .get(key)
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|row| {
            row.as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_f64().unwrap())
                .collect()
        })
        .collect()
}

/// A stroke a player would draw from what the Margin shows: the line through
/// the marks, or the arc from the launcher over the box onto the target.
/// `wrong` bends it so the goal fails.
fn geometry_stroke(margin: &Value, wrong: bool) -> Vec<[f64; 2]> {
    let goal = margin.get("goal_id").and_then(Value::as_str).unwrap();
    let points = list(margin, "points");
    match goal {
        "path_connect" => {
            let mut points: Vec<[f64; 2]> = points.iter().map(|p| [p[0], p[1]]).collect();
            points.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let (first, last) = (points[0], *points.last().unwrap());
            let lift = if wrong { 3.0 } else { 0.0 };
            (0..=24)
                .map(|i| {
                    let t = f64::from(i) / 24.0;
                    [
                        first[0] + (last[0] - first[0]) * t,
                        first[1] + (last[1] + lift - first[1]) * t,
                    ]
                })
                .collect()
        }
        "obstacle_arc" => {
            let launcher = &points[0];
            let target = list(margin, "targets")[0].clone();
            let top = list(margin, "obstacles")
                .iter()
                .map(|o| o[3])
                .fold(f64::MIN, f64::max);
            let peak = if wrong { 0.3 * top } else { 1.4 * top };
            let d = target[0] - launcher[0];
            (0..=40)
                .map(|i| {
                    let x = d * f64::from(i) / 40.0;
                    [
                        launcher[0] + x,
                        launcher[1] + 4.0 * peak * x * (d - x) / (d * d),
                    ]
                })
                .collect()
        }
        other => panic!("no reference stroke for goal {other}"),
    }
}

fn play_walk(play: &mut Play) {
    let (id, x, z) = play.wait_for_offer();
    assert_eq!(play.quest_title(), ONBOARDING_ACTIONS[0]);
    assert_eq!(play.g.offered_kind(), Some("explore"));
    let cards = play.g.unlocked_cards();
    play.open(id, x, z);
    for _ in 0..FRAME_BUDGET {
        if !play.g.encounter_open() {
            break;
        }
        if let Some((destination, _)) = play.g.encounter_marker() {
            play.g.teleport(destination.x, destination.z);
        }
        play.step();
    }
    assert!(!play.g.encounter_open(), "the walk never finished");
    assert!(play.g.unlocked_cards() > cards, "the walk unlocked no card");
}

/// Plays one sketch offer: the Margin must open with `kind_goal` for `concept`.
fn play_sketch(play: &mut Play, step: usize, kind_goal: &str, concept: &str) {
    let (id, x, z) = play.wait_for_offer();
    assert_eq!(play.quest_title(), ONBOARDING_ACTIONS[step]);
    assert_eq!(play.g.offered_kind(), Some("margin"), "step {step} kind");
    assert_eq!(play.g.last_offer_concept().as_deref(), Some(concept));
    let cards = play.g.unlocked_cards();
    play.open(id, x, z);
    let margin = play.latest("margin").expect("the Margin opens").clone();
    assert_eq!(margin.get("open").and_then(Value::as_bool), Some(true));
    assert_eq!(
        margin.get("goal_id").and_then(Value::as_str),
        Some(kind_goal)
    );
    assert_eq!(
        margin
            .get("hints")
            .and_then(Value::as_array)
            .map(<[Value]>::len),
        Some(3)
    );

    // The shipped solver agrees the puzzle can be solved.
    let seed = margin.get("seed").and_then(Value::as_f64).unwrap() as u64;
    let difficulty = margin.get("difficulty").and_then(Value::as_f64).unwrap() as u8;
    let puzzle = generate_puzzle(kind_goal, seed, difficulty).expect("puzzle");
    assert!(puzzle.evaluate_curve(&puzzle.sample_solution()).solved);

    // A wrong stroke is refused with feedback and leaves the Margin open.
    play.stroke(&geometry_stroke(&margin, true));
    let (verified, feedback) = play.submit();
    assert!(!verified, "step {step}: the wrong stroke was accepted");
    assert!(!feedback.trim().is_empty(), "step {step}: no feedback");
    assert!(play.g.encounter_open());
    play.command(r#"{"c":"margin_clear"}"#.to_owned());

    // The reference stroke is accepted and the encounter then closes itself.
    play.stroke(&geometry_stroke(&margin, false));
    let (verified, feedback) = play.submit();
    assert!(
        verified,
        "step {step}: the reference stroke failed: {feedback}"
    );
    let mut closed = false;
    for _ in 0..FRAME_BUDGET {
        play.step();
        if play
            .latest("margin")
            .is_some_and(|m| m.get("open").and_then(Value::as_bool) == Some(false))
        {
            closed = true;
            break;
        }
    }
    assert!(closed, "step {step}: the Margin never closed after success");
    assert!(!play.g.encounter_open());
    assert!(play.g.unlocked_cards() > cards, "step {step}: no card");
}

#[test]
fn first_three_offers_teach_walk_line_and_arc_for_every_seed() {
    for seed in SEEDS {
        let mut play = Play::new(seed);
        play_walk(&mut play);
        play_sketch(&mut play, 1, "path_connect", "math.arith.number_line");
        play_sketch(&mut play, 2, "obstacle_arc", "phys.kin.projectile");
        assert_eq!(play.g.offers_served(), 3, "seed {seed}");
    }
}
