//! The sketch encounter, driven by the Margin simulation.

use crate::bridge;
use crate::content::Encounter;
use crate::interact::{EncounterRuntime, Outcome, RuntimeCtx};
use nerd_json::Value;
use nerd_margin::{generate_puzzle, MarginState, Vec2};

const MAX_POINT_VALUE: f64 = 1_000_000.0;
const SUCCESS_DELAY: f32 = 1.2;

/// Build a runtime with a deterministic puzzle seed.
pub fn make(_encounter: &Encounter, seed: u64) -> Box<dyn EncounterRuntime> {
    Box::new(MarginRuntime::new(seed))
}

/// An open Margin puzzle and its interaction state.
pub struct MarginRuntime {
    seed: u64,
    /// The scene the sketch is for, shown above the graph paper.
    brief: String,
    state: MarginState,
    elapsed: f32,
    success_wait: Option<f32>,
    hints_used: u8,
    misses: u8,
    finished: bool,
}

impl MarginRuntime {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            brief: String::new(),
            state: MarginState::default(),
            elapsed: 0.0,
            success_wait: None,
            hints_used: 0,
            misses: 0,
            finished: false,
        }
    }

    fn send(&self, ctx: &mut RuntimeCtx<'_>) {
        bridge::send_margin(ctx.ui, &self.state, &self.brief);
    }

    fn hint(&mut self) {
        if self.hints_used < 3 {
            self.hints_used += 1;
            self.state.set_hint_level(self.hints_used);
        }
    }
}

fn stroke(value: &Value) -> Option<Vec<Vec2>> {
    let points = value.get("pts")?.as_array()?;
    if !(3..=1500).contains(&points.len()) {
        return None;
    }
    points
        .iter()
        .map(|point| {
            let values = point.as_array()?;
            if values.len() != 3 {
                return None;
            }
            let x = values[0].as_f64()?;
            let y = values[1].as_f64()?;
            let t = values[2].as_f64()?;
            if [x, y, t]
                .iter()
                .any(|v| !v.is_finite() || v.abs() > MAX_POINT_VALUE)
            {
                return None;
            }
            Some(Vec2::new(x, y))
        })
        .collect()
}

impl EncounterRuntime for MarginRuntime {
    fn start(&mut self, encounter: &Encounter, ctx: &mut RuntimeCtx<'_>) {
        self.elapsed = 0.0;
        self.hints_used = 0;
        self.misses = 0;
        self.success_wait = None;
        self.finished = false;
        self.brief = encounter.setup.clone();
        let puzzle = generate_puzzle(&encounter.goal, self.seed, encounter.difficulty)
            .or_else(|| generate_puzzle("path_connect", self.seed, encounter.difficulty));
        self.state = match puzzle {
            Some(mut puzzle) => {
                for (target, hint) in puzzle.hints.iter_mut().zip(&encounter.hints) {
                    if !hint.trim().is_empty() {
                        *target = bridge::clean_text(hint);
                    }
                }
                MarginState::new(puzzle)
            }
            None => MarginState::default(),
        };
        self.send(ctx);
    }

    fn command(
        &mut self,
        command: &str,
        value: &Value,
        ctx: &mut RuntimeCtx<'_>,
    ) -> Option<Outcome> {
        if self.finished {
            return None;
        }
        if self.success_wait.is_some() {
            return None;
        }
        match command {
            "margin_stroke" => {
                if let Some(points) = stroke(value) {
                    if self.state.add_stroke(&points) {
                        self.send(ctx);
                    }
                }
            }
            "margin_undo" => {
                self.state.undo();
                self.send(ctx);
            }
            "margin_clear" => {
                self.state.clear();
                self.send(ctx);
            }
            "margin_hint" => {
                self.hint();
                self.send(ctx);
            }
            "margin_submit" => {
                if let Some(result) = self.state.submit() {
                    if result.solved {
                        self.success_wait = Some(0.0);
                    } else {
                        self.misses = self.misses.saturating_add(1);
                        if self.misses >= 3 {
                            self.misses = 0;
                            self.hint();
                        }
                    }
                    self.send(ctx);
                }
            }
            "margin_close" => {
                self.finished = true;
                self.close(ctx);
                return Some(Outcome::abandoned(self.elapsed));
            }
            _ => {}
        }
        None
    }

    fn update(&mut self, dt: f32, ctx: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        if self.finished {
            return None;
        }
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.elapsed += dt;
        if let Some(wait) = &mut self.success_wait {
            *wait += dt;
            if *wait >= SUCCESS_DELAY {
                self.finished = true;
                self.close(ctx);
                return Some(Outcome::success(self.elapsed, self.hints_used));
            }
        }
        None
    }

    fn earned(&self) -> Option<Outcome> {
        self.success_wait
            .map(|_| Outcome::success(self.elapsed, self.hints_used))
    }

    fn close(&mut self, ctx: &mut RuntimeCtx<'_>) {
        self.state = MarginState::default();
        self.send(ctx);
    }
}
