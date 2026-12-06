//! Seeded Margin encounters.
use crate::sandbox::{self, Obstacle, SimOutcome, Target};
use crate::{fit_best, CurveKind, FittedCurve, Vec2};
use nerd_json::JsonWriter;
use nerd_math::Pcg64;

/// Simulation bounds in metres, with y increasing upwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewRect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl ViewRect {
    /// Map CSS pixels to simulation coordinates. Canvas dimensions must be positive and finite.
    pub fn canvas_to_sim(&self, px: f64, py: f64, width: f64, height: f64) -> Vec2 {
        assert!(width.is_finite() && width > 0.0 && height.is_finite() && height > 0.0);
        Vec2::new(
            self.x0 + px / width * (self.x1 - self.x0),
            self.y1 - py / height * (self.y1 - self.y0),
        )
    }

    /// Map simulation coordinates to CSS pixels, the inverse of `canvas_to_sim`.
    pub fn sim_to_canvas(&self, p: Vec2, width: f64, height: f64) -> [f64; 2] {
        assert!(width.is_finite() && width > 0.0 && height.is_finite() && height > 0.0);
        [
            (p.x - self.x0) / (self.x1 - self.x0) * width,
            (self.y1 - p.y) / (self.y1 - self.y0) * height,
        ]
    }
}

/// A generated encounter. Coordinates are simulation metres, with y up.
#[derive(Clone, Debug, PartialEq)]
pub struct MarginPuzzle {
    pub goal_id: String,
    pub seed: u64,
    pub difficulty: u8,
    pub title: String,
    pub hints: [String; 3],
    pub given_curves: Vec<FittedCurve>,
    pub obstacles: Vec<Obstacle>,
    pub targets: Vec<Target>,
    pub points: Vec<Vec2>,
    /// Class labels corresponding to `points`, or empty for unlabelled points.
    pub point_labels: Vec<i8>,
    pub species: Option<String>,
    pub allowed_curves: Vec<CurveKind>,
    solution: FittedCurve,
}

/// A physical evaluation, including the trajectory to display.
pub type MarginResult = SimOutcome;

/// Build a puzzle from a stable seed. Unknown goals are rejected.
pub fn generate_puzzle(goal_id: &str, seed: u64, difficulty: u8) -> Option<MarginPuzzle> {
    if matches!(goal_id, "orbit_stable" | "slingshot_capture") {
        return Some(generate_gravity(goal_id, seed, difficulty));
    }
    if matches!(goal_id, "bridge_cross" | "ramp_climb" | "bounce_bank") {
        return Some(generate_mechanics(goal_id, seed, difficulty));
    }
    if goal_id == "creature_law_match" {
        return Some(generate_creature(seed, difficulty));
    }
    if matches!(goal_id, "linear_classify" | "minima_reach" | "path_connect") {
        return Some(generate_computing(goal_id, seed, difficulty));
    }
    if matches!(
        goal_id,
        "wave_cancel" | "wave_resonate" | "fourier_match" | "decay_match" | "growth_cap"
    ) {
        return Some(generate_signal(goal_id, seed, difficulty));
    }
    if !matches!(goal_id, "target_hit" | "obstacle_arc") {
        return None;
    }
    let mut rng = Pcg64::from_seed(seed);
    let distance = 4.0 + rng.next_f64() * 2.0;
    let apex = 1.0 + rng.next_f64();
    let a = -4.0 * apex / (distance * distance);
    let solution = FittedCurve::Parabola {
        a,
        b: -a * distance,
        c: 0.0,
        min_x: 0.0,
        max_x: distance,
    };
    let target = Target {
        center: Vec2::new(distance, 0.0),
        radius: (0.28 - f64::from(difficulty.min(10)) * 0.015).max(0.1),
    };
    let obstacles = if goal_id == "obstacle_arc" {
        vec![Obstacle {
            min: Vec2::new(distance * 0.47, -0.5),
            max: Vec2::new(distance * 0.53, apex * 0.65),
        }]
    } else {
        vec![]
    };
    let hints = [
        "Watch where the projectile lands.".into(),
        "The curve must start at the launcher and bend downward.".into(),
        if obstacles.is_empty() {
            "Aim the arc through the target.".into()
        } else {
            "Raise the arc above the obstacle and land at the target.".into()
        },
    ];
    Some(MarginPuzzle {
        goal_id: goal_id.into(),
        seed,
        difficulty,
        title: if goal_id == "target_hit" {
            "Reach the target"
        } else {
            "Clear the obstacle"
        }
        .into(),
        hints,
        given_curves: vec![],
        obstacles,
        targets: vec![target],
        points: vec![Vec2::new(0.0, 0.0)],
        point_labels: vec![],
        species: None,
        allowed_curves: vec![CurveKind::Parabola],
        solution,
    })
}

