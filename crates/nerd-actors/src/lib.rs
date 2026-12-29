//! Procedural actors, animation and camera-relative rendering.
#![forbid(unsafe_code)]
pub mod anim;
pub mod creatures;
pub mod parts;
use anim::{AnimState, HumanoidPose};
use creatures::{CreatureActor, CreatureMeshes, CreatureSpecies};
use nerd_gfx::{
    material, AoParams, Instance, MeshBuilder, MeshData, MeshKey, PassMask, RenderSink,
};
use nerd_math::{DVec3, Mat4, Vec3};
use parts::{CharacterAppearance, HumanoidPartMeshes};

/// Keys are unique within this registry. Callers must reserve its range in the shared sink.
pub struct ActorRenderer {
    next: u32,
}
impl Default for ActorRenderer {
    fn default() -> Self {
        Self::new(10_000)
    }
}
#[derive(Clone, Debug)]
pub struct ActorScene {
    pub keys: Vec<MeshKey>,
    kind: SceneKind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneKind {
    Humanoid,
    Gauss,
    Creature,
}
impl ActorRenderer {
    pub fn new(first_key: u32) -> Self {
        Self { next: first_key }
    }
    fn register(
        &mut self,
        sink: &mut impl RenderSink,
        meshes: impl IntoIterator<Item = MeshData>,
    ) -> ActorScene {
        let mut keys = Vec::new();
        for mesh in meshes {
            let key = MeshKey(self.next);
            self.next = self.next.checked_add(1).expect("actor mesh keys exhausted");
            sink.upload_mesh(key, mesh);
            keys.push(key);
        }
        ActorScene {
            keys,
            kind: SceneKind::Humanoid,
        }
    }
    pub fn register_humanoid(
        &mut self,
        sink: &mut impl RenderSink,
        appearance: &CharacterAppearance,
    ) -> ActorScene {
        if appearance.npc == Some(parts::NpcId::Gauss) {
            return self.register_gauss(sink);
        }
        let m = HumanoidPartMeshes::build(appearance);
        let [notebook, pen] = parts::sketch_props();
        self.register(
            sink,
            [
                m.head,
                m.torso,
                m.coat_hem,
                m.arm_l,
                m.arm_r,
                m.leg_l,
                m.leg_r,
                m.scarf_tail,
                notebook,
                pen,
            ],
        )
    }
    pub fn register_creature(
        &mut self,
        sink: &mut impl RenderSink,
        species: CreatureSpecies,
    ) -> ActorScene {
        let mut scene = self.register(sink, CreatureMeshes::build(species).parts);
        scene.kind = SceneKind::Creature;
        scene
    }
    pub fn register_gauss(&mut self, sink: &mut impl RenderSink) -> ActorScene {
        let mut body = MeshBuilder::with_seed(90);
        body.jitter(0.03).color(0x66717a).material(material::METAL);
        body.add_cylinder(Vec3::new(0.0, -0.12, 0.0), 0.25, 0.30, 0.28, 6, true);
        body.color(0xc18c3d);
        body.add_cylinder(Vec3::new(0.0, 0.12, 0.0), 0.045, 0.27, 0.23, 6, true);
        body.color(0xffbb48).material(material::GLASS).emissive(220);
        body.add_icosphere(Vec3::new(0.0, 0.02, 0.28), 0.075, 1);
        body.bake_ao(&AoParams::default(), &[]);
        let mut antenna = MeshBuilder::new();
        antenna.color(0xc49851).material(material::METAL);
        antenna.add_cylinder(Vec3::ZERO, 0.20, 0.015, 0.015, 6, true);
        antenna.add_icosphere(Vec3::new(0.0, 0.22, 0.0), 0.045, 0);
        let mut brush = MeshBuilder::new();
        brush.color(0x454648).material(material::METAL);
        brush.add_cylinder(Vec3::new(0.0, -0.04, 0.0), 0.08, 0.26, 0.26, 12, true);
        // Asymmetric bristles make rotation legible.
        brush.color(0x86745c);
        for i in 0..6 {
            let a = i as f32 * nerd_math::TAU / 6.0;
            brush.add_box_center(
                Vec3::new(a.cos() * 0.19, -0.08, a.sin() * 0.19),
                Vec3::new(0.025, 0.06, 0.035),
            );
        }
        let mut scene = self.register(sink, [body.finish(), antenna.finish(), brush.finish()]);
        scene.kind = SceneKind::Gauss;
        scene
    }
    pub fn drop_scene(&mut self, sink: &mut impl RenderSink, scene: ActorScene) {
        for key in scene.keys {
            sink.drop_mesh(key);
        }
    }
}
fn draw(sink: &mut impl RenderSink, key: MeshKey, m: Mat4) {
    sink.draw(key, PassMask::SHADOW_MAIN, &[Instance::from_mat4(&m)]);
}
fn rotation(axis: Vec3, angle: f32) -> Mat4 {
    Mat4::from_trs(
        Vec3::ZERO,
        nerd_math::Quat::from_axis_angle(axis, angle),
        Vec3::ONE,
    )
}
fn root(world: DVec3, camera: DVec3, yaw: f32) -> Option<Mat4> {
    let p = world - camera;
    if !p.is_finite() || !yaw.is_finite() {
        return None;
    }
    let p = p.to_f32();
    if !p.is_finite() {
        return None;
    }
    Some(Mat4::translation(p) * Mat4::rotation_y(yaw))
}
impl ActorScene {
    /// Draws a person at `world`. `yaw` turns the model about the vertical
    /// axis: at 0 it faces +z, at a quarter turn +x.
    pub fn draw_humanoid(
        &self,
        sink: &mut impl RenderSink,
        world: DVec3,
        camera: DVec3,
        yaw: f32,
        pose: &HumanoidPose,
    ) {
        if self.kind != SceneKind::Humanoid || self.keys.len() != 10 {
            return;
        }
        if let Some(root) = root(world, camera, yaw) {
            for (key, local) in self.keys.iter().zip(pose.transforms) {
                draw(sink, *key, root * local);
            }
            if pose.state == AnimState::Sketch {
                draw(
                    sink,
                    self.keys[8],
                    root * pose.transforms[3] * Mat4::translation(Vec3::new(0.08, -0.35, 0.05)),
                );
                draw(
                    sink,
                    self.keys[9],
                    root * pose.transforms[4] * Mat4::translation(Vec3::new(-0.06, -0.35, 0.08)),
                );
            }
        }
    }
    pub fn draw_gauss(&self, sink: &mut impl RenderSink, world: DVec3, camera: DVec3, time: f32) {
        if self.kind != SceneKind::Gauss
            || self.keys.len() != 3
            || !time.is_finite()
            || !(time * 8.0).is_finite()
        {
            return;
        }
        if let Some(root) = root(world, camera, 0.0) {
            let root =
                root * Mat4::translation(Vec3::new(0.0, 0.9 + 0.07 * (time * 2.0).sin(), 0.0));
            let local = [
                Mat4::IDENTITY,
                Mat4::translation(Vec3::new(0.0, 0.22 + 0.02 * (time * 2.0).sin(), 0.0)),
                Mat4::translation(Vec3::new(0.0, -0.2, 0.0)) * Mat4::rotation_y(time * 8.0),
            ];
            for (key, m) in self.keys.iter().zip(local) {
                draw(sink, *key, root * m);
            }
        }
    }
    pub fn draw_creature(
        &self,
        sink: &mut impl RenderSink,
        actor: &CreatureActor,
        camera: DVec3,
        time: f32,
    ) {
        if self.kind != SceneKind::Creature || !time.is_finite() || !actor.antler_angle.is_finite()
        {
            return;
        }
        if let Some(root) = root(actor.position, camera, actor.yaw) {
            let frequency = if actor.species == CreatureSpecies::BounceBoar {
                12.0
            } else {
                7.0
            };
            let phase = time * frequency;
            let hop = phase.sin().max(0.0);
            let squash = if actor.species == CreatureSpecies::BounceBoar {
                1.0 - 0.12 * (1.0 - hop)
            } else {
                1.0
            };
            let body = Mat4::scale(Vec3::new(1.0 + (1.0 - squash) * 0.4, squash, 1.0));
            let head_bob = if actor.species == CreatureSpecies::SineHare {
                hop * 0.07
            } else {
                phase.sin() * 0.015
            };
            let head = Mat4::translation(Vec3::new(0.0, 0.62 + head_bob, 0.37))
                * rotation(
                    Vec3::X,
                    if actor.species == CreatureSpecies::SineHare {
                        phase.sin() * 0.17
                    } else {
                        0.0
                    },
                );
            let extra = if actor.species == CreatureSpecies::OrbitFox {
                Mat4::translation(Vec3::new(0.0, 0.48, -0.25))
                    * Mat4::rotation_y((time * 3.0).sin() * 0.55)
            } else {
                Mat4::translation(Vec3::new(0.0, 0.80 + head_bob, 0.35))
                    * rotation(Vec3::Z, actor.antler_angle as f32)
            };
            for (key, local) in self.keys.iter().take(3).zip([body, head, extra]) {
                draw(sink, *key, root * local);
            }
            for (i, key) in self.keys.iter().skip(3).enumerate() {
                let x = if i % 2 == 0 { -0.18 } else { 0.18 };
                let z = if i < 2 { 0.18 } else { -0.18 };
                let offset = match actor.species {
                    CreatureSpecies::OrbitFox => [0.0, 2.0, 3.0, 5.0][i] * nerd_math::PI / 3.0,
                    CreatureSpecies::SineHare => {
                        if i < 2 {
                            nerd_math::PI
                        } else {
                            0.0
                        }
                    }
                    _ => {
                        if i == 0 || i == 3 {
                            0.0
                        } else {
                            nerd_math::PI
                        }
                    }
                };
                let angle = (phase + offset).sin()
                    * if actor.species == CreatureSpecies::SineHare && i >= 2 {
                        0.65
                    } else {
                        0.38
                    };
                let local =
                    Mat4::translation(Vec3::new(x, 0.32 * squash, z)) * rotation(Vec3::X, angle);
                draw(sink, *key, root * local);
            }
        }
    }
    pub fn label_anchor(world: DVec3, camera: DVec3, height: f32) -> Option<Vec3> {
        if !height.is_finite() {
            return None;
        }
        let p = world - camera + DVec3::new(0.0, height as f64, 0.0);
        if !p.is_finite() {
            return None;
        }
        let p = p.to_f32();
        p.is_finite().then_some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anim::{AnimState, FootSide};
    use parts::{NpcId, ResidentRole};
    use std::collections::HashMap;
    const CAST: [NpcId; 8] = [
        NpcId::ProfAmara,
        NpcId::DrKenji,
        NpcId::DrLeyla,
        NpcId::DrSofia,
        NpcId::Tobias,
        NpcId::Mika,
        NpcId::Dara,
        NpcId::Gauss,
    ];
    const SPECIES: [CreatureSpecies; 4] = [
        CreatureSpecies::SineHare,
        CreatureSpecies::OrbitFox,
        CreatureSpecies::PendulumElk,
        CreatureSpecies::BounceBoar,
    ];
    fn valid(m: &MeshData) {
        assert!(!m.verts.is_empty() && !m.indices.is_empty());
        assert!(m.indices.iter().all(|&i| (i as usize) < m.verts.len()));
        assert!(m.verts.iter().all(|v| v.position().is_finite()
            && v.normal().is_finite()
            && v.normal().length() > 0.9));
    }
    #[test]
    fn character_meshes_deterministic_and_valid() {
        let mut appearances = vec![CharacterAppearance::yunoko()];
        appearances.extend(CAST.map(CharacterAppearance::named));
        for role in [
            ResidentRole::Technician,
            ResidentRole::Cook,
            ResidentRole::Student,
            ResidentRole::Researcher,
        ] {
            appearances.push(CharacterAppearance::resident(42, role));
            appearances.push(CharacterAppearance::resident(u64::MAX, role));
        }
        for a in appearances {
            let x = HumanoidPartMeshes::build(&a);
            let y = HumanoidPartMeshes::build(&a);
            for (a, b) in x.meshes().iter().zip(y.meshes()) {
                valid(a);
                assert_eq!(a.content_hash(), b.content_hash());
            }
        }
    }
    #[test]
    fn yunoko_colors_and_glasses() {
        let a = CharacterAppearance::yunoko();
        assert_eq!(
            (a.hat_color, a.scarf, a.coat),
            (0xf0412d, 0xf0412d, 0x6d7482)
        );
        let m = HumanoidPartMeshes::build(&a);
        assert!(m.head.verts.iter().any(|v| v.material() == material::METAL));
        assert!(m.head.verts.iter().any(|v| v.material() == material::GLASS));
        assert!(m
            .head
            .verts
            .iter()
            .any(|v| v.col[0] > 200 && v.col[1] < 100));
        assert!(m
            .scarf_tail
            .verts
            .iter()
            .any(|v| v.col[0] > 200 && v.col[1] < 100));
        assert!(m
            .torso
            .verts
            .iter()
            .any(|v| v.material() == material::CLOTH));
    }
    #[test]
    fn creature_meshes_deterministic_and_valid() {
        for s in SPECIES {
            let a = CreatureMeshes::build(s);
            let b = CreatureMeshes::build(s);
            for (x, y) in a.parts.iter().zip(&b.parts) {
                valid(x);
                assert_eq!(x.content_hash(), y.content_hash());
            }
        }
    }
    #[test]
    fn animation_finite_and_steps() {
        let mut p = HumanoidPose::default();
        for state in [
            AnimState::Idle,
            AnimState::Walk,
            AnimState::Run,
            AnimState::Jump,
            AnimState::Fall,
            AnimState::Talk,
            AnimState::Sketch,
            AnimState::Shiver,
        ] {
            let mut left = false;
            let mut right = false;
            for _ in 0..100 {
                p.update(state, 0.016, 2.0, 1.0, 0.3, 0.2);
                assert!(p.transforms.iter().flat_map(|m| m.m).all(f32::is_finite));
                for e in &p.footsteps {
                    left |= e.side == FootSide::Left;
                    right |= e.side == FootSide::Right;
                }
            }
            if matches!(state, AnimState::Walk | AnimState::Run) {
                assert!(left && right);
            }
        }
    }
    #[test]
    fn creature_motion_laws() {
        let anchor = DVec3::new(4.0, 2.0, 5.0);
        let mut h = CreatureActor::new(CreatureSpecies::SineHare, anchor);
        for step in 0..4000 {
            let before = h.position;
            h.step(0.016, f64::from(step) * 0.016);
            let along = h.position.x - anchor.x;
            assert!(along.abs() <= h.bounds + 1e-9, "the hare stays in its lane");
            let hop = h.amplitude * (1.0 + (h.frequency * along).sin());
            assert!((h.position.y - anchor.y - hop).abs() < 1e-9 && hop >= 0.0);
            // Half a second after a turn it looks where it goes: +x is a quarter turn.
            let way = h.position.x - before.x;
            if step > 40 && along.abs() < h.bounds - 1.0 {
                assert!(f64::from(h.yaw.sin()) * way > 0.99 * way.abs());
            }
        }
        let mut f = CreatureActor::new(CreatureSpecies::OrbitFox, anchor);
        for t in [0.0, 1.0, 2.0, 5.0] {
            f.step(0.1, t);
            assert!(((f.position - anchor).length() - f.radius).abs() < 1e-10);
        }
        let mut e = CreatureActor::new(CreatureSpecies::PendulumElk, anchor);
        e.step(0.1, 1.3);
        assert!((e.antler_angle - 0.5 * (1.3f64).cos()).abs() < 1e-10);
        let mut b = CreatureActor::new(CreatureSpecies::BounceBoar, anchor);
        b.position.x = anchor.x + 3.9;
        b.velocity = DVec3::new(2.0, 0.0, 0.0);
        b.restitution = 0.5;
        b.step(0.1, 0.1);
        assert!((b.velocity.x + 1.0).abs() < 1e-10);
        assert!((b.position.x - (anchor.x + 3.95)).abs() < 1e-10);
    }
    #[derive(Default)]
    struct Sink {
        meshes: HashMap<MeshKey, MeshData>,
        draws: Vec<(MeshKey, PassMask, Instance)>,
    }
    impl RenderSink for Sink {
        fn upload_mesh(&mut self, k: MeshKey, m: MeshData) {
            assert!(self.meshes.insert(k, m).is_none());
        }
        fn drop_mesh(&mut self, k: MeshKey) {
            self.meshes.remove(&k);
        }
        fn draw(&mut self, k: MeshKey, p: PassMask, i: &[Instance]) {
            assert!(self.meshes.contains_key(&k));
            for x in i {
                self.draws.push((k, p, *x));
            }
        }
    }
    #[test]
    fn renderer_uploads_draws_and_drops_with_budget() {
        let mut r = ActorRenderer::default();
        let mut s = Sink::default();
        let h = r.register_humanoid(&mut s, &CharacterAppearance::yunoko());
        let g = r.register_gauss(&mut s);
        let c = r.register_creature(&mut s, CreatureSpecies::PendulumElk);
        let mut p = HumanoidPose::default();
        p.update(AnimState::Walk, 0.1, 1.0, 0.0, 0.0, 0.0);
        let world = DVec3::new(1_000_000_001.0, 0.0, 0.0);
        let camera = DVec3::new(1_000_000_000.0, 0.0, 0.0);
        h.draw_humanoid(&mut s, world, camera, 0.0, &p);
        g.draw_gauss(&mut s, world, camera, 0.0);
        c.draw_creature(
            &mut s,
            &CreatureActor::new(CreatureSpecies::PendulumElk, world),
            camera,
            0.0,
        );
        assert_eq!(s.draws.len(), 18);
        assert!(s
            .draws
            .iter()
            .all(|(_, pass, i)| pass.0 == PassMask::SHADOW_MAIN.0 && (i.m[9] - 1.0).abs() < 1.0));
        let tris: usize = s
            .draws
            .iter()
            .map(|(k, _, _)| s.meshes[k].triangle_count())
            .sum();
        assert!(tris < 500_000);
        assert!(s.draws.len() < 300);
        assert_eq!(
            ActorScene::label_anchor(world, camera, 2.0),
            Some(Vec3::new(1.0, 2.0, 0.0))
        );
        r.drop_scene(&mut s, h);
        r.drop_scene(&mut s, g);
        r.drop_scene(&mut s, c);
        assert!(s.meshes.is_empty());
    }
    #[test]
    fn sketch_draws_handheld_paper_and_animated_pen() {
        let mut sink = Sink::default();
        let scene =
            ActorRenderer::default().register_humanoid(&mut sink, &CharacterAppearance::yunoko());
        let mut pose = HumanoidPose::default();
        pose.update(AnimState::Sketch, 0.1, 0.0, 0.0, 0.0, 0.0);
        scene.draw_humanoid(&mut sink, DVec3::ZERO, DVec3::ZERO, 0.0, &pose);
        assert_eq!(sink.draws.len(), 10);
        assert_eq!(sink.draws[8].0, scene.keys[8]);
        assert_eq!(sink.draws[9].0, scene.keys[9]);
        let pen = sink.draws[9].2.m;
        assert!(sink.meshes[&scene.keys[8]]
            .verts
            .iter()
            .any(|v| v.col[..3] == [238, 243, 250] && v.material() == material::MATTE));
        assert!(sink.meshes[&scene.keys[9]]
            .verts
            .iter()
            .any(|v| v.col[..3] == [240, 65, 45] && v.material() == material::MATTE));
        sink.draws.clear();
        pose.update(AnimState::Sketch, 0.1, 0.0, 0.0, 0.0, 0.0);
        scene.draw_humanoid(&mut sink, DVec3::ZERO, DVec3::ZERO, 0.0, &pose);
        assert_ne!(pen, sink.draws[9].2.m);
        sink.draws.clear();
        pose.update(AnimState::Idle, 0.1, 0.0, 0.0, 0.0, 0.0);
        scene.draw_humanoid(&mut sink, DVec3::ZERO, DVec3::ZERO, 0.0, &pose);
        assert_eq!(sink.draws.len(), 8);
    }
    #[test]
    fn creature_legs_are_independently_animated() {
        for species in SPECIES {
            let mut sink = Sink::default();
            let scene = ActorRenderer::default().register_creature(&mut sink, species);
            let actor = CreatureActor::new(species, DVec3::ZERO);
            scene.draw_creature(&mut sink, &actor, DVec3::ZERO, 0.1);
            assert_eq!(sink.draws.len(), 7);
            assert_ne!(sink.draws[3].2.m[5..8], sink.draws[5].2.m[5..8]);
            let first = sink.draws[3].2.m;
            sink.draws.clear();
            scene.draw_creature(&mut sink, &actor, DVec3::ZERO, 0.2);
            assert_ne!(first, sink.draws[3].2.m);
        }
    }
    #[test]
    fn gauss_registration_and_drone_motion() {
        let mut sink = Sink::default();
        let scene = ActorRenderer::default()
            .register_humanoid(&mut sink, &CharacterAppearance::named(NpcId::Gauss));
        assert_eq!(scene.kind, SceneKind::Gauss);
        assert!(sink.meshes[&scene.keys[0]]
            .verts
            .iter()
            .any(|v| v.material() == material::GLASS && v.emissive() > 200));
        scene.draw_humanoid(
            &mut sink,
            DVec3::ZERO,
            DVec3::ZERO,
            0.0,
            &HumanoidPose::default(),
        );
        assert!(sink.draws.is_empty());
        scene.draw_gauss(&mut sink, DVec3::ZERO, DVec3::ZERO, 0.0);
        let first: Vec<_> = sink.draws.iter().map(|d| d.2.m).collect();
        assert_eq!(first.len(), 3);
        sink.draws.clear();
        scene.draw_gauss(&mut sink, DVec3::ZERO, DVec3::ZERO, 0.2);
        assert_ne!(first[0], sink.draws[0].2.m);
        assert_ne!(first[2], sink.draws[2].2.m);
    }
}
