//! Fixed-step projectile simulation for Margin encounters.
use crate::{CurveKind, FittedCurve, Vec2};

/// Simulation time step in seconds.
pub const DT: f64 = 1.0 / 120.0;

/// Circular target, in simulation metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub center: Vec2,
    pub radius: f64,
}

/// An axis-aligned solid obstacle, in simulation metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    pub min: Vec2,
    pub max: Vec2,
}

/// The result of a physical or mathematical trial.
#[derive(Clone, Debug, PartialEq)]
pub struct SimOutcome {
    pub solved: bool,
    pub score: f64,
    pub trajectory: Vec<Vec2>,
    pub feedback: String,
    pub physical_event: String,
}

fn invalid() -> SimOutcome {
    SimOutcome {
        solved: false,
        score: 0.0,
        trajectory: Vec::new(),
        feedback: "Draw a valid projectile arc.".into(),
        physical_event: "invalid_arc".into(),
    }
}

/// Sample a player's signal against the encounter's source and measurements.
pub fn signal(goal: &str, curve: &FittedCurve, given: &[FittedCurve]) -> SimOutcome {
    let valid_kind = match goal {
        "wave_cancel" | "wave_resonate" | "fourier_match" => {
            matches!(curve, FittedCurve::Sine { .. })
        }
        "decay_match" | "growth_cap" => matches!(curve, FittedCurve::Exponential { .. }),
        _ => false,
    };
    let Some(source) = given.first() else {
        return invalid();
    };
    if !valid_kind {
        return signal_failure("Choose the curve shown in the notebook.");
    }
    let (start, end) = if matches!(goal, "decay_match" | "growth_cap") {
        (0.0, 6.0)
    } else {
        (0.0, 12.0)
    };
    let covers = match curve {
        FittedCurve::Sine { min_x, max_x, .. } | FittedCurve::Exponential { min_x, max_x, .. } => {
            min_x.is_finite() && max_x.is_finite() && *min_x <= start + 0.05 && *max_x >= end - 0.05
        }
        _ => false,
    };
    if !covers {
        return signal_failure("Extend the curve across the full interval.");
    }
    let mut trajectory = Vec::with_capacity(241);
    let (mut error, mut source_power, mut combined_power) = (0.0, 0.0, 0.0);
    let mut overshoot = false;
    let cap = match source {
        FittedCurve::Exponential { offset, .. } => *offset,
        _ => 0.0,
    };
    for i in 0..=240 {
        let x = start + (end - start) * f64::from(i) / 240.0;
        let Some(y) = curve.eval_y(x).filter(|v| v.is_finite() && v.abs() < 1e6) else {
            return signal_failure("The trace became unstable.");
        };
        let Some(base) = source.eval_y(x).filter(|v| v.is_finite()) else {
            return signal_failure("The source trace is invalid.");
        };
        let target = if goal == "fourier_match" {
            let Some(harmonic) = given
                .get(1)
                .and_then(|c| c.eval_y(x))
                .filter(|v| v.is_finite())
            else {
                return signal_failure("The signal is missing a harmonic.");
            };
            base + harmonic
        } else {
            base
        };
        let difference = if goal == "wave_cancel" {
            y + base
        } else {
            y - target
        };
        error += difference * difference;
        source_power += base * base;
        combined_power += (y + base) * (y + base);
        overshoot |= goal == "growth_cap" && y > cap + 0.01;
        trajectory.push(Vec2::new(
            x,
            if goal == "wave_cancel" || goal == "wave_resonate" {
                y + base
            } else {
                y
            },
        ));
    }
    let rms = (error / 241.0).sqrt();
    let reference = (source_power / 241.0).sqrt();
    let solved = if goal == "wave_resonate" {
        rms < reference * 0.25 && combined_power.sqrt() >= source_power.sqrt() * 1.8
    } else {
        rms < if goal == "fourier_match" {
            0.12
        } else {
            0.12 * reference.max(1.0)
        } && !overshoot
    };
    let (feedback, event) = match (goal, solved) {
        ("wave_cancel", true) => ("The waves cancel.", "wave_cancelled"),
        ("wave_cancel", false) => (
            "A residual wave remains. Adjust the phase and amplitude.",
            "residual_wave",
        ),
        ("wave_resonate", true) => ("The waves reinforce each other.", "resonance"),
        ("wave_resonate", false) => (
            "The oscillation is weak. Bring the waves into step.",
            "weak_response",
        ),
        ("growth_cap", false) if overshoot => ("The trace crosses the cap.", "cap_overshoot"),
        (_, true) => ("The trace follows the measurements.", "trace_matched"),
        _ => ("The trace drifts from the measurements.", "trace_missed"),
    };
    SimOutcome {
        solved,
        score: (1.0 / (1.0 + rms)).clamp(0.0, 1.0),
        trajectory,
        feedback: feedback.into(),
        physical_event: event.into(),
    }
}

