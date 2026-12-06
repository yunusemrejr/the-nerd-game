//! 4x4 matrix, column-major, WebGL clip space (z in [-1, 1]).

use crate::quat::Quat;
use crate::vec::{Vec3, Vec4};
use std::ops::Mul;

/// Column-major 4x4 matrix: element (row r, column c) is `m[c * 4 + r]`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Mat4 {
    pub m: [f32; 16],
}

impl Default for Mat4 {
    fn default() -> Self {
        Mat4::IDENTITY
    }
}

impl Mat4 {
    /// Identity.
    pub const IDENTITY: Mat4 = Mat4 {
        m: [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    };

    /// Element at `row`, `col`.
    #[inline]
    pub fn at(&self, row: usize, col: usize) -> f32 {
        self.m[col * 4 + row]
    }

    /// Translation matrix.
    pub fn translation(t: Vec3) -> Mat4 {
        let mut r = Mat4::IDENTITY;
        r.m[12] = t.x;
        r.m[13] = t.y;
        r.m[14] = t.z;
        r
    }

    /// Non-uniform scale matrix.
    pub fn scale(s: Vec3) -> Mat4 {
        let mut r = Mat4::IDENTITY;
        r.m[0] = s.x;
        r.m[5] = s.y;
        r.m[10] = s.z;
        r
    }

    /// Rotation about +Y by `a` radians.
    pub fn rotation_y(a: f32) -> Mat4 {
        Quat::from_axis_angle(Vec3::Y, a).to_mat4()
    }

    /// Translation * rotation * scale.
    pub fn from_trs(t: Vec3, q: Quat, s: Vec3) -> Mat4 {
        let mut r = q.to_mat4();
        for (i, k) in [s.x, s.y, s.z].into_iter().enumerate() {
            for j in 0..3 {
                r.m[i * 4 + j] *= k;
            }
        }
        r.m[12] = t.x;
        r.m[13] = t.y;
        r.m[14] = t.z;
        r
    }

    /// Right-handed perspective projection, vertical field of view in radians.
    pub fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
        let f = 1.0 / (fovy * 0.5).tan();
        let nf = 1.0 / (near - far);
        let mut r = Mat4 { m: [0.0; 16] };
        r.m[0] = f / aspect;
        r.m[5] = f;
        r.m[10] = (far + near) * nf;
        r.m[11] = -1.0;
        r.m[14] = 2.0 * far * near * nf;
        r
    }

    /// Orthographic projection.
    pub fn ortho(l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) -> Mat4 {
        let mut o = Mat4::IDENTITY;
        o.m[0] = 2.0 / (r - l);
        o.m[5] = 2.0 / (t - b);
        o.m[10] = -2.0 / (f - n);
        o.m[12] = -(r + l) / (r - l);
        o.m[13] = -(t + b) / (t - b);
        o.m[14] = -(f + n) / (f - n);
        o
    }

