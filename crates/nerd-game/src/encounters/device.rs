//! The lab device encounter: turn the controls until every reading meets its goal.
//!
//! The law is content (`devices*.json`, see [`crate::device_model`]); this file
//! only runs it. A device that works must hold for a moment before the
//! encounter ends, so sweeping a slider past the right place is not enough.

use crate::bridge::clean_text;
use crate::content::Encounter;
use crate::device_model::{DeviceState, ReadingView};
use crate::interact::{EncounterRuntime, Outcome, RuntimeCtx};
use nerd_json::{JsonWriter, Value};

/// Seconds every reading must stay in range.
const HOLD_S: f32 = 1.0;
/// Seconds the finished device stays on screen.
const SHOW_S: f32 = 1.4;

struct Device {
    state: Option<DeviceState>,
    hints: Vec<String>,
    hints_used: usize,
    elapsed: f32,
    held: f32,
    solved: bool,
    finished: bool,
}

pub fn make(encounter: &Encounter, seed: u64) -> Box<dyn EncounterRuntime> {
    Box::new(Device {
        state: encounter.device.as_ref().map(|model| model.start(seed)),
        hints: encounter.hints.iter().map(|s| clean_text(s)).collect(),
        hints_used: 0,
        elapsed: 0.0,
        held: 0.0,
        solved: false,
        finished: false,
    })
}

impl Device {
    fn works(&self) -> bool {
        self.state.as_ref().is_some_and(DeviceState::works)
    }

    fn send(&self, ctx: &mut RuntimeCtx<'_>) {
        let Some(state) = &self.state else {
            return;
        };
        ctx.ui.send(|w| {
            w.begin_object()
                .key("t")
                .str("device")
                .key("open")
                .bool(true);
            w.key("title").str(state.title());
            w.key("brief").str(&state.brief());
            w.key("controls").begin_array();
            for (control, value) in state.controls() {
                w.begin_object();
                w.key("id").str(&control.id);
                w.key("label").str(&control.label);
                w.key("min").f64(control.min).key("max").f64(control.max);
                w.key("step").f64(control.step).key("value").f64(value);
                w.key("text").str(&control.text(value));
                if !control.words.is_empty() {
                    w.key("words").begin_array();
                    for word in &control.words {
                        w.str(word);
                    }
                    w.end_array();
                }
                w.end_object();
            }
            w.end_array().key("readings").begin_array();
            for reading in state.readings() {
                write_reading(w, &reading);
            }
            w.end_array();
            w.key("hint_level").u64(self.hints_used as u64);
            w.key("hints_left")
                .u64((self.hints.len() - self.hints_used) as u64);
            if let Some(hint) = self
                .hints_used
                .checked_sub(1)
                .and_then(|i| self.hints.get(i))
            {
                w.key("hint").str(hint);
            }
            w.key("works").bool(self.works());
            w.key("solved").bool(self.solved).end_object();
        });
    }
}

fn write_reading(w: &mut JsonWriter, reading: &ReadingView) {
    w.begin_object();
    w.key("label").str(&reading.label);
    w.key("text").str(&reading.text);
    if let Some(met) = reading.met {
        w.key("met").bool(met);
        w.key("goal").str(&reading.goal_text);
    }
    if let Some((low, high)) = reading.accepted.filter(|_| !reading.worded) {
        w.key("value").f64(reading.value);
        // An open side is left out; JSON has no infinity.
        if low.is_finite() {
            w.key("low").f64(low);
        }
        if high.is_finite() {
            w.key("high").f64(high);
        }
    }
    w.end_object();
}

impl EncounterRuntime for Device {
    fn start(&mut self, _: &Encounter, ctx: &mut RuntimeCtx<'_>) {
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
        match command {
            "device_set" if !self.solved => {
                let id = value.get("id").and_then(Value::as_str)?;
                let number = value
                    .get("value")
                    .and_then(Value::as_f64)
                    .filter(|n| n.is_finite())?;
                if self.state.as_mut()?.set(id, number) {
                    self.held = 0.0;
                    self.send(ctx);
                }
            }
            "device_hint" if !self.solved && self.hints_used < self.hints.len() => {
                self.hints_used += 1;
                self.send(ctx);
            }
            "close" => {
                self.finished = true;
                self.close(ctx);
                // Leaving while the finished device is still on show keeps the success.
                return Some(self.outcome());
            }
            _ => {}
        }
        None
    }

    fn update(&mut self, dt: f32, ctx: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        if self.finished || !dt.is_finite() || dt <= 0.0 {
            return None;
        }
        self.elapsed += dt;
        if self.state.is_none() {
            // Content checks make this impossible; a missing model must still not trap the player.
            self.finished = true;
            return Some(Outcome::abandoned(self.elapsed));
        }
        self.held = if self.works() { self.held + dt } else { 0.0 };
        if !self.solved && self.held >= HOLD_S {
            self.solved = true;
            self.send(ctx);
        }
        if self.solved && self.held >= HOLD_S + SHOW_S {
            self.finished = true;
            self.close(ctx);
            return Some(self.outcome());
        }
        None
    }

    fn close(&mut self, ctx: &mut RuntimeCtx<'_>) {
        ctx.ui.send(|w| {
            w.begin_object()
                .key("t")
                .str("device")
                .key("open")
                .bool(false)
                .end_object();
        });
    }
}

impl Device {
    fn outcome(&self) -> Outcome {
        if self.solved {
            Outcome::success(self.elapsed, self.hints_used as u8)
        } else {
            Outcome::abandoned(self.elapsed)
        }
    }
}
