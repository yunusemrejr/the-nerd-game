//! What stands inside each landmark: furniture and equipment, built from boxes and cylinders.
//!
//! Coordinates are building-local metres: the floor top is y = 0, the door is in the north wall
//! (z = -half_z, between x = -1 and 1), the back wall is at z = +half_z. Everything stays clear of
//! the doorway so the way in is open.
use crate::buildings::{Building, BuildingId};
use nerd_gfx::{material, MeshBuilder};
use nerd_math::Vec3;

const WOOD: u32 = 0x6C4936;
const DARK_WOOD: u32 = 0x4A3225;
const STEEL: u32 = 0x7C8296;
const NAVY: u32 = 0x33406B;
const AMBER: u32 = 0xFFB04A;
const PAPER: u32 = 0xE9E4D4;
const RED: u32 = 0xB5533C;
const GREEN: u32 = 0x6F8F3A;
const COPPER: u32 = 0xC27A3F;
const SCREEN: u32 = 0x7FE3D0;

/// One furniture piece: a colour, a material and an emissive level.
#[derive(Clone, Copy)]
struct Style(u32, u8, u8);

const fn matte(color: u32) -> Style {
    Style(color, material::MATTE, 0)
}
const fn metal(color: u32) -> Style {
    Style(color, material::METAL, 0)
}
const fn glow(color: u32, level: u8) -> Style {
    Style(color, material::GLASS, level)
}

fn cuboid(m: &mut MeshBuilder, s: Style, min: [f32; 3], max: [f32; 3]) {
    m.color(s.0).material(s.1).emissive(s.2);
    m.add_box(
        Vec3::new(min[0], min[1], min[2]),
        Vec3::new(max[0], max[1], max[2]),
    );
}

fn post(m: &mut MeshBuilder, s: Style, base: [f32; 3], height: f32, radius: f32) {
    m.color(s.0).material(s.1).emissive(s.2);
    m.add_cylinder(
        Vec3::new(base[0], base[1], base[2]),
        height,
        radius,
        radius,
        8,
        true,
    );
}

fn ball(m: &mut MeshBuilder, s: Style, center: [f32; 3], radius: f32) {
    m.color(s.0).material(s.1).emissive(s.2);
    m.add_icosphere(Vec3::new(center[0], center[1], center[2]), radius, 1);
}

/// A table top on four legs.
fn table(m: &mut MeshBuilder, top: Style, min_x: f32, min_z: f32, max_x: f32, max_z: f32, h: f32) {
    cuboid(m, top, [min_x, h - 0.1, min_z], [max_x, h, max_z]);
    for (x, z) in [
        (min_x + 0.12, min_z + 0.12),
        (max_x - 0.12, min_z + 0.12),
        (min_x + 0.12, max_z - 0.12),
        (max_x - 0.12, max_z - 0.12),
    ] {
        post(m, matte(DARK_WOOD), [x, 0.0, z], h - 0.1, 0.06);
    }
}

/// A row of books standing on a shelf at height `y`, between `x0` and `x1`, flat against z = `z`.
fn books(m: &mut MeshBuilder, x0: f32, x1: f32, y: f32, z: f32) {
    let palette = [RED, NAVY, GREEN, AMBER, PAPER, COPPER];
    let n = ((x1 - x0) / 0.16) as usize;
    for i in 0..n {
        let x = x0 + i as f32 * 0.16;
        let tall = 0.28 + 0.07 * ((i * 7) % 4) as f32;
        cuboid(
            m,
            matte(palette[i % palette.len()]),
            [x, y, z - 0.22],
            [x + 0.13, y + tall, z],
        );
    }
}

/// Fills the building with its furniture. Call after the shell and before its exterior details.
pub fn furnish(m: &mut MeshBuilder, b: &Building) {
    m.jitter(0.01);
    match b.id {
        BuildingId::FerryShack => ferry_shack(m, b),
        BuildingId::Canteen => canteen(m, b),
        BuildingId::Dorms => dorms(m, b),
        BuildingId::PhysicsLab => physics_lab(m, b),
        BuildingId::DataHall => data_hall(m, b),
        BuildingId::Observatory => observatory(m),
        BuildingId::RangerStation => ranger_station(m, b),
        BuildingId::Greenhouse => greenhouse(m, b),
        BuildingId::Bathhouse => bathhouse(m, b),
    }
    m.jitter(0.04);
}

