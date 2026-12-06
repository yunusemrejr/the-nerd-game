//! nerd-math: vectors, matrices, quaternions, RNG, hashing, noise, easing, geometry and colour.
//!
//! No dependencies. Noise, hashing and the RNGs use only integer maths and exactly rounded
//! float operations (+ - * / sqrt floor), so results are bit-identical on native and wasm.

mod color;
mod ease;
mod geom;
mod hash;
mod mat;
mod noise;
mod quat;
mod rng;
mod scalar;
mod vec;

pub use color::{
    hex_rgb, hsl_to_rgb, jitter, linear_to_srgb, mix, oklch_to_rgb, rgb_to_u8, srgb_to_linear,
};
pub use ease::*;
pub use geom::{Aabb, Frustum, Ray};
pub use hash::{hash2, hash3, hash_unit, mix64};
pub use mat::Mat4;
pub use noise::{simplex2, simplex3, value2, value3, warp2, worley2, worley3, Fbm};
pub use quat::Quat;
pub use rng::{Pcg32, Pcg64};
pub use scalar::{clamp, inverse_lerp, lerp, remap, saturate, smootherstep, smoothstep, wrap};
pub use vec::{DVec2, DVec3, Vec2, Vec3, Vec4};

/// Pi as f32, re-exported so callers do not need `std::f32::consts`.
pub const PI: f32 = std::f32::consts::PI;
/// Two pi.
pub const TAU: f32 = std::f32::consts::TAU;