fn signal_failure(feedback: &str) -> SimOutcome {
    SimOutcome {
        solved: false,
        score: 0.0,
        trajectory: vec![],
        feedback: feedback.into(),
        physical_event: "invalid_trace".into(),
    }
}

/// Compare a curve with observed positions of a creature.
pub fn creature(curve: &FittedCurve, observations: &[Vec2], allowed: &[CurveKind]) -> SimOutcome {
    let kind = match curve {
        FittedCurve::Line { .. } => CurveKind::Line,
        FittedCurve::Parabola { .. } => CurveKind::Parabola,
        FittedCurve::Circle { .. } => CurveKind::Circle,
        FittedCurve::Sine { .. } => CurveKind::Sine,
        FittedCurve::Exponential { .. } => CurveKind::Exponential,
    };
    if !allowed.contains(&kind)
        || observations.len() < 3
        || observations
            .iter()
            .any(|p| !p.x.is_finite() || !p.y.is_finite())
    {
        return signal_failure("Trace the creature's observed movement.");
    }
    let trajectory = curve.sample_points(241);
    if trajectory.len() < 2
        || trajectory
            .iter()
            .any(|p| !p.x.is_finite() || !p.y.is_finite())
    {
        return signal_failure("The movement trace is invalid.");
    }
    let error = observations
        .iter()
        .map(|p| {
            trajectory
                .windows(2)
                .map(|s| segment_distance(s[0], s[1], *p))
                .fold(f64::INFINITY, f64::min)
                .powi(2)
        })
        .sum::<f64>();
    let rms = (error / observations.len() as f64).sqrt();
    let solved = rms < 0.12;
    SimOutcome {
        solved,
        score: 1.0 / (1.0 + rms),
        trajectory,
        feedback: if solved {
            "The creature follows the trace."
        } else {
            "The creature's movement falls out of step."
        }
        .into(),
        physical_event: if solved {
            "creature_matched"
        } else {
            "creature_out_of_step"
        }
        .into(),
    }
}

fn surface(curve: &FittedCurve, x: f64) -> Option<(f64, f64)> {
    match *curve {
        FittedCurve::Line {
            a,
            b,
            c,
            start,
            end,
        } if b.abs() > 1e-9 && x >= start.x.min(end.x) - 0.01 && x <= start.x.max(end.x) + 0.01 => {
            Some((-(a * x + c) / b, -a / b))
        }
        FittedCurve::Parabola {
            a,
            b,
            c,
            min_x,
            max_x,
        } if x >= min_x - 0.01 && x <= max_x + 0.01 => Some(((a * x + b) * x + c, 2.0 * a * x + b)),
        _ => None,
    }
    .filter(|(y, slope)| y.is_finite() && slope.is_finite() && y.abs() < 1e5 && slope.abs() < 1e3)
}

fn gravity_acceleration(position: Vec2, center: Vec2) -> Option<Vec2> {
    let dx = position.x - center.x;
    let dy = position.y - center.y;
    let r = dx.hypot(dy);
    if !r.is_finite() || !(0.05..=1e4).contains(&r) {
        return None;
    }
    let scale = -1.0 / (r * r * r);
    Some(Vec2::new(dx * scale, dy * scale))
}

