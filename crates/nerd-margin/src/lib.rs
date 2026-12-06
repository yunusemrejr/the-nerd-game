//! Curve fitting and simulation for the Margin.
#![forbid(unsafe_code)]

pub mod fit;
pub mod puzzles;
pub mod sandbox;
pub use fit::{fit_best, fit_curve, CurveHandle, CurveKind, FitReport, FittedCurve};
pub use puzzles::{generate_puzzle, MarginPuzzle, MarginResult, ViewRect};

/// A point in the two-dimensional Margin coordinate system.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// Meaning of a curve's ink, independent of its color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PenKind {
    Given,
    Player,
    Verified,
    Hint,
}

/// Current notebook work for a single Margin encounter.
#[derive(Clone, Debug, Default)]
pub struct MarginState {
    pub active_puzzle: Option<MarginPuzzle>,
    pub player_strokes: Vec<Vec<Vec2>>,
    pub fitted_curve: Option<FittedCurve>,
    pub hint_level: u8,
    pub result: Option<MarginResult>,
}

impl MarginState {
    pub fn new(puzzle: MarginPuzzle) -> Self {
        Self {
            active_puzzle: Some(puzzle),
            ..Self::default()
        }
    }

    /// Add a finite, nondegenerate stroke; rejected input does not change state.
    pub fn add_stroke(&mut self, points: &[Vec2]) -> bool {
        let Some(puzzle) = self.active_puzzle.as_ref() else {
            return false;
        };
        let Some(report) = fit_best(points, &puzzle.allowed_curves) else {
            return false;
        };
        self.result = None;
        self.player_strokes.push(points.to_vec());
        self.fitted_curve = Some(report.curve);
        true
    }

    /// Undo the latest stroke and restore the previous fitted curve.
    pub fn undo(&mut self) {
        self.result = None;
        self.player_strokes.pop();
        self.fitted_curve = self
            .player_strokes
            .last()
            .and_then(|p| fit_best(p, &self.active_puzzle.as_ref()?.allowed_curves))
            .map(|r| r.curve);
    }

    pub fn clear(&mut self) {
        self.result = None;
        self.player_strokes.clear();
        self.fitted_curve = None;
    }

    pub fn set_hint_level(&mut self, level: u8) {
        self.hint_level = level.min(3);
    }

    pub fn move_handle(&mut self, id: u8, position: Vec2) {
        if let Some(curve) = self.fitted_curve.as_mut() {
            *curve = curve.apply_handle(id, position);
            self.result = None;
        }
    }

    /// Evaluate the current curve and retain its result until the drawing changes.
    pub fn submit(&mut self) -> Option<MarginResult> {
        self.result = self
            .active_puzzle
            .as_ref()
            .zip(self.fitted_curve.as_ref())
            .map(|(puzzle, curve)| puzzle.evaluate_curve(curve));
        self.result.clone()
    }

    /// Emit the active Margin bridge message, including the current fit.
    pub fn to_json(&self) -> String {
        match &self.active_puzzle {
            Some(puzzle) => {
                puzzle.to_json_with_fit(self.fitted_curve.as_ref(), self.result.as_ref())
            }
            None => "{\"t\":\"margin\",\"open\":false,\"verified\":false,\"result\":null}".into(),
        }
    }
}

#[cfg(test)]
mod state_tests {
    use super::*;
    #[test]
    fn result_and_sampled_curves_are_serialized_and_invalidated() {
        let puzzle = generate_puzzle("target_hit", 13, 0).unwrap();
        let samples = puzzle.sample_solution().sample_points(50);
        let mut state = MarginState::new(puzzle);
        let value = nerd_json::parse(&state.to_json()).unwrap();
        assert_eq!(value.get("verified").unwrap().as_bool(), Some(false));
        assert!(value.get("result").unwrap().is_null());
        assert!(state.add_stroke(&samples));
        assert!(state.submit().unwrap().solved);
        let value = nerd_json::parse(&state.to_json()).unwrap();
        assert_eq!(value.get("verified").unwrap().as_bool(), Some(true));
        let result = value.get("result").unwrap();
        for field in [
            "solved",
            "score",
            "feedback",
            "physical_event",
            "trajectory",
        ] {
            assert!(result.get(field).is_some());
        }
        let fit = value.get("fit").unwrap();
        assert!(fit.get("vertical_x").unwrap().is_null());
        assert!(!fit.get("points").unwrap().as_array().unwrap().is_empty());
        state.clear();
        let value = nerd_json::parse(&state.to_json()).unwrap();
        assert_eq!(value.get("verified").unwrap().as_bool(), Some(false));
        assert!(value.get("result").unwrap().is_null());
        let mut state = MarginState::new(generate_puzzle("linear_classify", 0, 0).unwrap());
        assert!(state.add_stroke(&[
            Vec2::new(2.0, 0.0),
            Vec2::new(2.0, 1.0),
            Vec2::new(2.0, 2.0)
        ]));
        let value = nerd_json::parse(&state.to_json()).unwrap();
        assert!(!value
            .get("fit")
            .unwrap()
            .get("points")
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn stroke_undo_handle_and_hint_state() {
        let puzzle = generate_puzzle("target_hit", 13, 0).unwrap();
        let samples = puzzle.sample_solution().sample_points(30);
        let mut state = MarginState::new(puzzle);
        assert!(state.add_stroke(&samples));
        let json = nerd_json::parse(&state.to_json()).unwrap();
        assert_eq!(
            json.get("fit").unwrap().get("kind").unwrap().as_str(),
            Some("parabola")
        );
        assert!(state.submit().unwrap().solved);
        let original = state.fitted_curve.clone().unwrap();
        let handle = original.handles()[1];
        state.move_handle(
            handle.id,
            Vec2::new(handle.position.x, handle.position.y + 1.0),
        );
        assert_ne!(state.fitted_curve.as_ref(), Some(&original));
        state.set_hint_level(255);
        assert_eq!(state.hint_level, 3);
        assert!(!state.add_stroke(&[Vec2::new(f64::NAN, 0.0); 3]));
        state.undo();
        assert!(state.submit().is_none());
    }
    #[test]
    fn state_fits_allowed_types_and_serializes_live_fit() {
        for id in [
            "linear_classify",
            "orbit_stable",
            "wave_cancel",
            "decay_match",
        ] {
            let puzzle = generate_puzzle(id, 0, 1).unwrap();
            let points = puzzle.sample_solution().sample_points(100);
            let mut state = MarginState::new(puzzle);
            assert!(state.add_stroke(&points));
            let value = nerd_json::parse(&state.to_json()).unwrap();
            let fit = value.get("fit").unwrap();
            assert!(!fit.is_null(), "{id}");
            assert!(!fit
                .get("equation")
                .unwrap()
                .as_str()
                .unwrap()
                .contains("{{m:"));
            assert!(state.submit().unwrap().solved, "{id}");
        }
        let mut state = MarginState::new(generate_puzzle("linear_classify", 0, 0).unwrap());
        assert!(state.add_stroke(&[
            Vec2::new(2.0, 0.0),
            Vec2::new(2.0, 1.0),
            Vec2::new(2.0, 2.0)
        ]));
        let value = nerd_json::parse(&state.to_json()).unwrap();
        assert!(
            (value
                .get("fit")
                .unwrap()
                .get("vertical_x")
                .unwrap()
                .as_f64()
                .unwrap()
                - 2.0)
                .abs()
                < 1e-9
        );
    }
}
