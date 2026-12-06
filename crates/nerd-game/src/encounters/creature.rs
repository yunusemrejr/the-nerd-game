//! The creature encounter runtime. A creature's law of motion is a curve
//! (sine, circle or parabola), so taming one is the same sketch-and-verify
//! loop as the Margin; the creature goal ids resolve through the Margin runtime.

use crate::content::Encounter;
use crate::interact::EncounterRuntime;

/// Build the runtime for one creature encounter; `seed` makes the draw repeatable.
pub fn make(encounter: &Encounter, seed: u64) -> Box<dyn EncounterRuntime> {
    super::margin::make(encounter, seed)
}
