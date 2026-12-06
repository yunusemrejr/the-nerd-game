//! Integration of the streamed island with the game render contract.
use crate::world::{FrameCtx, Surface, WorldSource, WorldStats};
use nerd_gfx::{DrawFlags, Instance, MeshData, MeshKey, PassMask, RenderSink};
use nerd_math::{DVec2, DVec3};
use nerd_world::{ClimateFrame, SurfaceKind, World, ZoneId};
use std::collections::BTreeSet;

struct Draw {
    key: MeshKey,
    pass: PassMask,
    flags: DrawFlags,
    param: f32,
    instances: Vec<Instance>,
}
struct TrackingSink<'a> {
    sink: &'a mut dyn RenderSink,
    keys: &'a mut BTreeSet<MeshKey>,
    draws: Vec<Draw>,
}
impl RenderSink for TrackingSink<'_> {
    fn upload_mesh(&mut self, key: MeshKey, mesh: MeshData) {
        self.keys.insert(key);
        self.sink.upload_mesh(key, mesh);
    }
    fn drop_mesh(&mut self, key: MeshKey) {
        self.keys.remove(&key);
        self.sink.drop_mesh(key);
    }
    fn draw(&mut self, key: MeshKey, pass: PassMask, instances: &[Instance]) {
        self.draw_ex(key, pass, DrawFlags::default(), 0.0, instances);
    }
    fn draw_ex(
        &mut self,
        key: MeshKey,
        pass: PassMask,
        flags: DrawFlags,
        param: f32,
        instances: &[Instance],
    ) {
        if self.sink.is_resident(key) {
            self.draws.push(Draw {
                key,
                pass,
                flags,
                param,
                instances: instances.to_vec(),
            });
        }
    }
    fn is_resident(&self, key: MeshKey) -> bool {
        self.sink.is_resident(key)
    }
    fn upload_budget_left(&self) -> usize {
        self.sink.upload_budget_left()
    }
}

