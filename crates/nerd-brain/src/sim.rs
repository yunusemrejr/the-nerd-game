//! Small seeded obstacle world for offline steering evaluation.
use crate::steer::{SteerInput, SteerOutput};
use crate::{Mlp, Rng};

const DT: f32 = 0.1;
const RANGE: f32 = 4.0;

#[derive(Clone, Copy)]
struct Circle {
    x: f32,
    z: f32,
    radius: f32,
}

pub fn fitness(seed: u64, mut controller: impl FnMut(&SteerInput) -> SteerOutput) -> f32 {
    let mut rng = Rng::new(seed);
    let mut obstacles = [Circle {
        x: 0.0,
        z: 0.0,
        radius: 0.0,
    }; 8];
    for obstacle in &mut obstacles {
        *obstacle = Circle {
            x: rng.range(-7.0, 7.0),
            z: rng.range(-7.0, 7.0),
            radius: rng.range(0.4, 1.0),
        };
    }
    let (mut x, mut z, mut heading, mut speed, mut angular) = (
        0.0_f32,
        0.0_f32,
        rng.range(-std::f32::consts::PI, std::f32::consts::PI),
        0.0_f32,
        0.0_f32,
    );
    let (mut gx, mut gz) = (rng.range(-6.0, 6.0), rng.range(-6.0, 6.0));
    let mut score = 0.0;
    let mut previous_turn = 0.0;
    for _ in 0..250 {
        let dx = gx - x;
        let dz = gz - z;
        let dist = dx.hypot(dz).max(1e-6);
        let (sin, cos) = heading.sin_cos();
        let mut input = [0.0; 16];
        input[0] = (dx * cos + dz * sin) / dist;
        input[1] = (dz * cos - dx * sin) / dist;
        input[2] = (dist / 12.0).min(1.0);
        for (i, angle) in [-0.8_f32, -1.4, 0.0, 1.4, 0.8].iter().enumerate() {
            let (s, c) = (heading + angle).sin_cos();
            let mut hit = RANGE;
            for o in &obstacles {
                let ox = o.x - x;
                let oz = o.z - z;
                let projection = ox * c + oz * s;
                let discriminant =
                    o.radius * o.radius - (ox * ox + oz * oz - projection * projection);
                if discriminant >= 0.0 {
                    let t = projection - discriminant.sqrt();
                    if t >= 0.0 {
                        hit = hit.min(t);
                    }
                }
            }
            input[3 + i] = hit / RANGE;
        }
        input[8] = speed;
        input[9] = angular;
        input[10..13].copy_from_slice(&[0.5, 0.5, 0.5]);
        input[13] = 0.5;
        let out = controller(&SteerInput(input));
        let turn = if out.turn.is_finite() {
            out.turn.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let target = if out.speed.is_finite() {
            out.speed.clamp(0.0, 1.0)
        } else {
            0.0
        };
        angular += (turn - angular) * 0.3;
        speed += (target - speed) * 0.3;
        heading += angular * DT * 2.0;
        let nx = x + heading.cos() * speed * DT * 2.0;
        let nz = z + heading.sin() * speed * DT * 2.0;
        if obstacles
            .iter()
            .any(|o| (nx - o.x).hypot(nz - o.z) < o.radius + 0.2)
        {
            score -= 0.5;
            speed = 0.0;
        } else {
            x = nx;
            z = nz;
        }
        score += (dist - (gx - x).hypot(gz - z)) * 2.0;
        score -= (turn - previous_turn).abs() * 0.01;
        previous_turn = turn;
        if (gx - x).hypot(gz - z) < 0.6 {
            score += 15.0;
            gx = rng.range(-6.0, 6.0);
            gz = rng.range(-6.0, 6.0);
        }
    }
    score
}

pub fn network_output(net: &mut Mlp, input: &SteerInput) -> SteerOutput {
    let mut out = [0.0; 4];
    net.forward(&input.0, &mut out);
    SteerOutput {
        turn: out[0].clamp(-1.0, 1.0),
        speed: (out[1] * 0.5 + 0.5).clamp(0.0, 1.0),
        interact: (out[2] * 0.5 + 0.5).clamp(0.0, 1.0),
        speak: (out[3] * 0.5 + 0.5).clamp(0.0, 1.0),
    }
}

pub fn baseline(input: &SteerInput) -> SteerOutput {
    let a = &input.0;
    let avoid = (1.0 - a[3]) + (1.0 - a[4]) - (1.0 - a[6]) - (1.0 - a[7]);
    SteerOutput {
        turn: (a[1].atan2(a[0]) * 1.5 + avoid * 1.2).clamp(-1.0, 1.0),
        speed: (0.25 + 0.75 * a[5]).clamp(0.0, 1.0),
        interact: 0.0,
        speak: 0.0,
    }
}