    /// View matrix looking from `eye` to `target`.
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
        let f = (target - eye).normalized();
        let mut s = f.cross(up).normalized();
        if s == Vec3::ZERO {
            // `up` parallel to the view direction: pick any perpendicular axis.
            s = f.cross(Vec3::X).normalized();
            if s == Vec3::ZERO {
                s = Vec3::Z;
            }
        }
        let u = s.cross(f);
        Mat4 {
            m: [
                s.x,
                u.x,
                -f.x,
                0.0,
                s.y,
                u.y,
                -f.y,
                0.0,
                s.z,
                u.z,
                -f.z,
                0.0,
                -s.dot(eye),
                -u.dot(eye),
                f.dot(eye),
                1.0,
            ],
        }
    }

    /// Transpose.
    pub fn transpose(&self) -> Mat4 {
        let mut r = Mat4 { m: [0.0; 16] };
        for c in 0..4 {
            for row in 0..4 {
                r.m[row * 4 + c] = self.m[c * 4 + row];
            }
        }
        r
    }

    /// General inverse; `None` when singular.
    pub fn inverse(&self) -> Option<Mat4> {
        let a = &self.m;
        let mut inv = [0.0f32; 16];
        inv[0] = a[5] * a[10] * a[15] - a[5] * a[11] * a[14] - a[9] * a[6] * a[15]
            + a[9] * a[7] * a[14]
            + a[13] * a[6] * a[11]
            - a[13] * a[7] * a[10];
        inv[4] = -a[4] * a[10] * a[15] + a[4] * a[11] * a[14] + a[8] * a[6] * a[15]
            - a[8] * a[7] * a[14]
            - a[12] * a[6] * a[11]
            + a[12] * a[7] * a[10];
        inv[8] = a[4] * a[9] * a[15] - a[4] * a[11] * a[13] - a[8] * a[5] * a[15]
            + a[8] * a[7] * a[13]
            + a[12] * a[5] * a[11]
            - a[12] * a[7] * a[9];
        inv[12] = -a[4] * a[9] * a[14] + a[4] * a[10] * a[13] + a[8] * a[5] * a[14]
            - a[8] * a[6] * a[13]
            - a[12] * a[5] * a[10]
            + a[12] * a[6] * a[9];
        inv[1] = -a[1] * a[10] * a[15] + a[1] * a[11] * a[14] + a[9] * a[2] * a[15]
            - a[9] * a[3] * a[14]
            - a[13] * a[2] * a[11]
            + a[13] * a[3] * a[10];
        inv[5] = a[0] * a[10] * a[15] - a[0] * a[11] * a[14] - a[8] * a[2] * a[15]
            + a[8] * a[3] * a[14]
            + a[12] * a[2] * a[11]
            - a[12] * a[3] * a[10];
        inv[9] = -a[0] * a[9] * a[15] + a[0] * a[11] * a[13] + a[8] * a[1] * a[15]
            - a[8] * a[3] * a[13]
            - a[12] * a[1] * a[11]
            + a[12] * a[3] * a[9];
        inv[13] = a[0] * a[9] * a[14] - a[0] * a[10] * a[13] - a[8] * a[1] * a[14]
            + a[8] * a[2] * a[13]
            + a[12] * a[1] * a[10]
            - a[12] * a[2] * a[9];
        inv[2] = a[1] * a[6] * a[15] - a[1] * a[7] * a[14] - a[5] * a[2] * a[15]
            + a[5] * a[3] * a[14]
            + a[13] * a[2] * a[7]
            - a[13] * a[3] * a[6];
        inv[6] = -a[0] * a[6] * a[15] + a[0] * a[7] * a[14] + a[4] * a[2] * a[15]
            - a[4] * a[3] * a[14]
            - a[12] * a[2] * a[7]
            + a[12] * a[3] * a[6];
        inv[10] = a[0] * a[5] * a[15] - a[0] * a[7] * a[13] - a[4] * a[1] * a[15]
            + a[4] * a[3] * a[13]
            + a[12] * a[1] * a[7]
            - a[12] * a[3] * a[5];
        inv[14] = -a[0] * a[5] * a[14] + a[0] * a[6] * a[13] + a[4] * a[1] * a[14]
            - a[4] * a[2] * a[13]
            - a[12] * a[1] * a[6]
            + a[12] * a[2] * a[5];
        inv[3] = -a[1] * a[6] * a[11] + a[1] * a[7] * a[10] + a[5] * a[2] * a[11]
            - a[5] * a[3] * a[10]
            - a[9] * a[2] * a[7]
            + a[9] * a[3] * a[6];
        inv[7] = a[0] * a[6] * a[11] - a[0] * a[7] * a[10] - a[4] * a[2] * a[11]
            + a[4] * a[3] * a[10]
            + a[8] * a[2] * a[7]
            - a[8] * a[3] * a[6];
        inv[11] = -a[0] * a[5] * a[11] + a[0] * a[7] * a[9] + a[4] * a[1] * a[11]
            - a[4] * a[3] * a[9]
            - a[8] * a[1] * a[7]
            + a[8] * a[3] * a[5];
        inv[15] = a[0] * a[5] * a[10] - a[0] * a[6] * a[9] - a[4] * a[1] * a[10]
            + a[4] * a[2] * a[9]
            + a[8] * a[1] * a[6]
            - a[8] * a[2] * a[5];
        let det = a[0] * inv[0] + a[1] * inv[4] + a[2] * inv[8] + a[3] * inv[12];
        if det.abs() < 1e-20 || !det.is_finite() {
            return None;
        }
        let id = 1.0 / det;
        for v in &mut inv {
            *v *= id;
        }
        Some(Mat4 { m: inv })
    }

    /// Transform a point (w = 1) with perspective divide when the matrix is projective.
    pub fn transform_point(&self, p: Vec3) -> Vec3 {
        let v = *self * p.extend(1.0);
        if v.w != 1.0 && v.w.abs() > 1e-20 {
            v.xyz() * (1.0 / v.w)
        } else {
            v.xyz()
        }
    }

    /// Transform a direction (w = 0).
    pub fn transform_vector(&self, v: Vec3) -> Vec3 {
        (*self * v.extend(0.0)).xyz()
    }

    /// First three rows of the four columns, column-major: the layout of `Instance::m`.
    pub fn to_3x4(&self) -> [f32; 12] {
        let m = &self.m;
        [
            m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10], m[12], m[13], m[14],
        ]
    }
}

