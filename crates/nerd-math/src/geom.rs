//! Axis-aligned boxes, rays and view frusta.

use crate::mat::Mat4;
use crate::vec::{Vec3, Vec4};

/// Axis-aligned bounding box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    /// An empty box that any point extends.
    pub const EMPTY: Aabb = Aabb {
        min: Vec3::splat(f32::MAX),
        max: Vec3::splat(f32::MIN),
    };

    /// Box from two corners (order irrelevant).
    pub fn new(a: Vec3, b: Vec3) -> Aabb {
        Aabb {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// Box from centre and half-extents.
    pub fn from_center(c: Vec3, half: Vec3) -> Aabb {
        Aabb {
            min: c - half,
            max: c + half,
        }
    }

    /// True for a box that contains no point.
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y || self.min.z > self.max.z
    }

    /// Grow to include `p`.
    pub fn expand(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    /// Smallest box containing both.
    pub fn union(self, o: Aabb) -> Aabb {
        Aabb {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }

    /// Centre point.
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// Half-extents.
    pub fn half_extents(&self) -> Vec3 {
        (self.max - self.min) * 0.5
    }

    /// Point containment (borders inclusive).
    pub fn contains(&self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    /// Box overlap (touching counts).
    pub fn intersects(&self, o: &Aabb) -> bool {
        self.min.x <= o.max.x
            && self.max.x >= o.min.x
            && self.min.y <= o.max.y
            && self.max.y >= o.min.y
            && self.min.z <= o.max.z
            && self.max.z >= o.min.z
    }

    /// Bounds of this box after an affine transform.
    pub fn transformed(&self, m: &Mat4) -> Aabb {
        let c = m.transform_point(self.center());
        let h = self.half_extents();
        let ex = |row: usize| {
            m.at(row, 0).abs() * h.x + m.at(row, 1).abs() * h.y + m.at(row, 2).abs() * h.z
        };
        Aabb::from_center(c, Vec3::new(ex(0), ex(1), ex(2)))
    }

    /// Distance from `p` to the box (0 inside).
    pub fn distance_to(&self, p: Vec3) -> f32 {
        let d = (self.min - p).max(p - self.max).max(Vec3::ZERO);
        d.length()
    }
}

/// Half-line `origin + t * dir`, `t >= 0`.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    /// Ray with a normalised direction.
    pub fn new(origin: Vec3, dir: Vec3) -> Ray {
        Ray {
            origin,
            dir: dir.normalized(),
        }
    }

    /// Point at distance `t`.
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }

    /// Entry distance into `b` (0 when starting inside), or `None`.
    pub fn intersect_aabb(&self, b: &Aabb) -> Option<f32> {
        let (mut t0, mut t1) = (0.0f32, f32::MAX);
        let o = self.origin.to_array();
        let d = self.dir.to_array();
        let (lo, hi) = (b.min.to_array(), b.max.to_array());
        for i in 0..3 {
            if d[i].abs() < 1e-12 {
                if o[i] < lo[i] || o[i] > hi[i] {
                    return None;
                }
            } else {
                let inv = 1.0 / d[i];
                let (mut a, mut c) = ((lo[i] - o[i]) * inv, (hi[i] - o[i]) * inv);
                if a > c {
                    std::mem::swap(&mut a, &mut c);
                }
                t0 = t0.max(a);
                t1 = t1.min(c);
                if t0 > t1 {
                    return None;
                }
            }
        }
        Some(t0)
    }

    /// Nearest non-negative hit distance on a sphere.
    pub fn intersect_sphere(&self, c: Vec3, r: f32) -> Option<f32> {
        let oc = self.origin - c;
        let b = oc.dot(self.dir);
        let disc = b * b - (oc.dot(oc) - r * r);
        if disc < 0.0 {
            return None;
        }
        let s = disc.sqrt();
        let t = -b - s;
        if t >= 0.0 {
            Some(t)
        } else if -b + s >= 0.0 {
            Some(0.0)
        } else {
            None
        }
    }

    /// Hit distance on the plane `dot(n, p) = d` (n need not be unit), or `None` if parallel or behind.
    pub fn intersect_plane(&self, n: Vec3, d: f32) -> Option<f32> {
        let den = n.dot(self.dir);
        if den.abs() < 1e-9 {
            return None;
        }
        let t = (d - n.dot(self.origin)) / den;
        (t >= 0.0).then_some(t)
    }
}

/// Six clip planes `(nx, ny, nz, d)` with inside where `dot(n, p) + d >= 0`.
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    pub planes: [Vec4; 6],
}