impl MarginPuzzle {
    /// Bounds include all visible geometry and the example solution, with padding on both axes.
    pub fn view_rect(&self) -> ViewRect {
        let mut bounds = ViewRect {
            x0: f64::INFINITY,
            y0: f64::INFINITY,
            x1: f64::NEG_INFINITY,
            y1: f64::NEG_INFINITY,
        };
        let mut include = |p: Vec2| {
            if p.x.is_finite() && p.y.is_finite() {
                bounds.x0 = bounds.x0.min(p.x);
                bounds.x1 = bounds.x1.max(p.x);
                bounds.y0 = bounds.y0.min(p.y);
                bounds.y1 = bounds.y1.max(p.y);
            }
        };
        for &p in &self.points {
            include(p);
        }
        for o in &self.obstacles {
            include(o.min);
            include(o.max);
        }
        for t in &self.targets {
            let r = t.radius.abs();
            include(Vec2::new(t.center.x - r, t.center.y - r));
            include(Vec2::new(t.center.x + r, t.center.y + r));
        }
        for curve in self
            .given_curves
            .iter()
            .chain(std::iter::once(&self.solution))
        {
            for p in curve.sample_points(257) {
                include(p);
            }
            if let FittedCurve::Circle { center, radius, .. } = curve {
                let r = radius.abs();
                include(Vec2::new(center.x - r, center.y - r));
                include(Vec2::new(center.x + r, center.y + r));
            }
        }
        if !bounds.x0.is_finite() {
            return ViewRect {
                x0: -1.0,
                y0: -1.0,
                x1: 1.0,
                y1: 1.0,
            };
        }
        let span = (bounds.x1 - bounds.x0).max(bounds.y1 - bounds.y0).max(1.0);
        let padding = span * 0.1;
        bounds.x0 -= padding;
        bounds.x1 += padding;
        bounds.y0 -= padding;
        bounds.y1 += padding;
        bounds
    }

    /// A known solution, useful for demonstrations and generated-puzzle checks.
    pub fn sample_solution(&self) -> FittedCurve {
        self.solution.clone()
    }
    pub fn evaluate_curve(&self, curve: &FittedCurve) -> MarginResult {
        if matches!(self.goal_id.as_str(), "orbit_stable" | "slingshot_capture") {
            return sandbox::gravity(&self.goal_id, curve, &self.points, &self.targets);
        }
        if matches!(
            self.goal_id.as_str(),
            "bridge_cross" | "ramp_climb" | "bounce_bank"
        ) {
            return sandbox::mechanics(&self.goal_id, curve, &self.points, &self.targets);
        }
        if self.goal_id == "creature_law_match" {
            return sandbox::creature(curve, &self.points, &self.allowed_curves);
        }
        if matches!(
            self.goal_id.as_str(),
            "linear_classify" | "minima_reach" | "path_connect"
        ) {
            return sandbox::computing(
                &self.goal_id,
                curve,
                &self.points,
                &self.point_labels,
                &self.obstacles,
                &self.targets,
            );
        }
        if matches!(
            self.goal_id.as_str(),
            "wave_cancel" | "wave_resonate" | "fourier_match" | "decay_match" | "growth_cap"
        ) {
            return sandbox::signal(&self.goal_id, curve, &self.given_curves);
        }
        match (self.points.first(), self.targets.first()) {
            (Some(&launch), Some(&target)) => {
                sandbox::projectile(curve, launch, 9.8, target, &self.obstacles, 10.0)
            }
            _ => SimOutcome {
                solved: false,
                score: 0.0,
                trajectory: vec![],
                feedback: "This puzzle is missing its launcher or target.".into(),
                physical_event: "invalid_puzzle".into(),
            },
        }
    }
    pub fn evaluate_stroke(&self, stroke: &[Vec2]) -> MarginResult {
        match fit_best(stroke, &self.allowed_curves) {
            Some(report) => self.evaluate_curve(&report.curve),
            None => SimOutcome {
                solved: false,
                score: 0.0,
                trajectory: vec![],
                feedback: "Draw a longer arc from the launcher.".into(),
                physical_event: "invalid_stroke".into(),
            },
        }
    }
    /// Bridge-compatible Margin open message, with generated geometry included.
    pub fn to_json(&self) -> String {
        self.to_json_with_fit(None, None)
    }

