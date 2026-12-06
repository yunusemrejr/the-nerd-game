//! Time-based procedural character poses; transforms are relative to the actor origin.
use nerd_math::{Mat4, Quat, Vec3, TAU};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimState {
    Idle,
    Walk,
    Run,
    Jump,
    Fall,
    Talk,
    Sketch,
    Shiver,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FootSide {
    Left,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootstepEvent {
    pub side: FootSide,
    pub speed: f32,
}
#[derive(Clone, Debug)]
pub struct HumanoidPose {
    pub transforms: [Mat4; 8],
    pub footsteps: Vec<FootstepEvent>,
    pub state: AnimState,
    phase: f32,
    hem: f32,
}
fn transform(p: Vec3, yaw: f32, pitch: f32, roll: f32) -> Mat4 {
    Mat4::from_trs(p, Quat::from_euler(yaw, pitch, roll), Vec3::ONE)
}
impl Default for HumanoidPose {
    fn default() -> Self {
        Self {
            transforms: [Mat4::IDENTITY; 8],
            footsteps: Vec::new(),
            state: AnimState::Idle,
            phase: 0.0,
            hem: 0.0,
        }
    }
}
impl HumanoidPose {
    pub fn update(
        &mut self,
        state: AnimState,
        dt: f32,
        speed: f32,
        wind: f32,
        look_yaw: f32,
        look_pitch: f32,
    ) {
        self.state = state;
        self.footsteps.clear();
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.25)
        } else {
            0.0
        };
        let speed = if speed.is_finite() {
            speed.clamp(0.0, 20.0)
        } else {
            0.0
        };
        let active = matches!(state, AnimState::Walk | AnimState::Run);
        let rate = if active {
            if state == AnimState::Run {
                10.0
            } else {
                6.0
            }
        } else {
            1.8
        };
        let old = self.phase;
        self.phase += dt * rate;
        if active {
            let start = (old / std::f32::consts::PI).floor() as i64;
            let end = (self.phase / std::f32::consts::PI).floor() as i64;
            for n in start + 1..=end {
                self.footsteps.push(FootstepEvent {
                    side: if n % 2 == 0 {
                        FootSide::Left
                    } else {
                        FootSide::Right
                    },
                    speed,
                });
            }
        }
        self.phase = self.phase.rem_euclid(TAU * 2.0);
        let cycle = self.phase.sin();
        let swing = if state == AnimState::Jump {
            0.45
        } else if state == AnimState::Fall {
            -0.3
        } else if active {
            cycle * if state == AnimState::Run { 0.8 } else { 0.5 }
        } else {
            0.0
        };
        let target = if wind.is_finite() {
            (wind * 0.08 - swing * 0.25).clamp(-0.6, 0.6)
        } else {
            -swing * 0.25
        };
        self.hem += (target - self.hem) * (1.0 - (-dt * 5.0).exp());
        let bob = if active {
            (self.phase * 2.0).cos() * 0.025
        } else {
            self.phase.sin() * 0.008
        };
        let lean = if state == AnimState::Run { 0.13 } else { 0.0 };
        let torso = transform(
            Vec3::new(0.0, 1.02 + bob, 0.0),
            0.0,
            lean,
            if state == AnimState::Shiver {
                (self.phase * 12.0).sin() * 0.04
            } else {
                0.0
            },
        );
        self.transforms[1] = torso;
        self.transforms[0] = torso
            * transform(
                Vec3::new(0.0, 0.53, 0.0),
                if look_yaw.is_finite() {
                    look_yaw.clamp(-1.2, 1.2)
                } else {
                    0.0
                },
                if look_pitch.is_finite() {
                    look_pitch.clamp(-0.7, 0.7)
                } else {
                    0.0
                },
                0.0,
            );
        self.transforms[2] = torso * transform(Vec3::new(0.0, -0.3, 0.0), 0.0, self.hem, 0.0);
        let gesture = if state == AnimState::Jump {
            1.4
        } else if state == AnimState::Fall {
            0.7
        } else if state == AnimState::Talk {
            0.35 + cycle * 0.2
        } else if state == AnimState::Sketch {
            1.1
        } else {
            0.0
        };
        self.transforms[3] =
            torso * transform(Vec3::new(-0.28, 0.20, 0.0), 0.0, swing - gesture, 0.08);
        self.transforms[4] = torso
            * transform(
                Vec3::new(0.28, 0.20, 0.0),
                0.0,
                -swing - gesture * 0.75
                    + if state == AnimState::Sketch {
                        (self.phase * 5.0).sin() * 0.12
                    } else {
                        0.0
                    },
                -0.08,
            );
        self.transforms[5] = transform(Vec3::new(-0.13, 0.40 + bob, 0.0), 0.0, -swing, 0.0);
        self.transforms[6] = transform(Vec3::new(0.13, 0.40 + bob, 0.0), 0.0, swing, 0.0);
        self.transforms[7] = torso
            * transform(
                Vec3::new(0.1, 0.27, -0.16),
                0.0,
                self.hem * 1.3 + cycle * 0.08,
                0.1,
            );
    }
}
