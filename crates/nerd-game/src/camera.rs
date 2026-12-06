//! Third-person orbit camera with terrain collision, and the title flyover.

use crate::world::WorldSource;
use nerd_math::{clamp, DVec3, Mat4, Vec3};

/// Smallest clearance between the camera and the ground.
pub const GROUND_CLEARANCE: f32 = 0.5;

/// Orbit camera around a smoothed focus point.
#[derive(Clone, Debug)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    focus: DVec3,
    cur_dist: f32,
    pos: DVec3,
}

impl OrbitCamera {
    /// Camera looking over the shoulder of a player at `target`, facing `yaw`.
    pub fn new(target: DVec3, yaw: f32) -> OrbitCamera {
        OrbitCamera {
            yaw,
            pitch: 0.35,
            dist: 5.5,
            focus: target,
            cur_dist: 5.5,
            pos: target,
        }
    }

    /// World position of the eye.
    pub fn position(&self) -> DVec3 {
        self.pos
    }

    /// Unit forward vector in the horizontal plane.
    pub fn forward_flat(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos())
    }

    /// View matrix with rotation only (the world is shifted by the camera position instead).
    pub fn view_rotation(&self) -> Mat4 {
        let to = (self.focus - self.pos).to_f32();
        Mat4::look_at(
            Vec3::ZERO,
            if to.length() > 1e-4 {
                to
            } else {
                self.forward_flat()
            },
            Vec3::Y,
        )
    }

    /// Jump to `target` without smoothing.
    pub fn snap(&mut self, target: DVec3, world: &dyn WorldSource) {
        self.focus = target;
        self.cur_dist = self.dist;
        self.place(world, f32::MAX);
    }

    /// Orbit by look deltas (radians), zoom by `zoom` steps, follow `target`, then resolve terrain collision.
    pub fn update(
        &mut self,
        dt: f32,
        target: DVec3,
        look: (f32, f32),
        zoom: f32,
        world: &dyn WorldSource,
    ) {
        self.yaw = (self.yaw + look.0) % std::f32::consts::TAU;
        self.pitch = clamp(self.pitch + look.1, -0.15, 1.35);
        self.dist = clamp(self.dist * (1.0 + zoom * 0.08), 2.5, 14.0);
        let k = 1.0 - (-14.0 * dt).exp();
        self.focus = self.focus + (target - self.focus) * k as f64;
        self.place(world, dt);
    }

    fn place(&mut self, world: &dyn WorldSource, dt: f32) {
        let dir = Vec3::new(
            -self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        );
        // March from the focus towards the camera; the first sample inside the ground pulls the camera in.
        let mut allowed = self.dist;
        let mut t = 0.4;
        while t <= self.dist {
            let p = self.focus + dir.to_f64() * t as f64;
            if (p.y as f32) < world.height_at(p.x, p.z) + GROUND_CLEARANCE {
                allowed = (t - 0.4).max(0.8);
                break;
            }
            t += 0.4;
        }
        // Walls and buildings pull the camera in too, using the same collision as the player.
        let wanted = self.focus + dir.to_f64() * allowed as f64;
        let clear = world.clear_distance(self.focus, wanted) as f32;
        if clear < allowed {
            allowed = (clear - 0.1).max(0.8);
        }
        // Pull in at once, ease back out.
        self.cur_dist = if allowed < self.cur_dist || dt == f32::MAX {
            allowed
        } else {
            self.cur_dist + (allowed - self.cur_dist) * (1.0 - (-3.0 * dt).exp())
        };
        let mut p = self.focus + dir.to_f64() * self.cur_dist as f64;
        let floor = world.height_at(p.x, p.z) as f64 + GROUND_CLEARANCE as f64;
        if p.y < floor {
            p.y = floor;
        }
        self.pos = p;
    }

    /// Title flyover: a slow circle around `centre` at `radius`, always above the terrain.
    pub fn flyover(&mut self, time: f64, centre: DVec3, radius: f64, world: &dyn WorldSource) {
        let a = time * 0.035;
        let x = centre.x + a.cos() * radius;
        let z = centre.z + a.sin() * radius;
        let y = (world.height_at(x, z) as f64 + 55.0).max(centre.y + 40.0);
        self.focus = DVec3::new(centre.x, centre.y + 20.0, centre.z);
        self.pos = DVec3::new(x, y, z);
        let d = self.focus - self.pos;
        self.yaw = (d.x.atan2(-d.z)) as f32;
    }
}
