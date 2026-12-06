//! Collision queries for terrain and the built island.
use crate::{
    buildings::{building_height, BuildingId, BUILDINGS},
    terrain::{sample_terrain, SurfaceKind},
};
use nerd_math::DVec3;
pub fn interior_at(seed: u64, p: DVec3) -> Option<BuildingId> {
    BUILDINGS
        .iter()
        .find(|b| {
            let y = building_height(seed, b) as f64;
            p.x > b.x - b.half_x as f64 + 0.3
                && p.x < b.x + b.half_x as f64 - 0.3
                && p.z > b.z - b.half_z as f64 + 0.3
                && p.z < b.z + b.half_z as f64 - 0.3
                && p.y >= y - 0.3
                && p.y < y + 3.5
        })
        .map(|b| b.id)
}
pub fn surface_at(seed: u64, p: DVec3) -> SurfaceKind {
    if interior_at(seed, p).is_some() {
        SurfaceKind::Wood
    } else {
        sample_terrain(seed, p.x, p.z).surface
    }
}
pub fn resolve_player_move(
    seed: u64,
    pos: DVec3,
    vel: DVec3,
    radius: f32,
    height: f32,
    step_up: f32,
) -> DVec3 {
    if !pos.is_finite()
        || !vel.is_finite()
        || !radius.is_finite()
        || !height.is_finite()
        || !step_up.is_finite()
        || radius <= 0.0
        || height <= 0.0
        || step_up < 0.0
    {
        return pos;
    }
    // Subdivide movement to prevent crossing thin walls or props in a single step.
    let count = (vel.x.hypot(vel.z) / (radius as f64 * 0.5).max(0.05))
        .ceil()
        .max(1.0);
    if count > 256.0 {
        return pos;
    }
    let delta = vel * (1.0 / count);
    let mut current = pos;
    for _ in 0..count as usize {
        current = resolve_step(seed, current, delta, radius, height, step_up);
    }
    current
}
fn resolve_step(
    seed: u64,
    pos: DVec3,
    vel: DVec3,
    radius: f32,
    height: f32,
    step_up: f32,
) -> DVec3 {
    let r = radius.max(0.0) as f64;
    let mut p = pos + vel;
    let ground = sample_terrain(seed, p.x, p.z).height as f64;
    let old = sample_terrain(seed, pos.x, pos.z).height as f64;
    if ground - old > step_up.max(0.0) as f64 {
        p.x = pos.x;
        p.z = pos.z;
    } else if p.y < ground {
        p.y = ground;
    }
    for b in &BUILDINGS {
        let y = building_height(seed, b) as f64;
        if p.y + height.max(0.0) as f64 <= y || p.y >= y + 3.5 {
            continue;
        }
        let lx = p.x - b.x;
        let lz = p.z - b.z;
        let hx = b.half_x as f64;
        let hz = b.half_z as f64;
        let wall_x = (lx.abs() - hx).abs() < r + 0.3 && lz.abs() < hz + r;
        let wall_z = (lz.abs() - hz).abs() < r + 0.3 && lx.abs() < hx + r;
        let door = lz < 0.0 && lx.abs() < 1.0 - r;
        if wall_x || (wall_z && !door) {
            p.x = pos.x;
            p.z = pos.z;
        }
    }
    let cx = (p.x / 32.0).floor() as i32;
    let cz = (p.z / 32.0).floor() as i32;
    for dx in -1_i32..=1 {
        for dz in -1_i32..=1 {
            if let (Some(x), Some(z)) = (cx.checked_add(dx), cz.checked_add(dz)) {
                for (kind, px, pz) in crate::buildings::chunk_props(seed, x, z) {
                    let size = match kind {
                        crate::buildings::PropKind::Spruce => 0.3,
                        crate::buildings::PropKind::Boulder => 0.8,
                        _ => 0.0,
                    };
                    if size > 0.0 && (p.x - px).hypot(p.z - pz) < r + size {
                        p.x = pos.x;
                        p.z = pos.z;
                    }
                }
            }
        }
    }
    p
}

/// Resolve movement against the Archive's chunk-local side walls. Coordinates use
/// the same (0, -30, 85) world-space origin as the Archive renderer.
pub fn resolve_archive_move(pos: DVec3, vel: DVec3, radius: f32) -> DVec3 {
    if !pos.is_finite() || !vel.is_finite() || !radius.is_finite() || radius <= 0.0 || radius >= 1.0
    {
        return pos;
    }
    let count = (vel.x.hypot(vel.z) / (radius as f64 * 0.5).max(0.05))
        .ceil()
        .max(1.0);
    if count > 256.0 {
        return pos;
    }
    let d = vel * (1.0 / count);
    let mut p = pos;
    for _ in 0..count as usize {
        let next = p + d;
        let x = (next.x - crate::zones::ARCHIVE_ORIGIN.x).rem_euclid(32.0);
        let z = (next.z - crate::zones::ARCHIVE_ORIGIN.z).rem_euclid(32.0);
        let wall =
            !(12.0..20.0).contains(&z) && (x < 0.5 + radius as f64 || x > 31.5 - radius as f64);
        if !wall {
            p = next;
        }
    }
    p
}