/// Integrate central gravity using velocity Verlet at 120 Hz (GM = 1).
pub fn gravity(goal: &str, curve: &FittedCurve, points: &[Vec2], targets: &[Target]) -> SimOutcome {
    let (Some(&center), Some(&launch), Some(&target)) =
        (points.first(), points.get(1), targets.first())
    else {
        return signal_failure("The orbit is missing its mass, launch, or target.");
    };
    if ![
        center.x,
        center.y,
        launch.x,
        launch.y,
        target.center.x,
        target.center.y,
        target.radius,
    ]
    .iter()
    .all(|v| v.is_finite())
        || target.radius <= 0.0
    {
        return signal_failure("The orbital coordinates are invalid.");
    }
    let tangent = match curve {
        FittedCurve::Circle {
            center: guide,
            radius,
            closed,
            ..
        } if radius.is_finite()
            && *radius > 0.0
            && (distance(*guide, launch) - radius).abs() < 0.15
            && (goal != "orbit_stable"
                || (*closed
                    && distance(*guide, center) < 0.15
                    && (*radius - target.radius).abs() < 0.15)) =>
        {
            let dx = launch.x - guide.x;
            let dy = launch.y - guide.y;
            let n = dx.hypot(dy);
            Vec2::new(-dy / n, dx / n)
        }
        FittedCurve::Parabola { .. } if goal == "slingshot_capture" => {
            let Some((y, slope)) = surface(curve, launch.x) else {
                return signal_failure("The guide misses the launch point.");
            };
            if (y - launch.y).abs() > 0.15 {
                return signal_failure("The guide misses the launch point.");
            }
            let n = (1.0 + slope * slope).sqrt();
            Vec2::new(1.0 / n, slope / n)
        }
        _ => return signal_failure("The guide misses the launch point or orbit."),
    };
    let radius = distance(launch, center);
    if radius < 0.05 || !radius.is_finite() {
        return signal_failure("The launch is too close to the mass.");
    }
    let speed = (1.0 / radius).sqrt()
        * if goal == "slingshot_capture" {
            0.85
        } else {
            1.0
        };
    let mut velocity = Vec2::new(tangent.x * speed, tangent.y * speed);
    let mut position = launch;
    let mut trajectory = vec![launch];
    let mut solved = false;
    let mut event = "orbit_unstable";
    let steps = if goal == "orbit_stable" {
        (std::f64::consts::TAU * radius.powf(1.5) / DT).ceil() as usize
    } else {
        (30.0 / DT) as usize
    };
    if steps > 7200 {
        return signal_failure("The orbit takes too long to test.");
    }
    let mut stable = true;
    for _ in 0..steps {
        let Some(accel) = gravity_acceleration(position, center) else {
            stable = false;
            break;
        };
        let next = Vec2::new(
            position.x + velocity.x * DT + 0.5 * accel.x * DT * DT,
            position.y + velocity.y * DT + 0.5 * accel.y * DT * DT,
        );
        let Some(next_accel) = gravity_acceleration(next, center) else {
            stable = false;
            break;
        };
        velocity.x += 0.5 * (accel.x + next_accel.x) * DT;
        velocity.y += 0.5 * (accel.y + next_accel.y) * DT;
        let r = distance(next, center);
        let energy = 0.5 * (velocity.x * velocity.x + velocity.y * velocity.y) - 1.0 / r;
        if goal == "orbit_stable" && (r - target.radius).abs() > 0.15 {
            stable = false;
        }
        if goal == "slingshot_capture"
            && segment_circle(position, next, target).is_some()
            && energy < 0.0
        {
            solved = true;
            event = "probe_captured";
        }
        trajectory.push(next);
        position = next;
        if !stable || solved {
            break;
        }
    }
    if goal == "orbit_stable" && stable && trajectory.len() == steps + 1 {
        solved = true;
        event = "orbit_stable";
    }
    if goal == "slingshot_capture" && !solved {
        event = "capture_missed";
    }
    SimOutcome {
        solved,
        score: if solved { 1.0 } else { 0.0 },
        trajectory,
        feedback: match event {
            "orbit_stable" => "The body stayed in orbit for a full revolution.",
            "probe_captured" => "The probe entered the capture region on a bound orbit.",
            "capture_missed" => "The probe missed the capture region or escaped.",
            _ => "The body left the allowed orbit.",
        }
        .into(),
        physical_event: event.into(),
    }
}

