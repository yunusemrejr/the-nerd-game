//! Crowd step cost: `cargo run --release -p nerd-brain --example crowd_bench`.
//!
//! 64 agents with random brains cross a flat open field with three circular
//! obstacles for 600 steps of 1/60 s; the example prints the mean and the 99th
//! percentile of one `Crowd::update` in microseconds. The budget is 400 us.

use std::time::Instant;

use nerd_brain::crowd::{Crowd, CrowdEvent, Point, WorldQuery};
use nerd_brain::Rng;
use nerd_math::Vec2;

const AGENTS: usize = 64;
const STEPS: usize = 600;
const DT: f32 = 1.0 / 60.0;
const FIELD: f32 = 60.0;
const BUDGET_US: f64 = 400.0;

/// A flat field with a few round obstacles.
struct Field {
    circles: [(Vec2, f32); 3],
}

impl WorldQuery for Field {
    fn ground_height(&self, _x: f64, _z: f64) -> f32 {
        0.0
    }

    fn ray(&self, origin: Vec2, direction: Vec2, range: f32) -> f32 {
        let mut nearest = range;
        for (centre, radius) in &self.circles {
            let to_centre = Vec2::new(centre.x - origin.x, centre.y - origin.y);
            let along = to_centre.x * direction.x + to_centre.y * direction.y;
            if along <= 0.0 {
                continue;
            }
            let miss_sq = to_centre.x * to_centre.x + to_centre.y * to_centre.y - along * along;
            let chord_sq = radius * radius - miss_sq;
            if chord_sq < 0.0 {
                continue;
            }
            let hit = along - chord_sq.sqrt();
            if hit >= 0.0 && hit < nearest {
                nearest = hit;
            }
        }
        nearest
    }
}

fn random_point(rng: &mut Rng) -> Point {
    [
        f64::from(rng.range(-FIELD, FIELD)),
        f64::from(rng.range(-FIELD, FIELD)),
    ]
}

fn main() {
    let field = Field {
        circles: [
            (Vec2::new(-15.0, 5.0), 6.0),
            (Vec2::new(10.0, -12.0), 8.0),
            (Vec2::new(20.0, 18.0), 5.0),
        ],
    };
    let mut crowd = Crowd::random(AGENTS, 2024).expect("64 agents fit");
    let mut rng = Rng::new(99);
    for slot in 0..AGENTS {
        crowd.place(
            slot,
            random_point(&mut rng),
            rng.range(0.0, std::f32::consts::TAU),
        );
        crowd.set_goal(slot, Some(random_point(&mut rng)));
    }

    let mut micros = Vec::with_capacity(STEPS);
    let mut arrivals = 0usize;
    for _ in 0..STEPS {
        let started = Instant::now();
        crowd.update(DT, &field);
        micros.push(started.elapsed().as_secs_f64() * 1e6);
        let arrived: Vec<u16> = crowd
            .events()
            .iter()
            .filter_map(|event| match event {
                CrowdEvent::Arrived { agent } => Some(*agent),
                _ => None,
            })
            .collect();
        arrivals += arrived.len();
        for agent in arrived {
            crowd.set_goal(usize::from(agent), Some(random_point(&mut rng)));
        }
    }

    let mean = micros.iter().sum::<f64>() / micros.len() as f64;
    let max = micros.iter().copied().fold(0.0, f64::max);
    micros.sort_by(f64::total_cmp);
    let p99 = micros[(micros.len() * 99).div_ceil(100) - 1];
    println!(
        "crowd of {AGENTS}, {STEPS} steps at dt 1/60: mean {mean:.1} us, p99 {p99:.1} us, max {max:.1} us, {arrivals} arrivals, state hash {:016x}",
        crowd.state_hash()
    );
    println!(
        "budget {BUDGET_US:.0} us per update: {}",
        if p99 < BUDGET_US { "met" } else { "MISSED" }
    );
}
