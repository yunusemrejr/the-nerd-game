//! The seam between the game loop and whatever produces the world.

use nerd_gfx::RenderSink;
use nerd_math::{DVec2, DVec3, Frustum};

/// What the ground is made of; also the footstep sound id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Surface {
    Snow = 0,
    Ice = 1,
    Rock = 2,
    Slush = 3,
    Wood = 4,
    Indoor = 5,
}

/// Zone names, indexed by zone id (the same ids go to the audio events).
pub const ZONES: [&str; 10] = [
    "Landing Cove",
    "Basecamp Bernoulli",
    "Pendulum Hall",
    "Turing Annex",
    "Euler Observatory",
    "Kepler Reserve",
    "Fourier Greenhouses",
    "Carnot Springs",
    "The Archive",
    "The Floe Sea",
];

/// Per-frame facts the world needs to decide what to stream and draw.
pub struct FrameCtx {
    /// Camera position in world metres; instance transforms are `world - cam`.
    pub cam: DVec3,
    /// Frustum in camera-relative space (planes of the view-projection matrix).
    pub frustum: Frustum,
    /// Seconds since the game started.
    pub time: f64,
    /// Simulation step in seconds.
    pub dt: f32,
    /// 1 low, 2 medium, 3 high (auto has already been resolved).
    pub quality: u32,
    /// Wind speed in m/s and its angle, for swaying props.
    pub wind: (f32, f32),
}

/// Counters the world reports for the stats array and the loading flag.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldStats {
    /// Chunks (tiles) the GPU holds.
    pub loaded: u32,
    /// Fraction of the currently wanted area that is drawable, 0..1.
    pub coverage: f32,
}

/// Terrain, props and everything else that lives in the world. `StubWorld` is the stand-in.
pub trait WorldSource {
    /// Terrain height in metres at a world position. Pure function of the seed.
    fn height_at(&self, x: f64, z: f64) -> f32;
    /// Ground material at a world position.
    fn surface_at(&self, x: f64, z: f64) -> Surface;
    /// Zone id (index into [`ZONES`]).
    fn zone_at(&self, x: f64, z: f64) -> u8;
    /// A walkable place to start.
    fn spawn_point(&self) -> DVec2;
    /// Forget everything and start over from `seed`; drops every mesh through `sink`.
    fn reset(&mut self, seed: u64, sink: &mut dyn RenderSink);
    /// Stream chunks within the work budget and issue this frame's draws.
    fn update(&mut self, ctx: &FrameCtx, sink: &mut dyn RenderSink);
    /// Counters for the HUD and the loading flag.
    fn stats(&self) -> WorldStats;
}