/// Simulate a puck constrained to a curve, or a projectile bouncing from it.
pub fn mechanics(
    goal: &str,
    curve: &FittedCurve,
    points: &[Vec2],
    targets: &[Target],
) -> SimOutcome {
    let (Some(&launch), Some(&target)) = (points.first(), targets.first()) else {
        return signal_failure("The trial is missing its launch or target.");
    };
    if ![
        launch.x,
        launch.y,
        target.center.x,
        target.center.y,
        target.radius,
    ]
    .iter()
    .all(|x| x.is_finite())
        || target.radius <= 0.0
    {
        return signal_failure("The trial has invalid coordinates.");
    }
    let mut position = launch;
    let mut trajectory = vec![position];
    let mut solved = false;
    let mut event = "puck_stopped";
    if goal == "bounce_bank" {
        let mut velocity = Vec2::new(3.0, -2.0);
        let mut bounced = false;
        event = "missed_bank";
        for _ in 0..600 {
            let next = Vec2::new(
                position.x + velocity.x * DT,
                position.y + velocity.y * DT - 4.9 * DT * DT,
            );
            velocity.y -= 9.8 * DT;
            if !bounced {
                if let (Some((y0, _)), Some((y1, slope))) =
                    (surface(curve, position.x), surface(curve, next.x))
                {
                    let (d0, d1) = (position.y - y0, next.y - y1);
                    if d0 >= 0.0 && d1 <= 0.0 {
                        let t = d0 / (d0 - d1);
                        let hit = Vec2::new(
                            position.x + t * (next.x - position.x),
                            position.y + t * (next.y - position.y),
                        );
                        let norm = (1.0 + slope * slope).sqrt();
                        let normal = Vec2::new(-slope / norm, 1.0 / norm);
                        let dot = velocity.x * normal.x + velocity.y * normal.y;
                        velocity.x -= 1.85 * dot * normal.x;
                        velocity.y -= 1.85 * dot * normal.y;
                        position = hit;
                        trajectory.push(position);
                        bounced = true;
                        event = "rebound_missed";
                        continue;
                    }
                }
            } else if segment_circle(position, next, target).is_some() {
                solved = true;
                event = "target_reached";
            }
            trajectory.push(next);
            position = next;
            if solved || position.y < launch.y - 20.0 || position.x.abs() > 100.0 {
                break;
            }
        }
    } else if matches!(goal, "bridge_cross" | "ramp_climb") {
        let Some((y, _)) = surface(curve, launch.x) else {
            return signal_failure("The surface does not reach the launch point.");
        };
        if (y - launch.y).abs() > 0.32 {
            return signal_failure("The puck falls before reaching the surface.");
        }
        position.y = y;
        let mut speed = if goal == "ramp_climb" { 6.0 } else { 3.0 };
        for _ in 0..1200 {
            let Some((_, slope)) = surface(curve, position.x) else {
                event = "fell_off";
                break;
            };
            let norm = (1.0 + slope * slope).sqrt();
            speed += (-9.8 * slope / norm - 0.08 * 9.8 / norm) * DT;
            if speed <= 0.0 {
                break;
            }
            let x = position.x + speed * DT / norm;
            let Some((y, _)) = surface(curve, x) else {
                if distance(position, target.center) <= target.radius {
                    solved = true;
                    event = "target_reached";
                } else {
                    event = "fell_off";
                }
                break;
            };
            let next = Vec2::new(x, y);
            if segment_circle(position, next, target).is_some() {
                solved = true;
                event = "target_reached";
            }
            trajectory.push(next);
            position = next;
            if solved {
                break;
            }
        }
    } else {
        return signal_failure("This trial is unavailable.");
    }
    SimOutcome {
        solved,
        score: if solved { 1.0 } else { 0.0 },
        trajectory,
        feedback: match event {
            "target_reached" => "The puck reached the target.",
            "fell_off" => "The puck fell off the surface.",
            "missed_bank" => "The puck missed the bank.",
            "rebound_missed" => "The puck rebounded away from the target.",
            _ => "The puck stopped before the target.",
        }
        .into(),
        physical_event: event.into(),
    }
}

