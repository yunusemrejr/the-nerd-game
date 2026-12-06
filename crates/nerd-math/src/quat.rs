//! Unit quaternion rotations.

use crate::mat::Mat4;
use crate::vec::Vec3;
use std::ops::Mul;

/// Quaternion `(x, y, z, w)`; rotations are kept normalised.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Quat::IDENTITY
    }
}

impl Quat {
    /// No rotation.
    pub const IDENTITY: Quat = Quat {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    /// Rotation by `angle` radians about `axis` (need not be normalised).
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Quat {
        let a = axis.normalized();
        let (s, c) = (angle * 0.5).sin_cos();
        Quat {
            x: a.x * s,
            y: a.y * s,
            z: a.z * s,
            w: c,
        }
    }

    /// Yaw about Y, pitch about X, roll about Z, composed as `yaw * pitch * roll` (roll is applied to a vector first).
    pub fn from_euler(yaw: f32, pitch: f32, roll: f32) -> Quat {
        Quat::from_axis_angle(Vec3::Y, yaw)
            * Quat::from_axis_angle(Vec3::X, pitch)
            * Quat::from_axis_angle(Vec3::Z, roll)
    }

    /// Dot product of the four components.
    #[inline]
    pub fn dot(self, o: Quat) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z + self.w * o.w
    }

    /// Scaled to unit length; identity when degenerate.
    pub fn normalized(self) -> Quat {
        let l = self.dot(self).sqrt();
        if l > 1e-12 {
            let i = 1.0 / l;
            Quat {
                x: self.x * i,
                y: self.y * i,
                z: self.z * i,
                w: self.w * i,
            }
        } else {
            Quat::IDENTITY
        }
    }

    /// Inverse rotation (conjugate of a unit quaternion).
    pub fn conjugate(self) -> Quat {
        Quat {
            x: -self.x,
            y: -self.y,
            z: -self.z,
            w: self.w,
        }
    }

    /// Spherical interpolation along the shortest arc.
    pub fn slerp(self, mut o: Quat, t: f32) -> Quat {
        let mut d = self.dot(o);
        if d < 0.0 {
            o = Quat {
                x: -o.x,
                y: -o.y,
                z: -o.z,
                w: -o.w,
            };
            d = -d;
        }
        if d > 0.9995 {
            // Nearly parallel: lerp avoids dividing by sin(~0).
            return Quat {
                x: self.x + (o.x - self.x) * t,
                y: self.y + (o.y - self.y) * t,
                z: self.z + (o.z - self.z) * t,
                w: self.w + (o.w - self.w) * t,
            }
            .normalized();
        }
        let th = d.min(1.0).acos();
        let s = th.sin();
        let a = ((1.0 - t) * th).sin() / s;
        let b = (t * th).sin() / s;
        Quat {
            x: self.x * a + o.x * b,
            y: self.y * a + o.y * b,
            z: self.z * a + o.z * b,
            w: self.w * a + o.w * b,
        }
    }

    /// Rotate a vector.
    pub fn rotate(self, v: Vec3) -> Vec3 {
        let q = Vec3::new(self.x, self.y, self.z);
        let t = q.cross(v) * 2.0;
        v + t * self.w + q.cross(t)
    }

    /// Rotation matrix (no translation).
    pub fn to_mat4(self) -> Mat4 {
        let Quat { x, y, z, w } = self;
        let (x2, y2, z2) = (x + x, y + y, z + z);
        let (xx, xy, xz) = (x * x2, x * y2, x * z2);
        let (yy, yz, zz) = (y * y2, y * z2, z * z2);
        let (wx, wy, wz) = (w * x2, w * y2, w * z2);
        Mat4 {
            m: [
                1.0 - (yy + zz),
                xy + wz,
                xz - wy,
                0.0,
                xy - wz,
                1.0 - (xx + zz),
                yz + wx,
                0.0,
                xz + wy,
                yz - wx,
                1.0 - (xx + yy),
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
            ],
        }
    }
}

impl Mul for Quat {
    type Output = Quat;
    /// Hamilton product: `(a * b).rotate(v) == a.rotate(b.rotate(v))`.
    fn mul(self, o: Quat) -> Quat {
        Quat {
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            z: self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn axis_angle_quarter_turn() {
        let q = Quat::from_axis_angle(Vec3::Y, std::f32::consts::FRAC_PI_2);
        assert!(close(q.rotate(Vec3::X), Vec3::new(0.0, 0.0, -1.0)));
        assert!(close(
            q.to_mat4().transform_vector(Vec3::X),
            q.rotate(Vec3::X)
        ));
    }

    #[test]
    fn product_composes_rotations() {
        let a = Quat::from_axis_angle(Vec3::Y, 0.4);
        let b = Quat::from_axis_angle(Vec3::X, -0.9);
        let v = Vec3::new(0.3, 0.5, -0.7);
        assert!(close((a * b).rotate(v), a.rotate(b.rotate(v))));
        assert!(close(a.conjugate().rotate(a.rotate(v)), v));
    }

    #[test]
    fn slerp_hits_ends_and_midpoint() {
        let a = Quat::IDENTITY;
        let b = Quat::from_axis_angle(Vec3::Y, 1.0);
        assert!(close(a.slerp(b, 0.0).rotate(Vec3::X), Vec3::X));
        assert!(close(a.slerp(b, 1.0).rotate(Vec3::X), b.rotate(Vec3::X)));
        let mid = Quat::from_axis_angle(Vec3::Y, 0.5);
        assert!(close(a.slerp(b, 0.5).rotate(Vec3::X), mid.rotate(Vec3::X)));
        // Shortest arc across the double cover.
        let neg = Quat {
            x: -b.x,
            y: -b.y,
            z: -b.z,
            w: -b.w,
        };
        assert!(close(
            a.slerp(neg, 0.5).rotate(Vec3::X),
            mid.rotate(Vec3::X)
        ));
    }

    #[test]
    fn euler_yaw_only_matches_axis_angle() {
        let q = Quat::from_euler(0.8, 0.0, 0.0);
        assert!(close(
            q.rotate(Vec3::X),
            Quat::from_axis_angle(Vec3::Y, 0.8).rotate(Vec3::X)
        ));
    }
}
