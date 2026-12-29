//! What a lab device is: its controls, its law and what counts as working.
//!
//! Models live in `content/<field>/devices*.json`, one per device encounter, in
//! the shape `docs/CONTENT.md` describes. Loading parses every formula and
//! checks every name, so a device that loads can always be shown and read.

use std::collections::HashSet;
use std::sync::Arc;

use nerd_json::Value;
use nerd_math::Pcg32;

use crate::formula::Formula;

/// The variable that counts how many different settings were tried.
const SEEN: &str = "seen";
/// Most positions a control may have, so a slider stays a slider.
const MAX_STEPS: f64 = 2000.0;

/// One knob, dial or switch.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// A name for every position, for switches and selectors.
    pub words: Vec<String>,
    start: Formula,
}

/// What a reading must be for the device to work.
#[derive(Clone, Debug, PartialEq)]
enum Goal {
    /// Shown for information only.
    None,
    Equal {
        target: Formula,
        tolerance: Formula,
    },
    AtLeast(Formula),
    AtMost(Formula),
}

/// One meter on the device.
#[derive(Clone, Debug, PartialEq)]
struct Reading {
    label: String,
    unit: String,
    value: Formula,
    goal: Goal,
    /// A name for each whole value from 0.
    words: Vec<String>,
    /// A text shown shifted through the alphabet by the reading's value.
    caesar: Option<String>,
}

/// Text with numbers from the device's own formulas in it.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Text(String),
    Value(Formula),
}

/// A whole device, as authored.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceModel {
    pub encounter: String,
    pub title: String,
    pub controls: Vec<Control>,
    brief: Vec<Part>,
    readings: Vec<Reading>,
    /// Random numbers of one visit: low, high, step.
    vars: Vec<(f64, f64, f64)>,
    lets: Vec<Formula>,
    counts_settings: bool,
}

/// One reading as the page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadingView {
    pub label: String,
    pub value: f64,
    pub text: String,
    /// The accepted span, when the reading has a goal.
    pub accepted: Option<(f64, f64)>,
    pub goal_text: String,
    /// `None` for a reading without a goal.
    pub met: Option<bool>,
    /// True when the value is a word or a text, so a gauge would say nothing.
    pub worded: bool,
}

/// A device in use.
pub struct DeviceState {
    model: Arc<DeviceModel>,
    /// Values in name order: `seen`, the random numbers, the derived ones, the controls.
    values: Vec<f64>,
    first_control: usize,
    tried: HashSet<Vec<i32>>,
}

impl DeviceModel {
    /// Reads one entry of a `devices*.json` file; the error names the problem.
    pub fn parse(entry: &Value) -> Result<Self, String> {
        let encounter = text(entry, "encounter")?;
        let title = text(entry, "title")?;
        let mut names = vec![SEEN.to_owned()];
        let mut claim = |name: &str| -> Result<(), String> {
            let plain = !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                && !name.as_bytes()[0].is_ascii_digit()
                && name != "pi";
            if !plain {
                return Err(format!("\"{name}\" is not a usable name"));
            }
            if names.iter().any(|known| known == name) {
                return Err(format!("the name {name} is used twice"));
            }
            names.push(name.to_owned());
            Ok(())
        };

        let mut vars = Vec::new();
        for (name, range) in object(entry, "vars")? {
            claim(name)?;
            let numbers: Vec<f64> = range
                .as_array()
                .unwrap_or_default()
                .iter()
                .filter_map(Value::as_f64)
                .collect();
            match numbers[..] {
                [low, high, step] if low < high && step > 0.0 => vars.push((low, high, step)),
                _ => return Err(format!("{name} must be [low, high, step]")),
            }
        }
        let lets_in = object(entry, "lets")?;
        for (name, _) in lets_in {
            claim(name)?;
        }
        let controls_in = array(entry, "controls")?;
        if controls_in.is_empty() || controls_in.len() > 8 {
            return Err("a device has one to eight controls".to_owned());
        }
        for control in controls_in {
            claim(&text(control, "id")?)?;
        }

        // A derived number may use the random ones and the derived ones before it.
        let mut lets = Vec::with_capacity(lets_in.len());
        for (index, (name, value)) in lets_in.iter().enumerate() {
            let known = &names[..1 + vars.len() + index];
            lets.push(formula(value, known).map_err(|e| format!("{name}: {e}"))?);
        }
        let fixed = &names[..1 + vars.len() + lets.len()];
        let mut controls = Vec::with_capacity(controls_in.len());
        for control in controls_in {
            controls.push(parse_control(control, fixed)?);
        }
        let mut readings = Vec::new();
        for reading in array(entry, "readings")? {
            readings.push(parse_reading(reading, &names)?);
        }
        if readings.iter().all(|r| r.goal == Goal::None) {
            return Err("no reading has a goal".to_owned());
        }
        let counts_settings = array(entry, "readings")?.iter().any(|r| {
            r.get("is")
                .and_then(Value::as_str)
                .is_some_and(|f| f.contains(SEEN))
        });
        Ok(DeviceModel {
            encounter,
            title,
            brief: parse_brief(&text(entry, "brief")?, fixed)?,
            controls,
            readings,
            vars,
            lets,
            counts_settings,
        })
    }