/// Evaluate a separator, gradient-descent valley, or waypoint path.
pub fn computing(
    goal: &str,
    curve: &FittedCurve,
    points: &[Vec2],
    labels: &[i8],
    obstacles: &[Obstacle],
    targets: &[Target],
) -> SimOutcome {
    let mut trajectory = Vec::new();
    let (solved, success, failure, success_event, failure_event) = match goal {
        "linear_classify" => {
            let FittedCurve::Line { a, b, c, .. } = *curve else {
                return signal_failure("Draw a straight separator.");
            };
            let norm = a.hypot(b);
            if !norm.is_finite()
                || norm < 1e-9
                || !c.is_finite()
                || points.len() < 2
                || points.len() != labels.len()
                || labels.iter().any(|l| !matches!(l, -1 | 1))
            {
                return signal_failure("The separator or labels are invalid.");
            }
            // Lines are unoriented, so either choice of normal may label the groups.
            let margins: Vec<_> = points
                .iter()
                .zip(labels)
                .map(|(p, l)| f64::from(*l) * (a * p.x + b * p.y + c) / norm)
                .collect();
            let ok = margins.iter().all(|m| *m >= 0.25) || margins.iter().all(|m| *m <= -0.25);
            trajectory = curve.sample_points(100);
            (
                ok,
                "The line separates both groups with room to spare.",
                "A point is too close to the line or on the wrong side.",
                "groups_separated",
                "margin_missed",
            )
        }
        "minima_reach" => {
            let FittedCurve::Parabola {
                a,
                b,
                c,
                min_x,
                max_x,
            } = *curve
            else {
                return signal_failure("Draw a parabolic valley.");
            };
            let (Some(start), Some(target)) = (points.first(), targets.first()) else {
                return signal_failure("The descent is missing its start or target.");
            };
            if ![
                a,
                b,
                c,
                min_x,
                max_x,
                start.x,
                target.center.x,
                target.center.y,
                target.radius,
            ]
            .iter()
            .all(|v| v.is_finite())
                || a <= 0.0
                || target.radius <= 0.0
            {
                return signal_failure("The valley is invalid.");
            }
            let mut x = start.x;
            for _ in 0..240 {
                let y = (a * x + b) * x + c;
                if !x.is_finite() || !y.is_finite() || x.abs() > 1e6 || x < min_x || x > max_x {
                    break;
                }
                trajectory.push(Vec2::new(x, y));
                x -= 0.1 * (2.0 * a * x + b);
            }
            let minimum = Vec2::new(-b / (2.0 * a), c - b * b / (4.0 * a));
            let ok = trajectory.last().is_some_and(|p| {
                distance(*p, target.center) <= target.radius
                    && distance(*p, minimum) <= target.radius
            });
            (
                ok,
                "Descent reached the minimum.",
                "Descent stalled or missed the target.",
                "minimum_reached",
                "descent_missed",
            )
        }
        "path_connect" => {
            if !matches!(
                curve,
                FittedCurve::Line { .. } | FittedCurve::Parabola { .. } | FittedCurve::Sine { .. }
            ) || points.len() < 2
            {
                return signal_failure("Draw a path through the waypoints.");
            }
            trajectory = curve.sample_points(241);
            if trajectory.len() < 2
                || trajectory
                    .iter()
                    .any(|p| !p.x.is_finite() || !p.y.is_finite())
            {
                return signal_failure("The path is invalid.");
            }
            let collision = trajectory.windows(2).any(|s| {
                obstacles
                    .iter()
                    .any(|o| segment_rect(s[0], s[1], *o).is_some())
            });
            let connected = points.iter().all(|p| {
                trajectory
                    .windows(2)
                    .any(|s| segment_distance(s[0], s[1], *p) <= 0.2)
            });
            (
                connected && !collision,
                "The path connects every waypoint.",
                "The path misses a waypoint or hits an obstacle.",
                "path_connected",
                "path_blocked",
            )
        }
        _ => return signal_failure("This goal is unavailable."),
    };
    SimOutcome {
        solved,
        score: if solved { 1.0 } else { 0.0 },
        trajectory,
        feedback: if solved { success } else { failure }.into(),
        physical_event: if solved { success_event } else { failure_event }.into(),
    }
}