    pub(crate) fn to_json_with_fit(
        &self,
        fit: Option<&FittedCurve>,
        result: Option<&MarginResult>,
    ) -> String {
        let mut w = JsonWriter::new();
        w.begin_object()
            .key("t")
            .str("margin")
            .key("open")
            .bool(true)
            .key("title")
            .str(&self.title)
            .key("goal_id")
            .str(&self.goal_id)
            .key("seed")
            .u64(self.seed)
            .key("difficulty")
            .u64(u64::from(self.difficulty))
            .key("hints")
            .begin_array();
        for hint in &self.hints {
            w.str(hint);
        }
        let view = self.view_rect();
        w.end_array()
            .key("coords")
            .str("sim_meters_y_up")
            .key("view")
            .begin_object()
            .key("x0")
            .f64(view.x0)
            .key("y0")
            .f64(view.y0)
            .key("x1")
            .f64(view.x1)
            .key("y1")
            .f64(view.y1)
            .end_object()
            .key("verified")
            .bool(result.is_some_and(|r| r.solved))
            .key("result");
        if let Some(result) = result {
            result.write_json(&mut w);
        } else {
            w.null();
        }
        w.key("fit");
        write_fit(&mut w, fit);
        w.key("given_curves").begin_array();
        for curve in &self.given_curves {
            write_fit(&mut w, Some(curve));
        }
        w.end_array().key("obstacles").begin_array();
        for o in &self.obstacles {
            w.begin_array()
                .f64(o.min.x)
                .f64(o.min.y)
                .f64(o.max.x)
                .f64(o.max.y)
                .end_array();
        }
        w.end_array().key("targets").begin_array();
        for t in &self.targets {
            w.begin_array()
                .f64(t.center.x)
                .f64(t.center.y)
                .f64(t.radius)
                .end_array();
        }
        w.end_array().key("points").begin_array();
        for p in &self.points {
            w.begin_array().f64(p.x).f64(p.y).end_array();
        }
        w.end_array().key("species");
        if let Some(species) = &self.species {
            w.str(species);
        } else {
            w.null();
        }
        w.key("point_labels").begin_array();
        for label in &self.point_labels {
            w.f64(f64::from(*label));
        }
        w.end_array().end_object();
        w.into_string()
    }
}

fn generate_gravity(goal_id: &str, seed: u64, difficulty: u8) -> MarginPuzzle {
    let mut rng = Pcg64::from_seed(seed);
    let center = Vec2::new(rng.next_f64() * 0.2, rng.next_f64() * 0.2);
    let solution = FittedCurve::Circle {
        center,
        radius: 2.0,
        start_angle: 0.0,
        end_angle: std::f64::consts::TAU,
        closed: true,
    };
    let target = if goal_id == "orbit_stable" {
        Target {
            center,
            radius: 2.0,
        }
    } else {
        Target {
            center: Vec2::new(center.x - 1.13, center.y),
            radius: 0.3,
        }
    };
    let hints = if goal_id == "orbit_stable" {
        [
            "Keep the body in orbit.",
            "Place the center on the mass.",
            "Draw a circle through the launch point.",
        ]
    } else {
        [
            "Guide the probe into capture.",
            "Aim along the path at launch.",
            "A circular guide sends the probe around the mass.",
        ]
    };
    MarginPuzzle {
        goal_id: goal_id.into(),
        seed,
        difficulty,
        title: if goal_id == "orbit_stable" {
            "Hold an orbit"
        } else {
            "Capture the probe"
        }
        .into(),
        hints: hints.map(str::to_owned),
        given_curves: vec![],
        obstacles: vec![],
        targets: vec![target],
        points: vec![center, Vec2::new(center.x + 2.0, center.y)],
        point_labels: vec![],
        species: None,
        allowed_curves: if goal_id == "orbit_stable" {
            vec![CurveKind::Circle]
        } else {
            vec![CurveKind::Circle, CurveKind::Parabola]
        },
        solution,
    }
}

fn generate_mechanics(goal_id: &str, seed: u64, difficulty: u8) -> MarginPuzzle {
    let mut rng = Pcg64::from_seed(seed);
    let shift = rng.next_f64() * 0.2;
    let (start, end, launch, target) = match goal_id {
        "bridge_cross" => (
            Vec2::new(0.0, 1.0 + shift),
            Vec2::new(4.0, shift),
            Vec2::new(0.0, 1.0 + shift),
            Vec2::new(4.0, shift),
        ),
        "ramp_climb" => (
            Vec2::new(0.0, shift),
            Vec2::new(4.0, 1.0 + shift),
            Vec2::new(0.0, shift),
            Vec2::new(4.0, 1.0 + shift),
        ),
        _ => (
            Vec2::new(0.0, shift),
            Vec2::new(4.0, shift),
            Vec2::new(0.0, 2.0 + shift),
            Vec2::new(2.5, 1.4 + shift),
        ),
    };
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length = dx.hypot(dy);
    let (a, b) = (-dy / length, dx / length);
    let solution = FittedCurve::Line {
        a,
        b,
        c: -a * start.x - b * start.y,
        start,
        end,
    };
    let hints = match goal_id {
        "bridge_cross" => [
            "Carry the puck across the gap.",
            "Join the two sides with a surface.",
            "A gentle downhill line reaches the far side.",
        ],
        "ramp_climb" => [
            "Guide the sled to the higher ledge.",
            "The sled loses speed as it climbs.",
            "Connect the launch point to the target.",
        ],
        _ => [
            "Send the puck toward the target.",
            "The puck reflects from your surface.",
            "Try a level bank beneath the launch.",
        ],
    };
    MarginPuzzle {
        goal_id: goal_id.into(),
        seed,
        difficulty,
        title: match goal_id {
            "bridge_cross" => "Cross the gap",
            "ramp_climb" => "Climb the ramp",
            _ => "Bank the puck",
        }
        .into(),
        hints: hints.map(str::to_owned),
        given_curves: vec![],
        obstacles: vec![],
        targets: vec![Target {
            center: target,
            radius: 0.32,
        }],
        points: vec![launch],
        point_labels: vec![],
        species: None,
        allowed_curves: vec![CurveKind::Line, CurveKind::Parabola],
        solution,
    }
}

