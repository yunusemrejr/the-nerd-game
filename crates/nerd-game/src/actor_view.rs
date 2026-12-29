//! World-anchored actor placement and animation.
use crate::crowd_adapter::CrowdDirector;
use nerd_actors::{
    anim::{AnimState, FootstepEvent, HumanoidPose},
    creatures::{CreatureActor, CreatureSpecies},
    parts::{CharacterAppearance, NpcId},
    ActorRenderer, ActorScene,
};
use nerd_gfx::RenderSink;
use nerd_math::DVec3;

pub(crate) const CAST: [(NpcId, f64, f64); 8] = [
    (NpcId::ProfAmara, -20.0, -110.0),
    (NpcId::DrKenji, -145.0, 90.0),
    (NpcId::DrLeyla, 10.0, 70.0),
    (NpcId::DrSofia, 135.0, -90.0),
    (NpcId::Tobias, 140.0, 70.0),
    (NpcId::Mika, 4.5, -267.0),
    (NpcId::Dara, -5.0, -265.0),
    (NpcId::Gauss, 1.5, -252.0),
];
const ANIMALS: [(CreatureSpecies, f64, f64); 4] = [
    (CreatureSpecies::SineHare, 9.5, -258.0),
    (CreatureSpecies::OrbitFox, 125.0, 65.0),
    (CreatureSpecies::PendulumElk, 155.0, 55.0),
    (CreatureSpecies::BounceBoar, 165.0, 90.0),
];
pub struct ActorView {
    player: ActorScene,
    cast: Vec<ActorScene>,
    animals: Vec<(ActorScene, CreatureActor)>,
    pose: HumanoidPose,
    cast_poses: [HumanoidPose; 8],
    labels: Vec<NameTag>,
}

/// The name of a person or a creature near the camera, for the page's labels.
pub struct NameTag {
    /// The same for the same actor on every frame.
    pub id: u32,
    /// Label kind from docs/ABI.md: 1 a person, 5 a creature.
    pub kind: u32,
    pub name: String,
    pub pos: DVec3,
}
/// Model turn for a compass heading: 0 is north (-z), a quarter turn east (+x).
/// The models face +z, so the two run in opposite directions.
fn compass_yaw(heading: f32) -> f32 {
    std::f32::consts::PI - heading
}

/// Model turn for the crowd's heading, the angle from +x towards +z.
fn plane_yaw(heading: f32) -> f32 {
    std::f32::consts::FRAC_PI_2 - heading
}

