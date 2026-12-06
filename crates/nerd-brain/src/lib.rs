//! nerd-brain (see docs/ARCHITECTURE.md for scope and ownership).
//!
//! Small deterministic neural nets for NPC steering, speech and tutor policy:
//! dense layers, MLPs, GRUs, sampling helpers, versioned blobs and evolution
//! strategies. Zero third-party crates, no `unsafe`, f32 only.

pub mod blob;
pub mod crowd;
pub mod es;
pub mod nn;
pub mod rng;
pub mod sim;
pub mod speech;
pub mod steer;

pub use blob::*;
pub use es::{evolve_mlp, EsOptimizer};
pub use nn::{argmax, sample_categorical, softmax_temp, Activation, Dense, Gru, Mlp, Params};
pub use rng::Rng;
