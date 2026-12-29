//! The conversation encounter: say something, see where it leads.
//!
//! Every idea gets an honest answer. A wrong one is answered with what would
//! happen, then drops off the list, so a talk always ends well; how many wrong
//! turns it took is what the tutor hears.

use crate::bridge;
use crate::content::Encounter;
use crate::interact::{EncounterRuntime, Outcome, RuntimeCtx, ABANDON_RADIUS};
use crate::talk::Talk;
use nerd_brain::rng::Rng;
use nerd_json::Value;
use std::sync::Arc;

/// Label id of the head the open conversation's speech bubble points at.
pub const SPEAKER_LABEL: u32 = 0x8000_0001;

const LEAVE: &str = "Let me think about it.";
const GOODBYE: &str = "See you around.";

struct Conversation {
    talk: Option<Arc<Talk>>,
    rng: Rng,
    beat: usize,
    /// Answers still on offer, as indices into the beat, in screen order.
    open: Vec<usize>,
    wrong: u8,
    elapsed: f32,
    /// Seconds left to read the last line, once the talk has reached its end.
    parting: Option<f32>,
    finished: bool,
}

/// Build the conversation of `encounter`; `seed` orders the answers.
pub fn make(encounter: &Encounter, seed: u64) -> Box<dyn EncounterRuntime> {
    Box::new(Conversation {
        talk: encounter.talk.clone(),
        rng: Rng::new(seed),
        beat: 0,
        open: Vec::new(),
        wrong: 0,
        elapsed: 0.0,
        parting: None,
        finished: false,
    })
}

impl Conversation {
    fn say(&self, ctx: &mut RuntimeCtx<'_>, lines: &[String]) {
        let Some(talk) = &self.talk else {
            return;
        };
        let choices: Vec<String> = if self.parting.is_some() {
            vec![GOODBYE.to_owned()]
        } else {
            let answers = &talk.beats[self.beat].answers;
            self.open
                .iter()
                .map(|&index| answers[index].say.clone())
                .chain([LEAVE.to_owned()])
                .collect()
        };
        let (name, role) = talk.introduction();
        bridge::send_dialogue(ctx.ui, SPEAKER_LABEL, name, role, lines, &choices);
    }

    fn open_beat(&mut self, beat: usize, answers: usize) {
        self.beat = beat;
        self.open = (0..answers).collect();
        for last in (1..answers).rev() {
            let other = self.rng.below(last + 1);
            self.open.swap(last, other);
        }
    }

    fn end(&mut self, ctx: &mut RuntimeCtx<'_>, outcome: Outcome) -> Option<Outcome> {
        self.finished = true;
        self.close(ctx);
        Some(outcome)
    }

    fn choose(&mut self, choice: usize, ctx: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        let talk = Arc::clone(self.talk.as_ref()?);
        if self.parting.is_some() {
            return self.end(ctx, Outcome::success(self.elapsed, self.wrong));
        }
        if choice == self.open.len() {
            return self.end(ctx, Outcome::abandoned(self.elapsed));
        }
        let &index = self.open.get(choice)?;
        let mut lines = vec![talk.beats[self.beat].answers[index].reply.clone()];
        if index != 0 {
            self.wrong = self.wrong.saturating_add(1);
            self.open.remove(choice);
        } else if let Some(next) = talk.beats.get(self.beat + 1) {
            self.open_beat(self.beat + 1, next.answers.len());
            lines.push(next.says.clone());
        } else {
            // Long enough to read the line without hurrying.
            self.parting = Some(3.0 + 0.06 * lines[0].chars().count() as f32);
        }
        self.say(ctx, &lines);
        None
    }
}

impl EncounterRuntime for Conversation {
    fn start(&mut self, _: &Encounter, ctx: &mut RuntimeCtx<'_>) {
        if let Some(first) = self.talk.as_ref().map(|talk| talk.beats[0].clone()) {
            self.open_beat(0, first.answers.len());
            self.say(ctx, &[first.says]);
        }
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
            "close" => self.end(ctx, Outcome::abandoned(self.elapsed)),
            "choose" => {
                let index = value.get("index").and_then(Value::as_i64)?;
                self.choose(usize::try_from(index).ok()?, ctx)
            }
            _ => None,
        }
    }

    fn update(&mut self, dt: f32, ctx: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        if self.finished || !dt.is_finite() || dt <= 0.0 {
            return None;
        }
        self.elapsed += dt;
        if self.talk.is_none() {
            // Content checks make this impossible; a missing talk must still not trap the player.
            return self.end(ctx, Outcome::abandoned(self.elapsed));
        }
        let left = self.parting.as_mut()?;
        *left -= dt;
        if *left > 0.0 {
            return None;
        }
        self.end(ctx, Outcome::success(self.elapsed, self.wrong))
    }

    fn earned(&self) -> Option<Outcome> {
        self.parting
            .map(|_| Outcome::success(self.elapsed, self.wrong))
    }

    fn close(&mut self, ctx: &mut RuntimeCtx<'_>) {
        bridge::close_dialogue(ctx.ui);
    }

    /// Walking off after the last line is a goodbye, not a failure.
    fn leash(&self) -> f32 {
        if self.parting.is_some() {
            f32::INFINITY
        } else {
            ABANDON_RADIUS
        }
    }
}
