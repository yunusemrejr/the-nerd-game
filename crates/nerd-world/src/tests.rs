use crate::{
    archive,
    buildings::{self, PropKind, BUILDINGS},
    climate::Climate,
    collision, terrain,
    zones::{self, ZoneId, ZONES},
    World,
};
use nerd_gfx::{DrawFlags, Instance, MeshData, MeshKey, PassMask, RenderSink};
use nerd_math::DVec3;
use std::collections::HashMap;
#[derive(Default)]
struct Sink {
    meshes: HashMap<MeshKey, MeshData>,
    draws: usize,
    triangles: usize,
    drops: usize,
    fades: Vec<f32>,
}
impl RenderSink for Sink {
    fn upload_mesh(&mut self, key: MeshKey, mesh: MeshData) {
        assert!(self.meshes.insert(key, mesh).is_none());
    }
    fn drop_mesh(&mut self, key: MeshKey) {
        assert!(self.meshes.remove(&key).is_some());
        self.drops += 1;
    }
    fn draw(&mut self, key: MeshKey, _: PassMask, instances: &[Instance]) {
        self.draws += 1;
        self.triangles += self.meshes[&key].triangle_count() * instances.len();
    }
    fn draw_ex(
        &mut self,
        key: MeshKey,
        pass: PassMask,
        flags: DrawFlags,
        _: f32,
        instances: &[Instance],
    ) {
        if flags.0 & DrawFlags::DITHER_FADE.0 != 0 {
            self.fades.push(instances[0].params[0]);
        }
        self.draw(key, pass, instances);
    }
}
#[test]
fn fixed_zone_names_and_centers() {
    let names = [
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
    assert_eq!(ZONES.map(|z| z.name), names);
    for z in &ZONES[..8] {
        assert_eq!(zones::zone_at(z.center.0, z.center.1, false), z.id);
    }
    assert_eq!(zones::zone_at(0.0, 85.0, true), ZoneId::TheArchive);
    assert_eq!(
        zones::zone_at(100_000.0, -100_000.0, false),
        ZoneId::TheFloeSea
    );
}
#[test]
fn procedural_meshes_are_deterministic_and_far_vertices_finite() {
    for (x, z) in [(0, 0), (3125, -3125)] {
        let a = terrain::build_chunk_mesh(42, x, z);
        assert_eq!(
            a.content_hash(),
            terrain::build_chunk_mesh(42, x, z).content_hash()
        );
        assert!(a.verts.iter().all(|v| v.position().is_finite()));
        let h = archive::build_hall(42, x, z);
        assert_eq!(
            h.content_hash(),
            archive::build_hall(42, x, z).content_hash()
        );
        assert!(h.verts.iter().all(|v| v.position().is_finite()));
    }
    for b in &BUILDINGS {
        assert_eq!(
            buildings::shell_mesh(42, b).content_hash(),
            buildings::shell_mesh(42, b).content_hash()
        );
        assert_eq!(
            buildings::roof_mesh(42, b).content_hash(),
            buildings::roof_mesh(42, b).content_hash()
        );
    }
    for p in [
        PropKind::Spruce,
        PropKind::Boulder,
        PropKind::Lamp,
        PropKind::Grid,
        PropKind::Floe,
    ] {
        assert_eq!(
            buildings::prop_mesh(42, p).content_hash(),
            buildings::prop_mesh(42, p).content_hash()
        );
    }
    assert_eq!(archive::hall_name(0, 0), "Hilbert's Hotel");
}
#[test]
fn climate_day_and_smooth_weather() {
    let mut c = Climate::new(3);
    let a = c.update(0.0, 0.0, 0.0);
    let b = c.update(1.0, 0.0, 0.0);
    assert!((b.hour - a.hour - 0.02).abs() < 0.001);
    assert!((b.snow_amount - a.snow_amount).abs() < 0.1);
    assert!(b.sun_dir.is_finite());
}
#[test]
fn interior_and_roof_fade() {
    let b = BUILDINGS[0];
    let y = buildings::building_height(5, &b) as f64;
    let inside = DVec3::new(b.x, y + 1.0, b.z);
    assert_eq!(collision::interior_at(5, inside), Some(b.id));
    let mut world = World::new(5);
    let mut sink = Sink::default();
    world.update(0.25, inside, false, &mut sink);
    world.render(inside, inside, false, &mut sink);
    assert!(sink.fades.iter().any(|v| (*v - 0.5).abs() < 0.001));
    sink.fades.clear();
    world.update(0.25, inside, false, &mut sink);
    world.render(inside, inside, false, &mut sink);
    assert!(sink.fades.contains(&0.0));
    sink.fades.clear();
    let outside = DVec3::new(b.x + 20.0, y + 1.0, b.z);
    world.update(0.5, outside, false, &mut sink);
    world.render(outside, outside, false, &mut sink);
    assert!(sink.fades.contains(&1.0));
}
#[test]
fn walls_block_and_door_admits() {
    let b = BUILDINGS[0];
    let y = buildings::building_height(2, &b) as f64;
    let start = DVec3::new(b.x + 3.0, y + 0.1, b.z - b.half_z as f64 - 1.0);
    let moved = collision::resolve_player_move(2, start, DVec3::new(0.0, 0.0, 0.9), 0.3, 1.8, 0.5);
    assert!(moved.z < b.z - b.half_z as f64 - 0.3);
    let fast = collision::resolve_player_move(2, start, DVec3::new(0.0, 0.0, 3.0), 0.3, 1.8, 0.5);
    assert!(fast.z < b.z - b.half_z as f64 - 0.3);
    let start = DVec3::new(b.x, y + 0.1, b.z - b.half_z as f64 - 1.0);
    let moved = collision::resolve_player_move(2, start, DVec3::new(0.0, 0.0, 0.9), 0.3, 1.8, 0.5);
    assert!(moved.z > start.z);
}
#[test]
fn chunks_stream_four_per_frame_and_evict() {
    let mut w = World::new(7);
    let mut s = Sink::default();
    let origin = DVec3::new(0.0, 2.0, 0.0);
    w.update(0.1, origin, false, &mut s);
    assert_eq!(w.stats.chunks, 4);
    for _ in 0..30 {
        w.update(0.1, origin, false, &mut s);
    }
    assert_eq!(w.stats.chunks, 121);
    w.render(origin, origin, false, &mut s);
    assert!(s.draws <= 300 && s.triangles <= 500_000);
    assert_eq!(s.triangles, w.stats.triangles);
    let far = DVec3::new(100_000.0, 2.0, -100_000.0);
    for _ in 0..30 {
        w.update(0.1, far, false, &mut s);
    }
    assert!(s.drops > 0);
    assert!(w.stats.chunks <= 144);
    s.draws = 0;
    s.triangles = 0;
    w.render(far, far, false, &mut s);
    assert!(s.draws <= 300 && s.triangles <= 500_000);
}

#[test]
fn archive_streaming_reaches_far_coordinates() {
    let mut w = World::new(4);
    let mut s = Sink::default();
    let p = DVec3::new(100_000.0, -30.0, -100_000.0);
    for _ in 0..25 {
        w.update(0.1, p, true, &mut s);
    }
    w.render(p, p, true, &mut s);
    assert_eq!(w.stats.chunks, 25);
    assert_eq!(s.draws, 25);
    assert_eq!(w.stats.triangles, s.triangles);
    assert!(s.draws <= 300 && s.triangles <= 500_000);
}

#[test]
fn step_up_limits_a_rising_slope() {
    let seed = 11;
    let mut checked = false;
    for x in 210..240 {
        let x = x as f64;
        let z = -210.0;
        let y = terrain::sample_terrain(seed, x, z).height as f64;
        let direction = if terrain::sample_terrain(seed, x + 0.2, z).height as f64 > y {
            0.2
        } else {
            -0.2
        };
        let next = terrain::sample_terrain(seed, x + direction, z).height as f64;
        if next <= y + 0.001 {
            continue;
        }
        let start = DVec3::new(x, y, z);
        let delta = DVec3::new(direction, 0.0, 0.0);
        let blocked = collision::resolve_player_move(seed, start, delta, 0.5, 1.8, 0.0);
        let allowed = collision::resolve_player_move(seed, start, delta, 0.5, 1.8, 0.5);
        if (allowed.x - start.x).abs() > 0.19 {
            assert_eq!(blocked.x, start.x);
            assert!((allowed.y - next).abs() < 1e-5);
            checked = true;
            break;
        }
    }
    assert!(checked, "no unobstructed rising slope found");
}

#[test]
fn landmarks_and_props_have_distinct_geometry_and_placements() {
    let hashes: std::collections::HashSet<_> = BUILDINGS
        .iter()
        .map(|b| buildings::shell_mesh(42, b).content_hash())
        .collect();
    assert_eq!(hashes.len(), BUILDINGS.len());
    let kinds = [
        PropKind::Lamp,
        PropKind::Grid,
        PropKind::Fence,
        PropKind::Bench,
        PropKind::Noticeboard,
        PropKind::Wreck,
        PropKind::Outpost,
        PropKind::Buoy,
    ];
    let hashes: std::collections::HashSet<_> = kinds
        .iter()
        .map(|p| buildings::prop_mesh(42, *p).content_hash())
        .collect();
    assert_eq!(hashes.len(), kinds.len());
    for site in zones::MARGIN_SITES {
        let props = buildings::chunk_props(
            3,
            (site.x / 32.0).floor() as i32,
            (site.z / 32.0).floor() as i32,
        );
        assert!(props.contains(&(PropKind::Grid, site.x, site.z)));
    }
    assert!(buildings::chunk_props(3, 0, -9)
        .iter()
        .any(|p| p.0 == PropKind::Lamp));
    assert!(buildings::chunk_props(3, 4, 3)
        .iter()
        .any(|p| p.0 == PropKind::Fence));
    assert!((3120..3130).any(|x| buildings::chunk_props(3, x, -3125)
        .iter()
        .any(|p| p.0 == PropKind::Wreck)));
}

#[test]
fn archive_features_and_wall_collision() {
    assert_ne!(zones::ARCHIVE_ENTRANCE.z, BUILDINGS[5].z);
    assert_eq!(archive::hall_name(0, 0), "Hilbert's Hotel");
    assert_ne!(archive::door_number(0, 0, 0), archive::door_number(0, 0, 1));
    assert_eq!(archive::alcove_centers().len(), 2);
    let wall = DVec3::new(1.5, -30.0, 90.0);
    let blocked = collision::resolve_archive_move(wall, DVec3::new(-2.0, 0.0, 0.0), 0.3);
    assert!(blocked.x >= 0.8);
    let opening = DVec3::new(1.5, -30.0, 101.0);
    let passed = collision::resolve_archive_move(opening, DVec3::new(-2.0, 0.0, 0.0), 0.3);
    assert!(passed.x < 0.0);
}

#[derive(Default)]
struct BudgetSink {
    used: usize,
    largest: usize,
    uploads: usize,
}
impl RenderSink for BudgetSink {
    fn upload_mesh(&mut self, _: MeshKey, mesh: MeshData) {
        self.used += mesh.byte_size();
        self.largest = self.largest.max(self.used);
        self.uploads += 1;
        assert!(self.used <= 1_500_000);
    }
    fn drop_mesh(&mut self, _: MeshKey) {}
    fn draw(&mut self, _: MeshKey, _: PassMask, _: &[Instance]) {}
    fn upload_budget_left(&self) -> usize {
        24_000usize.saturating_sub(self.used)
    }
}
#[test]
fn shared_and_chunk_uploads_respect_each_frame_budget() {
    let mut w = World::new(7);
    let mut sink = BudgetSink::default();
    for _ in 0..80 {
        sink.used = 0;
        w.update(0.016, DVec3::new(0.0, 2.0, 0.0), false, &mut sink);
        assert!(sink.used <= 24_000);
    }
    assert!(sink.uploads > 30);
    assert_eq!(w.stats.chunks, 121);
    assert!(sink.largest <= 24_000);
}

#[test]
fn archive_public_api_and_digits() {
    assert!(crate::at_archive_entrance(crate::ARCHIVE_ENTRANCE));
    assert!(!crate::at_archive_entrance(DVec3::new(20.0, 0.0, 40.0)));
    let world = crate::World::new(1);
    let p = crate::ARCHIVE_ORIGIN + DVec3::new(1.5, 0.0, 5.0);
    let blocked = world.resolve_move(p, DVec3::new(-2.0, 0.0, 0.0), 0.3, 1.8, 0.4, true);
    assert!(blocked.x >= crate::ARCHIVE_ORIGIN.x + 0.8);
    assert_eq!(
        archive::DIGIT_SEGMENTS,
        [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f]
    );
    assert!(archive::door_number(0, 0, 0) < 10_000);
}

#[test]
fn paddock_encloses_four_sides_with_gate() {
    let ranger = BUILDINGS
        .iter()
        .find(|b| b.id == buildings::BuildingId::RangerStation)
        .unwrap();
    let mesh = buildings::shell_mesh(1, ranger);
    let has = |x: f32, z: f32| {
        mesh.verts
            .iter()
            .any(|v| (v.pos[0] - x).abs() < 0.15 && (v.pos[2] - z).abs() < 0.15 && v.pos[1] > 1.0)
    };
    assert!(has(-18.0, -16.0) && has(18.0, -16.0));
    assert!(has(-18.0, 24.0) && has(18.0, 24.0));
    assert!(has(-6.0, -16.0) && has(6.0, -16.0));
    let south: Vec<_> = (4..=5)
        .flat_map(|x| buildings::chunk_props(1, x, 3))
        .filter(|p| p.0 == PropKind::Fence && p.2 == 104.0)
        .collect();
    assert_eq!(south.len(), 10);
    assert!(south.iter().any(|p| p.1 == 132.0) && south.iter().any(|p| p.1 == 168.0));
}

#[test]
fn pad_and_sea_props_have_embedded_bases() {
    for (kind, expected) in [
        (PropKind::Grid, -0.6),
        (PropKind::Wreck, -0.4),
        (PropKind::Outpost, -0.4),
        (PropKind::Buoy, -0.4),
    ] {
        let mesh = buildings::prop_mesh(42, kind);
        let min_y = mesh
            .verts
            .iter()
            .map(|v| v.pos[1])
            .fold(f32::INFINITY, f32::min);
        assert!((min_y - expected).abs() < 0.0001, "{kind:?}: {min_y}");
    }
}