impl Frustum {
    /// Extract planes from a view-projection matrix (WebGL clip space, z in [-1, 1]).
    pub fn from_view_proj(vp: &Mat4) -> Frustum {
        let row = |r: usize| Vec4::new(vp.at(r, 0), vp.at(r, 1), vp.at(r, 2), vp.at(r, 3));
        let (r0, r1, r2, r3) = (row(0), row(1), row(2), row(3));
        let raw = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 + r2, r3 - r2];
        let mut planes = raw;
        for p in &mut planes {
            let l = p.xyz().length();
            if l > 1e-12 {
                *p *= 1.0 / l;
            }
        }
        Frustum { planes }
    }

    /// False only when the box is entirely outside one plane (conservative).
    pub fn intersects_aabb(&self, b: &Aabb) -> bool {
        for p in &self.planes {
            let v = Vec3::new(
                if p.x >= 0.0 { b.max.x } else { b.min.x },
                if p.y >= 0.0 { b.max.y } else { b.min.y },
                if p.z >= 0.0 { b.max.z } else { b.min.z },
            );
            if p.xyz().dot(v) + p.w < 0.0 {
                return false;
            }
        }
        true
    }

    /// False only when the sphere is entirely outside one plane (conservative).
    pub fn intersects_sphere(&self, c: Vec3, r: f32) -> bool {
        self.planes.iter().all(|p| p.xyz().dot(c) + p.w >= -r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aabb_basics() {
        let mut b = Aabb::EMPTY;
        assert!(b.is_empty());
        b.expand(Vec3::new(1.0, 2.0, 3.0));
        b.expand(Vec3::new(-1.0, 0.0, 5.0));
        assert_eq!(b.center(), Vec3::new(0.0, 1.0, 4.0));
        assert!(b.contains(Vec3::new(0.0, 1.0, 4.0)));
        assert!(!b.contains(Vec3::new(2.0, 1.0, 4.0)));
        assert!(b.intersects(&Aabb::new(Vec3::new(0.5, 1.0, 4.0), Vec3::splat(9.0))));
        assert!(!b.intersects(&Aabb::new(Vec3::splat(10.0), Vec3::splat(11.0))));
        assert_eq!(b.distance_to(b.center()), 0.0);
        assert!((b.distance_to(Vec3::new(3.0, 1.0, 4.0)) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn transformed_box_bounds_rotated_corners() {
        let b = Aabb::from_center(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0));
        let m = Mat4::rotation_y(std::f32::consts::FRAC_PI_4);
        let t = b.transformed(&m);
        assert!((t.max.x - std::f32::consts::SQRT_2).abs() < 1e-5);
        assert!((t.max.y - 1.0).abs() < 1e-5);
    }

    #[test]
    fn ray_tests() {
        let b = Aabb::from_center(Vec3::new(0.0, 0.0, -5.0), Vec3::ONE);
        let r = Ray::new(Vec3::ZERO, -Vec3::Z);
        assert!((r.intersect_aabb(&b).unwrap() - 4.0).abs() < 1e-5);
        assert!(Ray::new(Vec3::ZERO, Vec3::Z).intersect_aabb(&b).is_none());
        assert!(Ray::new(Vec3::new(5.0, 0.0, 0.0), -Vec3::Z)
            .intersect_aabb(&b)
            .is_none());
        assert_eq!(
            Ray::new(Vec3::new(0.0, 0.0, -5.0), Vec3::X).intersect_aabb(&b),
            Some(0.0)
        );
        assert!((r.intersect_sphere(Vec3::new(0.0, 0.0, -5.0), 1.0).unwrap() - 4.0).abs() < 1e-5);
        assert!(r.intersect_sphere(Vec3::new(0.0, 3.0, -5.0), 1.0).is_none());
        let g = Ray::new(Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, -1.0, 0.0));
        assert_eq!(g.intersect_plane(Vec3::Y, 0.0), Some(2.0));
        assert!(Ray::new(Vec3::new(0.0, 2.0, 0.0), Vec3::X)
            .intersect_plane(Vec3::Y, 0.0)
            .is_none());
    }

    #[test]
    fn frustum_culls_behind_and_beside() {
        let proj = Mat4::perspective(1.0, 1.0, 0.1, 100.0);
        let view = Mat4::look_at(Vec3::ZERO, -Vec3::Z, Vec3::Y);
        let f = Frustum::from_view_proj(&(proj * view));
        let at = |c: Vec3| Aabb::from_center(c, Vec3::splat(0.5));
        assert!(f.intersects_aabb(&at(Vec3::new(0.0, 0.0, -10.0))));
        assert!(!f.intersects_aabb(&at(Vec3::new(0.0, 0.0, 10.0))));
        assert!(!f.intersects_aabb(&at(Vec3::new(50.0, 0.0, -10.0))));
        assert!(!f.intersects_aabb(&at(Vec3::new(0.0, 0.0, -200.0))));
        assert!(f.intersects_sphere(Vec3::new(0.0, 0.0, -10.0), 1.0));
        assert!(!f.intersects_sphere(Vec3::new(0.0, 0.0, 10.0), 1.0));
        assert!(f.intersects_sphere(Vec3::new(6.0, 0.0, -10.0), 2.0));
    }
}
