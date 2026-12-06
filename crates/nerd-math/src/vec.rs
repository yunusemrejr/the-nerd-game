//! Small vector types. `Vec*` are f32, `DVec*` are f64 (used for world positions).

use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub, SubAssign};

macro_rules! impl_vec {
    ($name:ident, $t:ty, $n:expr, [$($f:ident),+]) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        #[repr(C)]
        pub struct $name { $(pub $f: $t),+ }

        impl $name {
            /// All components 0.
            pub const ZERO: Self = Self { $($f: 0.0),+ };
            /// All components 1.
            pub const ONE: Self = Self { $($f: 1.0),+ };
            /// Build from components.
            #[inline] pub const fn new($($f: $t),+) -> Self { Self { $($f),+ } }
            /// All components equal to `v`.
            #[inline] pub const fn splat(v: $t) -> Self { Self { $($f: v),+ } }
            /// Components as an array.
            #[inline] pub fn to_array(self) -> [$t; $n] { [$(self.$f),+] }
            /// Dot product.
            #[inline] pub fn dot(self, o: Self) -> $t { 0.0 $(+ self.$f * o.$f)+ }
            /// Squared length.
            #[inline] pub fn length_sq(self) -> $t { self.dot(self) }
            /// Euclidean length.
            #[inline] pub fn length(self) -> $t { self.dot(self).sqrt() }
            /// Unit vector, or zero when the length is (nearly) zero.
            #[inline] pub fn normalized(self) -> Self {
                let l = self.length();
                if l > 1e-12 { self * (1.0 / l) } else { Self::ZERO }
            }
            /// Linear interpolation towards `o`.
            #[inline] pub fn lerp(self, o: Self, t: $t) -> Self { self + (o - self) * t }
            /// Component-wise minimum.
            #[inline] pub fn min(self, o: Self) -> Self { Self { $($f: self.$f.min(o.$f)),+ } }
            /// Component-wise maximum.
            #[inline] pub fn max(self, o: Self) -> Self { Self { $($f: self.$f.max(o.$f)),+ } }
            /// Component-wise absolute value.
            #[inline] pub fn abs(self) -> Self { Self { $($f: self.$f.abs()),+ } }
            /// Component-wise clamp.
            #[inline] pub fn clamp(self, lo: Self, hi: Self) -> Self { self.max(lo).min(hi) }
            /// Distance to `o`.
            #[inline] pub fn distance(self, o: Self) -> $t { (self - o).length() }
            /// True when every component is finite.
            #[inline] pub fn is_finite(self) -> bool { true $(&& self.$f.is_finite())+ }
        }

        impl Add for $name { type Output = Self; #[inline] fn add(self, o: Self) -> Self { Self { $($f: self.$f + o.$f),+ } } }
        impl Sub for $name { type Output = Self; #[inline] fn sub(self, o: Self) -> Self { Self { $($f: self.$f - o.$f),+ } } }
        impl Mul for $name { type Output = Self; #[inline] fn mul(self, o: Self) -> Self { Self { $($f: self.$f * o.$f),+ } } }
        impl Mul<$t> for $name { type Output = Self; #[inline] fn mul(self, s: $t) -> Self { Self { $($f: self.$f * s),+ } } }
        impl Mul<$name> for $t { type Output = $name; #[inline] fn mul(self, v: $name) -> $name { v * self } }
        impl Div<$t> for $name { type Output = Self; #[inline] fn div(self, s: $t) -> Self { Self { $($f: self.$f / s),+ } } }
        impl Neg for $name { type Output = Self; #[inline] fn neg(self) -> Self { Self { $($f: -self.$f),+ } } }
        impl AddAssign for $name { #[inline] fn add_assign(&mut self, o: Self) { $(self.$f += o.$f;)+ } }
        impl SubAssign for $name { #[inline] fn sub_assign(&mut self, o: Self) { $(self.$f -= o.$f;)+ } }
        impl MulAssign<$t> for $name { #[inline] fn mul_assign(&mut self, s: $t) { $(self.$f *= s;)+ } }
    };
}

impl_vec!(Vec2, f32, 2, [x, y]);
impl_vec!(Vec3, f32, 3, [x, y, z]);
impl_vec!(Vec4, f32, 4, [x, y, z, w]);
impl_vec!(DVec2, f64, 2, [x, y]);
impl_vec!(DVec3, f64, 3, [x, y, z]);

impl Vec2 {
    /// Counter-clockwise perpendicular.
    #[inline]
    pub fn perp(self) -> Vec2 {
        Vec2::new(-self.y, self.x)
    }
    /// 2D cross product (z of the 3D cross).
    #[inline]
    pub fn cross(self, o: Vec2) -> f32 {
        self.x * o.y - self.y * o.x
    }
}

impl Vec3 {
    /// +X.
    pub const X: Vec3 = Vec3::new(1.0, 0.0, 0.0);
    /// +Y (up).
    pub const Y: Vec3 = Vec3::new(0.0, 1.0, 0.0);
    /// +Z.
    pub const Z: Vec3 = Vec3::new(0.0, 0.0, 1.0);
    /// Right-handed cross product.
    #[inline]
    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    /// Append a `w` component.
    #[inline]
    pub fn extend(self, w: f32) -> Vec4 {
        Vec4::new(self.x, self.y, self.z, w)
    }
    /// Reflect around a unit normal.
    #[inline]
    pub fn reflect(self, n: Vec3) -> Vec3 {
        self - n * (2.0 * self.dot(n))
    }
    /// Widen to f64.
    #[inline]
    pub fn to_f64(self) -> DVec3 {
        DVec3::new(self.x as f64, self.y as f64, self.z as f64)
    }
}

impl Vec4 {
    /// Drop `w`.
    #[inline]
    pub fn xyz(self) -> Vec3 {
        Vec3::new(self.x, self.y, self.z)
    }
}

impl Vec2 {
    /// Widen to f64.
    #[inline]
    pub fn to_f64(self) -> DVec2 {
        DVec2::new(self.x as f64, self.y as f64)
    }
}

impl DVec2 {
    /// Narrow to f32.
    #[inline]
    pub fn to_f32(self) -> Vec2 {
        Vec2::new(self.x as f32, self.y as f32)
    }
}

impl DVec3 {
    /// Narrow to f32.
    #[inline]
    pub fn to_f32(self) -> Vec3 {
        Vec3::new(self.x as f32, self.y as f32, self.z as f32)
    }
    /// Right-handed cross product.
    #[inline]
    pub fn cross(self, o: DVec3) -> DVec3 {
        DVec3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ops() {
        let a = Vec3::new(1.0, 2.0, 3.0);
        let b = Vec3::new(4.0, 5.0, 6.0);
        assert_eq!(a + b, Vec3::new(5.0, 7.0, 9.0));
        assert_eq!(a.dot(b), 32.0);
        assert_eq!(Vec3::X.cross(Vec3::Y), Vec3::Z);
        assert_eq!((a * 2.0).to_array(), [2.0, 4.0, 6.0]);
        assert!((Vec3::new(3.0, 0.0, 4.0).normalized().length() - 1.0).abs() < 1e-6);
        assert_eq!(Vec3::ZERO.normalized(), Vec3::ZERO);
        assert_eq!(Vec2::new(1.0, 0.0).perp(), Vec2::new(0.0, 1.0));
        assert!(!Vec3::new(f32::NAN, 0.0, 0.0).is_finite());
    }

    #[test]
    fn double_precision_round_trip() {
        let p = DVec3::new(1.0e7 + 0.25, 2.0, -3.0e6);
        assert_eq!(p.to_f32().to_f64().x, 1.0e7 + 0.0);
        assert_eq!(p.x - 1.0e7, 0.25);
    }

    #[test]
    fn reflect_keeps_length() {
        let v = Vec3::new(1.0, -1.0, 0.0);
        let r = v.reflect(Vec3::Y);
        assert_eq!(r, Vec3::new(1.0, 1.0, 0.0));
    }
}