pub struct WorldAdapter {
    world: World,
    seed: u64,
    keys: BTreeSet<MeshKey>,
    player: DVec3,
    focus: DVec3,
    coverage: f32,
}
impl WorldAdapter {
    pub fn new(seed: u64) -> Self {
        Self {
            world: World::new(seed),
            seed,
            keys: BTreeSet::new(),
            player: nerd_world::zones::SPAWN,
            focus: nerd_world::zones::SPAWN,
            coverage: 0.0,
        }
    }
    pub fn set_player(&mut self, player: DVec3) {
        self.player = player;
    }
    pub fn set_focus(&mut self, focus: DVec3) {
        self.focus = focus;
    }
    fn in_archive(&self) -> bool {
        self.player.y < -20.0
    }
    pub fn interior_at(&self, pos: DVec3) -> bool {
        pos.y < -20.0 || nerd_world::interior_at(self.seed, pos).is_some()
    }
    pub fn resolve_move(
        &self,
        pos: DVec3,
        delta: DVec3,
        radius: f32,
        height: f32,
        step_up: f32,
    ) -> DVec3 {
        self.world
            .resolve_move(pos, delta, radius, height, step_up, pos.y < -20.0)
    }
    pub fn climate(&self) -> &ClimateFrame {
        &self.world.climate_frame
    }
}
impl WorldSource for WorldAdapter {
    fn clear_distance(&self, from: DVec3, to: DVec3) -> f64 {
        let delta = to - from;
        let wanted = delta.length();
        if !(wanted.is_finite() && wanted > 1e-6) {
            return 0.0;
        }
        // Ray against each building's box, grown by the camera's radius. From outside the ray
        // stops at the wall; from inside it stops at the wall it leaves through.
        const CAMERA_RADIUS: f64 = 0.35;
        const BOX_HEIGHT: f64 = 3.8;
        let mut stop = 1.0f64;
        for b in nerd_world::buildings::BUILDINGS.iter() {
            let floor = nerd_world::buildings::building_height(self.seed, b) as f64 - 0.3;
            let lo = [
                b.x - b.half_x as f64 - CAMERA_RADIUS,
                floor,
                b.z - b.half_z as f64 - CAMERA_RADIUS,
            ];
            let hi = [
                b.x + b.half_x as f64 + CAMERA_RADIUS,
                floor + BOX_HEIGHT,
                b.z + b.half_z as f64 + CAMERA_RADIUS,
            ];
            let origin = [from.x, from.y, from.z];
            let dir = [delta.x, delta.y, delta.z];
            let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
            let mut miss = false;
            for axis in 0..3 {
                if dir[axis].abs() < 1e-9 {
                    miss |= origin[axis] < lo[axis] || origin[axis] > hi[axis];
                } else {
                    let a = (lo[axis] - origin[axis]) / dir[axis];
                    let c = (hi[axis] - origin[axis]) / dir[axis];
                    t0 = t0.max(a.min(c));
                    t1 = t1.min(a.max(c));
                }
            }
            if miss || t0 > t1 || t1 <= 0.0 || t0 >= 1.0 {
                continue;
            }
            stop = stop.min(if t0 > 0.0 { t0 } else { t1.min(1.0) });
        }
        stop * wanted
    }
    fn height_at(&self, x: f64, z: f64) -> f32 {
        if self.in_archive() {
            nerd_world::ARCHIVE_ORIGIN.y as f32
        } else {
            nerd_world::sample_terrain(self.seed, x, z).height
        }
    }
    fn surface_at(&self, x: f64, z: f64) -> Surface {
        if self.in_archive() {
            return Surface::Indoor;
        }
        let y = self.height_at(x, z);
        if nerd_world::interior_at(self.seed, DVec3::new(x, y as f64, z)).is_some() {
            return Surface::Indoor;
        }
        match nerd_world::sample_terrain(self.seed, x, z).surface {
            SurfaceKind::Snow => Surface::Snow,
            SurfaceKind::Ice => Surface::Ice,
            SurfaceKind::Stone | SurfaceKind::Metal => Surface::Rock,
            SurfaceKind::Slush | SurfaceKind::Water => Surface::Slush,
            SurfaceKind::Wood => Surface::Wood,
        }
    }
    fn zone_at(&self, x: f64, z: f64) -> u8 {
        match nerd_world::zones::zone_at(x, z, self.in_archive()) {
            ZoneId::LandingCove => 0,
            ZoneId::BasecampBernoulli => 1,
            ZoneId::PendulumHall => 2,
            ZoneId::TuringAnnex => 3,
            ZoneId::EulerObservatory => 4,
            ZoneId::KeplerReserve => 5,
            ZoneId::FourierGreenhouses => 6,
            ZoneId::CarnotSprings => 7,
            ZoneId::TheArchive => 8,
            ZoneId::TheFloeSea => 9,
        }
    }
    fn spawn_point(&self) -> DVec2 {
        DVec2::new(nerd_world::zones::SPAWN.x, nerd_world::zones::SPAWN.z)
    }
    fn reset(&mut self, seed: u64, sink: &mut dyn RenderSink) {
        for key in std::mem::take(&mut self.keys) {
            sink.drop_mesh(key);
        }
        *self = Self::new(seed);
    }
    fn update(&mut self, ctx: &FrameCtx, sink: &mut dyn RenderSink) {
        let archive = self.in_archive();
        let mut tracked = TrackingSink {
            sink,
            keys: &mut self.keys,
            draws: Vec::new(),
        };
        self.world.update(ctx.dt, self.focus, archive, &mut tracked);
        self.world.render_with_frustum(
            ctx.cam,
            self.focus,
            archive,
            Some(&ctx.frustum),
            &mut tracked,
        );
        tracked.draws.sort_by_key(|d| d.key);
        for draw in &mut tracked.draws {
            draw.instances.sort_by(|a, b| {
                a.m.iter()
                    .zip(b.m.iter())
                    .map(|(x, y)| x.total_cmp(y))
                    .find(|o| !o.is_eq())
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        for d in tracked.draws {
            tracked
                .sink
                .draw_ex(d.key, d.pass, d.flags, d.param, &d.instances);
        }
        self.coverage = 1.0
            - self.world.stats.pending as f32
                / if archive {
                    25.0
                } else {
                    nerd_world::SURFACE_TARGET as f32
                };
        if tracked
            .keys
            .iter()
            .any(|key| !tracked.sink.is_resident(*key))
        {
            self.coverage = self.coverage.min(0.99);
        }
    }
    fn stats(&self) -> WorldStats {
        WorldStats {
            loaded: self.world.stats.chunks as u32,
            coverage: self.coverage.clamp(0.0, 1.0),
        }
    }
}

#[cfg(test)]
mod camera_clearance_tests {
    use super::*;

    fn at(w: &WorldAdapter, x: f64, z: f64) -> DVec3 {
        DVec3::new(x, w.height_at(x, z) as f64 + 1.4, z)
    }

    #[test]
    fn open_ground_is_clear_and_a_wall_stops_the_camera() {
        let w = WorldAdapter::new(5);
        // The ferry shack stands at (0, -260), 10 m by 8 m.
        let free_from = at(&w, 40.0, -300.0);
        let free_to = at(&w, 40.0, -310.0);
        assert!(
            (w.clear_distance(free_from, free_to) - (free_to - free_from).length()).abs() < 1e-6
        );
        let from = at(&w, 12.0, -260.0);
        let behind_wall = at(&w, -12.0, -260.0);
        let clear = w.clear_distance(from, behind_wall);
        assert!(
            clear < 24.0 - 15.0,
            "the shack must stop the ray, got {clear}"
        );
        assert!(
            clear > 4.0,
            "it stops at the wall, not at the player, got {clear}"
        );
    }

    #[test]
    fn a_camera_beside_a_building_keeps_its_distance() {
        let w = WorldAdapter::new(5);
        // Basecamp canteen at (0, -130), 16 m by 12 m: a player at x = 12 with the camera
        // 5 m behind must not be pulled in by the wall on the side.
        let from = at(&w, 12.0, -130.0);
        let cam = at(&w, 12.0, -135.0);
        assert!((w.clear_distance(from, cam) - (cam - from).length()).abs() < 1e-6);
    }
}
