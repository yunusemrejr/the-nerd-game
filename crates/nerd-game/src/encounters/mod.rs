//! Runtimes for the encounter kinds that need their own surface. Each module
//! owns one kind and exposes `make`; the registry in [`make`] only dispatches.

pub mod creature;
pub mod device;
pub mod margin;
pub mod npc;

use crate::content::Encounter;
use crate::director::EncounterKind;
use crate::interact::EncounterRuntime;

/// The runtime for a kind that has its own module; `None` for kinds handled in
/// `interact.rs` (discovery and explore).
pub fn make(
    kind: EncounterKind,
    encounter: &Encounter,
    seed: u64,
) -> Option<Box<dyn EncounterRuntime>> {
    match kind {
        EncounterKind::Margin => Some(margin::make(encounter, seed)),
        EncounterKind::Device => Some(device::make(encounter, seed)),
        EncounterKind::Npc => Some(npc::make(encounter, seed)),
        EncounterKind::Creature => Some(creature::make(encounter, seed)),
        _ => None,
    }
}