    /// The device on one visit: `seed` draws its numbers.
    pub fn start(self: &Arc<Self>, seed: u64) -> DeviceState {
        let mut rng = Pcg32::new(seed, 0x4445_5649);
        let mut values = vec![0.0];
        for &(low, high, step) in &self.vars {
            let steps = ((high - low) / step).round() as u32;
            values.push(low + f64::from(rng.below(steps + 1)) * step);
        }
        for derived in &self.lets {
            values.push(derived.eval(&values));
        }
        let first_control = values.len();
        for control in &self.controls {
            let start = control.settle(control.start.eval(&values));
            values.push(start);
        }
        let mut state = DeviceState {
            model: Arc::clone(self),
            values,
            first_control,
            tried: HashSet::new(),
        };
        state.count_setting();
        state
    }
}

impl Control {
    /// The nearest position the control can take.
    fn settle(&self, value: f64) -> f64 {
        let value = if value.is_finite() { value } else { self.min };
        let steps = ((value - self.min) / self.step).round();
        (self.min + steps * self.step).clamp(self.min, self.max)
    }

    /// The position as the page prints it.
    pub fn text(&self, value: f64) -> String {
        match self
            .words
            .get(((value - self.min) / self.step).round() as usize)
        {
            Some(word) => word.clone(),
            None => with_unit(value, &self.unit),
        }
    }
}

impl DeviceState {
    pub fn title(&self) -> &str {
        &self.model.title
    }

    /// The facts of this visit in plain words.
    pub fn brief(&self) -> String {
        self.model
            .brief
            .iter()
            .map(|part| match part {
                Part::Text(text) => text.clone(),
                Part::Value(formula) => number(formula.eval(&self.values)),
            })
            .collect()
    }

    /// Every control with its current value.
    pub fn controls(&self) -> impl Iterator<Item = (&Control, f64)> {
        self.model
            .controls
            .iter()
            .zip(self.values[self.first_control..].iter().copied())
    }

    /// Moves a control to the nearest position it has; `false` for an unknown one.
    pub fn set(&mut self, id: &str, value: f64) -> bool {
        let Some(index) = self.model.controls.iter().position(|c| c.id == id) else {
            return false;
        };
        self.values[self.first_control + index] = self.model.controls[index].settle(value);
        self.count_setting();
        true
    }

    fn count_setting(&mut self) {
        if self.model.counts_settings && self.tried.len() < 4096 {
            let position = self
                .controls()
                .map(|(control, value)| ((value - control.min) / control.step).round() as i32)
                .collect();
            self.tried.insert(position);
            self.values[0] = self.tried.len() as f64;
        }
    }

    pub fn readings(&self) -> impl Iterator<Item = ReadingView> + '_ {
        self.model.readings.iter().map(|r| r.view(&self.values))
    }

    /// True when every reading with a goal meets it.
    pub fn works(&self) -> bool {
        self.model.readings.iter().all(|reading| {
            reading
                .accepted(&self.values)
                .is_none_or(|(low, high)| within(reading.value.eval(&self.values), low, high))
        })
    }
}

