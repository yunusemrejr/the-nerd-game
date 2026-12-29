//! nerd-game: everything that runs per frame, natively testable. `nerd-wasm` is the thin C ABI over [`Game`].
//!
//! Data flow: input -> player and camera -> sky and weather -> [`WorldSource`] streams meshes and draws into the
//! [`Packet`] (a `RenderSink`) -> the packet header, uniforms, stats and audio events are written for JS to read.

pub mod actor_view;
pub mod bridge;
mod camera;
pub mod content;
mod crowd_adapter;
pub mod device_model;
pub mod director;
pub mod encounters;
pub mod formula;
mod game;
mod input;
pub mod interact;
pub mod net_selector;
pub mod notebook;
mod pack;
mod packet;
mod player;
mod sky;
pub mod talk;
mod terrain_stub;
pub mod ui;
mod world;
pub mod world_adapter;

pub use content::Content;
pub use game::{Game, Quality, Settings};
pub use input::{Input, Key};
pub use packet::{Packet, PacketView, HEADER_WORDS, MAGIC, UNIFORM_LEN, UPLOAD_BUDGET};
pub use sky::{Atmosphere, Sky, Weather};
pub use terrain_stub::StubWorld;
pub use world::{FrameCtx, Surface, WorldSource, WorldStats, ZONES};
