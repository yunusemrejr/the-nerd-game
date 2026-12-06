//! The creature encounter runtime. Placeholder until its own worker lands it:
//! resolves like a discovery so the game never stalls.

use crate::content::Encounter;
use crate::interact::{EncounterRuntime, NotYetRuntime};

/// Build the runtime for one creature encounter; `seed` makes the draw repeatable.
pub fn make(_encounter: &Encounter, _seed: u64) -> Box<dyn EncounterRuntime> {
    Box::new(NotYetRuntime::new())
}