impl Reading {
    fn accepted(&self, values: &[f64]) -> Option<(f64, f64)> {
        match &self.goal {
            Goal::None => None,
            Goal::Equal { target, tolerance } => {
                let (target, tolerance) = (target.eval(values), tolerance.eval(values).max(0.0));
                Some((target - tolerance, target + tolerance))
            }
            Goal::AtLeast(low) => Some((low.eval(values), f64::INFINITY)),
            Goal::AtMost(high) => Some((f64::NEG_INFINITY, high.eval(values))),
        }
    }

    fn view(&self, values: &[f64]) -> ReadingView {
        let value = self.value.eval(values);
        let accepted = self.accepted(values);
        let show = |value: f64| match self.words.get(value.round().max(0.0) as usize) {
            Some(word) => word.clone(),
            None => with_unit(value, &self.unit),
        };
        let goal_text = match (&self.goal, accepted) {
            // A shifted text is its own verdict: naming the goal would give it away.
            _ if self.caesar.is_some() => String::new(),
            (Goal::Equal { target, tolerance }, _) => {
                let tolerance = tolerance.eval(values);
                let target = show(target.eval(values));
                if tolerance > 0.0 && self.words.is_empty() {
                    format!("{target} ± {}", number(tolerance))
                } else {
                    target
                }
            }
            (Goal::AtLeast(_), Some((low, _))) => format!("at least {}", show(low)),
            (Goal::AtMost(_), Some((_, high))) => format!("at most {}", show(high)),
            _ => String::new(),
        };
        ReadingView {
            label: self.label.clone(),
            value,
            text: match &self.caesar {
                Some(text) => shift_text(text, value),
                None => show(value),
            },
            accepted,
            goal_text,
            met: accepted.map(|(low, high)| within(value, low, high)),
            worded: self.caesar.is_some() || !self.words.is_empty(),
        }
    }
}

fn within(value: f64, low: f64, high: f64) -> bool {
    // Sliders move in decimal steps: allow for the last bits of their sums.
    let slack = 1e-6 * value.abs().max(1.0);
    value >= low - slack && value <= high + slack
}

/// A number the way a person writes it: at most four significant digits, no trailing zeros.
pub fn number(value: f64) -> String {
    let size = value.abs();
    let digits = match size {
        s if s >= 1000.0 => 0,
        s if s >= 100.0 => 1,
        s if s >= 10.0 => 2,
        s if s >= 0.01 || s == 0.0 => 3,
        _ => 6,
    };
    let full = format!("{value:.digits$}");
    let text = if full.contains('.') {
        full.trim_end_matches('0').trim_end_matches('.')
    } else {
        full.as_str()
    };
    if matches!(text, "-0" | "") {
        "0".to_owned()
    } else {
        // A true minus sign, as in the rest of the notebook.
        text.replacen('-', "\u{2212}", 1)
    }
}

fn with_unit(value: f64, unit: &str) -> String {
    match unit {
        "" => number(value),
        "%" | "°" => format!("{}{unit}", number(value)),
        _ => format!("{} {unit}", number(value)),
    }
}

/// `text` with every letter moved on by `by` places, wrapping at Z.
fn shift_text(text: &str, by: f64) -> String {
    let by = (by.round() as i64).rem_euclid(26) as u8;
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' => (b'A' + (b - b'A' + by) % 26) as char,
            _ => b as char,
        })
        .collect()
}

fn text(value: &Value, key: &str) -> Result<String, String> {
    let text = value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{key} is missing or empty"))?;
    if text.chars().any(char::is_control) {
        return Err(format!("{key} holds a control character"));
    }
    Ok(text.to_owned())
}

fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value], String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{key} must be a list"))
}

/// An optional object, as its pairs in file order.
fn object<'a>(value: &'a Value, key: &str) -> Result<&'a [(String, Value)], String> {
    match value.get(key) {
        None => Ok(&[]),
        Some(Value::Obj(pairs)) => Ok(pairs),
        Some(_) => Err(format!("{key} must be an object")),
    }
}

