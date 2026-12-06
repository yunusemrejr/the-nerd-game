//! Deterministic instrument calibration encounter.

use crate::bridge::clean_text;
use crate::content::{Encounter, Param};
use crate::interact::{EncounterRuntime, Outcome, RuntimeCtx};
use nerd_json::Value;
use nerd_math::Pcg32;

struct Control {
    id: String,
    min: f32,
    max: f32,
    value: f32,
    weight: f32,
}

struct Device {
    title: String,
    controls: Vec<Control>,
    target: f32,
    tolerance: f32,
    hints: Vec<String>,
    hints_used: u8,
    elapsed: f32,
    stable: f32,
    finished: bool,
}

pub fn make(encounter: &Encounter, seed: u64) -> Box<dyn EncounterRuntime> {
    let mut rng = Pcg32::new(seed, 0x4445_5649);
    let mut controls = Vec::new();
    for (name, param) in &encounter.params {
        if matches!(name.as_str(), "target_reading" | "tolerance" | "controls") {
            continue;
        }
        if let Param::Range(min, max) = param {
            if min.is_finite() && max.is_finite() && min < max {
                controls.push(Control {
                    id: clean_text(name),
                    min: *min,
                    max: *max,
                    value: *min,
                    weight: rng.range(0.5, 1.5),
                });
            }
        }
    }
    if let Some(count) = encounter
        .range("controls")
        .map(|(_, high)| high)
        .or_else(|| encounter.number("controls"))
    {
        if count.is_finite() && count >= 1.0 {
            controls.truncate(count as usize);
        }
    }
    if controls.is_empty() {
        controls.push(Control {
            id: "control".into(),
            min: 0.0,
            max: 1.0,
            value: 0.0,
            weight: 1.0,
        });
    }
    let target = encounter
        .range("target_reading")
        .map(|(a, b)| (a + b) * 0.5)
        .or_else(|| encounter.number("target_reading"))
        .unwrap_or(1.0);
    let tolerance = encounter
        .range("tolerance")
        .map(|(a, b)| (a + b) * 0.5)
        .or_else(|| encounter.number("tolerance"))
        .unwrap_or(0.05)
        .abs();
    Box::new(Device {
        title: clean_text(&encounter.setup),
        controls,
        target,
        tolerance,
        hints: encounter.hints.iter().map(|s| clean_text(s)).collect(),
        hints_used: 0,
        elapsed: 0.0,
        stable: 0.0,
        finished: false,
    })
}

impl Device {
    fn reading(&self) -> f32 {
        let total: f32 = self.controls.iter().map(|c| c.weight).sum();
        let fraction: f32 = self
            .controls
            .iter()
            .map(|c| c.weight * (c.value - c.min) / (c.max - c.min))
            .sum::<f32>()
            / total;
        let delta = fraction - 0.5;
        if delta.abs() <= f32::EPSILON {
            self.target
        } else {
            self.target + delta * (self.target.abs().max(1.0) * 2.0)
        }
    }
    fn in_band(&self) -> bool {
        (self.reading() - self.target).abs() <= self.tolerance
    }
    fn send(&self, ctx: &mut RuntimeCtx<'_>) {
        ctx.ui.send(|w| {
            w.begin_object()
                .key("t")
                .str("device")
                .key("open")
                .bool(true)
                .key("title")
                .str(&self.title)
                .key("controls")
                .begin_array();
            for c in &self.controls {
                w.begin_object()
                    .key("id")
                    .str(&c.id)
                    .key("label")
                    .str(&c.id.replace('_', " "))
                    .key("min")
                    .f32(c.min)
                    .key("max")
                    .f32(c.max)
                    .key("value")
                    .f32(c.value)
                    .end_object();
            }
            w.end_array()
                .key("readings")
                .begin_array()
                .begin_object()
                .key("label")
                .str("Reading")
                .key("value")
                .f32(self.reading())
                .key("target")
                .f32(self.target)
                .key("tol")
                .f32(self.tolerance)
                .key("in_band")
                .bool(self.in_band())
                .end_object()
                .end_array()
                .end_object();
        });
    }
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
            "device_set" => {
                if let (Some(id), Some(number)) = (
                    value.get("id").and_then(Value::as_str),
                    value.get("value").and_then(Value::as_f64),
                ) {
                    if number.is_finite() {
                        if let Some(control) = self.controls.iter_mut().find(|c| c.id == id) {
                            control.value =
                                number.clamp(f64::from(control.min), f64::from(control.max)) as f32;
                            if !self.in_band() {
                                self.stable = 0.0;
                            }
                            self.send(ctx);
                        }
                    }
                }
            }
            "hint" => {
                if let Some(hint) = self.hints.get(usize::from(self.hints_used)) {
                    ctx.ui.send_text("toast", hint);
                    self.hints_used = self.hints_used.saturating_add(1);
                }
            }
            "close" => {
                self.finished = true;
                return Some(Outcome::abandoned(self.elapsed));
            }
            _ => {}
        }
        None
    }
    fn update(&mut self, dt: f32, _: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        if self.finished || !dt.is_finite() || dt <= 0.0 {
            return None;
        }
        self.elapsed += dt;
        if self.in_band() {
            self.stable += dt;
        } else {
            self.stable = 0.0;
        }
        if self.stable >= 1.0 {
            self.finished = true;
            return Some(Outcome::success(self.elapsed, self.hints_used));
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