/// Integrate a projectile using the slope and curvature of a drawn parabola.
/// The parabola must pass through the launch point and bend downward. A step is
/// swept against the target and obstacle, so thin geometry cannot be skipped.
pub fn projectile(
    curve: &FittedCurve,
    launch: Vec2,
    gravity: f64,
    target: Target,
    obstacles: &[Obstacle],
    duration: f64,
) -> SimOutcome {
    let FittedCurve::Parabola {
        a,
        b,
        c,
        min_x,
        max_x,
    } = *curve
    else {
        return invalid();
    };
    if ![
        a,
        b,
        c,
        min_x,
        max_x,
        launch.x,
        launch.y,
        gravity,
        target.center.x,
        target.center.y,
        target.radius,
        duration,
    ]
    .iter()
    .all(|x| x.is_finite())
        || a >= -1e-9
        || gravity <= 0.0
        || target.radius <= 0.0
        || duration <= 0.0
        || duration > 60.0
        || min_x > launch.x
        || max_x < launch.x
        || ((a * launch.x + b) * launch.x + c - launch.y).abs() > target.radius
        || obstacles.iter().any(|o| {
            ![o.min.x, o.min.y, o.max.x, o.max.y]
                .iter()
                .all(|x| x.is_finite())
                || o.min.x > o.max.x
                || o.min.y > o.max.y
        })
    {
        return invalid();
    }
    let vx = (-gravity / (2.0 * a)).sqrt();
    let mut velocity = Vec2::new(vx, (2.0 * a * launch.x + b) * vx);
    if !velocity.x.is_finite()
        || !velocity.y.is_finite()
        || velocity.x > 10000.0
        || velocity.y.abs() > 10000.0
    {
        return invalid();
    }
    let mut position = launch;
    let mut trajectory = vec![position];
    let mut closest = distance(position, target.center);
    let mut event = "missed_target";
    let mut solved = closest <= target.radius;
    for _ in 0..(duration / DT).ceil() as usize {
        if solved {
            break;
        }
        let next = Vec2::new(
            position.x + velocity.x * DT,
            position.y + velocity.y * DT - 0.5 * gravity * DT * DT,
        );
        velocity.y -= gravity * DT;
        let hit_obstacle = obstacles
            .iter()
            .filter_map(|o| segment_rect(position, next, *o))
            .min_by(f64::total_cmp);
        let hit_target = segment_circle(position, next, target);
        let end_t = match (hit_obstacle, hit_target) {
            (Some(o), Some(t)) if t < o => {
                solved = true;
                event = "target_hit";
                t
            }
            (Some(o), _) => {
                event = "obstacle_hit";
                o
            }
            (None, Some(t)) => {
                solved = true;
                event = "target_hit";
                t
            }
            (None, None) => 1.0,
        };
        let end = Vec2::new(
            position.x + (next.x - position.x) * end_t,
            position.y + (next.y - position.y) * end_t,
        );
        closest = closest.min(segment_distance(position, end, target.center));
        trajectory.push(end);
        position = end;
        if solved || event == "obstacle_hit" {
            break;
        }
    }
    if solved {
        event = "target_hit";
    }
    let feedback = match event {
        "target_hit" => "The projectile reached the target.",
        "obstacle_hit" => "The projectile struck the obstacle. Try a higher arc.",
        _ => "The projectile missed the target. Adjust the arc.",
    };
    SimOutcome {
        solved,
        score: if solved {
            1.0
        } else {
            (target.radius / closest.max(target.radius)).clamp(0.0, 1.0)
        },
        trajectory,
        feedback: feedback.into(),
        physical_event: event.into(),
    }
}

