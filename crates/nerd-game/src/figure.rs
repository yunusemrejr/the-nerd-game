//! Placeholder player figure built from primitives: body, two legs, two arms, drawn with an ink outline.

use crate::player::Player;
use nerd_gfx::{
    material, DrawFlags, Instance, MeshBuilder, MeshData, MeshKey, PassMask, RenderSink,
};
use nerd_math::{DVec3, Mat4, Quat, Vec3};

const BODY: u32 = 100;
const LEG: u32 = 101;
const ARM: u32 = 102;
const HIP: f32 = 0.8;
const SHOULDER: f32 = 1.38;

fn body() -> MeshData {
    let mut b = MeshBuilder::with_seed(21);
    b.jitter(0.03);
    b.color(0x59606B).material(material::CLOTH);
    b.add_cylinder(Vec3::new(0.0, 0.05, 0.0), 1.0, 0.36, 0.26, 8, true);
    b.color(0xF0412D);
    b.add_cylinder(Vec3::new(0.0, 1.28, 0.0), 0.14, 0.22, 0.22, 8, false);
    b.color(0xE8B89A).material(material::SKIN);
    b.add_icosphere(Vec3::new(0.0, 1.6, 0.0), 0.27, 1);
    b.color(0x101828).material(material::CLOTH);
    b.add_box(Vec3::new(-0.24, 1.55, 0.05), Vec3::new(0.24, 1.78, 0.27));
    b.color(0xF0412D);
    b.add_cylinder(Vec3::new(0.0, 1.72, 0.0), 0.12, 0.29, 0.27, 8, true);
    b.add_box(Vec3::new(-0.2, 1.7, -0.42), Vec3::new(0.2, 1.74, -0.2));
    b.color(0x101828).material(material::INK);
    b.add_box(Vec3::new(-0.2, 1.58, -0.285), Vec3::new(0.2, 1.64, -0.255));
    b.color(0x7A5A3A).material(material::CLOTH);
    b.add_box(Vec3::new(0.3, 0.55, -0.12), Vec3::new(0.44, 0.9, 0.18));
    b.finish()
}

fn limb(color: u32, len: f32, half: f32, skin: bool) -> MeshData {
    let mut b = MeshBuilder::with_seed(22);
    b.color(color).material(material::CLOTH).jitter(0.03);
    b.add_box(Vec3::new(-half, -len, -half), Vec3::new(half, 0.0, half));
    if skin {
        b.color(0xE8B89A).material(material::SKIN);
        b.add_box(
            Vec3::new(-half * 0.9, -len - 0.1, -half * 0.9),
            Vec3::new(half * 0.9, -len, half * 0.9),
        );
    } else {
        b.color(0x1B2236);
        b.add_box(
            Vec3::new(-half - 0.01, -len, -half - 0.08),
            Vec3::new(half + 0.01, -len + 0.14, half + 0.01),
        );
    }
    b.finish()
}

/// Mesh keys and the pose logic of the placeholder character.
pub struct Figure;

impl Figure {
    /// Upload the part meshes.
    pub fn upload(sink: &mut dyn RenderSink) {
        sink.upload_mesh(MeshKey(BODY), body());
        sink.upload_mesh(MeshKey(LEG), limb(0x2E3752, HIP, 0.1, false));
        sink.upload_mesh(MeshKey(ARM), limb(0x59606B, 0.62, 0.07, true));
    }

    /// Draw the player at `p`, `cam` being the camera position the instances are relative to.
    pub fn draw(sink: &mut dyn RenderSink, p: &Player, cam: DVec3) {
        let rel = (p.pos - cam).to_f32();
        let yaw = Quat::from_axis_angle(Vec3::Y, -p.heading);
        let amp = (p.speed / 3.2).min(1.5);
        let swing = (p.phase * std::f32::consts::TAU).sin() * 0.7 * amp;
        let bob = if p.grounded {
            (p.phase * std::f32::consts::TAU * 2.0).sin().abs() * 0.04 * amp
        } else {
            0.0
        };
        let at = |x: f32, y: f32, ang: f32| {
            let t = rel + yaw.rotate(Vec3::new(x, y + bob, 0.0));
            Instance::from_mat4(&Mat4::from_trs(
                t,
                yaw * Quat::from_axis_angle(Vec3::X, ang),
                Vec3::ONE,
            ))
        };
        let parts: [(u32, [Instance; 2], usize); 3] = [
            (BODY, [at(0.0, bob * 0.0, 0.0), at(0.0, 0.0, 0.0)], 1),
            (LEG, [at(-0.13, HIP, swing), at(0.13, HIP, -swing)], 2),
            (
                ARM,
                [
                    at(-0.4, SHOULDER, -swing * 0.8),
                    at(0.4, SHOULDER, swing * 0.8),
                ],
                2,
            ),
        ];
        for (key, inst, n) in parts {
            sink.draw_ex(
                MeshKey(key),
                PassMask::SHADOW_MAIN,
                DrawFlags::default(),
                0.0,
                &inst[..n],
            );
            sink.draw_ex(
                MeshKey(key),
                PassMask::OUTLINE,
                DrawFlags::OUTLINE_HULL,
                0.022,
                &inst[..n],
            );
        }
    }
}
