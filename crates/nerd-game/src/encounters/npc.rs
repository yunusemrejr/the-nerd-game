//! Authored dialogue encounter.

use crate::bridge::clean_text;
use crate::content::Encounter;
use crate::interact::{EncounterRuntime, Outcome, RuntimeCtx};
use nerd_brain::rng::Rng;
use nerd_json::Value;

struct Npc {
    seed: u64,
    elapsed: f32,
    patience: u8,
    correct: usize,
    choices: Vec<String>,
    name: String,
    intro: String,
    win: String,
    miss: String,
    ending: Option<bool>,
    ending_time: f32,
    finished: bool,
}

/// Build a repeatable conversation.
pub fn make(encounter: &Encounter, seed: u64) -> Box<dyn EncounterRuntime> {
    let mut rng = Rng::new(seed);
    let correct = rng.below(3);
    let mut choices = vec![
        "Let us look at it together.".to_owned(),
        "Leave it as it is.".to_owned(),
        "Ignore the problem.".to_owned(),
    ];
    choices.swap(0, correct);
    let patience = encounter
        .number("patience")
        .or_else(|| encounter.range("patience").map(|(a, _)| a))
        .unwrap_or(3.0)
        .clamp(1.0, 3.0) as u8;
    Box::new(Npc {
        seed,
        elapsed: 0.0,
        patience,
        correct,
        choices,
        name: "Resident".into(),
        intro: clean_text(&encounter.setup),
        win: clean_text(
            encounter
                .hints
                .last()
                .map(String::as_str)
                .unwrap_or(&encounter.setup),
        ),
        miss: clean_text(
            encounter
                .hints
                .first()
                .map(String::as_str)
                .unwrap_or(&encounter.setup),
        ),
        ending: None,
        ending_time: 0.0,
        finished: false,
    })
}

impl Npc {
    fn send(&self, ctx: &mut RuntimeCtx<'_>, line: &str, choices: bool) {
        ctx.ui.send(|w| {
            w.begin_object()
                .key("t")
                .str("dialogue")
                .key("npc")
                .u64(0)
                .key("name")
                .str(&self.name)
                .key("role")
                .str("")
                .key("lines")
                .begin_array()
                .str(line)
                .end_array()
                .key("choices")
                .begin_array();
            if choices {
                for choice in &self.choices {
                    w.str(choice);
                }
            }
            w.end_array().end_object();
        });
    }
}

impl EncounterRuntime for Npc {
    fn start(&mut self, encounter: &Encounter, ctx: &mut RuntimeCtx<'_>) {
        if let Some(grammar) = ctx.grammar {
            let mut rng = Rng::new(self.seed);
            if let Some(name) = grammar.group_voice(&encounter.script.intro) {
                self.name = clean_text(name);
            }
            if let Ok(line) = grammar.line(&encounter.script.intro, &mut rng) {
                self.intro = clean_text(&line);
            }
            if let Ok(line) = grammar.line(&encounter.script.success, &mut rng) {
                self.win = clean_text(&line);
            }
            if let Ok(line) = grammar.line(&encounter.script.fail, &mut rng) {
                self.miss = clean_text(&line);
            }
        }
        self.send(ctx, &self.intro, true);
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
        if command == "close" {
            self.finished = true;
            return Some(Outcome::abandoned(self.elapsed));
        }
        if command != "choose" || self.ending.is_some() {
            return None;
        }
        let index = value
            .get("index")
            .and_then(Value::as_i64)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|v| *v < self.choices.len())?;
        if index == self.correct {
            self.ending = Some(true);
            self.send(ctx, &self.win, false);
        } else {
            self.patience -= 1;
            if self.patience == 0 {
                self.ending = Some(false);
            }
            self.send(ctx, &self.miss, self.patience > 0);
        }
        None
    }
    fn update(&mut self, dt: f32, _ctx: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        if self.finished || !dt.is_finite() || dt <= 0.0 {
            return None;
        }
        self.elapsed += dt;
        if let Some(success) = self.ending {
            self.ending_time += dt;
            if self.ending_time >= 1.0 {
                self.finished = true;
                return Some(if success {
                    Outcome::success(self.elapsed, 0)
                } else {
                    Outcome::failure(self.elapsed, 0)
                });
            }
        }
        None
    }
    fn close(&mut self, ctx: &mut RuntimeCtx<'_>) {
        ctx.ui.send(|w| {
            w.begin_object()
                .key("t")
                .str("dialogue")
                .key("lines")
                .begin_array()
                .end_array()
                .end_object();
        });
    }
}