fn distance(a: Vec2, b: Vec2) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
fn segment_distance(a: Vec2, b: Vec2, p: Vec2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        ((p.x - a.x) * dx + (p.y - a.y) * dy) / len2
    } else {
        0.0
    }
    .clamp(0.0, 1.0);
    distance(Vec2::new(a.x + t * dx, a.y + t * dy), p)
}
fn segment_circle(a: Vec2, b: Vec2, target: Target) -> Option<f64> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (x, y) = (a.x - target.center.x, a.y - target.center.y);
    let aa = dx * dx + dy * dy;
    let cc = x * x + y * y - target.radius * target.radius;
    if cc <= 0.0 {
        return Some(0.0);
    }
    if aa == 0.0 {
        return None;
    }
    let bb = 2.0 * (x * dx + y * dy);
    let disc = bb * bb - 4.0 * aa * cc;
    if disc < 0.0 {
        return None;
    }
    let t = (-bb - disc.sqrt()) / (2.0 * aa);
    (0.0..=1.0).contains(&t).then_some(t)
}
fn segment_rect(a: Vec2, b: Vec2, obstacle: Obstacle) -> Option<f64> {
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 1.0;
    for (p, d, min, max) in [
        (a.x, b.x - a.x, obstacle.min.x, obstacle.max.x),
        (a.y, b.y - a.y, obstacle.min.y, obstacle.max.y),
    ] {
        if d.abs() < 1e-15 {
            if p < min || p > max {
                return None;
            }
        } else {
            let t1 = (min - p) / d;
            let t2 = (max - p) / d;
            lo = lo.max(t1.min(t2));
            hi = hi.min(t1.max(t2));
            if lo > hi {
                return None;
            }
        }
    }
    Some(lo)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn arc() -> FittedCurve {
        FittedCurve::Parabola {
            a: -0.25,
            b: 1.0,
            c: 0.0,
            min_x: 0.0,
            max_x: 4.0,
        }
    }
    #[test]
    fn hits_target_and_stops_at_obstacle() {
        let target = Target {
            center: Vec2::new(4.0, 0.0),
            radius: 0.1,
        };
        let ok = projectile(&arc(), Vec2::new(0.0, 0.0), 9.8, target, &[], 3.0);
        assert!(ok.solved, "{ok:?}");
        let wall = Obstacle {
            min: Vec2::new(1.99, 0.0),
            max: Vec2::new(2.01, 1.2),
        };
        let failed = projectile(&arc(), Vec2::new(0.0, 0.0), 9.8, target, &[wall], 3.0);
        assert!(!failed.solved);
        assert_eq!(failed.physical_event, "obstacle_hit");
    }
    #[test]
    fn rejects_invalid_and_wrong_way_arcs() {
        let target = Target {
            center: Vec2::new(4.0, 0.0),
            radius: 0.1,
        };
        assert!(!projectile(&arc(), Vec2::new(0.0, 0.0), f64::NAN, target, &[], 3.0).solved);
        let curve = FittedCurve::Parabola {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            min_x: 0.0,
            max_x: 4.0,
        };
        assert!(!projectile(&curve, Vec2::new(0.0, 0.0), 9.8, target, &[], 3.0).solved);
    }
}
