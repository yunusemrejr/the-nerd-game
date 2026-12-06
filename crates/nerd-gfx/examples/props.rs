//! Builds a spruce, a lab house with a lit window and a street lamp, and prints their sizes.
//! Run: `cargo run -p nerd-gfx --example props`

use nerd_gfx::{material, AoParams, MeshBuilder, MeshData};
use nerd_math::{hex_rgb, rgb_to_u8, Aabb, Mat4, Vec2, Vec3};

fn spruce(seed: u64) -> MeshData {
    let mut b = MeshBuilder::with_seed(seed);
    b.color(0x5A4632).material(material::MATTE).jitter(0.06);
    b.add_cylinder(Vec3::ZERO, 1.2, 0.22, 0.16, 6, true);
    b.color(0x1E4A47).material(material::FOLIAGE).jitter(0.10);
    for (i, (y, r)) in [(0.9, 1.5), (1.9, 1.15), (2.8, 0.8)]
        .into_iter()
        .enumerate()
    {
        let tilt = Mat4::rotation_y(i as f32 * 0.5);
        b.with_transform(&tilt, |b| {
            b.add_cone(Vec3::new(0.0, y, 0.0), 1.6, r, 7, true)
        });
    }
    b.bake_ao(&AoParams::default(), &[]);
    b.finish()
}

fn house() -> MeshData {
    let mut b = MeshBuilder::with_seed(7);
    b.color(0xB5533C).material(material::MATTE).jitter(0.04);
    b.add_box(Vec3::new(-3.0, 0.0, -2.0), Vec3::new(3.0, 2.6, 2.0));
    // Gabled roof: a triangular prism along x.
    b.color(0x33406B);
    let roof = [
        (
            Vec3::new(-3.4, 2.6, -2.4),
            Vec3::new(-3.4, 2.6, 2.4),
            Vec3::new(-3.4, 4.0, 0.0),
        ),
        (
            Vec3::new(3.4, 2.6, 2.4),
            Vec3::new(3.4, 2.6, -2.4),
            Vec3::new(3.4, 4.0, 0.0),
        ),
    ];
    for (a, c, d) in roof {
        b.add_triangle(a, c, d);
    }
    b.add_quad(
        Vec3::new(-3.4, 2.6, 2.4),
        Vec3::new(3.4, 2.6, 2.4),
        Vec3::new(3.4, 4.0, 0.0),
        Vec3::new(-3.4, 4.0, 0.0),
    );
    b.add_quad(
        Vec3::new(3.4, 2.6, -2.4),
        Vec3::new(-3.4, 2.6, -2.4),
        Vec3::new(-3.4, 4.0, 0.0),
        Vec3::new(3.4, 4.0, 0.0),
    );
    // Warm window standing slightly proud of the front wall.
    let mark = b.vertex_count();
    b.rgb(rgb_to_u8(hex_rgb(0xFFB04A)));
    b.add_box(Vec3::new(-1.2, 1.0, 2.0), Vec3::new(0.2, 2.0, 2.06));
    b.set_material_range(mark..b.vertex_count(), material::GLASS);
    b.set_emissive_range(mark..b.vertex_count(), 230);
    b.bake_ao(&AoParams::default(), &[]);
    b.finish()
}

fn lamp() -> MeshData {
    let mut b = MeshBuilder::new();
    b.color(0x3A4A78).material(material::METAL);
    b.add_cylinder(Vec3::ZERO, 3.2, 0.08, 0.06, 6, true);
    b.add_box(Vec3::new(-0.3, 3.15, -0.3), Vec3::new(0.3, 3.25, 0.3));
    let mark = b.vertex_count();
    b.rgb(rgb_to_u8(hex_rgb(0xFFB04A)));
    b.add_icosphere(Vec3::new(0.0, 3.45, 0.0), 0.22, 1);
    b.set_material_range(mark..b.vertex_count(), material::GLASS);
    b.set_emissive_range(mark..b.vertex_count(), 255);
    b.finish()
}

fn report(name: &str, m: &MeshData) {
    println!(
        "{name:<8} {:>5} vertices {:>5} triangles {:>7} bytes  hash {:016x}",
        m.verts.len(),
        m.triangle_count(),
        m.byte_size(),
        m.content_hash()
    );
}

fn main() {
    report("spruce", &spruce(1));
    report("house", &house());
    report("lamp", &lamp());
    // An L-shaped annex shows concave extrusion.
    let l = [
        Vec2::new(0.0, 0.0),
        Vec2::new(4.0, 0.0),
        Vec2::new(4.0, 1.5),
        Vec2::new(1.5, 1.5),
        Vec2::new(1.5, 4.0),
        Vec2::new(0.0, 4.0),
    ];
    let mut b = MeshBuilder::new();
    b.add_prism(&l, 0.0, 2.5, true);
    b.bake_ao(
        &AoParams::default(),
        &[Aabb::from_center(Vec3::new(5.0, 1.0, 0.0), Vec3::ONE)],
    );
    report("annex", &b.finish());
}