fn ferry_shack(m: &mut MeshBuilder, b: &Building) {
    let (x, z) = (b.half_x - 0.3, b.half_z - 0.3);
    // Stove with a pipe through the roof line.
    post(m, metal(0x3B3F4C), [x - 1.0, 0.0, z - 1.0], 0.9, 0.35);
    post(m, metal(0x3B3F4C), [x - 1.0, 0.9, z - 1.0], 2.5, 0.08);
    cuboid(
        m,
        glow(AMBER, 240),
        [x - 1.35, 0.25, z - 1.72],
        [x - 0.65, 0.6, z - 1.66],
    );
    // Crates against the west wall and a coil of rope.
    for (i, dz) in [0.0f32, 1.0, 2.0].iter().enumerate() {
        cuboid(
            m,
            matte(WOOD),
            [-x, 0.0, -0.4 + dz],
            [-x + 0.9, 0.7 + 0.25 * (i % 2) as f32, 0.5 + dz],
        );
    }
    post(m, matte(0xB09A6C), [-x + 1.6, 0.0, 2.6], 0.25, 0.35);
    // Tide chart on the back wall and a lantern on a shelf.
    cuboid(m, matte(PAPER), [-1.6, 1.2, z - 0.05], [1.6, 2.4, z]);
    for i in 0..9 {
        let t = i as f32 / 8.0;
        let y = 1.8 + 0.45 * (t * std::f32::consts::TAU).sin();
        cuboid(
            m,
            matte(NAVY),
            [-1.5 + 0.375 * i as f32, y, z - 0.07],
            [-1.3 + 0.375 * i as f32, y + 0.06, z - 0.05],
        );
    }
    cuboid(m, matte(WOOD), [2.2, 1.4, z - 0.5], [3.8, 1.46, z]);
    ball(m, glow(AMBER, 245), [3.0, 1.62, z - 0.25], 0.16);
}

fn canteen(m: &mut MeshBuilder, b: &Building) {
    let (x, z) = (b.half_x - 0.3, b.half_z - 0.3);
    // Serving counter along the back wall with a lit shelf of jars above it.
    cuboid(
        m,
        matte(DARK_WOOD),
        [-5.0, 0.0, z - 1.3],
        [5.0, 1.05, z - 0.3],
    );
    cuboid(m, matte(WOOD), [-5.1, 1.05, z - 1.4], [5.1, 1.12, z - 0.2]);
    cuboid(m, matte(WOOD), [-5.0, 1.8, z - 0.5], [5.0, 1.86, z]);
    for i in 0..10 {
        let c = [RED, AMBER, GREEN, PAPER][i % 4];
        cuboid(
            m,
            Style(c, material::GLASS, 120),
            [-4.6 + i as f32 * 0.95, 1.86, z - 0.4],
            [-4.2 + i as f32 * 0.95, 2.26, z - 0.1],
        );
    }
    // Stools in front of the counter.
    for i in 0..5 {
        let sx = -4.0 + 2.0 * i as f32;
        post(m, matte(DARK_WOOD), [sx, 0.0, z - 2.0], 0.62, 0.05);
        post(m, matte(RED), [sx, 0.62, z - 2.0], 0.08, 0.23);
    }
    // Table legs under the two long tops, with benches either side.
    for px in [-3.0f32, 1.0] {
        for (lx, lz) in [(0.1, 0.3), (1.9, 0.3), (0.1, 1.9), (1.9, 1.9)] {
            post(m, matte(DARK_WOOD), [px + lx, 0.0, lz], 0.65, 0.06);
        }
        cuboid(m, matte(WOOD), [px, 0.38, -0.5], [px + 2.0, 0.46, -0.1]);
        cuboid(m, matte(WOOD), [px, 0.38, 2.2], [px + 2.0, 0.46, 2.6]);
        ball(m, glow(AMBER, 230), [px + 1.0, 0.9, 1.1], 0.12);
    }
    // Menu board on the east wall, with chalk lines.
    cuboid(m, matte(NAVY), [x - 0.08, 1.2, -2.2], [x, 2.7, 2.0]);
    for (i, w) in [3.0f32, 2.2, 2.7, 1.8].iter().enumerate() {
        cuboid(
            m,
            matte(PAPER),
            [x - 0.1, 2.35 - 0.3 * i as f32, -1.9],
            [x - 0.08, 2.4 - 0.3 * i as f32, -1.9 + w * 0.6],
        );
    }
    // Hanging lamps.
    for lx in [-4.0f32, 0.0, 4.0] {
        post(m, matte(0x3B3F4C), [lx, 3.0, 0.8], 0.4, 0.015);
        ball(m, glow(AMBER, 245), [lx, 2.9, 0.8], 0.22);
    }
}