fn formula(value: &Value, names: &[String]) -> Result<Formula, String> {
    match value {
        Value::Str(text) => Formula::parse(text, names).map_err(|e| e.to_string()),
        Value::Num(n) => Formula::parse(&format!("{n}"), names)
            .or_else(|_| Formula::parse(&format!("({n})"), names))
            .map_err(|e| e.to_string()),
        _ => Err("expected a number or a formula".to_owned()),
    }
}

fn words(value: &Value) -> Result<Vec<String>, String> {
    match value.get("words") {
        None => Ok(Vec::new()),
        Some(list) => list
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .map(|item| item.as_str().map(str::to_owned))
                    .collect()
            })
            .filter(|items: &Vec<String>| items.len() >= 2)
            .ok_or_else(|| "words must be a list of at least two texts".to_owned()),
    }
}

fn optional(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn parse_control(value: &Value, fixed: &[String]) -> Result<Control, String> {
    let id = text(value, "id")?;
    let fail = |message: &str| format!("control {id}: {message}");
    let words = words(value).map_err(|e| fail(&e))?;
    let num = |key: &str| value.get(key).and_then(Value::as_f64);
    let min = num("min").unwrap_or(0.0);
    let step = num("step").unwrap_or(1.0);
    let max = match num("max") {
        Some(max) => max,
        None if !words.is_empty() => min + step * (words.len() - 1) as f64,
        None => return Err(fail("max is missing")),
    };
    if !(min < max && step > 0.0 && (max - min) / step <= MAX_STEPS) {
        return Err(fail("the range or its step is not usable"));
    }
    if !words.is_empty() && ((max - min) / step).round() as usize + 1 != words.len() {
        return Err(fail("there must be one word for every position"));
    }
    let start = match value.get("start") {
        Some(start) => formula(start, fixed),
        None => formula(&Value::Num(min), fixed),
    }
    .map_err(|e| fail(&e))?;
    Ok(Control {
        label: text(value, "label").map_err(|e| fail(&e))?,
        unit: optional(value, "unit"),
        min,
        max,
        step,
        words,
        start,
        id,
    })
}

fn parse_reading(value: &Value, names: &[String]) -> Result<Reading, String> {
    let label = text(value, "label")?;
    let fail = |message: String| format!("reading \"{label}\": {message}");
    let read = |key: &str| {
        value
            .get(key)
            .map(|v| formula(v, names).map_err(|e| fail(format!("{key}: {e}"))))
            .transpose()
    };
    let is = read("is")?.ok_or_else(|| fail("is is missing".to_owned()))?;
    let tolerance = match read("tol")? {
        Some(tolerance) => tolerance,
        None => formula(&Value::Num(0.0), names)?,
    };
    let goal = match (read("target")?, read("at_least")?, read("at_most")?) {
        (None, None, None) => Goal::None,
        (Some(target), None, None) => Goal::Equal { target, tolerance },
        (None, Some(low), None) => Goal::AtLeast(low),
        (None, None, Some(high)) => Goal::AtMost(high),
        _ => return Err(fail("give one of target, at_least and at_most".to_owned())),
    };
    let caesar = value
        .get("caesar")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if caesar.as_ref().is_some_and(|text| !text.is_ascii()) {
        return Err(fail("caesar must be plain letters".to_owned()));
    }
    Ok(Reading {
        unit: optional(value, "unit"),
        value: is,
        goal,
        words: words(value).map_err(fail)?,
        caesar,
        label,
    })
}

/// Splits `"Lift {mass} kg"` into text and formulas.
fn parse_brief(brief: &str, names: &[String]) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut rest = brief;
    while let Some(open) = rest.find('{') {
        let close = rest[open..]
            .find('}')
            .ok_or_else(|| "brief: a { is never closed".to_owned())?
            + open;
        if open > 0 {
            parts.push(Part::Text(rest[..open].to_owned()));
        }
        parts.push(Part::Value(
            Formula::parse(&rest[open + 1..close], names).map_err(|e| format!("brief: {e}"))?,
        ));
        rest = &rest[close + 1..];
    }
    if !rest.is_empty() {
        parts.push(Part::Text(rest.to_owned()));
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(json: &str) -> Result<Arc<DeviceModel>, String> {
        DeviceModel::parse(&nerd_json::parse(json).expect("test JSON")).map(Arc::new)
    }

    const CART: &str = r#"{
        "encounter": "enc.device.cart", "title": "Cart",
        "brief": "The cart has {mass} kg and must gain {push / mass} m/s each second.",
        "vars": {"mass": [2, 6, 2]}, "lets": {"push": "mass * 1.5"},
        "controls": [{"id": "force", "label": "Pull", "unit": "N", "max": 12, "step": 0.5}],
        "readings": [{"label": "Gain", "unit": "m/s²", "is": "force / mass", "target": 1.5, "tol": 0.01}]
    }"#;

    #[test]
    fn a_device_follows_its_law_and_its_seed() {
        let cart = model(CART).unwrap();
        let mut masses = HashSet::new();
        for seed in 0..40 {
            let mut state = cart.start(seed);
            let mass = state.values[1];
            masses.insert(mass as i32);
            assert_eq!(state.values, cart.start(seed).values);
            assert_eq!(
                state.brief(),
                format!("The cart has {mass} kg and must gain 1.5 m/s each second.")
            );
            assert!(!state.works());
            assert!(state.set("force", mass * 1.5 + 0.2), "snaps to the step");
            assert!(state.works());
            assert!(!state.set("wheel", 1.0));
            state.set("force", f64::NAN);
            assert_eq!(state.controls().next().unwrap().1, 0.0);
        }
        assert_eq!(masses, HashSet::from([2, 4, 6]));
    }

    #[test]
    fn goals_words_and_tried_settings() {
        let bench = model(
            r#"{"encounter": "e", "title": "Bench", "brief": "Try all.",
            "controls": [{"id": "a", "label": "A", "words": ["off", "on"]},
                         {"id": "b", "label": "B", "words": ["off", "on"]}],
            "readings": [{"label": "Rows", "is": "seen", "target": 4},
                         {"label": "Lamp", "is": "and(a, b)", "words": ["dark", "lit"]},
                         {"label": "Note", "is": "a", "caesar": "XYZ A"}]}"#,
        )
        .unwrap();
        let mut state = bench.start(1);
        let lamp = |state: &DeviceState| state.readings().nth(1).unwrap().text;
        assert_eq!(lamp(&state), "dark");
        for (id, value) in [("a", 1.0), ("b", 1.0), ("b", 1.0), ("a", 0.0)] {
            assert!(!state.works() || id == "never");
            state.set(id, value);
        }
        assert!(state.works());
        state.set("a", 1.0);
        assert_eq!(lamp(&state), "lit");
        let note = state.readings().nth(2).unwrap();
        assert_eq!((note.text.as_str(), note.met), ("YZA B", None));
        assert_eq!(state.controls().next().unwrap().0.text(1.0), "on");
    }

    #[test]
    fn mistakes_are_named() {
        for (from, to, needle) in [
            ("force / mass", "force / weight", "unknown name weight"),
            ("\"id\": \"force\"", "\"id\": \"mass\"", "used twice"),
            (
                "\"id\": \"force\"",
                "\"id\": \"2 fast\"",
                "not a usable name",
            ),
            ("{mass} kg", "{mass kg", "expected"),
            ("[2, 6, 2]", "[6, 2, 2]", "[low, high, step]"),
            ("\"target\": 1.5", "\"aim\": 1.5", "no reading has a goal"),
            ("\"step\": 0.5", "\"step\": 0", "not usable"),
            (
                "\"title\": \"Cart\"",
                "\"title\": \" \"",
                "title is missing",
            ),
            (
                "\"brief\": \"The",
                "\"brief\": \"{force} The",
                "unknown name force",
            ),
        ] {
            let text = CART.replace(from, to);
            assert_ne!(text, CART, "{from}");
            let error = model(&text).expect_err(to);
            assert!(error.contains(needle), "{to}: {error}");
        }
    }

    #[test]
    fn numbers_read_like_a_notebook() {
        for (value, want) in [
            (0.0, "0"),
            (-0.0, "0"),
            (27.0, "27"),
            (0.1 + 0.2, "0.3"),
            (-1.25, "−1.25"),
            (1732.4, "1732"),
            (99.96, "99.96"),
            (0.0031, "0.0031"),
        ] {
            assert_eq!(number(value), want);
        }
    }
}