fn generate_creature(seed: u64, difficulty: u8) -> MarginPuzzle {
    let mut rng = Pcg64::from_seed(seed);
    let offset = rng.next_f64() * 0.5;
    let (species, solution, kind) = match seed % 4 {
        0 => (
            "SineHare",
            FittedCurve::Sine {
                amplitude: 1.0,
                frequency: 1.0,
                phase: offset,
                offset: 0.0,
                min_x: 0.0,
                max_x: 8.0,
            },
            CurveKind::Sine,
        ),
        1 => (
            "OrbitFox",
            FittedCurve::Circle {
                center: Vec2::new(offset, 0.0),
                radius: 2.0,
                start_angle: 0.0,
                end_angle: std::f64::consts::TAU,
                closed: true,
            },
            CurveKind::Circle,
        ),
        2 => (
            "BounceBoar",
            FittedCurve::Parabola {
                a: -0.25,
                b: 1.0,
                c: offset,
                min_x: 0.0,
                max_x: 4.0,
            },
            CurveKind::Parabola,
        ),
        _ => (
            "PendulumElk",
            FittedCurve::Sine {
                amplitude: 1.5,
                frequency: 0.8,
                phase: offset,
                offset: 0.0,
                min_x: 0.0,
                max_x: 8.0,
            },
            CurveKind::Sine,
        ),
    };
    MarginPuzzle {
        goal_id: "creature_law_match".into(),
        seed,
        difficulty,
        title: "Follow the creature".into(),
        hints: [
            "Watch the creature's movement.".into(),
            "Trace the shape of its path.".into(),
            "Match the observed curve across its full range.".into(),
        ],
        given_curves: vec![],
        obstacles: vec![],
        targets: vec![],
        points: solution.sample_points(65),
        point_labels: vec![],
        species: Some(species.into()),
        allowed_curves: vec![kind],
        solution,
    }
}

fn generate_computing(goal_id: &str, seed: u64, difficulty: u8) -> MarginPuzzle {
    let mut rng = Pcg64::from_seed(seed);
    let shift = rng.next_f64() * 0.5;
    let line = FittedCurve::Line {
        a: 0.0,
        b: 1.0,
        c: -shift,
        start: Vec2::new(0.0, shift),
        end: Vec2::new(6.0, shift),
    };
    let (solution, points, targets, hints, allowed_curves) = match goal_id {
        "linear_classify" => (
            line,
            vec![
                Vec2::new(1.0, shift + 1.0),
                Vec2::new(4.0, shift + 1.2),
                Vec2::new(2.0, shift - 1.0),
                Vec2::new(5.0, shift - 1.2),
            ],
            vec![],
            [
                "Separate the two groups.",
                "Leave room between the line and each point.",
                "The upper group belongs above the separator.",
            ],
            vec![CurveKind::Line],
        ),
        "minima_reach" => (
            FittedCurve::Parabola {
                a: 0.5,
                b: -2.0,
                c: 2.0 + shift,
                min_x: 0.0,
                max_x: 4.0,
            },
            vec![Vec2::new(0.0, 2.0 + shift)],
            vec![Target {
                center: Vec2::new(2.0, shift),
                radius: 0.2,
            }],
            [
                "Find the bottom of the valley.",
                "A positive curvature makes a minimum.",
                "Place the lowest point on the target.",
            ],
            vec![CurveKind::Parabola],
        ),
        _ => (
            line,
            vec![
                Vec2::new(0.0, shift),
                Vec2::new(3.0, shift),
                Vec2::new(6.0, shift),
            ],
            vec![],
            [
                "Connect each waypoint.",
                "Keep the path clear of the obstacle.",
                "A straight path passes through the marks.",
            ],
            vec![CurveKind::Line, CurveKind::Parabola, CurveKind::Sine],
        ),
    };
    let obstacles = if goal_id == "path_connect" {
        vec![Obstacle {
            min: Vec2::new(2.0, shift + 0.5),
            max: Vec2::new(4.0, shift + 1.0),
        }]
    } else {
        vec![]
    };
    MarginPuzzle {
        goal_id: goal_id.into(),
        seed,
        difficulty,
        title: match goal_id {
            "linear_classify" => "Separate the groups",
            "minima_reach" => "Find the minimum",
            _ => "Connect the waypoints",
        }
        .into(),
        hints: hints.map(str::to_owned),
        given_curves: vec![],
        obstacles,
        targets,
        points,
        point_labels: if goal_id == "linear_classify" {
            vec![1, 1, -1, -1]
        } else {
            vec![]
        },
        species: None,
        allowed_curves,
        solution,
    }
}