fn dorms(m: &mut MeshBuilder, b: &Building) {
    let (x, z) = (b.half_x - 0.3, b.half_z - 0.3);
    // Three bunk beds along the west wall.
    for (i, bz) in [-3.5f32, -0.5, 2.5].iter().enumerate() {
        let blanket = [RED, NAVY, GREEN][i];
        for (px, pz) in [(0.0, 0.0), (1.1, 0.0), (0.0, 2.0), (1.1, 2.0)] {
            post(
                m,
                matte(DARK_WOOD),
                [-x + 0.05 + px, 0.0, bz + pz],
                2.0,
                0.05,
            );
        }
        for (y, c) in [(0.45f32, blanket), (1.4, [NAVY, RED, AMBER][i])] {
            cuboid(
                m,
                matte(WOOD),
                [-x + 0.02, y - 0.1, *bz],
                [-x + 1.18, y, bz + 2.0],
            );
            cuboid(
                m,
                Style(c, material::CLOTH, 0),
                [-x + 0.05, y, bz + 0.1],
                [-x + 1.15, y + 0.14, bz + 1.9],
            );
            cuboid(
                m,
                Style(PAPER, material::CLOTH, 0),
                [-x + 0.1, y + 0.14, bz + 0.15],
                [-x + 0.95, y + 0.24, bz + 0.6],
            );
        }
    }
    // Lockers along the east wall.
    for i in 0..6 {
        let lz = -4.2 + i as f32 * 1.05;
        cuboid(m, metal(STEEL), [x - 0.6, 0.0, lz], [x, 2.0, lz + 0.95]);
        cuboid(
            m,
            metal(0x4D5368),
            [x - 0.62, 0.9, lz + 0.35],
            [x - 0.6, 1.0, lz + 0.6],
        );
    }
    // A rug and a reading desk with a lamp at the back.
    cuboid(
        m,
        Style(0x8E3B33, material::CLOTH, 0),
        [-2.5, 0.0, -3.0],
        [2.5, 0.03, -0.6],
    );
    table(m, matte(WOOD), -2.0, z - 1.4, 0.0, z - 0.4, 0.78);
    ball(m, glow(AMBER, 240), [-1.0, 1.0, z - 0.9], 0.14);
}

fn physics_lab(m: &mut MeshBuilder, b: &Building) {
    let (x, z) = (b.half_x - 0.3, b.half_z - 0.3);
    // Whiteboard on the back wall with a parabola drawn on it: the game's first lesson.
    cuboid(m, matte(PAPER), [-4.0, 1.0, z - 0.05], [4.0, 2.9, z]);
    for i in 0..13 {
        let px = -3.0 + 0.5 * i as f32;
        let y = 2.55 - 0.13 * px * px;
        cuboid(
            m,
            matte(NAVY),
            [px - 0.12, y, z - 0.07],
            [px + 0.12, y + 0.07, z - 0.05],
        );
    }
    cuboid(m, matte(RED), [-3.2, 1.25, z - 0.07], [3.2, 1.29, z - 0.05]);
    // Instrument bench along the east wall with oscilloscopes and coils.
    cuboid(m, matte(WOOD), [x - 1.2, 0.0, -4.2], [x, 0.95, 4.2]);
    cuboid(
        m,
        metal(0x3B3F4C),
        [x - 1.25, 0.95, -4.25],
        [x + 0.02, 1.0, 4.25],
    );
    for sz in [-3.4f32, -1.4] {
        cuboid(
            m,
            metal(0x4D5368),
            [x - 1.0, 1.0, sz],
            [x - 0.2, 1.5, sz + 0.9],
        );
        cuboid(
            m,
            glow(SCREEN, 235),
            [x - 1.02, 1.1, sz + 0.1],
            [x - 1.0, 1.4, sz + 0.8],
        );
    }
    for cz in [0.2f32, 1.2, 2.2] {
        post(m, metal(COPPER), [x - 0.7, 1.0, cz], 0.5, 0.22);
        post(m, metal(STEEL), [x - 0.7, 1.5, cz], 0.12, 0.1);
    }
    ball(m, glow(AMBER, 240), [x - 0.7, 1.25, 3.4], 0.2);
    // A dynamics track on the west side: a ramp and two carts.
    cuboid(m, matte(WOOD), [-x, 0.0, -3.5], [-x + 0.8, 0.7, -3.0]);
    cuboid(m, metal(STEEL), [-x, 0.7, -3.5], [-x + 4.5, 0.78, -3.0]);
    cuboid(m, matte(RED), [-x + 1.0, 0.78, -3.4], [-x + 1.5, 1.0, -3.1]);
    cuboid(
        m,
        matte(NAVY),
        [-x + 3.0, 0.78, -3.4],
        [-x + 3.5, 1.0, -3.1],
    );
    // Stools by the bench.
    for sz in [-2.0f32, 0.5, 3.0] {
        post(m, matte(DARK_WOOD), [x - 2.0, 0.0, sz], 0.62, 0.05);
        post(m, matte(STEEL), [x - 2.0, 0.62, sz], 0.07, 0.22);
    }
}

