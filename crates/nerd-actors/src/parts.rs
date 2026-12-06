//! Procedural, independently articulated character meshes.
use nerd_gfx::{material, AoParams, MeshBuilder, MeshData};
use nerd_math::{Mat4, Pcg32, Quat, Vec3, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NpcId {
    ProfAmara,
    DrKenji,
    DrLeyla,
    DrSofia,
    Tobias,
    Mika,
    Dara,
    Gauss,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResidentRole {
    Technician,
    Cook,
    Student,
    Researcher,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hat {
    Cap,
    Beanie,
    Ushanka,
    Hood,
}
#[derive(Clone, Debug)]
pub struct CharacterAppearance {
    pub name: String,
    pub coat: u32,
    pub scarf: u32,
    pub skin: u32,
    pub hat: Hat,
    pub hat_color: u32,
    pub glasses: bool,
    pub seed: u64,
    pub npc: Option<NpcId>,
}
impl CharacterAppearance {
    pub fn yunoko() -> Self {
        Self {
            name: "Yunoko Vurogu".into(),
            coat: 0x6d7482,
            scarf: 0xf0412d,
            skin: 0xd6a07c,
            hat: Hat::Cap,
            hat_color: 0xf0412d,
            glasses: true,
            seed: 1,
            npc: None,
        }
    }
    pub fn named(id: NpcId) -> Self {
        let (name, coat, scarf, skin, hat, hat_color, glasses) = match id {
            NpcId::ProfAmara => (
                "Prof. Amara Okonkwo",
                0x273d5c,
                0xd39a42,
                0x78472e,
                Hat::Hood,
                0x273d5c,
                false,
            ),
            NpcId::DrKenji => (
                "Dr. Kenji Arai",
                0x41444a,
                0x8795a0,
                0xd3a082,
                Hat::Hood,
                0x41444a,
                true,
            ),
            NpcId::DrLeyla => (
                "Dr. Leyla Demir",
                0xb5533c,
                0xd5ad87,
                0xc89470,
                Hat::Beanie,
                0xe9dec5,
                false,
            ),
            NpcId::DrSofia => (
                "Dr. Sofia Reyes",
                0x536a4b,
                0xd3b778,
                0xbb805d,
                Hat::Beanie,
                0x73764d,
                false,
            ),
            NpcId::Tobias => (
                "Tobias Lindqvist",
                0x344b3b,
                0x9e8b72,
                0xd6a589,
                Hat::Hood,
                0x344b3b,
                false,
            ),
            NpcId::Mika => (
                "Mika Aoyama",
                0xc78a34,
                0xe2bd80,
                0xd8aa8c,
                Hat::Beanie,
                0xe9dfca,
                false,
            ),
            NpcId::Dara => (
                "Dara Whitfield",
                0x576579,
                0xb66b42,
                0x9e694d,
                Hat::Cap,
                0x9a6549,
                true,
            ),
            NpcId::Gauss => (
                "Gauss",
                0x59636b,
                0xc99843,
                0xd0a34c,
                Hat::Cap,
                0xc99843,
                false,
            ),
        };
        Self {
            name: name.into(),
            coat,
            scarf,
            skin,
            hat,
            hat_color,
            glasses,
            seed: id as u64 + 10,
            npc: Some(id),
        }
    }
    pub fn resident(seed: u64, role: ResidentRole) -> Self {
        let mut r = Pcg32::from_seed(seed ^ (role as u64).wrapping_mul(0x9e3779b97f4a7c15));
        let coats = [0x526b7e, 0x80594f, 0x68775a, 0x806e91, 0x9a783f, 0x6d7482];
        let skins = [0x7b503c, 0xae7656, 0xd49e79, 0xe0b599, 0x996044];
        let hats = [Hat::Beanie, Hat::Cap, Hat::Ushanka, Hat::Hood];
        let first = ["Ari", "Noor", "Emi", "Sam", "Iris", "Ola", "Ren", "Jules"];
        let last = [
            "Kaya", "Sato", "Berg", "Singh", "Chen", "Reed", "Ali", "Park",
        ];
        let name = format!(
            "{} {}",
            first[r.below(first.len() as u32) as usize],
            last[r.below(last.len() as u32) as usize]
        );
        Self {
            name,
            coat: coats[r.below(coats.len() as u32) as usize],
            scarf: coats[r.below(coats.len() as u32) as usize],
            skin: skins[r.below(skins.len() as u32) as usize],
            hat: hats[r.below(4) as usize],
            hat_color: coats[r.below(coats.len() as u32) as usize],
            glasses: r.chance(0.35),
            seed,
            npc: None,
        }
    }
}

pub struct HumanoidPartMeshes {
    pub head: MeshData,
    pub torso: MeshData,
    pub coat_hem: MeshData,
    pub arm_l: MeshData,
    pub arm_r: MeshData,
    pub leg_l: MeshData,
    pub leg_r: MeshData,
    pub scarf_tail: MeshData,
}
fn builder(seed: u64) -> MeshBuilder {
    let mut b = MeshBuilder::with_seed(seed);
    b.jitter(0.035);
    b
}
fn finish(mut b: MeshBuilder) -> MeshData {
    b.bake_ao(
        &AoParams {
            ground_y: -1.0,
            ..AoParams::default()
        },
        &[],
    );
    b.finish()
}
fn box_at(b: &mut MeshBuilder, p: [f32; 3], h: [f32; 3]) {
    b.add_box_center(Vec3::new(p[0], p[1], p[2]), Vec3::new(h[0], h[1], h[2]));
}
fn ring(b: &mut MeshBuilder, x: f32, y: f32, z: f32, radius: f32) {
    for i in 0..12 {
        let a = TAU * i as f32 / 12.0;
        let c = TAU * (i + 1) as f32 / 12.0;
        let mid = Vec3::new(
            x + radius * (a.cos() + c.cos()) * 0.5,
            y + radius * (a.sin() + c.sin()) * 0.5,
            z,
        );
        let angle = (c - a).sin().atan2(c.cos() - a.cos());
        let m = Mat4::from_trs(mid, Quat::from_axis_angle(Vec3::Z, angle), Vec3::ONE);
        b.with_transform(&m, |b| {
            box_at(b, [0.0, 0.0, 0.0], [radius * 0.27, 0.006, 0.006])
        });
    }
}
impl HumanoidPartMeshes {
    pub fn build(a: &CharacterAppearance) -> Self {
        let mut h = builder(a.seed);
        h.color(a.skin)
            .material(material::SKIN)
            .add_icosphere(Vec3::ZERO, 0.23, 1);
        h.color(0x251f20).material(material::MATTE);
        box_at(&mut h, [0.0, 0.13, -0.06], [0.17, 0.09, 0.15]);
        h.color(a.skin).material(material::SKIN);
        box_at(&mut h, [0.0, -0.025, 0.225], [0.035, 0.035, 0.04]);
        h.color(0x23242a).material(material::MATTE);
        for x in [-0.085, 0.085] {
            h.add_icosphere(
                Vec3::new(x, 0.015, if a.glasses { 0.255 } else { 0.207 }),
                0.018,
                0,
            );
        }
        h.color(a.hat_color).material(material::CLOTH);
        h.add_cylinder(Vec3::new(0.0, 0.14, 0.0), 0.10, 0.20, 0.16, 10, true);
        match a.hat {
            Hat::Cap => {
                // A pitched, arched bill, made from adjacent closed segments.
                for i in 0..8 {
                    let x0 = -0.18 + i as f32 * 0.045;
                    let x1 = x0 + 0.045;
                    let point = |x: f32, front: bool, underside: bool| {
                        let arch = 0.035 * (1.0 - (x / 0.18).powi(2));
                        let z = if front { 0.34 - 1.2 * x * x } else { 0.12 };
                        let y = 0.145 + arch
                            - if front { 0.035 } else { 0.0 }
                            - if underside { 0.012 } else { 0.0 };
                        Vec3::new(x, y, z)
                    };
                    let (a, b, c, d) = (
                        point(x0, false, false),
                        point(x1, false, false),
                        point(x1, true, false),
                        point(x0, true, false),
                    );
                    let (e, f, g, j) = (
                        point(x0, false, true),
                        point(x1, false, true),
                        point(x1, true, true),
                        point(x0, true, true),
                    );
                    h.add_quad(a, d, c, b);
                    h.add_quad(e, f, g, j);
                    h.add_quad(d, j, g, c);
                    h.add_quad(a, b, f, e);
                    h.add_quad(a, e, j, d);
                    h.add_quad(b, c, g, f);
                }
                h.add_icosphere(Vec3::new(0.0, 0.345, 0.0), 0.018, 0);
            }
            Hat::Beanie => {
                h.add_icosphere(Vec3::new(0.0, 0.24, 0.0), 0.035, 0);
            }
            Hat::Ushanka => {
                for x in [-0.2, 0.2] {
                    box_at(&mut h, [x, 0.06, 0.0], [0.04, 0.12, 0.12]);
                }
            }
            Hat::Hood => {
                h.material(material::FUR);
                for x in [-0.2, 0.2] {
                    box_at(&mut h, [x, 0.03, 0.08], [0.035, 0.16, 0.10]);
                }
            }
        }
        if a.npc == Some(NpcId::Mika) {
            h.color(0xf0412d).material(material::CLOTH);
            box_at(&mut h, [0.0, 0.19, 0.192], [0.17, 0.018, 0.014]);
        }
        if a.glasses {
            h.color(0x34383b).material(material::METAL);
            for x in [-0.085, 0.085] {
                if a.npc == Some(NpcId::DrKenji) {
                    for y in [-0.035, 0.065] {
                        box_at(&mut h, [x, y, 0.239], [0.065, 0.005, 0.005]);
                    }
                    for dx in [-0.065, 0.065] {
                        box_at(&mut h, [x + dx, 0.015, 0.239], [0.005, 0.05, 0.005]);
                    }
                } else {
                    // The lens is a faceted disk behind the eyes; the rim sits
                    // 2 cm ahead of its plane to avoid coplanar surfaces.
                    h.color(0xc4e2e8).material(material::GLASS);
                    for i in 0..12 {
                        let a = TAU * i as f32 / 12.0;
                        let b = TAU * (i + 1) as f32 / 12.0;
                        h.add_triangle(
                            Vec3::new(x, 0.015, 0.239),
                            Vec3::new(x + 0.059 * a.cos(), 0.015 + 0.059 * a.sin(), 0.239),
                            Vec3::new(x + 0.059 * b.cos(), 0.015 + 0.059 * b.sin(), 0.239),
                        );
                    }
                    h.color(0x34383b).material(material::METAL);
                    ring(&mut h, x, 0.015, 0.259, 0.065);
                }
                h.color(0xc4e2e8).material(material::GLASS).emissive(35);
                box_at(&mut h, [x + 0.02, 0.035, 0.265], [0.012, 0.004, 0.002]);
                h.emissive(0);
                h.color(0x34383b).material(material::METAL);
            }
            box_at(&mut h, [0.0, 0.015, 0.259], [0.02, 0.005, 0.005]);
        }
        if a.npc == Some(NpcId::Dara) {
            h.color(0xb88b3e).material(material::METAL);
            for x in [-0.085, 0.085] {
                ring(&mut h, x, 0.16, 0.22, 0.06);
            }
        }
        if a.npc == Some(NpcId::Tobias) {
            h.color(0x674d3b).material(material::FUR);
            box_at(&mut h, [0.0, -0.13, 0.17], [0.14, 0.065, 0.06]);
        }
        let mut t = builder(a.seed.wrapping_add(1));
        t.color(a.coat).material(material::CLOTH);
        t.add_cylinder(Vec3::new(0.0, -0.3, 0.0), 0.6, 0.25, 0.22, 8, true);
        t.color(a.scarf).material(material::CLOTH);
        t.add_cylinder(Vec3::new(0.0, 0.23, 0.0), 0.09, 0.18, 0.17, 8, true);
        if a.npc.is_none() {
            t.color(0x795437).material(material::MATTE);
            box_at(&mut t, [0.24, -0.18, 0.05], [0.08, 0.13, 0.11]);
            t.color(0xebe6d5);
            box_at(&mut t, [0.25, -0.06, 0.08], [0.06, 0.025, 0.08]);
        }
        if a.npc == Some(NpcId::Mika) {
            t.color(0xe0a24c).material(material::CLOTH);
            for y in [-0.22, -0.08, 0.06] {
                t.add_cylinder(Vec3::new(0.0, y, 0.0), 0.025, 0.255, 0.255, 8, true);
            }
        }
        if a.npc == Some(NpcId::DrSofia) {
            t.color(0xa35d3c).material(material::MATTE);
            t.add_cylinder(Vec3::new(0.31, -0.17, 0.20), 0.13, 0.06, 0.08, 7, true);
            t.color(0x568347).material(material::FOLIAGE);
            t.add_icosphere(Vec3::new(0.31, 0.0, 0.20), 0.08, 0);
        }
        if a.npc == Some(NpcId::DrKenji) {
            t.color(0xc9cdd0).material(material::METAL);
            box_at(&mut t, [-0.12, 0.16, 0.2], [0.025, 0.015, 0.01]);
        }
        if a.npc == Some(NpcId::Dara) {
            t.color(0x455466).material(material::CLOTH);
            box_at(&mut t, [0.0, -0.12, 0.23], [0.17, 0.18, 0.015]);
        }
        let mut hem = builder(a.seed.wrapping_add(2));
        hem.color(a.coat).material(material::CLOTH);
        hem.add_cylinder(Vec3::new(0.0, -0.34, 0.0), 0.34, 0.30, 0.25, 8, true);
        let limb = |arm: bool, seed: u64| {
            let mut b = builder(seed);
            b.color(if arm { a.coat } else { 0x454b54 })
                .material(material::CLOTH);
            b.add_cylinder(Vec3::new(0.0, -0.32, 0.0), 0.32, 0.075, 0.09, 7, true);
            b.color(if arm { 0x55483f } else { 0x282d32 })
                .material(material::MATTE);
            box_at(
                &mut b,
                [0.0, -0.34, if arm { 0.0 } else { 0.05 }],
                [0.085, 0.07, if arm { 0.085 } else { 0.14 }],
            );
            finish(b)
        };
        let mut s = builder(a.seed.wrapping_add(7));
        s.color(a.scarf).material(material::CLOTH);
        box_at(&mut s, [0.0, -0.2, 0.0], [0.08, 0.2, 0.025]);
        Self {
            head: finish(h),
            torso: finish(t),
            coat_hem: finish(hem),
            arm_l: limb(true, a.seed.wrapping_add(3)),
            arm_r: limb(true, a.seed.wrapping_add(4)),
            leg_l: limb(false, a.seed.wrapping_add(5)),
            leg_r: limb(false, a.seed.wrapping_add(6)),
            scarf_tail: finish(s),
        }
    }
    pub fn meshes(&self) -> [&MeshData; 8] {
        [
            &self.head,
            &self.torso,
            &self.coat_hem,
            &self.arm_l,
            &self.arm_r,
            &self.leg_l,
            &self.leg_r,
            &self.scarf_tail,
        ]
    }
}

/// Hand-held props in hand-local coordinates, attached only while sketching.
pub fn sketch_props() -> [MeshData; 2] {
    let mut notebook = builder(101);
    notebook
        .color(0xeef3fa)
        .material(material::MATTE)
        .jitter(0.0);
    for side in [-1.0, 1.0] {
        let page = Mat4::from_trs(
            Vec3::new(side * 0.085, 0.0, 0.04),
            Quat::from_axis_angle(Vec3::Z, side * 0.10),
            Vec3::ONE,
        );
        notebook.with_transform(&page, |b| {
            box_at(b, [0.0, -0.02, 0.0], [0.085, 0.012, 0.12])
        });
    }
    notebook.color(0xb8c7e0);
    box_at(&mut notebook, [0.0, -0.005, 0.04], [0.003, 0.003, 0.12]);
    let mut pen = builder(102);
    pen.color(0xf0412d).material(material::MATTE).jitter(0.0);
    box_at(&mut pen, [0.0, 0.0, 0.0], [0.012, 0.012, 0.11]);
    [notebook.finish(), pen.finish()]
}