fn generate_signal(goal_id: &str, seed: u64, difficulty: u8) -> MarginPuzzle {
    let mut rng = Pcg64::from_seed(seed);
    let amplitude = 0.8 + rng.next_f64() * 0.4;
    let frequency = 0.8 + rng.next_f64() * 0.4;
    let phase = rng.next_f64() * 0.6;
    let source = FittedCurve::Sine {
        amplitude,
        frequency,
        phase,
        offset: 0.0,
        min_x: 0.0,
        max_x: 12.0,
    };
    let (solution, given_curves, kind) = match goal_id {
        "wave_cancel" => (
            FittedCurve::Sine {
                amplitude: -amplitude,
                frequency,
                phase,
                offset: 0.0,
                min_x: 0.0,
                max_x: 12.0,
            },
            vec![source],
            CurveKind::Sine,
        ),
        "wave_resonate" => (source.clone(), vec![source], CurveKind::Sine),
        "fourier_match" => (
            source.clone(),
            vec![
                source,
                FittedCurve::Sine {
                    amplitude: amplitude * 0.08,
                    frequency: frequency * 2.0,
                    phase: phase * 2.0,
                    offset: 0.0,
                    min_x: 0.0,
                    max_x: 12.0,
                },
            ],
            CurveKind::Sine,
        ),
        "decay_match" => {
            let trace = FittedCurve::Exponential {
                a: 2.0 + amplitude,
                k: -0.7,
                offset: 0.5,
                min_x: 0.0,
                max_x: 6.0,
            };
            (trace.clone(), vec![trace], CurveKind::Exponential)
        }
        _ => {
            let trace = FittedCurve::Exponential {
                a: -2.0 - amplitude,
                k: -0.7,
                offset: 3.0 + amplitude,
                min_x: 0.0,
                max_x: 6.0,
            };
            (trace.clone(), vec![trace], CurveKind::Exponential)
        }
    };
    let (title, hints) = match goal_id {
        "wave_cancel" => (
            "Cancel the wave",
            [
                "Watch the combined wave.",
                "Match the source frequency.",
                "Draw the same wave upside down.",
            ],
        ),
        "wave_resonate" => (
            "Build resonance",
            [
                "Watch the combined wave.",
                "Match the source frequency.",
                "Keep the peaks in step with the source.",
            ],
        ),
        "fourier_match" => (
            "Match the signal",
            [
                "Follow the blue signal.",
                "Look for its repeating pattern.",
                "Match the strongest harmonic.",
            ],
        ),
        "decay_match" => (
            "Trace the cooling",
            [
                "Follow the measurements.",
                "The trace falls quickly at first.",
                "Approach the baseline without crossing it.",
            ],
        ),
        _ => (
            "Approach the cap",
            [
                "Follow the growth trace.",
                "Growth slows near the cap.",
                "Approach the cap without crossing it.",
            ],
        ),
    };
    MarginPuzzle {
        goal_id: goal_id.into(),
        seed,
        difficulty,
        title: title.into(),
        hints: hints.map(str::to_owned),
        given_curves,
        obstacles: vec![],
        targets: vec![],
        points: vec![],
        point_labels: vec![],
        species: None,
        allowed_curves: vec![kind],
        solution,
    }
}

fn write_fit(w: &mut JsonWriter, curve: Option<&FittedCurve>) {
    let Some(curve) = curve else {
        w.null();
        return;
    };
    let (kind, params): (&str, Vec<f64>) = match curve {
        FittedCurve::Line { a, b, c, .. } if b.abs() > 1e-12 => ("line", vec![-a / b, -c / b]),
        FittedCurve::Line { .. } => ("line", vec![]),
        FittedCurve::Parabola { a, b, c, .. } => ("parabola", vec![*a, *b, *c]),
        FittedCurve::Circle { center, radius, .. } => ("circle", vec![center.x, center.y, *radius]),
        FittedCurve::Sine {
            amplitude,
            frequency,
            phase,
            offset,
            ..
        } => ("sine", vec![*amplitude, *frequency, *phase, *offset]),
        FittedCurve::Exponential { a, k, offset, .. } => ("exponential", vec![*a, *k, *offset]),
    };
    if params.iter().any(|x| !x.is_finite()) {
        w.null();
        return;
    }
    w.begin_object()
        .key("kind")
        .str(kind)
        .key("params")
        .begin_array();
    for value in params {
        w.f64(value);
    }
    let markup = curve.to_math_markup();
    let equation = markup
        .strip_prefix("{{m: ")
        .and_then(|s| s.strip_suffix("}}"))
        .unwrap_or(&markup);
    w.end_array().key("vertical_x");
    if let FittedCurve::Line { a, b, c, .. } = curve {
        if b.abs() <= 1e-12 && (-c / a).is_finite() {
            w.f64(-c / a);
        } else {
            w.null();
        }
    } else {
        w.null();
    }
    w.key("equation").str(equation).key("points").begin_array();
    for p in curve.sample_points(257) {
        w.begin_array().f64(p.x).f64(p.y).end_array();
    }
    w.end_array().end_object();
}