fn data_hall(m: &mut MeshBuilder, b: &Building) {
    let x = b.half_x - 0.3;
    // Server racks along the west wall; every rack carries rows of status lights.
    for i in 0..6 {
        let rz = -4.2 + i as f32 * 1.4;
        cuboid(m, metal(0x2A2E3C), [-x, 0.0, rz], [-x + 1.0, 2.3, rz + 1.1]);
        for row in 0..8 {
            let on = (i * 3 + row * 5) % 7 != 0;
            let c = if on { SCREEN } else { AMBER };
            cuboid(
                m,
                glow(c, 230),
                [-x + 1.0, 0.25 + 0.25 * row as f32, rz + 0.15],
                [-x + 1.02, 0.31 + 0.25 * row as f32, rz + 0.95],
            );
        }
    }
    // Three workstations along the east wall: desk, monitor, chair.
    for wz in [-3.4f32, -0.6, 2.2] {
        table(m, matte(WOOD), x - 1.2, wz, x, wz + 2.0, 0.78);
        cuboid(
            m,
            metal(0x2A2E3C),
            [x - 0.5, 0.78, wz + 0.6],
            [x - 0.4, 1.3, wz + 1.4],
        );
        cuboid(
            m,
            glow(SCREEN, 235),
            [x - 0.52, 0.85, wz + 0.65],
            [x - 0.5, 1.25, wz + 1.35],
        );
        post(m, matte(NAVY), [x - 2.0, 0.0, wz + 1.0], 0.45, 0.04);
        post(m, matte(NAVY), [x - 2.0, 0.45, wz + 1.0], 0.07, 0.25);
    }
    // Cable tray across the ceiling and a hanging cable.
    cuboid(m, metal(STEEL), [-x, 3.1, -4.0], [x, 3.25, -3.7]);
    post(m, matte(0x161922), [-3.0, 2.0, -3.9], 1.1, 0.03);
    // A long table in the middle with a laptop glow.
    table(m, matte(NAVY), -4.5, -3.0, -1.5, -1.4, 0.75);
    cuboid(m, glow(SCREEN, 235), [-3.4, 0.75, -2.5], [-2.6, 0.78, -1.9]);
}

