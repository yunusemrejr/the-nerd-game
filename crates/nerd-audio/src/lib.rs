//! nerd-audio: procedural sound and music, rendered by plain Rust DSP. Everything is generated from a seed;
//! there are no samples. The same crate runs natively (tests, WAV rendering) and in WebAssembly inside an AudioWorklet.
//!
//! Event arguments (see docs/ABI.md): footstep (surface id, speed m/s, pan), ambience (wind, snow, rain, each 0..1),
//! zone (zone id 0..9, hour 0..24, indoor 0/1), mood (energy, tension, wonder, each 0..1), ui id, creature
//! (species 0..4, distance 0..1, pan), door (open 1 / close 0, material 0 wood / 1 metal), ink (pressure, speed, both 0..1;
//! pressure 0 ends the stroke), eureka tier 0..9, thunder distance 0..1.

// DSP code indexes several parallel arrays per voice, and envelopes expose `next()` as a sample generator, not an Iterator.
#![allow(clippy::needless_range_loop, clippy::should_implement_trait)]

pub mod ambience;
pub mod delay;
pub mod engine;
pub mod env;
pub mod filters;
pub mod fm;
pub mod grains;
pub mod karplus;
pub mod limiter;
pub mod music;
pub mod noise;
pub mod osc;
pub mod reverb;
pub mod scales;
pub mod scenes;
pub mod sfx;
pub mod util;

pub use engine::{kind, Engine};
