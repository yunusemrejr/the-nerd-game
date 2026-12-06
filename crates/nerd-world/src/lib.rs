//! Kelvin Island's procedural world, climate and spatial queries.
#![forbid(unsafe_code)]
pub mod archive;
pub mod buildings;
pub mod chunks;
pub mod climate;
pub mod collision;
pub mod interiors;
pub mod terrain;
pub mod zones;
pub use chunks::{World, WorldStats, SURFACE_TARGET};
pub use climate::{Climate, ClimateFrame, Weather};
pub use collision::{interior_at, resolve_archive_move, resolve_player_move, surface_at};
pub use terrain::{build_chunk_mesh, sample_terrain, SurfaceKind, TerrainSample};
pub use zones::{at_archive_entrance, ZoneId, ARCHIVE_ENTRANCE, ARCHIVE_ORIGIN, ZONES};
#[cfg(test)]
mod tests;
