//! nerd-gfx: GPU-facing data types and the procedural mesh builder.
//!
//! Everything the renderer consumes is defined here: `Vertex` (20 bytes), `Instance` (64 bytes),
//! `MeshData`, the pass flags and the `RenderSink` trait that world and actor code draw through.
//! Meshes are triangle lists with counter-clockwise front faces and flat (per-face) normals.

mod builder;
mod bytes;
mod mesh;
mod sink;
mod triangulate;

pub use builder::{AoParams, MeshBuilder, Style};
pub use mesh::{material, Instance, MeshData, Vertex};
pub use sink::{DrawFlags, MeshKey, PassMask, RenderSink, DEFAULT_OUTLINE_WIDTH};
pub use triangulate::triangulate;