fn observatory(m: &mut MeshBuilder) {
    // An orrery on the floor: the sun at the centre already exists, planets hang on thin stems.
    for (i, (radius, size)) in [(1.2f32, 0.1f32), (1.9, 0.14), (2.6, 0.16), (3.3, 0.12)]
        .iter()
        .enumerate()
    {
        let angle = 0.9 + 1.7 * i as f32;
        let (px, pz) = (radius * angle.cos(), radius * angle.sin());
        post(m, metal(STEEL), [px, 0.0, pz], 0.6 + 0.1 * i as f32, 0.015);
        ball(
            m,
            Style([0x9AD4EE, RED, AMBER, GREEN][i], material::MATTE, 0),
            [px, 0.65 + 0.1 * i as f32, pz],
            *size,
        );
    }
    // Telescope on a stone pier, pointing at the slit.
    post(
        m,
        Style(STEEL, material::STONE, 0),
        [-4.5, 0.0, 3.5],
        1.1,
        0.6,
    );
    cuboid(m, metal(0x2A2E3C), [-4.85, 1.1, 3.15], [-4.15, 1.5, 3.85]);
    post(m, metal(NAVY), [-4.5, 1.5, 3.5], 1.7, 0.3);
    post(m, metal(0x2A2E3C), [-4.5, 3.2, 3.5], 0.18, 0.34);
    // Star-chart table and bookshelves at the back.
    table(m, matte(WOOD), 3.0, -4.0, 6.0, -2.2, 0.8);
    cuboid(m, matte(NAVY), [3.2, 0.8, -3.8], [5.8, 0.83, -2.4]);
    for i in 0..9 {
        let a = i as f32 * 2.399;
        cuboid(
            m,
            glow(AMBER, 240),
            [
                4.5 + 0.9 * a.cos() - 0.04,
                0.83,
                -3.1 + 0.55 * a.sin() - 0.04,
            ],
            [
                4.5 + 0.9 * a.cos() + 0.04,
                0.86,
                -3.1 + 0.55 * a.sin() + 0.04,
            ],
        );
    }
    for (sx, h) in [(-7.4f32, 2.4f32), (3.0, 2.4)] {
        cuboid(m, matte(DARK_WOOD), [sx, 0.0, 6.4], [sx + 4.3, h, 7.0]);
        for y in [0.6f32, 1.2, 1.8] {
            books(m, sx + 0.1, sx + 4.2, y, 6.45);
        }
    }
}

fn ranger_station(m: &mut MeshBuilder, b: &Building) {
    let (x, z) = (b.half_x - 0.3, b.half_z - 0.3);
    // Stove with a chimney and a glowing door.
    cuboid(
        m,
        Style(STEEL, material::STONE, 0),
        [x - 1.6, 0.0, z - 1.5],
        [x, 0.9, z],
    );
    post(m, metal(0x3B3F4C), [x - 0.8, 0.9, z - 0.75], 2.5, 0.1);
    cuboid(
        m,
        glow(AMBER, 240),
        [x - 1.3, 0.25, z - 1.52],
        [x - 0.6, 0.6, z - 1.5],
    );
    // The table in the middle carries a map with pinned sightings.
    cuboid(m, matte(PAPER), [-1.8, 0.8, 1.1], [1.8, 0.83, 1.9]);
    for (i, (px, pz)) in [(-1.2f32, 1.4f32), (-0.2, 1.7), (0.6, 1.3), (1.3, 1.6)]
        .iter()
        .enumerate()
    {
        post(
            m,
            matte([RED, NAVY, GREEN, AMBER][i]),
            [*px, 0.83, *pz],
            0.12,
            0.04,
        );
    }
    for (lx, lz) in [(-1.7f32, 1.15f32), (1.7, 1.15), (-1.7, 1.85), (1.7, 1.85)] {
        post(m, matte(DARK_WOOD), [lx, 0.0, lz], 0.8, 0.06);
    }
    // Cots along the west wall.
    for cz in [-3.4f32, -0.8] {
        cuboid(m, matte(WOOD), [-x, 0.25, cz], [-x + 1.0, 0.33, cz + 2.1]);
        cuboid(
            m,
            Style(0x5E6B4A, material::CLOTH, 0),
            [-x + 0.05, 0.33, cz + 0.05],
            [-x + 0.95, 0.5, cz + 2.0],
        );
    }
    // Gear rack on the east wall: coats on pegs.
    cuboid(m, matte(DARK_WOOD), [x - 0.1, 1.9, -3.5], [x, 2.0, -0.5]);
    for (i, c) in [0x8A5A2E, 0x3E5A44, RED, NAVY].iter().enumerate() {
        cuboid(
            m,
            Style(*c, material::CLOTH, 0),
            [x - 0.4, 0.8, -3.4 + 0.75 * i as f32],
            [x - 0.1, 1.9, -2.9 + 0.75 * i as f32],
        );
    }
}

