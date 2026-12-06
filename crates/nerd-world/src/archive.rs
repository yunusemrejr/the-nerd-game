//! Procedural Archive halls, in chunk-local coordinates.
use nerd_gfx::{material, MeshBuilder, MeshData};
use nerd_math::Vec3;

pub fn hall_name(cx: i32, cz: i32) -> String {
    if cx == 0 && cz == 0 {
        "Hilbert's Hotel".to_string()
    } else {
        format!("Hall {cx}, {cz}")
    }
}
/// Door numbers are stable for every hall, including negative chunk coordinates.
pub fn door_number(cx: i32, cz: i32, side: u32) -> u64 {
    let zig = |n: i32| (((n as i64) * 2) ^ ((n as i64) >> 63)) as u64;
    nerd_math::mix64(zig(cx) ^ zig(cz).rotate_left(32) ^ side as u64) % 10_000
}
/// Two recessed puzzle alcoves sit in the side walls of each hall.
pub fn alcove_centers() -> [(f32, f32); 2] {
    [(1.0, 16.0), (31.0, 16.0)]
}

/// Segment bit order: top, upper right, lower right, bottom, lower left, upper left, middle.
pub const DIGIT_SEGMENTS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
const SEGMENTS: [(f32, f32, f32, f32); 7] = [
    (0.04, 0.52, 0.28, 0.57),
    (0.27, 0.29, 0.32, 0.54),
    (0.27, 0.03, 0.32, 0.28),
    (0.04, 0.0, 0.28, 0.05),
    (0.0, 0.03, 0.05, 0.28),
    (0.0, 0.29, 0.05, 0.54),
    (0.04, 0.26, 0.28, 0.31),
];
pub fn build_hall(seed: u64, cx: i32, cz: i32) -> MeshData {
    let mut m =
        MeshBuilder::with_seed(seed ^ (cx as u64).rotate_left(19) ^ (cz as u64).rotate_left(37));
    m.jitter(0.08).color(0x7C8296).material(material::STONE);
    m.add_box(Vec3::new(0.0, -0.4, 0.0), Vec3::new(32.0, 0.0, 32.0));
    // Side walls leave a recess in each side and an open passage at chunk edges.
    for x in [0.0, 31.5] {
        for (z0, z1) in [(0.0, 12.0), (20.0, 32.0)] {
            m.add_box(Vec3::new(x, 0.0, z0), Vec3::new(x + 0.5, 6.0, z1));
        }
    }
    // Repeated pointed vault ribs, leaving the hallway open end to end.
    for z in [1.0, 9.0, 23.0, 31.0] {
        for x in [0.5, 30.9] {
            m.add_box(Vec3::new(x, 0.0, z), Vec3::new(x + 0.6, 5.0, z + 0.5));
        }
        m.add_quad(
            Vec3::new(0.5, 5.0, z),
            Vec3::new(0.5, 5.0, z + 0.5),
            Vec3::new(16.0, 9.0, z + 0.5),
            Vec3::new(16.0, 9.0, z),
        );
        m.add_quad(
            Vec3::new(16.0, 9.0, z),
            Vec3::new(16.0, 9.0, z + 0.5),
            Vec3::new(31.5, 5.0, z + 0.5),
            Vec3::new(31.5, 5.0, z),
        );
    }
    // Door panels and framed puzzle panels occupy the recessed bays.
    for (side, x) in [(0, 0.52), (1, 31.42)] {
        m.color(0x6C4936).material(material::MATTE).emissive(0);
        m.add_box(Vec3::new(x, 0.0, 13.0), Vec3::new(x + 0.08, 2.8, 15.0));
        m.color(0x9AD4EE).material(material::GRID);
        m.add_box(Vec3::new(x, 1.0, 17.0), Vec3::new(x + 0.1, 2.4, 19.0));
        // A compact four-digit room plate, facing the hall from either wall.
        let number = door_number(cx, cz, side);
        m.color(0xFFB04A)
            .material(material::GLASS)
            .emissive(230)
            .jitter(0.0);
        for digit in 0..4 {
            let value = ((number / 10_u64.pow(3 - digit)) % 10) as usize;
            let mask = DIGIT_SEGMENTS[value];
            let base = 13.12 + digit as f32 * 0.43;
            for (segment, &(z0, y0, z1, y1)) in SEGMENTS.iter().enumerate() {
                if mask & (1 << segment) != 0 {
                    m.add_box(
                        Vec3::new(x - 0.04, 2.25 + y0, base + z0),
                        Vec3::new(x + 0.12, 2.25 + y1, base + z1),
                    );
                }
            }
        }
    }
    m.color(0xFFB04A).material(material::GLASS).emissive(235);
    for z in [5.0, 16.0, 27.0] {
        for x in [1.0, 31.0] {
            m.add_icosphere(Vec3::new(x, 3.0, z), 0.2, 0);
        }
    }
    m.finish()
}