impl Mul for Mat4 {
    type Output = Mat4;
    fn mul(self, o: Mat4) -> Mat4 {
        let mut r = [0.0f32; 16];
        for c in 0..4 {
            for row in 0..4 {
                let mut s = 0.0;
                for k in 0..4 {
                    s += self.m[k * 4 + row] * o.m[c * 4 + k];
                }
                r[c * 4 + row] = s;
            }
        }
        Mat4 { m: r }
    }
}

impl Mul<Vec4> for Mat4 {
    type Output = Vec4;
    #[inline]
    fn mul(self, v: Vec4) -> Vec4 {
        let m = &self.m;
        Vec4::new(
            m[0] * v.x + m[4] * v.y + m[8] * v.z + m[12] * v.w,
            m[1] * v.x + m[5] * v.y + m[9] * v.z + m[13] * v.w,
            m[2] * v.x + m[6] * v.y + m[10] * v.z + m[14] * v.w,
            m[3] * v.x + m[7] * v.y + m[11] * v.z + m[15] * v.w,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn inverse_round_trip() {
        let m = Mat4::from_trs(
            Vec3::new(3.0, -2.0, 5.0),
            Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalized(), 0.7),
            Vec3::new(2.0, 1.0, 0.5),
        );
        let i = m.inverse().unwrap();
        let p = Vec3::new(1.0, 2.0, 3.0);
        assert!(close(i.transform_point(m.transform_point(p)), p));
        let id = m * i;
        for (got, want) in id.m.iter().zip(Mat4::IDENTITY.m.iter()) {
            assert!((got - want).abs() < 1e-4);
        }
        assert!(Mat4::scale(Vec3::ZERO).inverse().is_none());
    }

    #[test]
    fn perspective_maps_near_far_to_clip_range() {
        let p = Mat4::perspective(1.0, 1.5, 0.1, 100.0);
        let n = p * Vec4::new(0.0, 0.0, -0.1, 1.0);
        let f = p * Vec4::new(0.0, 0.0, -100.0, 1.0);
        assert!((n.z / n.w + 1.0).abs() < 1e-4);
        assert!((f.z / f.w - 1.0).abs() < 1e-4);
    }

    #[test]
    fn look_at_puts_target_on_negative_z() {
        let v = Mat4::look_at(Vec3::new(0.0, 5.0, 10.0), Vec3::ZERO, Vec3::Y);
        let t = v.transform_point(Vec3::ZERO);
        assert!(t.x.abs() < 1e-5 && t.y.abs() < 1e-5 && t.z < 0.0);
        assert!((t.z + Vec3::new(0.0, 5.0, 10.0).length()).abs() < 1e-4);
        // Degenerate up vector must not produce NaN.
        let d = Mat4::look_at(Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO, Vec3::Y);
        assert!(d.m.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn ortho_maps_box_corners() {
        let o = Mat4::ortho(-2.0, 2.0, -1.0, 1.0, 1.0, 5.0);
        assert!(close(
            o.transform_point(Vec3::new(2.0, 1.0, -5.0)),
            Vec3::new(1.0, 1.0, 1.0)
        ));
        assert!(close(
            o.transform_point(Vec3::new(-2.0, -1.0, -1.0)),
            Vec3::new(-1.0, -1.0, -1.0)
        ));
    }

    #[test]
    fn to_3x4_layout() {
        let m = Mat4::translation(Vec3::new(1.0, 2.0, 3.0));
        let a = m.to_3x4();
        assert_eq!(&a[9..], &[1.0, 2.0, 3.0]);
        assert_eq!(a[0], 1.0);
    }

    #[test]
    fn transpose_twice_is_identity_op() {
        let m = Mat4::from_trs(Vec3::new(1.0, 2.0, 3.0), Quat::IDENTITY, Vec3::ONE);
        assert_eq!(m.transpose().transpose(), m);
    }
}
