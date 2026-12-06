//! Landmark shells and their separate removable roofs.
use crate::zones::{ZoneId, ZONES};
use nerd_gfx::{material, MeshBuilder, MeshData};
use nerd_math::{Vec2, Vec3};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuildingId {
    FerryShack,
    Canteen,
    Dorms,
    PhysicsLab,
    DataHall,
    Observatory,
    RangerStation,
    Greenhouse,
    Bathhouse,
}
#[derive(Clone, Copy, Debug)]
pub struct Building {
    pub id: BuildingId,
    pub zone: ZoneId,
    pub x: f64,
    pub z: f64,
    pub half_x: f32,
    pub half_z: f32,
}
pub const BUILDINGS: [Building; 9] = [
    Building {
        id: BuildingId::FerryShack,
        zone: ZoneId::LandingCove,
        x: 0.0,
        z: -260.0,
        half_x: 5.0,
        half_z: 4.0,
    },
    Building {
        id: BuildingId::Canteen,
        zone: ZoneId::BasecampBernoulli,
        x: 0.0,
        z: -130.0,
        half_x: 8.0,
        half_z: 6.0,
    },
    Building {
        id: BuildingId::Dorms,
        zone: ZoneId::BasecampBernoulli,
        x: -22.0,
        z: -130.0,
        half_x: 8.0,
        half_z: 6.0,
    },
    Building {
        id: BuildingId::PhysicsLab,
        zone: ZoneId::PendulumHall,
        x: -130.0,
        z: -40.0,
        half_x: 8.0,
        half_z: 6.0,
    },
    Building {
        id: BuildingId::DataHall,
        zone: ZoneId::TuringAnnex,
        x: -150.0,
        z: 100.0,
        half_x: 8.0,
        half_z: 6.0,
    },
    Building {
        id: BuildingId::Observatory,
        zone: ZoneId::EulerObservatory,
        x: 0.0,
        z: 85.0,
        half_x: 8.0,
        half_z: 8.0,
    },
    Building {
        id: BuildingId::RangerStation,
        zone: ZoneId::KeplerReserve,
        x: 150.0,
        z: 80.0,
        half_x: 6.0,
        half_z: 5.0,
    },
    Building {
        id: BuildingId::Greenhouse,
        zone: ZoneId::FourierGreenhouses,
        x: 145.0,
        z: -100.0,
        half_x: 8.0,
        half_z: 6.0,
    },
    Building {
        id: BuildingId::Bathhouse,
        zone: ZoneId::CarnotSprings,
        x: 70.0,
        z: 220.0,
        half_x: 7.0,
        half_z: 6.0,
    },
];
pub fn building_height(seed: u64, b: &Building) -> f32 {
    crate::terrain::sample_terrain(seed, b.x, b.z).height
}
pub fn shell_mesh(seed: u64, b: &Building) -> MeshData {
    let mut m = MeshBuilder::with_seed(seed ^ b.id as u64);
    let (x, z) = (b.half_x, b.half_z);
    m.jitter(0.04)
        .color(0x7C8296)
        .material(material::STONE)
        .add_box(Vec3::new(-x, -0.2, -z), Vec3::new(x, 0.0, z));
    let wall = match b.id {
        BuildingId::Greenhouse => 0x9AD4EE,
        BuildingId::FerryShack | BuildingId::RangerStation => 0x6C4936,
        BuildingId::Observatory | BuildingId::Bathhouse => 0x7C8296,
        BuildingId::DataHall => 0x33406B,
        _ => 0xB5533C,
    };
    m.color(wall).material(if b.id == BuildingId::Greenhouse {
        material::GLASS
    } else {
        material::MATTE
    });
    for (a, c) in [
        (Vec3::new(-x, 0.0, -z), Vec3::new(-x + 0.3, 3.5, z)),
        (Vec3::new(x - 0.3, 0.0, -z), Vec3::new(x, 3.5, z)),
        (Vec3::new(-x, 0.0, z - 0.3), Vec3::new(x, 3.5, z)),
        (Vec3::new(-x, 0.0, -z), Vec3::new(-1.0, 3.5, -z + 0.3)),
        (Vec3::new(1.0, 0.0, -z), Vec3::new(x, 3.5, -z + 0.3)),
    ] {
        m.add_box(a, c);
    }
    m.color(0xFFB04A)
        .material(material::GLASS)
        .emissive(235)
        .add_box(Vec3::new(-3.5, 1.3, -z - 0.03), Vec3::new(-2.0, 2.5, -z));
    m.emissive(0)
        .color(0x6C4936)
        .material(material::MATTE)
        .add_box(Vec3::new(-2.0, 0.0, 1.0), Vec3::new(2.0, 0.8, 2.0));
    crate::interiors::furnish(&mut m, b);
    if b.id == BuildingId::Observatory {
        m.color(0x33406B).material(material::METAL).add_cylinder(
            Vec3::new(0.0, 0.0, 0.0),
            2.5,
            0.035,
            0.035,
            6,
            true,
        );
        m.color(0xFFB04A)
            .add_icosphere(Vec3::new(0.0, 0.6, 0.0), 0.45, 1);
    }
    match b.id {
        BuildingId::FerryShack => {
            m.color(0x6C4936).material(material::MATTE);
            m.add_box(Vec3::new(-3.0, -0.15, -14.0), Vec3::new(3.0, 0.05, -z));
            for px in [-2.5, 2.5] {
                for pz in [-13.0, -9.0, -5.0] {
                    m.add_cylinder(Vec3::new(px, -2.0, pz), 2.0, 0.16, 0.16, 6, true);
                }
            }
        }
        BuildingId::Canteen | BuildingId::Dorms => {
            m.color(0x6C4936).material(material::MATTE);
            for px in [-3.0, 1.0] {
                m.add_box(Vec3::new(px, 0.65, 0.2), Vec3::new(px + 2.0, 0.8, 2.0));
            }
            m.color(0x7C8296)
                .material(material::STONE)
                .add_box(Vec3::new(-1.0, 0.0, z - 1.0), Vec3::new(1.0, 2.0, z - 0.3));
            m.color(0xFFB04A)
                .material(material::GLASS)
                .emissive(240)
                .add_box(Vec3::new(-0.6, 0.3, z - 1.05), Vec3::new(0.6, 1.0, z - 1.0));
        }
        BuildingId::PhysicsLab => {
            m.color(0x33406B).material(material::METAL);
            for px in [-4.0, 4.0] {
                m.add_cylinder(Vec3::new(px, 0.0, -z - 3.0), 6.0, 0.16, 0.16, 6, true);
            }
            m.add_box(
                Vec3::new(-4.0, 5.8, -z - 3.2),
                Vec3::new(4.0, 6.1, -z - 2.8),
            );
            m.add_cylinder(Vec3::new(0.0, 1.0, -z - 3.0), 5.0, 0.03, 0.03, 6, true);
            m.color(0xFFB04A)
                .add_icosphere(Vec3::new(0.0, 1.0, -z - 3.0), 0.6, 1);
            m.color(0x7C8296)
                .add_box(Vec3::new(2.0, 0.8, 1.0), Vec3::new(4.0, 1.0, 3.0));
        }
        BuildingId::DataHall => {
            m.color(0x7C8296).material(material::METAL);
            for px in [-6.0, -4.0, -2.0, 2.0, 4.0, 6.0] {
                m.add_box(Vec3::new(px, 0.3, z), Vec3::new(px + 0.15, 3.3, z + 0.5));
            }
            for px in [-4.0, 0.0, 4.0] {
                m.add_box(Vec3::new(px, 0.0, 2.0), Vec3::new(px + 1.0, 2.8, 3.0));
            }
            m.color(0xFFB04A).material(material::GLASS).emissive(230);
            for px in [-4.0, 0.0, 4.0] {
                for y in [0.5, 1.0, 1.5, 2.0] {
                    m.add_box(
                        Vec3::new(px + 0.1, y, 1.98),
                        Vec3::new(px + 0.9, y + 0.12, 2.0),
                    );
                }
            }
        }
        BuildingId::Observatory => {
            m.color(0x7C8296).material(material::STONE).add_cylinder(
                Vec3::new(0.0, -0.2, 0.0),
                0.2,
                8.5,
                8.5,
                12,
                true,
            );
        }
        BuildingId::RangerStation => {
            m.color(0x6C4936).material(material::MATTE).add_box(
                Vec3::new(-x - 1.0, 0.0, -z - 2.0),
                Vec3::new(x + 1.0, 0.15, -z),
            );
            // Other three sides of the paddock; the south side uses instanced rails.
            m.color(0x6C4936).material(material::MATTE).jitter(0.0);
            for px in [-18.0, 18.0] {
                for pz in (-16..=24).step_by(4) {
                    let pz = pz as f32;
                    m.add_box(
                        Vec3::new(px - 0.12, 0.0, pz - 0.12),
                        Vec3::new(px + 0.12, 1.5, pz + 0.12),
                    );
                }
                for y in [0.55, 1.15] {
                    m.add_box(
                        Vec3::new(px - 0.08, y, -16.0),
                        Vec3::new(px + 0.08, y + 0.12, 24.0),
                    );
                }
            }
            for px in [-18.0, -14.0, -10.0, -6.0, 6.0, 10.0, 14.0, 18.0] {
                m.add_box(
                    Vec3::new(px - 0.12, 0.0, -16.12),
                    Vec3::new(px + 0.12, 1.5, -15.88),
                );
            }
            for y in [0.55, 1.15] {
                for (a, b) in [(-18.0, -6.0), (6.0, 18.0)] {
                    m.add_box(Vec3::new(a, y, -16.08), Vec3::new(b, y + 0.12, -15.92));
                }
            }
        }
        BuildingId::Greenhouse => {
            m.color(0x6C4936).material(material::MATTE);
            for px in [-4.0, 3.0] {
                m.add_box(Vec3::new(px, 0.0, 0.0), Vec3::new(px + 2.0, 0.7, 3.0));
            }
            m.color(0x6F8F3A).material(material::FOLIAGE);
            for px in [-3.0, 4.0] {
                for pz in [0.7, 2.0] {
                    m.add_cone(Vec3::new(px, 0.7, pz), 1.8, 0.6, 6, true);
                }
            }
        }
        BuildingId::Bathhouse => {
            for (offset, level, size) in [(0.0, 0.12, 7.0), (7.0, -0.20, 6.0), (13.0, -0.52, 5.0)] {
                m.color(0x7C8296).material(material::STONE).add_box(
                    Vec3::new(x + 1.0 + offset, level - 0.5, -size / 2.0),
                    Vec3::new(x + 1.0 + offset + size, level, size / 2.0),
                );
                m.color(0x48B9BD).material(material::WATER).add_box(
                    Vec3::new(x + 1.5 + offset, level, -size / 2.0 + 0.5),
                    Vec3::new(x + 0.5 + offset + size, level + 0.04, size / 2.0 - 0.5),
                );
            }
        }
    }
    m.finish()
}
pub fn roof_mesh(seed: u64, b: &Building) -> MeshData {
    let mut m = MeshBuilder::with_seed(seed ^ (b.id as u64).wrapping_add(99));
    m.color(0x33406B).jitter(0.05).material(material::MATTE);
    if b.id == BuildingId::Observatory {
        let profile = [
            Vec2::new(b.half_x, 3.5),
            Vec2::new(b.half_x * 0.92, 5.0),
            Vec2::new(b.half_x * 0.7, 6.4),
            Vec2::new(b.half_x * 0.4, 7.3),
            Vec2::new(0.0, 7.6),
        ];
        // Leave one radial bay open from eaves to crown for the telescope slit.
        for pair in profile.windows(2) {
            for sector in 1..12 {
                let a = sector as f32 * std::f32::consts::TAU / 12.0;
                let b = (sector + 1) as f32 * std::f32::consts::TAU / 12.0;
                let point =
                    |r: Vec2, angle: f32| Vec3::new(r.x * angle.cos(), r.y, r.x * angle.sin());
                m.add_quad(
                    point(pair[0], a),
                    point(pair[0], b),
                    point(pair[1], b),
                    point(pair[1], a),
                );
            }
        }
    } else if b.id == BuildingId::Greenhouse {
        m.color(0x9AD4EE).material(material::GLASS);
        let profile = [
            Vec2::new(b.half_x, 3.5),
            Vec2::new(b.half_x * 0.8, 5.3),
            Vec2::new(b.half_x * 0.4, 6.5),
            Vec2::new(0.0, 6.8),
        ];
        m.add_lathe(&profile, 12);
    } else {
        let x = b.half_x + 0.6;
        let z = b.half_z + 0.6;
        m.add_quad(
            Vec3::new(-x, 3.5, -z),
            Vec3::new(-x, 3.5, z),
            Vec3::new(0.0, 5.8, z),
            Vec3::new(0.0, 5.8, -z),
        );
        m.add_quad(
            Vec3::new(0.0, 5.8, -z),
            Vec3::new(0.0, 5.8, z),
            Vec3::new(x, 3.5, z),
            Vec3::new(x, 3.5, -z),
        );
        m.add_triangle(
            Vec3::new(-x, 3.5, -z),
            Vec3::new(0.0, 5.8, -z),
            Vec3::new(x, 3.5, -z),
        );
        m.add_triangle(
            Vec3::new(x, 3.5, z),
            Vec3::new(0.0, 5.8, z),
            Vec3::new(-x, 3.5, z),
        );
        if matches!(b.id, BuildingId::Canteen | BuildingId::Dorms) {
            m.color(0xB5533C)
                .add_box(Vec3::new(3.0, 4.2, 2.0), Vec3::new(4.0, 6.7, 3.0));
        }
    }
    m.finish()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropKind {
    Spruce,
    Boulder,
    Lamp,
    Fence,
    Bench,
    Noticeboard,
    Grid,
    Floe,
    Wreck,
    Outpost,
    Buoy,
}
pub fn prop_mesh(seed: u64, kind: PropKind) -> MeshData {
    let mut m = MeshBuilder::with_seed(seed);
    m.jitter(0.06);
    match kind {
        PropKind::Spruce => {
            m.color(0x634D3F)
                .add_cylinder(Vec3::ZERO, 4.0, 0.22, 0.12, 6, true);
            m.color(0x1E4A47).material(material::FOLIAGE).add_cone(
                Vec3::new(0.0, 1.0, 0.0),
                4.0,
                1.5,
                7,
                true,
            );
            m.color(0xE9EEF5).material(material::SNOW).add_cone(
                Vec3::new(0.0, 4.0, 0.0),
                1.0,
                0.4,
                7,
                true,
            );
        }
        PropKind::Boulder => {
            m.color(0x7C8296).material(material::STONE).add_icosphere(
                Vec3::new(0.0, 0.7, 0.0),
                0.8,
                0,
            );
        }
        PropKind::Lamp => {
            m.color(0x33406B).material(material::METAL).add_cylinder(
                Vec3::ZERO,
                3.0,
                0.1,
                0.1,
                6,
                true,
            );
            m.color(0xFFB04A)
                .material(material::GLASS)
                .emissive(240)
                .add_icosphere(Vec3::new(0.0, 3.1, 0.0), 0.25, 0);
        }
        PropKind::Grid => {
            m.color(0x7C8296)
                .material(material::STONE)
                .add_box(Vec3::new(-2.0, -0.6, -2.0), Vec3::new(2.0, 0.0, 2.0));
            // Raised outer rim leaves the grid surface unobstructed.
            for x in [-2.0, 1.85] {
                m.add_box(Vec3::new(x, 0.0, -2.0), Vec3::new(x + 0.15, 0.08, 2.0));
            }
            for z in [-2.0, 1.85] {
                m.add_box(Vec3::new(-1.85, 0.0, z), Vec3::new(1.85, 0.08, z + 0.15));
            }
            m.color(0x9AD4EE)
                .material(material::GRID)
                .add_box(Vec3::new(-2.0, 0.0, -2.0), Vec3::new(2.0, 0.03, 2.0));
            m.color(0xE9EEF5).material(material::SNOW);
            for x in [-2.0, 1.85] {
                m.add_box(Vec3::new(x, 0.03, -2.0), Vec3::new(x + 0.15, 0.14, 2.0));
            }
            for z in [-2.0, 1.85] {
                m.add_box(Vec3::new(-2.0, 0.03, z), Vec3::new(2.0, 0.14, z + 0.15));
            }
            m.color(0xE9EEF5).material(material::GRID);
            for i in -3..=3 {
                let q = i as f32 * 0.5;
                m.add_box(Vec3::new(q, 0.04, -1.8), Vec3::new(q + 0.025, 0.05, 1.8));
                m.add_box(Vec3::new(-1.8, 0.04, q), Vec3::new(1.8, 0.05, q + 0.025));
            }
        }
        PropKind::Floe => {
            m.color(0x9AD4EE).material(material::ICE).add_cylinder(
                Vec3::ZERO,
                0.3,
                3.0,
                2.8,
                7,
                true,
            );
        }
        PropKind::Fence => {
            m.color(0x6C4936).material(material::MATTE);
            for x in [-2.0, 2.0] {
                m.add_box(Vec3::new(x - 0.1, 0.0, -0.1), Vec3::new(x + 0.1, 1.5, 0.1));
            }
            for y in [0.5, 1.1] {
                m.add_box(Vec3::new(-2.0, y, -0.06), Vec3::new(2.0, y + 0.12, 0.06));
            }
        }
        PropKind::Bench => {
            m.color(0x6C4936).material(material::MATTE);
            m.add_box(Vec3::new(-1.1, 0.5, -0.3), Vec3::new(1.1, 0.65, 0.3));
            m.add_box(Vec3::new(-1.1, 0.8, 0.22), Vec3::new(1.1, 1.15, 0.34));
            for x in [-0.8, 0.8] {
                m.add_box(
                    Vec3::new(x - 0.08, 0.0, -0.2),
                    Vec3::new(x + 0.08, 0.55, 0.2),
                );
            }
        }
        PropKind::Noticeboard => {
            m.color(0x6C4936).material(material::MATTE);
            for x in [-1.0, 1.0] {
                m.add_box(
                    Vec3::new(x - 0.08, 0.0, -0.08),
                    Vec3::new(x + 0.08, 2.5, 0.08),
                );
            }
            m.add_box(Vec3::new(-1.2, 1.1, -0.1), Vec3::new(1.2, 2.3, 0.1));
            m.color(0xE9EEF5)
                .add_box(Vec3::new(-0.8, 1.35, -0.12), Vec3::new(0.1, 2.0, -0.1));
        }
        PropKind::Wreck => {
            m.color(0x6C4936).material(material::MATTE);
            m.add_prism(
                &[
                    Vec2::new(-3.5, -1.0),
                    Vec2::new(2.5, -1.0),
                    Vec2::new(4.0, 0.0),
                    Vec2::new(2.5, 1.0),
                    Vec2::new(-3.5, 1.0),
                ],
                -0.4,
                1.0,
                true,
            );
            m.color(0x33406B).material(material::METAL).add_cylinder(
                Vec3::new(-1.0, 1.0, 0.0),
                3.0,
                0.12,
                0.08,
                6,
                true,
            );
        }
        PropKind::Outpost => {
            m.color(0x9AD4EE).material(material::ICE).add_cylinder(
                Vec3::new(0.0, -0.4, 0.0),
                0.8,
                4.0,
                3.7,
                8,
                true,
            );
            m.color(0xB5533C)
                .material(material::MATTE)
                .add_box(Vec3::new(-2.0, 0.4, -1.5), Vec3::new(2.0, 2.8, 1.5));
            m.color(0x33406B)
                .add_box(Vec3::new(-2.2, 2.8, -1.7), Vec3::new(2.2, 3.1, 1.7));
            m.color(0xFFB04A)
                .material(material::GLASS)
                .emissive(240)
                .add_box(Vec3::new(-0.7, 1.4, -1.52), Vec3::new(0.7, 2.2, -1.5));
        }
        PropKind::Buoy => {
            m.color(0xB5533C).material(material::MATTE).add_cylinder(
                Vec3::new(0.0, -0.4, 0.0),
                1.05,
                0.7,
                0.6,
                8,
                true,
            );
            m.color(0xE9EEF5)
                .add_cylinder(Vec3::new(0.0, 0.65, 0.0), 0.5, 0.6, 0.4, 8, true);
            m.color(0x33406B).material(material::METAL).add_cylinder(
                Vec3::new(0.0, 1.15, 0.0),
                1.1,
                0.06,
                0.06,
                6,
                true,
            );
            m.color(0xFFB04A)
                .material(material::GLASS)
                .emissive(240)
                .add_icosphere(Vec3::new(0.0, 2.3, 0.0), 0.18, 0);
        }
    }
    m.finish()
}
pub fn zone_name(id: ZoneId) -> &'static str {
    ZONES.iter().find(|z| z.id == id).map_or("", |z| z.name)
}
/// Repeatable outdoor props for one chunk, shared by rendering and collision.
pub fn chunk_props(seed: u64, cx: i32, cz: i32) -> Vec<(PropKind, f64, f64)> {
    use nerd_math::{hash2, Pcg32};
    let mut rng = Pcg32::from_seed(seed ^ hash2(cx, cz, (seed >> 32) as u32) as u64);
    let mut out = Vec::new();
    let mut place = |kind, x: f64, z: f64| {
        if (x / 32.0).floor() == cx as f64 && (z / 32.0).floor() == cz as f64 {
            out.push((kind, x, z));
        }
    };
    for site in &crate::zones::MARGIN_SITES {
        place(PropKind::Grid, site.x, site.z);
    }
    for z in [-275.0, -250.0, -225.0, -200.0, -175.0, -150.0, -115.0] {
        place(PropKind::Lamp, 9.0, z);
    }
    place(PropKind::Bench, 10.0, -120.0);
    place(PropKind::Noticeboard, -10.0, -120.0);
    for x in [
        132.0, 136.0, 140.0, 144.0, 148.0, 152.0, 156.0, 160.0, 164.0, 168.0,
    ] {
        place(PropKind::Fence, x, 104.0);
    }
    for _ in 0..5 {
        let x = cx as f64 * 32.0 + rng.range(2.0, 30.0) as f64;
        let z = cz as f64 * 32.0 + rng.range(2.0, 30.0) as f64;
        if BUILDINGS.iter().any(|b| {
            (x - b.x).abs() < b.half_x as f64 + 4.0 && (z - b.z).abs() < b.half_z as f64 + 4.0
        }) {
            continue;
        }
        let kind = if crate::zones::zone_at(x, z, false) == ZoneId::TheFloeSea {
            if rng.chance(0.65) {
                PropKind::Floe
            } else if rng.chance(0.4) {
                PropKind::Wreck
            } else if rng.chance(0.3) {
                PropKind::Outpost
            } else {
                PropKind::Buoy
            }
        } else if rng.chance(0.7) {
            PropKind::Spruce
        } else {
            PropKind::Boulder
        };
        out.push((kind, x, z));
    }
    out
}
