//! What the world lets you hear: a door when you walk through it, the room's echo, and the creatures around.

use nerd_game::Game;

const DT_MS: f32 = 16.667;
const DOOR: u32 = 7;
const ZONE: u32 = 3;
const CREATURE: u32 = 6;

struct Listener {
    g: Game,
    frame: u32,
}

impl Listener {
    fn new() -> Self {
        let mut g = Game::new(7, 2);
        g.resize(1280, 720, 1000);
        g.new_game(7);
        let mut listener = Self { g, frame: 0 };
        listener.hear(120);
        listener
    }

    /// Every audio event of the next `frames` frames.
    fn hear(&mut self, frames: u32) -> Vec<(u32, [f32; 3])> {
        let mut heard = Vec::new();
        for _ in 0..frames {
            self.g
                .frame(f64::from(self.frame) * f64::from(DT_MS), DT_MS);
            self.frame += 1;
            while self.g.ui_poll() != 0 {}
            let view = self.g.packet().view();
            for event in view.audio.as_chunks::<4>().0 {
                let [kind, a, b, c] = *event;
                heard.push((kind, [a, b, c].map(f32::from_bits)));
            }
        }
        heard
    }
}

fn of(kind: u32, heard: &[(u32, [f32; 3])]) -> Vec<[f32; 3]> {
    heard
        .iter()
        .filter(|(k, _)| *k == kind)
        .map(|(_, values)| *values)
        .collect()
}

#[test]
fn walking_through_a_door_is_heard_and_a_jump_is_not() {
    let mut play = Listener::new();
    let canteen = &nerd_world::buildings::BUILDINGS[1];
    let front = canteen.z - f64::from(canteen.half_z);
    play.g.teleport(canteen.x, front - 1.0);
    play.hear(2);

    play.g.teleport(canteen.x, front + 1.0);
    let heard = play.hear(2);
    assert_eq!(of(DOOR, &heard), [[1.0, 0.0, 0.0]], "the door opens");
    assert!(
        of(ZONE, &heard).iter().any(|zone| zone[2] == 1.0),
        "the room echoes"
    );
    assert!(of(DOOR, &play.hear(60)).is_empty(), "once");

    play.g.teleport(canteen.x, front - 1.0);
    let heard = play.hear(2);
    assert_eq!(of(DOOR, &heard), [[0.0, 0.0, 0.0]], "and closes");
    assert!(of(ZONE, &heard).iter().any(|zone| zone[2] == 0.0));

    play.g.teleport(canteen.x, front - 60.0);
    play.hear(2);
    play.g.teleport(canteen.x, canteen.z);
    let heard = play.hear(2);
    assert!(of(DOOR, &heard).is_empty(), "no door on arriving by jump");
    assert!(of(ZONE, &heard).iter().any(|zone| zone[2] == 1.0));
}

#[test]
fn creatures_call_now_and_then() {
    // Next to the hare at the landing, which may hop out of earshot, and amid the other three.
    for (x, z, expected, at_least) in [(9.0, -262.0, 0..=0, 1), (148.0, 70.0, 1..=3, 2)] {
        let mut play = Listener::new();
        play.g.teleport(x, z);
        let calls = of(CREATURE, &play.hear(2400));
        assert!(
            (at_least..=5).contains(&calls.len()),
            "{} calls in 40 seconds at {x}, {z}",
            calls.len()
        );
        for [species, distance, pan] in calls {
            assert!(expected.contains(&(species as u32)), "species {species}");
            assert!((0.0..=1.0).contains(&distance));
            assert!((-1.0..=1.0).contains(&pan));
        }
    }
    let mut play = Listener::new();
    play.g.teleport(-160.0, -140.0);
    assert!(of(CREATURE, &play.hear(700)).is_empty(), "nobody is near");
}