impl SimOutcome {
    pub fn to_json(&self) -> String {
        let mut w = JsonWriter::new();
        self.write_json(&mut w);
        w.into_string()
    }

    fn write_json(&self, w: &mut JsonWriter) {
        w.begin_object()
            .key("solved")
            .bool(self.solved)
            .key("score")
            .f64(self.score)
            .key("feedback")
            .str(&self.feedback)
            .key("physical_event")
            .str(&self.physical_event)
            .key("trajectory")
            .begin_array();
        for p in &self.trajectory {
            w.begin_array().f64(p.x).f64(p.y).end_array();
        }
        w.end_array().end_object();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn views_cover_geometry_and_round_trip() {
        for id in [
            "target_hit",
            "obstacle_arc",
            "bridge_cross",
            "ramp_climb",
            "bounce_bank",
            "orbit_stable",
            "slingshot_capture",
            "wave_cancel",
            "wave_resonate",
            "fourier_match",
            "decay_match",
            "growth_cap",
            "creature_law_match",
            "linear_classify",
            "minima_reach",
            "path_connect",
        ] {
            for seed in 0..4 {
                let puzzle = generate_puzzle(id, seed, 2).unwrap();
                let v = puzzle.view_rect();
                assert!(v.x1 > v.x0 && v.y1 > v.y0);
                let check = |p: Vec2| {
                    assert!(
                        p.x >= v.x0 && p.x <= v.x1 && p.y >= v.y0 && p.y <= v.y1,
                        "{id}: {p:?} {v:?}"
                    )
                };
                for &p in &puzzle.points {
                    check(p);
                }
                for o in &puzzle.obstacles {
                    check(o.min);
                    check(o.max);
                }
                for t in &puzzle.targets {
                    let r = t.radius.abs();
                    check(Vec2::new(t.center.x - r, t.center.y - r));
                    check(Vec2::new(t.center.x + r, t.center.y + r));
                }
                for curve in puzzle
                    .given_curves
                    .iter()
                    .chain(std::iter::once(&puzzle.solution))
                {
                    for p in curve.sample_points(1025) {
                        check(p);
                    }
                    if let FittedCurve::Circle { center, radius, .. } = curve {
                        check(Vec2::new(center.x - radius.abs(), center.y - radius.abs()));
                        check(Vec2::new(center.x + radius.abs(), center.y + radius.abs()));
                    }
                }
                for (x, y) in [(0.0, 0.0), (379.0, 211.0), (758.0, 422.0), (-20.0, 500.0)] {
                    let p = v.canvas_to_sim(x, y, 758.0, 422.0);
                    let [px, py] = v.sim_to_canvas(p, 758.0, 422.0);
                    assert!((px - x).abs() < 1e-9 && (py - y).abs() < 1e-9);
                }
                let value = nerd_json::parse(&puzzle.to_json()).unwrap();
                assert_eq!(
                    value.get("coords").unwrap().as_str(),
                    Some("sim_meters_y_up")
                );
                assert!(value.get("view").unwrap().get("x0").is_some());
                for curve in value.get("given_curves").unwrap().as_array().unwrap() {
                    assert!(!curve.get("points").unwrap().as_array().unwrap().is_empty());
                }
            }
        }
    }

    #[test]
    fn every_goal_accepts_noisy_solution_and_rejects_wrong_curve() {
        for id in [
            "target_hit",
            "obstacle_arc",
            "bridge_cross",
            "ramp_climb",
            "bounce_bank",
            "orbit_stable",
            "slingshot_capture",
            "wave_cancel",
            "wave_resonate",
            "fourier_match",
            "decay_match",
            "growth_cap",
            "creature_law_match",
            "linear_classify",
            "minima_reach",
            "path_connect",
        ] {
            for seed in [0, 1, 2, 3] {
                let puzzle = generate_puzzle(id, seed, 2).unwrap();
                let good = puzzle.sample_solution();
                assert!(puzzle.evaluate_curve(&good).solved, "{id} seed {seed}");
                let stroke: Vec<_> = good
                    .sample_points(100)
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| Vec2::new(p.x, p.y + 0.001 * (i as f64).sin()))
                    .collect();
                let result = puzzle.evaluate_stroke(&stroke);
                assert!(
                    result.solved,
                    "{id} seed {seed}: {} ({})",
                    result.feedback, result.physical_event
                );
                let wrong = match good {
                    FittedCurve::Line {
                        a,
                        b,
                        c,
                        start,
                        end,
                    } => FittedCurve::Line {
                        a,
                        b,
                        c: c - 4.0 * b,
                        start: Vec2::new(start.x, start.y + 4.0),
                        end: Vec2::new(end.x, end.y + 4.0),
                    },
                    FittedCurve::Parabola {
                        a,
                        b,
                        c,
                        min_x,
                        max_x,
                    } => FittedCurve::Parabola {
                        a,
                        b,
                        c: c + 4.0,
                        min_x,
                        max_x,
                    },
                    FittedCurve::Circle {
                        center,
                        radius,
                        start_angle,
                        end_angle,
                        closed,
                    } => FittedCurve::Circle {
                        center: Vec2::new(center.x, center.y + 4.0),
                        radius,
                        start_angle,
                        end_angle,
                        closed,
                    },
                    FittedCurve::Sine {
                        amplitude,
                        frequency,
                        phase,
                        offset,
                        min_x,
                        max_x,
                    } => FittedCurve::Sine {
                        amplitude,
                        frequency,
                        phase,
                        offset: offset + 4.0,
                        min_x,
                        max_x,
                    },
                    FittedCurve::Exponential {
                        a,
                        k,
                        offset,
                        min_x,
                        max_x,
                    } => FittedCurve::Exponential {
                        a,
                        k,
                        offset: offset + 4.0,
                        min_x,
                        max_x,
                    },
                };
                let failure = puzzle.evaluate_curve(&wrong);
                assert!(
                    !failure.solved
                        && !failure.feedback.is_empty()
                        && !failure.physical_event.is_empty(),
                    "{id} seed {seed}"
                );
                let again = generate_puzzle(id, seed, 2).unwrap();
                assert_eq!(puzzle.to_json(), again.to_json());
                assert_eq!(
                    puzzle.evaluate_curve(&puzzle.sample_solution()),
                    again.evaluate_curve(&again.sample_solution())
                );
            }
        }
    }
    #[test]
    fn gravity_trials_accept_sample_and_reject_wrong_guides() {
        for id in ["orbit_stable", "slingshot_capture"] {
            let puzzle = generate_puzzle(id, 123, 2).unwrap();
            let good = puzzle.sample_solution();
            assert!(
                puzzle.evaluate_curve(&good).solved,
                "{id}: {:?}",
                puzzle.evaluate_curve(&good)
            );
            let stroke: Vec<_> = good
                .sample_points(100)
                .into_iter()
                .enumerate()
                .map(|(i, p)| Vec2::new(p.x, p.y + 0.001 * (i as f64).sin()))
                .collect();
            assert!(
                puzzle.evaluate_stroke(&stroke).solved,
                "{id}: {:?}",
                puzzle.evaluate_stroke(&stroke)
            );
            let wrong = FittedCurve::Circle {
                center: Vec2::new(9.0, 9.0),
                radius: 1.0,
                start_angle: 0.0,
                end_angle: std::f64::consts::TAU,
                closed: true,
            };
            let result = puzzle.evaluate_curve(&wrong);
            assert!(!result.solved && !result.feedback.is_empty(), "{id}");
        }
    }
    #[test]
    fn mechanics_reach_target_and_wrong_surfaces_fail() {
        for id in ["bridge_cross", "ramp_climb", "bounce_bank"] {
            let puzzle = generate_puzzle(id, 123, 2).unwrap();
            let good = puzzle.sample_solution();
            assert!(
                puzzle.evaluate_curve(&good).solved,
                "{id}: {:?}",
                puzzle.evaluate_curve(&good)
            );
            let stroke: Vec<_> = good
                .sample_points(100)
                .into_iter()
                .enumerate()
                .map(|(i, p)| Vec2::new(p.x, p.y + 0.001 * (i as f64).sin()))
                .collect();
            assert!(
                puzzle.evaluate_stroke(&stroke).solved,
                "{id}: {:?}",
                puzzle.evaluate_stroke(&stroke)
            );
            let wrong = FittedCurve::Line {
                a: 0.0,
                b: 1.0,
                c: -10.0,
                start: Vec2::new(0.0, 10.0),
                end: Vec2::new(4.0, 10.0),
            };
            let result = puzzle.evaluate_curve(&wrong);
            assert!(!result.solved && !result.feedback.is_empty(), "{id}");
        }
    }
    #[test]
    fn all_creature_species_match_observed_motion() {
        for seed in 0..4 {
            let puzzle = generate_puzzle("creature_law_match", seed, 2).unwrap();
            let good = puzzle.sample_solution();
            assert!(puzzle.evaluate_curve(&good).solved);
            let stroke: Vec<_> = good
                .sample_points(100)
                .into_iter()
                .enumerate()
                .map(|(i, p)| Vec2::new(p.x, p.y + 0.001 * (i as f64).sin()))
                .collect();
            assert!(
                puzzle.evaluate_stroke(&stroke).solved,
                "seed {seed}: {:?}",
                puzzle.evaluate_stroke(&stroke)
            );
            let wrong = FittedCurve::Line {
                a: 0.0,
                b: 1.0,
                c: -10.0,
                start: Vec2::new(0.0, 10.0),
                end: Vec2::new(8.0, 10.0),
            };
            assert!(!puzzle.evaluate_curve(&wrong).solved);
        }
    }
    #[test]
    fn computing_goals_accept_solutions_and_reject_wrong_curves() {
        for id in ["linear_classify", "minima_reach", "path_connect"] {
            let puzzle = generate_puzzle(id, 123, 2).unwrap();
            let good = puzzle.sample_solution();
            assert!(
                puzzle.evaluate_curve(&good).solved,
                "{id}: {:?}",
                puzzle.evaluate_curve(&good)
            );
            let stroke: Vec<_> = good
                .sample_points(100)
                .into_iter()
                .enumerate()
                .map(|(i, p)| Vec2::new(p.x, p.y + 0.001 * (i as f64).sin()))
                .collect();
            assert!(
                puzzle.evaluate_stroke(&stroke).solved,
                "{id}: {:?}",
                puzzle.evaluate_stroke(&stroke)
            );
            let wrong = match good {
                FittedCurve::Line {
                    a,
                    b,
                    c,
                    start,
                    end,
                } => FittedCurve::Line {
                    a,
                    b,
                    c: c - 3.0,
                    start: Vec2::new(start.x, start.y + 3.0),
                    end: Vec2::new(end.x, end.y + 3.0),
                },
                FittedCurve::Parabola {
                    a,
                    b,
                    c,
                    min_x,
                    max_x,
                } => FittedCurve::Parabola {
                    a,
                    b,
                    c: c + 3.0,
                    min_x,
                    max_x,
                },
                _ => unreachable!(),
            };
            let result = puzzle.evaluate_curve(&wrong);
            assert!(!result.solved && !result.feedback.is_empty(), "{id}");
        }
    }
    #[test]
    fn signals_accept_sample_and_noisy_strokes_and_reject_wrong_traces() {
        for id in [
            "wave_cancel",
            "wave_resonate",
            "fourier_match",
            "decay_match",
            "growth_cap",
        ] {
            let puzzle = generate_puzzle(id, 123, 2).unwrap();
            let good = puzzle.sample_solution();
            assert!(
                puzzle.evaluate_curve(&good).solved,
                "{id}: {:?}",
                puzzle.evaluate_curve(&good)
            );
            let stroke: Vec<_> = good
                .sample_points(100)
                .into_iter()
                .enumerate()
                .map(|(i, p)| Vec2::new(p.x, p.y + 0.001 * (i as f64).sin()))
                .collect();
            assert!(
                puzzle.evaluate_stroke(&stroke).solved,
                "{id}: {:?}",
                puzzle.evaluate_stroke(&stroke)
            );
            let wrong = match good {
                FittedCurve::Sine {
                    frequency,
                    phase,
                    min_x,
                    max_x,
                    ..
                } => FittedCurve::Sine {
                    amplitude: 0.1,
                    frequency,
                    phase,
                    offset: 0.0,
                    min_x,
                    max_x,
                },
                FittedCurve::Exponential { min_x, max_x, .. } => FittedCurve::Exponential {
                    a: 0.1,
                    k: -0.7,
                    offset: 0.0,
                    min_x,
                    max_x,
                },
                _ => unreachable!(),
            };
            let result = puzzle.evaluate_curve(&wrong);
            assert!(
                !result.solved && !result.feedback.is_empty() && !result.physical_event.is_empty(),
                "{id}"
            );
        }
    }
    #[test]
    fn generated_projectiles_hit_and_bad_arc_misses() {
        for id in ["target_hit", "obstacle_arc"] {
            let p = generate_puzzle(id, 123, 2).unwrap();
            assert!(p.evaluate_curve(&p.sample_solution()).solved, "{id}");
            let bad = FittedCurve::Parabola {
                a: -1.0,
                b: 1.0,
                c: 0.0,
                min_x: 0.0,
                max_x: 8.0,
            };
            assert!(!p.evaluate_curve(&bad).solved, "{id}");
        }
    }
    #[test]
    fn seed_and_stroke_are_deterministic() {
        let a = generate_puzzle("obstacle_arc", 17, 3).unwrap();
        let b = generate_puzzle("obstacle_arc", 17, 3).unwrap();
        assert_eq!(a.to_json(), b.to_json());
        assert_eq!(
            a.evaluate_curve(&a.sample_solution()),
            b.evaluate_curve(&b.sample_solution())
        );
        let stroke: Vec<_> = a
            .sample_solution()
            .sample_points(50)
            .into_iter()
            .enumerate()
            .map(|(i, p)| Vec2::new(p.x, p.y + 0.001 * (i as f64).sin()))
            .collect();
        assert!(a.evaluate_stroke(&stroke).solved);
        assert!(nerd_json::parse(&a.to_json()).is_ok());
        assert!(nerd_json::parse(&a.evaluate_stroke(&stroke).to_json()).is_ok());
    }
}