impl ActorView {
    pub fn new(sink: &mut impl RenderSink) -> Self {
        let mut renderer = ActorRenderer::new(0x3000_0000);
        let player = renderer.register_humanoid(sink, &CharacterAppearance::yunoko());
        let cast = CAST
            .iter()
            .map(|(id, _, _)| renderer.register_humanoid(sink, &CharacterAppearance::named(*id)))
            .collect();
        let animals = ANIMALS
            .iter()
            .map(|(kind, x, z)| {
                (
                    renderer.register_creature(sink, *kind),
                    CreatureActor::new(*kind, DVec3::new(*x, 0.0, *z)),
                )
            })
            .collect();
        Self {
            player,
            cast,
            animals,
            pose: HumanoidPose::default(),
            cast_poses: std::array::from_fn(|_| HumanoidPose::default()),
            labels: Vec::new(),
        }
    }
    /// Species number (as docs/ABI.md counts them) and position of every creature.
    pub(crate) fn creatures(&self) -> impl Iterator<Item = (u32, DVec3)> + '_ {
        self.animals
            .iter()
            .map(|(_, actor)| (actor.species as u32, actor.position))
    }
    pub fn reset(&mut self, sink: &mut impl RenderSink) {
        for key in self
            .player
            .keys
            .iter()
            .chain(self.cast.iter().flat_map(|s| s.keys.iter()))
            .chain(self.animals.iter().flat_map(|(s, _)| s.keys.iter()))
        {
            sink.drop_mesh(*key);
        }
        *self = Self::new(sink);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw_player(
        &mut self,
        sink: &mut impl RenderSink,
        pos: DVec3,
        heading: f32,
        speed: f32,
        grounded: bool,
        dt: f32,
        cam: DVec3,
        sketching: bool,
    ) -> Vec<FootstepEvent> {
        let state = if sketching {
            AnimState::Sketch
        } else if !grounded {
            AnimState::Jump
        } else if speed > 4.5 {
            AnimState::Run
        } else if speed > 0.25 {
            AnimState::Walk
        } else {
            AnimState::Idle
        };
        self.pose.update(state, dt, speed, 0.0, 0.0, 0.0);
        self.player
            .draw_humanoid(sink, pos, cam, compass_yaw(heading), &self.pose);
        self.pose.footsteps.clone()
    }
    pub(crate) fn draw_npcs_and_creatures(
        &mut self,
        sink: &mut impl RenderSink,
        cam: DVec3,
        time: f64,
        dt: f32,
        crowd: &CrowdDirector,
        world_height_fn: impl Fn(f64, f64) -> f32,
    ) {
        self.labels.clear();
        for (i, (id, _, _)) in CAST.iter().enumerate() {
            let pos = crowd.position(i);
            if (pos - cam).length() > 75.0 {
                continue;
            }
            let name = CharacterAppearance::named(*id).name;
            if *id == NpcId::Gauss {
                self.cast[i].draw_gauss(sink, pos, cam, time as f32);
            } else {
                let speed = crowd.speed(i);
                let state = if speed > 0.1 {
                    AnimState::Walk
                } else {
                    AnimState::Idle
                };
                let pose = &mut self.cast_poses[i];
                pose.update(state, dt, speed, 0.0, 0.0, 0.0);
                self.cast[i].draw_humanoid(sink, pos, cam, plane_yaw(crowd.heading(i)), pose);
            }
            self.labels.push(NameTag {
                id: i as u32,
                kind: 1,
                name,
                pos: pos + DVec3::new(0.0, 2.1, 0.0),
            });
        }
        for (i, (scene, actor)) in self.animals.iter_mut().enumerate() {
            actor.anchor.y = world_height_fn(actor.anchor.x, actor.anchor.z) as f64;
            actor.step(dt as f64, time);
            // The law gives the height above the snow; the snow is where the creature is now.
            let lift = actor.position.y - actor.anchor.y;
            let ground = world_height_fn(actor.position.x, actor.position.z);
            let mut standing = actor.clone();
            standing.position.y = f64::from(ground) + lift;
            let actor = &standing;
            if (actor.position - cam).length() > 75.0 {
                continue;
            }
            scene.draw_creature(sink, actor, cam, time as f32);
            let name = match actor.species {
                CreatureSpecies::SineHare => "Sine Hare",
                CreatureSpecies::OrbitFox => "Orbit Fox",
                CreatureSpecies::PendulumElk => "Pendulum Elk",
                CreatureSpecies::BounceBoar => "Bounce Boar",
            };
            self.labels.push(NameTag {
                id: (CAST.len() + i) as u32,
                kind: 5,
                name: name.to_string(),
                pos: actor.position + DVec3::new(0.0, 1.5, 0.0),
            });
        }
    }
    pub fn label_anchors(&self) -> &[NameTag] {
        &self.labels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nerd_math::{Mat4, Vec3};

    /// Where the front of a model turned by `yaw` points, in the ground plane.
    fn front(yaw: f32) -> (f32, f32) {
        let ahead = Mat4::rotation_y(yaw).transform_vector(Vec3::new(0.0, 0.0, 1.0));
        (ahead.x, ahead.z)
    }

    #[test]
    fn people_face_the_way_they_walk() {
        for step in 0..16 {
            let heading = step as f32 * std::f32::consts::TAU / 16.0;
            let (sin, cos) = heading.sin_cos();
            // The player walks along (sin, -cos), see `Player::update`.
            let (x, z) = front(compass_yaw(heading));
            assert!(
                (x - sin).abs() < 1e-5 && (z + cos).abs() < 1e-5,
                "{heading}"
            );
            // The crowd walks along (cos, sin), see `nerd_brain::crowd`.
            let (x, z) = front(plane_yaw(heading));
            assert!(
                (x - cos).abs() < 1e-5 && (z - sin).abs() < 1e-5,
                "{heading}"
            );
        }
    }
}
