//! Player controller: acceleration-based walking, running, jumping, slope limits, terrain following.

use crate::world::{Surface, WorldSource};
use nerd_math::{DVec3, Vec2};

const WALK: f32 = 3.2;
const RUN: f32 = 6.5;
const GRAVITY: f32 = 22.0;
const JUMP_SPEED: f32 = 6.8;
/// Steepest slope that can be climbed (tangent of 45 degrees).
const CLIMB_TAN: f32 = 1.0;
/// Slope tangent above which the player slides down (about 55 degrees).
const SLIDE_TAN: f32 = 1.43;
const STRIDE: f32 = 1.6;

/// Events produced by one update, consumed by the audio bridge.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerEvents {
    pub step: bool,
    pub landed: bool,
}

/// The controlled character.
#[derive(Clone, Debug)]
pub struct Player {
    pub pos: DVec3,
    vel: Vec2,
    vy: f32,
    pub heading: f32,
    pub grounded: bool,
    pub sliding: bool,
    pub phase: f32,
    pub speed: f32,
    pub surface: Surface,
}

fn approach(v: f32, target: f32, step: f32) -> f32 {
    if v < target {
        (v + step).min(target)
    } else {
        (v - step).max(target)
    }
}

impl Player {
    /// Stand at `(x, z)` on the ground, facing `heading`.
    pub fn new(x: f64, z: f64, heading: f32, world: &dyn WorldSource) -> Player {
        Player {
            pos: DVec3::new(x, world.height_at(x, z) as f64, z),
            vel: Vec2::ZERO,
            vy: 0.0,
            heading,
            grounded: true,
            sliding: false,
            phase: 0.0,
            speed: 0.0,
            surface: world.surface_at(x, z),
        }
    }

    /// Ground gradient `(dh/dx, dh/dz)` by central differences.
    fn gradient(world: &dyn WorldSource, x: f64, z: f64) -> Vec2 {
        let e = 0.6;
        Vec2::new(
            (world.height_at(x + e, z) - world.height_at(x - e, z)) / (2.0 * e as f32),
            (world.height_at(x, z + e) - world.height_at(x, z - e)) / (2.0 * e as f32),
        )
    }

    /// Advance one step. `fwd`/`strafe` are intents in `[-1, 1]` relative to the camera whose flat heading is `cam_yaw`.
    pub fn update(
        &mut self,
        dt: f32,
        (fwd, strafe): (f32, f32),
        cam_yaw: f32,
        run: bool,
        jump: bool,
        world: &dyn WorldSource,
    ) -> PlayerEvents {
        let mut ev = PlayerEvents::default();
        let (sy, cy) = cam_yaw.sin_cos();
        let wish = Vec2::new(sy * fwd + cy * strafe, -cy * fwd + sy * strafe);
        let top = if run { RUN } else { WALK };
        let target = wish * top;
        let g = Self::gradient(world, self.pos.x, self.pos.z);
        let tan_slope = g.length();
        self.sliding = self.grounded && tan_slope > SLIDE_TAN;

        // Accelerate towards the wish velocity; braking is a little quicker than starting.
        let accel = if target.length_sq() > 0.0 { 24.0 } else { 30.0 } * dt;
        let air = if self.grounded { 1.0 } else { 0.35 };
        self.vel.x = approach(self.vel.x, target.x, accel * air);
        self.vel.y = approach(self.vel.y, target.y, accel * air);

        if self.grounded && tan_slope > CLIMB_TAN {
            // Too steep to climb: remove the uphill part of the velocity.
            let up = g.normalized();
            let into = self.vel.dot(up);
            if into > 0.0 {
                self.vel -= up * into;
            }
            if self.sliding {
                let slide = (-up)
                    * (GRAVITY * 0.45 * (tan_slope / (1.0 + tan_slope * tan_slope).sqrt()) * dt);
                self.vel += slide;
                let sp = self.vel.length();
                if sp > 9.0 {
                    self.vel *= 9.0 / sp;
                }
            }
        }

        self.pos.x += (self.vel.x * dt) as f64;
        self.pos.z += (self.vel.y * dt) as f64;
        self.speed = self.vel.length();

        let ground = world.height_at(self.pos.x, self.pos.z);
        let was_grounded = self.grounded;
        if self.grounded {
            let y = self.pos.y as f32;
            if ground < y - 0.5 {
                self.grounded = false;
                self.vy = 0.0;
            } else {
                // Smooth small steps so faceted terrain does not jitter the character.
                // Never lag far below the surface when climbing: feet may sink a few cm into snow, no more.
                let ny = (y + (ground - y) * (1.0 - (-28.0 * dt).exp())).max(ground - 0.03);
                self.pos.y = ny as f64;
                if jump {
                    self.vy = JUMP_SPEED;
                    self.grounded = false;
                }
            }
        }
        if !self.grounded {
            self.vy -= GRAVITY * dt;
            self.pos.y += (self.vy * dt) as f64;
            if self.pos.y as f32 <= ground && self.vy <= 0.0 {
                self.pos.y = ground as f64;
                self.grounded = true;
                self.vy = 0.0;
                ev.landed = !was_grounded;
            }
        }

        if self.speed > 0.25 {
            let want = self.vel.x.atan2(-self.vel.y);
            let mut d = want - self.heading;
            d = (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            self.heading += d * (1.0 - (-14.0 * dt).exp());
        }
        if self.grounded && self.speed > 0.25 {
            let before = (self.phase * 2.0).floor();
            self.phase += self.speed * dt / STRIDE;
            ev.step = (self.phase * 2.0).floor() > before;
        }
        self.surface = world.surface_at(self.pos.x, self.pos.z);
        self.heading = (self.heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        ev
    }
}