fn greenhouse(m: &mut MeshBuilder, b: &Building) {
    let x = b.half_x - 0.3;
    // Long planting beds along both side walls, each row sown with young plants.
    for side in [-1.0f32, 1.0] {
        let (a, c) = if side < 0.0 {
            (-x, -x + 1.3)
        } else {
            (x - 1.3, x)
        };
        cuboid(m, matte(DARK_WOOD), [a, 0.0, -3.8], [c, 0.55, 4.8]);
        cuboid(
            m,
            matte(0x3A2B22),
            [a + 0.08, 0.55, -3.7],
            [c - 0.08, 0.62, 4.7],
        );
        for i in 0..8 {
            let pz = -3.3 + i as f32 * 1.05;
            m.color(GREEN).material(material::FOLIAGE).emissive(0);
            m.add_cone(
                Vec3::new((a + c) / 2.0, 0.62, pz),
                0.7 + 0.08 * (i % 3) as f32,
                0.28,
                6,
                true,
            );
        }
    }
    // Water tank and a hose.
    m.color(0x9AD4EE).material(material::GLASS).emissive(60);
    m.add_cylinder(Vec3::new(0.0, 0.0, 4.0), 1.4, 0.6, 0.6, 10, true);
    post(m, metal(STEEL), [0.0, 1.4, 4.0], 0.15, 0.1);
    // Grow lights over the beds.
    for gz in [-2.5f32, 0.0, 2.5] {
        for gx in [-x + 0.65, x - 0.65] {
            post(m, matte(0x3B3F4C), [gx, 2.7, gz], 0.7, 0.012);
            cuboid(
                m,
                glow(0xF2F7C8, 250),
                [gx - 0.5, 2.62, gz - 0.12],
                [gx + 0.5, 2.7, gz + 0.12],
            );
        }
    }
}

fn bathhouse(m: &mut MeshBuilder, b: &Building) {
    let (x, z) = (b.half_x - 0.3, b.half_z - 0.3);
    // Slatted benches in two tiers along the back wall.
    for (tier, d) in [(0.0f32, 0.0f32), (0.45, 0.7)] {
        cuboid(
            m,
            matte(WOOD),
            [-x + 0.5, 0.35 + tier, z - 0.8 - d],
            [x - 0.5, 0.45 + tier, z - 0.1 - d],
        );
        for lx in [-x + 0.7, 0.0, x - 0.7] {
            cuboid(
                m,
                matte(DARK_WOOD),
                [lx - 0.06, 0.0, z - 0.7 - d],
                [lx + 0.06, 0.35 + tier, z - 0.2 - d],
            );
        }
    }
    // Hot stones in a stone basin with a faint glow.
    cuboid(
        m,
        Style(STEEL, material::STONE, 0),
        [-1.4, 0.0, -1.2],
        [1.4, 0.5, 1.0],
    );
    for (sx, sz) in [(-0.8f32, -0.3f32), (0.1, 0.4), (0.8, -0.4), (-0.2, -0.6)] {
        ball(m, Style(0x4A4E5C, material::STONE, 90), [sx, 0.62, sz], 0.3);
    }
    // Towel rack on the west wall and a wooden bucket.
    cuboid(m, matte(DARK_WOOD), [-x, 1.9, -3.0], [-x + 0.1, 2.0, 1.5]);
    for (i, c) in [PAPER, 0x6FA8C8, PAPER, RED, 0x6FA8C8].iter().enumerate() {
        cuboid(
            m,
            Style(*c, material::CLOTH, 0),
            [-x + 0.1, 0.9, -2.8 + 0.85 * i as f32],
            [-x + 0.3, 1.9, -2.2 + 0.85 * i as f32],
        );
    }
    post(m, matte(WOOD), [x - 1.0, 0.0, -2.5], 0.45, 0.28);
}

#[cfg(test)]
mod tests {
    use super::furnish;
    use crate::buildings::BUILDINGS;
    use nerd_gfx::MeshBuilder;

    #[test]
    fn furniture_stays_inside_the_walls_under_the_roof_and_clear_of_the_door() {
        for b in BUILDINGS.iter() {
            let mut m = MeshBuilder::with_seed(1);
            furnish(&mut m, b);
            let mesh = m.finish();
            assert!(!mesh.verts.is_empty(), "{:?} has no furniture", b.id);
            for v in &mesh.verts {
                let p = v.position();
                assert!(
                    p.x.abs() <= b.half_x - 0.25 && p.z.abs() <= b.half_z - 0.25,
                    "{:?}: furniture pokes through a wall at {p:?}",
                    b.id
                );
                assert!(p.y >= 0.0 && p.y <= 3.45, "{:?}: height {p:?}", b.id);
                assert!(
                    !(p.x.abs() < 1.0 && p.z < -b.half_z + 2.5 && p.y > 0.05),
                    "{:?}: furniture blocks the doorway at {p:?}",
                    b.id
                );
            }
        }
    }
}
