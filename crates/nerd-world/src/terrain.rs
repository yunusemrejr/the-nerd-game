//! Deterministic terrain, meshed in chunk-local coordinates.
use crate::zones::{zone_at, ZoneId};
use nerd_gfx::{material, MeshBuilder, MeshData};
use nerd_math::{simplex2, Vec3};
pub const CHUNK_SIZE: f64 = 32.0;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceKind {
    Snow,
    Ice,
    Wood,
    Stone,
    Slush,
    Metal,
    Water,
}
#[derive(Clone, Copy, Debug)]
pub struct TerrainSample {
    pub height: f32,
    pub normal: Vec3,
    pub zone: ZoneId,
    pub surface: SurfaceKind,
    pub snow_depth: f32,
}
fn base_height(seed: u64, x: f64, z: f64) -> f32 {
    let r = x.hypot(z);
    let coast = ((340.0 - r) / 50.0).clamp(0.0, 1.0) as f32;
    let n = simplex2((x / 90.0) as f32, (z / 90.0) as f32, seed as u32) * 3.0;
    let peak = (1.0 - ((x).hypot(z - 85.0) / 115.0)).clamp(0.0, 1.0) as f32;
    let spring = (1.0 - ((x - 100.0).hypot(z - 220.0) / 35.0)).clamp(0.0, 1.0) as f32;
    (1.0 + n + peak * peak * 34.0 - spring * 4.0) * coast - (1.0 - coast) * 1.2
}
fn height(seed: u64, x: f64, z: f64) -> f32 {
    let mut h = base_height(seed, x, z);
    for b in &crate::buildings::BUILDINGS {
        let dx = (x - b.x).abs() - b.half_x as f64 - 1.0;
        let dz = (z - b.z).abs() - b.half_z as f64 - 1.0;
        let d = dx.max(dz).max(0.0) as f32;
        let blend = 1.0 - nerd_math::smoothstep(0.0, 8.0, d);
        h += (base_height(seed, b.x, b.z) - h) * blend;
    }
    h
}
pub fn sample_terrain(seed: u64, x: f64, z: f64) -> TerrainSample {
    let x = if x.is_finite() { x } else { 0.0 };
    let z = if z.is_finite() { z } else { 0.0 };
    let y = height(seed, x, z);
    let dx = height(seed, x + 0.5, z) - height(seed, x - 0.5, z);
    let dz = height(seed, x, z + 0.5) - height(seed, x, z - 0.5);
    let zone = zone_at(x, z, false);
    let spring = (x - 100.0).hypot(z - 220.0) < 16.0;
    let surface = if spring {
        SurfaceKind::Water
    } else if zone == ZoneId::TheFloeSea {
        let n = simplex2((x / 17.0) as f32, (z / 17.0) as f32, seed as u32);
        if n > 0.0 {
            SurfaceKind::Ice
        } else {
            SurfaceKind::Water
        }
    } else if y > 18.0 && dx.abs() + dz.abs() > 0.5 {
        SurfaceKind::Stone
    } else {
        SurfaceKind::Snow
    };
    TerrainSample {
        height: y,
        normal: Vec3::new(-dx, 1.0, -dz).normalized(),
        zone,
        surface,
        snow_depth: if surface == SurfaceKind::Snow {
            0.3
        } else {
            0.0
        },
    }
}
pub fn build_chunk_mesh(seed: u64, cx: i32, cz: i32) -> MeshData {
    let mut b =
        MeshBuilder::with_seed(seed ^ (cx as u64).rotate_left(17) ^ (cz as u64).rotate_left(39));
    b.jitter(0.05);
    let ox = cx as f64 * CHUNK_SIZE;
    let oz = cz as f64 * CHUNK_SIZE;
    for z in 0..8 {
        for x in 0..8 {
            let px = x as f32 * 4.0;
            let pz = z as f32 * 4.0;
            let s = sample_terrain(seed, ox + px as f64 + 2.0, oz + pz as f64 + 2.0);
            let (color, mat) = match s.surface {
                SurfaceKind::Ice => (0x9AD4EE, material::ICE),
                SurfaceKind::Water => (0x1C4E78, material::WATER),
                SurfaceKind::Stone => (0x7C8296, material::STONE),
                _ => (0xE9EEF5, material::SNOW),
            };
            b.color(color).material(mat);
            let p = |dx: f32, dz: f32| {
                Vec3::new(
                    px + dx,
                    sample_terrain(seed, ox + (px + dx) as f64, oz + (pz + dz) as f64).height,
                    pz + dz,
                )
            };
            let mark = b.vertex_count();
            b.add_quad(p(0.0, 0.0), p(0.0, 4.0), p(4.0, 4.0), p(4.0, 0.0));
            // Nearby higher ground obscures the sky in hollows; slopes receive less ambient light.
            let around = [(4.0, 0.0), (-4.0, 0.0), (0.0, 4.0), (0.0, -4.0)];
            let occlusion: f32 = around
                .iter()
                .map(|(dx, dz)| {
                    (height(seed, ox + px as f64 + 2.0 + dx, oz + pz as f64 + 2.0 + dz) - s.height)
                        .max(0.0)
                })
                .sum();
            let shade = (1.0 - occlusion * 0.025 - (1.0 - s.normal.y) * 0.22).clamp(0.65, 1.0);
            b.scale_color_range(mark..b.vertex_count(), shade);
        }
    }
    if cx == 0 && cz == 1 {
        let y = height(seed, 0.0, 40.0);
        b.color(0x7C8296).material(material::STONE);
        for x in [0.0, 5.0] {
            b.add_box(Vec3::new(x, y, 8.0), Vec3::new(x + 1.0, y + 4.5, 9.0));
        }
        b.add_box(Vec3::new(0.0, y + 4.0, 8.0), Vec3::new(6.0, y + 5.0, 9.0));
    }
    b.finish()
}
