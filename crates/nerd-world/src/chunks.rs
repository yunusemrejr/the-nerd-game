//! Time-sliced chunk residency and camera-relative drawing.
use crate::{
    archive,
    buildings::{self, PropKind, BUILDINGS},
    climate::{Climate, ClimateFrame},
    collision,
    terrain::{self, CHUNK_SIZE},
    zones::ARCHIVE_ORIGIN,
};
use nerd_gfx::{material, DrawFlags, Instance, MeshBuilder, MeshKey, PassMask, RenderSink};
use nerd_math::{Aabb, DVec3, Frustum, Mat4, Vec2, Vec3};
use std::collections::HashMap;
const SURFACE_RADIUS: i32 = 5;
const ARCHIVE_RADIUS: i32 = 2;
pub const SURFACE_TARGET: usize = 121;
const OCEAN_KEY: MeshKey = MeshKey(0x1002_0000);
const MAX_CHUNKS: usize = 144;
const UPLOAD_LIMIT: usize = 1_500_000;
const PROPS: [PropKind; 11] = [
    PropKind::Spruce,
    PropKind::Boulder,
    PropKind::Floe,
    PropKind::Buoy,
    PropKind::Lamp,
    PropKind::Fence,
    PropKind::Bench,
    PropKind::Noticeboard,
    PropKind::Grid,
    PropKind::Wreck,
    PropKind::Outpost,
];
#[derive(Clone, Copy, Debug, Default)]
pub struct WorldStats {
    pub chunks: usize,
    pub triangles: usize,
    pub draw_calls: usize,
    pub instances: usize,
    pub pending: usize,
}
struct Chunk {
    key: MeshKey,
    triangles: usize,
    used: u64,
}
pub struct World {
    seed: u64,
    clock: u64,
    next_key: u32,
    chunks: HashMap<(bool, i32, i32), Chunk>,
    shared_count: usize,
    ocean_uploaded: bool,
    roofs: [f32; 9],
    building_triangles: [[usize; 2]; 9],
    prop_triangles: [usize; 11],
    pub climate: Climate,
    pub climate_frame: ClimateFrame,
    pub stats: WorldStats,
}
impl World {
    pub fn new(seed: u64) -> Self {
        let mut climate = Climate::new(seed);
        let climate_frame = climate.update(0.0, 0.0, 0.0);
        Self {
            seed,
            clock: 0,
            next_key: 0x2000_0000,
            chunks: HashMap::new(),
            shared_count: 0,
            ocean_uploaded: false,
            roofs: [0.0; 9],
            building_triangles: [[0; 2]; 9],
            prop_triangles: [0; 11],
            climate,
            climate_frame,
            stats: WorldStats::default(),
        }
    }
    pub fn resolve_move(
        &self,
        pos: DVec3,
        delta: DVec3,
        radius: f32,
        height: f32,
        step_up: f32,
        in_archive: bool,
    ) -> DVec3 {
        if in_archive {
            if !height.is_finite() || height <= 0.0 || !step_up.is_finite() || step_up < 0.0 {
                return pos;
            }
            collision::resolve_archive_move(pos, delta, radius)
        } else {
            collision::resolve_player_move(self.seed, pos, delta, radius, height, step_up)
        }
    }
    pub fn update(
        &mut self,
        dt: f32,
        player_pos: DVec3,
        in_archive: bool,
        sink: &mut dyn RenderSink,
    ) {
        if !player_pos.is_finite() {
            return;
        }
        self.clock = self.clock.wrapping_add(1);
        self.climate_frame = self.climate.update(dt, player_pos.x, player_pos.z);
        let inside = if in_archive {
            None
        } else {
            collision::interior_at(self.seed, player_pos)
        };
        let step = if dt.is_finite() {
            dt.clamp(0.0, 1.0) * 2.0
        } else {
            0.0
        };
        for (i, b) in BUILDINGS.iter().enumerate() {
            let target = if Some(b.id) == inside { 1.0 } else { 0.0 };
            self.roofs[i] += (target - self.roofs[i]).clamp(-step, step);
        }
        let mut budget = UPLOAD_LIMIT.min(sink.upload_budget_left());
        let total_shared = BUILDINGS.len() * 2 + PROPS.len();
        while self.shared_count < total_shared {
            let i = self.shared_count;
            let (key, mesh) = if i < BUILDINGS.len() * 2 {
                let index = i / 2;
                let mesh = if i.is_multiple_of(2) {
                    buildings::shell_mesh(self.seed, &BUILDINGS[index])
                } else {
                    buildings::roof_mesh(self.seed, &BUILDINGS[index])
                };
                (MeshKey(0x1000_0000 + i as u32), mesh)
            } else {
                let index = i - BUILDINGS.len() * 2;
                (
                    MeshKey(0x1001_0000 + index as u32),
                    buildings::prop_mesh(self.seed, PROPS[index]),
                )
            };
            let bytes = mesh.byte_size();
            if bytes > budget.min(sink.upload_budget_left()) {
                break;
            }
            if i < BUILDINGS.len() * 2 {
                self.building_triangles[i / 2][i % 2] = mesh.triangle_count();
            } else {
                self.prop_triangles[i - BUILDINGS.len() * 2] = mesh.triangle_count();
            }
            sink.upload_mesh(key, mesh);
            budget -= bytes;
            self.shared_count += 1;
        }
        if !self.ocean_uploaded {
            let mut mesh = MeshBuilder::with_seed(self.seed);
            mesh.color(0x9abacb).material(material::ICE);
            mesh.add_plane(
                Vec2::new(-2048.0, -2048.0),
                Vec2::new(4096.0, 4096.0),
                0.0,
                8,
                8,
            );
            let mesh = mesh.finish();
            if mesh.byte_size() <= budget.min(sink.upload_budget_left()) {
                budget -= mesh.byte_size();
                sink.upload_mesh(OCEAN_KEY, mesh);
                self.ocean_uploaded = true;
            }
        }
        let radius = if in_archive {
            ARCHIVE_RADIUS
        } else {
            SURFACE_RADIUS
        };
        let cx = ((player_pos.x - if in_archive { ARCHIVE_ORIGIN.x } else { 0.0 }) / CHUNK_SIZE)
            .floor() as i32;
        let cz = ((player_pos.z - if in_archive { ARCHIVE_ORIGIN.z } else { 0.0 }) / CHUNK_SIZE)
            .floor() as i32;
        let mut candidates = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if let (Some(x), Some(z)) = (cx.checked_add(dx), cz.checked_add(dz)) {
                    candidates.push((dx * dx + dz * dz, x, z));
                }
            }
        }
        candidates.sort_unstable();
        for &(_, x, z) in &candidates {
            if let Some(c) = self.chunks.get_mut(&(in_archive, x, z)) {
                c.used = self.clock;
            }
        }
        let mut generated = 0;
        for &(_, x, z) in &candidates {
            if generated == 4 {
                break;
            }
            if self.chunks.contains_key(&(in_archive, x, z)) {
                continue;
            }
            let mesh = if in_archive {
                archive::build_hall(self.seed, x, z)
            } else {
                terrain::build_chunk_mesh(self.seed, x, z)
            };
            let bytes = mesh.byte_size();
            if bytes > budget.min(sink.upload_budget_left()) {
                break;
            }
            let key = MeshKey(self.next_key);
            self.next_key = self.next_key.wrapping_add(1);
            let triangles = mesh.triangle_count();
            sink.upload_mesh(key, mesh);
            budget -= bytes;
            self.chunks.insert(
                (in_archive, x, z),
                Chunk {
                    key,
                    triangles,
                    used: self.clock,
                },
            );
            generated += 1;
        }
        while self.chunks.len() > MAX_CHUNKS {
            if let Some(key) = self
                .chunks
                .iter()
                .min_by_key(|(k, v)| (v.used, **k))
                .map(|(k, _)| *k)
            {
                if let Some(old) = self.chunks.remove(&key) {
                    sink.drop_mesh(old.key);
                }
            } else {
                break;
            }
        }
        self.stats.chunks = self.chunks.len();
        self.stats.pending = candidates
            .iter()
            .filter(|(_, x, z)| !self.chunks.contains_key(&(in_archive, *x, *z)))
            .count();
    }
    pub fn render(
        &mut self,
        camera_pos: DVec3,
        player_pos: DVec3,
        in_archive: bool,
        sink: &mut dyn RenderSink,
    ) {
        self.render_with_frustum(camera_pos, player_pos, in_archive, None, sink);
    }
    pub fn render_with_frustum(
        &mut self,
        camera_pos: DVec3,
        player_pos: DVec3,
        in_archive: bool,
        frustum: Option<&Frustum>,
        sink: &mut dyn RenderSink,
    ) {
        if !camera_pos.is_finite() || !player_pos.is_finite() {
            return;
        }
        self.stats.triangles = 0;
        self.stats.draw_calls = 0;
        self.stats.instances = 0;
        let radius = if in_archive {
            ARCHIVE_RADIUS
        } else {
            SURFACE_RADIUS
        };
        if !in_archive && self.ocean_uploaded {
            let at = Vec3::new(
                ((camera_pos.x / CHUNK_SIZE).floor() * CHUNK_SIZE - camera_pos.x) as f32,
                (-0.35 - camera_pos.y) as f32,
                ((camera_pos.z / CHUNK_SIZE).floor() * CHUNK_SIZE - camera_pos.z) as f32,
            );
            sink.draw(
                OCEAN_KEY,
                PassMask::MAIN,
                &[Instance::from_mat4(&Mat4::translation(at))],
            );
            self.stats.draw_calls += 1;
            self.stats.triangles += 128;
            self.stats.instances += 1;
        }
        let cx = ((player_pos.x - if in_archive { ARCHIVE_ORIGIN.x } else { 0.0 }) / CHUNK_SIZE)
            .floor() as i32;
        let cz = ((player_pos.z - if in_archive { ARCHIVE_ORIGIN.z } else { 0.0 }) / CHUNK_SIZE)
            .floor() as i32;
        for (&(archive, x, z), chunk) in &self.chunks {
            if archive != in_archive
                || (x as i64 - cx as i64).abs() > radius as i64
                || (z as i64 - cz as i64).abs() > radius as i64
            {
                continue;
            }
            let at = Vec3::new(
                (x as f64 * CHUNK_SIZE + if in_archive { ARCHIVE_ORIGIN.x } else { 0.0 }
                    - camera_pos.x) as f32,
                if in_archive {
                    (ARCHIVE_ORIGIN.y - camera_pos.y) as f32
                } else {
                    (-camera_pos.y) as f32
                },
                (z as f64 * CHUNK_SIZE + if in_archive { ARCHIVE_ORIGIN.z } else { 0.0 }
                    - camera_pos.z) as f32,
            );
            let visible = frustum.is_none_or(|f| {
                f.intersects_aabb(&Aabb::new(
                    at + Vec3::new(0.0, -10.0, 0.0),
                    at + Vec3::new(CHUNK_SIZE as f32, 55.0, CHUNK_SIZE as f32),
                ))
            });
            let shadow = frustum.is_none() || (at.x + 16.0).hypot(at.z + 16.0) < 100.0;
            let pass = (if visible { PassMask::MAIN.0 } else { 0 })
                | (if shadow { PassMask::SHADOW.0 } else { 0 });
            if pass == 0 {
                continue;
            }
            let instance = Instance::from_mat4(&Mat4::translation(at));
            sink.draw(chunk.key, PassMask(pass), &[instance]);
            self.stats.triangles += chunk.triangles;
            self.stats.draw_calls += 1;
            self.stats.instances += 1;
        }
        if !in_archive {
            for (i, kind) in PROPS.iter().enumerate() {
                if self.shared_count <= BUILDINGS.len() * 2 + i {
                    continue;
                }
                let mut instances = Vec::new();
                for &(is_archive, x, z) in self.chunks.keys() {
                    if is_archive
                        || (x as i64 - cx as i64).abs() > radius as i64
                        || (z as i64 - cz as i64).abs() > radius as i64
                    {
                        continue;
                    }
                    for (p, px, pz) in buildings::chunk_props(self.seed, x, z) {
                        if p != *kind {
                            continue;
                        }
                        let sample = terrain::sample_terrain(self.seed, px, pz);
                        let y = if sample.zone == crate::zones::ZoneId::TheFloeSea {
                            sample.height.max(-0.35)
                        } else {
                            sample.height
                        };
                        let at = Vec3::new(
                            (px - camera_pos.x) as f32,
                            (y as f64 - camera_pos.y) as f32,
                            (pz - camera_pos.z) as f32,
                        );
                        instances.push(Instance::from_mat4(&Mat4::translation(at)));
                    }
                }
                if !instances.is_empty() {
                    sink.draw(
                        MeshKey(0x1001_0000 + i as u32),
                        PassMask::SHADOW_MAIN,
                        &instances,
                    );
                    self.stats.draw_calls += 1;
                    self.stats.triangles += self.prop_triangles[i] * instances.len();
                    self.stats.instances += instances.len();
                }
            }
            for (i, b) in BUILDINGS.iter().enumerate() {
                if self.shared_count <= i * 2 + 1 {
                    continue;
                }
                let bx = (b.x / CHUNK_SIZE).floor() as i32;
                let bz = (b.z / CHUNK_SIZE).floor() as i32;
                if !self.chunks.contains_key(&(false, bx, bz))
                    || (bx as i64 - cx as i64).abs() > radius as i64
                    || (bz as i64 - cz as i64).abs() > radius as i64
                    || (b.x - player_pos.x).hypot(b.z - player_pos.z) > 150.0
                {
                    continue;
                }
                let at = Vec3::new(
                    (b.x - camera_pos.x) as f32,
                    (buildings::building_height(self.seed, b) as f64 - camera_pos.y) as f32,
                    (b.z - camera_pos.z) as f32,
                );
                let inst = Instance::from_mat4(&Mat4::translation(at));
                sink.draw(
                    MeshKey(0x1000_0000 + i as u32 * 2),
                    PassMask::SHADOW_MAIN,
                    &[inst],
                );
                let roof = inst.with_params([1.0 - self.roofs[i], 0.0, 0.0]);
                sink.draw_ex(
                    MeshKey(0x1000_0001 + i as u32 * 2),
                    PassMask::SHADOW_MAIN,
                    DrawFlags::DITHER_FADE,
                    0.0,
                    &[roof],
                );
                self.stats.triangles +=
                    self.building_triangles[i][0] + self.building_triangles[i][1];
                self.stats.draw_calls += 2;
                self.stats.instances += 2;
            }
        }
    }
}
