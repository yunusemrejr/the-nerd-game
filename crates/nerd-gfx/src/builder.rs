//! Procedural mesh construction. Every face gets its own vertices (flat shading, per-face colour).

use crate::mesh::{material, MeshData, Vertex};
use crate::triangulate::triangulate;
use nerd_math::{smoothstep, Aabb, Mat4, Pcg32, Vec2, Vec3};
use std::ops::Range;

/// Surface attributes applied to the faces emitted next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// sRGB colour.
    pub color: [u8; 3],
    /// Material id (see [`material`]).
    pub material: u8,
    /// Emissive amount 0..255.
    pub emissive: u8,
    /// Per-face brightness variation, as a fraction (0.05 = plus or minus 5 percent).
    pub jitter: f32,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            color: [200, 200, 200],
            material: material::MATTE,
            emissive: 0,
            jitter: 0.0,
        }
    }
}

/// Parameters of [`MeshBuilder::bake_ao`].
#[derive(Clone, Copy, Debug)]
pub struct AoParams {
    /// World y of the ground plane.
    pub ground_y: f32,
    /// Height above the ground over which contact darkening fades out.
    pub ground_height: f32,
    /// Darkening at the ground, 0..1.
    pub ground_strength: f32,
    /// Distance from an occluder box within which it darkens a vertex.
    pub occluder_radius: f32,
    /// Darkening right next to an occluder, 0..1.
    pub occluder_strength: f32,
}

impl Default for AoParams {
    fn default() -> Self {
        AoParams {
            ground_y: 0.0,
            ground_height: 1.2,
            ground_strength: 0.35,
            occluder_radius: 1.0,
            occluder_strength: 0.35,
        }
    }
}

/// Accumulates faces into a [`MeshData`]. Positions are passed through the current transform.
pub struct MeshBuilder {
    verts: Vec<Vertex>,
    indices: Vec<u32>,
    /// Attributes for the next faces; change freely between primitives.
    pub style: Style,
    rng: Pcg32,
    xf: Mat4,
    mirrored: bool,
    identity: bool,
    scratch: Vec<Vec3>,
}

impl Default for MeshBuilder {
    fn default() -> Self {
        MeshBuilder::new()
    }
}

impl MeshBuilder {
    /// Empty builder with jitter seed 0.
    pub fn new() -> MeshBuilder {
        MeshBuilder::with_seed(0)
    }

    /// Empty builder; `seed` drives the per-face colour jitter.
    pub fn with_seed(seed: u64) -> MeshBuilder {
        MeshBuilder {
            verts: Vec::new(),
            indices: Vec::new(),
            style: Style::default(),
            rng: Pcg32::from_seed(seed),
            xf: Mat4::IDENTITY,
            mirrored: false,
            identity: true,
            scratch: Vec::with_capacity(8),
        }
    }

    /// Set the colour from `0xRRGGBB`.
    pub fn color(&mut self, hex: u32) -> &mut Self {
        self.style.color = [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8];
        self
    }

    /// Set the colour from sRGB bytes.
    pub fn rgb(&mut self, rgb: [u8; 3]) -> &mut Self {
        self.style.color = rgb;
        self
    }

    /// Set the material id.
    pub fn material(&mut self, id: u8) -> &mut Self {
        self.style.material = id;
        self
    }

    /// Set the emissive amount.
    pub fn emissive(&mut self, e: u8) -> &mut Self {
        self.style.emissive = e;
        self
    }

    /// Set the per-face brightness jitter.
    pub fn jitter(&mut self, amount: f32) -> &mut Self {
        self.style.jitter = amount;
        self
    }

    /// Number of vertices so far; use as a range mark for the `*_range` methods.
    pub fn vertex_count(&self) -> usize {
        self.verts.len()
    }

    /// Number of triangles so far.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Bounds of everything built so far.
    pub fn bounds(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        for v in &self.verts {
            b.expand(v.position());
        }
        b
    }

    /// Finish and take the mesh.
    pub fn finish(self) -> MeshData {
        MeshData {
            verts: self.verts,
            indices: self.indices,
        }
    }

    /// Replace the transform applied to later primitives (identity by default).
    pub fn set_transform(&mut self, m: Mat4) {
        self.mirrored = det3(&m) < 0.0;
        self.identity = m == Mat4::IDENTITY;
        self.xf = m;
    }

    /// Run `f` with `m` composed onto the current transform, then restore it.
    pub fn with_transform<R>(&mut self, m: &Mat4, f: impl FnOnce(&mut Self) -> R) -> R {
        let prev = self.xf;
        self.set_transform(prev * *m);
        let r = f(self);
        self.set_transform(prev);
        r
    }

    /// Run `f` with the style saved and restored around it.
    pub fn with_style<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let prev = self.style;
        let r = f(self);
        self.style = prev;
        r
    }

    /// One convex planar polygon, counter-clockwise seen from outside; degenerate polygons are skipped.
    pub fn add_polygon(&mut self, pts: &[Vec3]) {
        if pts.len() < 3 {
            return;
        }
        let mut s = std::mem::take(&mut self.scratch);
        s.clear();
        for &p in pts {
            let w = if self.identity {
                p
            } else {
                self.xf.transform_point(p)
            };
            // Drop repeated points (cone tips, lathe poles) so they cannot corrupt the normal.
            if !matches!(s.last(), Some(&l) if l == w) {
                s.push(w);
            }
        }
        if s.len() > 1 && s[0] == s[s.len() - 1] {
            s.pop();
        }
        if s.len() >= 3 {
            if self.mirrored {
                s.reverse();
            }
            self.emit(&s);
        }
        self.scratch = s;
    }

    fn emit(&mut self, pts: &[Vec3]) {
        // Newell's method: exact for any planar polygon, no need to pick a good vertex triple.
        let mut n = Vec3::ZERO;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            n += a.cross(b);
        }
        let n = n.normalized();
        if n == Vec3::ZERO {
            return;
        }
        let st = self.style;
        let mut rgb = st.color;
        if st.jitter > 0.0 {
            let k = 1.0 + (self.rng.next_f32() * 2.0 - 1.0) * st.jitter;
            for c in &mut rgb {
                *c = (*c as f32 * k).clamp(0.0, 255.0).round() as u8;
            }
        }
        let base = self.verts.len() as u32;
        for &p in pts {
            self.verts
                .push(Vertex::new(p, n, st.material, rgb, st.emissive));
        }
        for i in 1..pts.len() as u32 - 1 {
            self.indices
                .extend_from_slice(&[base, base + i, base + i + 1]);
        }
    }

    /// One triangle, counter-clockwise from outside.
    pub fn add_triangle(&mut self, a: Vec3, b: Vec3, c: Vec3) {
        self.add_polygon(&[a, b, c]);
    }

    /// One planar quad, counter-clockwise from outside.
    pub fn add_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
        self.add_polygon(&[a, b, c, d]);
    }

    /// Axis-aligned box between two corners.
    pub fn add_box(&mut self, min: Vec3, max: Vec3) {
        let (a, b) = (min.min(max), min.max(max));
        let p = |x: bool, y: bool, z: bool| {
            Vec3::new(
                if x { b.x } else { a.x },
                if y { b.y } else { a.y },
                if z { b.z } else { a.z },
            )
        };
        self.add_quad(
            p(true, false, false),
            p(true, true, false),
            p(true, true, true),
            p(true, false, true),
        ); // +x
        self.add_quad(
            p(false, false, false),
            p(false, false, true),
            p(false, true, true),
            p(false, true, false),
        ); // -x
        self.add_quad(
            p(false, true, false),
            p(false, true, true),
            p(true, true, true),
            p(true, true, false),
        ); // +y
        self.add_quad(
            p(false, false, true),
            p(false, false, false),
            p(true, false, false),
            p(true, false, true),
        ); // -y
        self.add_quad(
            p(true, false, true),
            p(true, true, true),
            p(false, true, true),
            p(false, false, true),
        ); // +z
        self.add_quad(
            p(false, false, false),
            p(false, true, false),
            p(true, true, false),
            p(true, false, false),
        ); // -z
    }

    /// Box from centre and half extents.
    pub fn add_box_center(&mut self, center: Vec3, half: Vec3) {
        self.add_box(center - half, center + half);
    }

    /// Surface of revolution about +Y. `profile` is `(radius, y)` listed bottom to top for outward faces;
    /// a radius of 0 closes the end. `sides` is clamped to at least 3.
    pub fn add_lathe(&mut self, profile: &[Vec2], sides: u32) {
        let sides = sides.max(3);
        let ring = |r: f32, y: f32, k: u32| {
            // -sin keeps faces counter-clockwise from outside when the profile rises.
            let t = k as f32 / sides as f32 * std::f32::consts::TAU;
            Vec3::new(r * t.cos(), y, -r * t.sin())
        };
        for w in profile.windows(2) {
            let (p, q) = (w[0], w[1]);
            for k in 0..sides {
                let k1 = (k + 1) % sides;
                self.add_quad(
                    ring(p.x, p.y, k),
                    ring(p.x, p.y, k1),
                    ring(q.x, q.y, k1),
                    ring(q.x, q.y, k),
                );
            }
        }
    }

    /// Cylinder or frustum standing on `base` with its axis along +Y.
    pub fn add_cylinder(
        &mut self,
        base: Vec3,
        height: f32,
        r_bottom: f32,
        r_top: f32,
        sides: u32,
        caps: bool,
    ) {
        let mut prof = [Vec2::ZERO; 4];
        let mut n = 0;
        if caps {
            prof[n] = Vec2::new(0.0, 0.0);
            n += 1;
        }
        prof[n] = Vec2::new(r_bottom, 0.0);
        prof[n + 1] = Vec2::new(r_top, height);
        n += 2;
        if caps {
            prof[n] = Vec2::new(0.0, height);
            n += 1;
        }
        self.with_transform(&Mat4::translation(base), |b| b.add_lathe(&prof[..n], sides));
    }

    /// Cone standing on `base`, apex up.
    pub fn add_cone(&mut self, base: Vec3, height: f32, radius: f32, sides: u32, cap: bool) {
        self.add_cylinder(base, height, radius, 0.0, sides, cap);
    }

    /// Faceted sphere from an icosahedron split `subdivisions` times (clamped to 5): 20 * 4^n triangles.
    pub fn add_icosphere(&mut self, center: Vec3, radius: f32, subdivisions: u32) {
        let t = (1.0 + 5.0f32.sqrt()) * 0.5;
        let raw = [
            (-1.0, t, 0.0),
            (1.0, t, 0.0),
            (-1.0, -t, 0.0),
            (1.0, -t, 0.0),
            (0.0, -1.0, t),
            (0.0, 1.0, t),
            (0.0, -1.0, -t),
            (0.0, 1.0, -t),
            (t, 0.0, -1.0),
            (t, 0.0, 1.0),
            (-t, 0.0, -1.0),
            (-t, 0.0, 1.0),
        ];
        let v: Vec<Vec3> = raw
            .iter()
            .map(|&(x, y, z)| Vec3::new(x, y, z).normalized())
            .collect();
        let faces: [[usize; 3]; 20] = [
            [0, 11, 5],
            [0, 5, 1],
            [0, 1, 7],
            [0, 7, 10],
            [0, 10, 11],
            [1, 5, 9],
            [5, 11, 4],
            [11, 10, 2],
            [10, 7, 6],
            [7, 1, 8],
            [3, 9, 4],
            [3, 4, 2],
            [3, 2, 6],
            [3, 6, 8],
            [3, 8, 9],
            [4, 9, 5],
            [2, 4, 11],
            [6, 2, 10],
            [8, 6, 7],
            [9, 8, 1],
        ];
        let mut tris: Vec<[Vec3; 3]> = faces.iter().map(|f| [v[f[0]], v[f[1]], v[f[2]]]).collect();
        for _ in 0..subdivisions.min(5) {
            let mut next = Vec::with_capacity(tris.len() * 4);
            for [a, b, c] in tris {
                let (ab, bc, ca) = (
                    ((a + b) * 0.5).normalized(),
                    ((b + c) * 0.5).normalized(),
                    ((c + a) * 0.5).normalized(),
                );
                next.extend_from_slice(&[[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
            }
            tris = next;
        }
        for [a, b, c] in tris {
            // The sphere is convex about its centre, so a face whose normal points inwards is wound wrongly.
            let (a, b, c) = if (b - a).cross(c - a).dot(a + b + c) < 0.0 {
                (a, c, b)
            } else {
                (a, b, c)
            };
            self.add_triangle(
                center + a * radius,
                center + b * radius,
                center + c * radius,
            );
        }
    }

    /// Extrude a simple polygon given as `(x, z)` points (either winding, concave allowed) between `y0` and `y1`.
    pub fn add_prism(&mut self, outline: &[Vec2], y0: f32, y1: f32, caps: bool) {
        let n = outline.len();
        if n < 3 {
            return;
        }
        // Normalise to counter-clockwise in the (x, z) plane so wall order below is outward.
        let area: f32 = (0..n)
            .map(|i| {
                let (a, b) = (outline[i], outline[(i + 1) % n]);
                a.x * b.y - b.x * a.y
            })
            .sum();
        if area == 0.0 {
            return;
        }
        let ccw: Vec<Vec2> = if area > 0.0 {
            outline.to_vec()
        } else {
            outline.iter().rev().copied().collect()
        };
        let at = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
        for i in 0..n {
            let (a, b) = (ccw[i], ccw[(i + 1) % n]);
            self.add_quad(at(b, y0), at(a, y0), at(a, y1), at(b, y1));
        }
        if caps {
            for t in triangulate(&ccw) {
                let (a, b, c) = (ccw[t[0] as usize], ccw[t[1] as usize], ccw[t[2] as usize]);
                // Standard counter-clockwise in (x, z) faces down; swap for the top.
                self.add_triangle(at(a, y1), at(c, y1), at(b, y1));
                self.add_triangle(at(a, y0), at(b, y0), at(c, y0));
            }
        }
    }

    /// Flat upward-facing grid at height `y`; `min` is the minimum `(x, z)` corner, `nx` by `nz` cells.
    pub fn add_plane(&mut self, min: Vec2, size: Vec2, y: f32, nx: u32, nz: u32) {
        let (dx, dz) = (size.x / nx.max(1) as f32, size.y / nz.max(1) as f32);
        for j in 0..nz {
            for i in 0..nx {
                let (x, z) = (min.x + i as f32 * dx, min.y + j as f32 * dz);
                self.add_quad(
                    Vec3::new(x, y, z),
                    Vec3::new(x, y, z + dz),
                    Vec3::new(x + dx, y, z + dz),
                    Vec3::new(x + dx, y, z),
                );
            }
        }
    }

    /// Append a finished mesh through the current transform (normals follow, jitter is not re-applied).
    pub fn merge(&mut self, mesh: &MeshData) {
        let mut m = mesh.clone();
        if !self.identity {
            m.transform(&self.xf);
        }
        let base = self.verts.len() as u32;
        self.verts.extend_from_slice(&m.verts);
        self.indices.extend(m.indices.iter().map(|i| i + base));
    }

    /// Set the material of vertices in `range`.
    pub fn set_material_range(&mut self, range: Range<usize>, id: u8) {
        for v in &mut self.verts[range] {
            v.nrm[3] = id.min(127) as i8;
        }
    }

    /// Set the emissive amount of vertices in `range`.
    pub fn set_emissive_range(&mut self, range: Range<usize>, e: u8) {
        for v in &mut self.verts[range] {
            v.col[3] = e;
        }
    }

    /// Multiply the colour of vertices in `range` by `k` (above 1 brightens, saturating).
    pub fn scale_color_range(&mut self, range: Range<usize>, k: f32) {
        for v in &mut self.verts[range] {
            for c in &mut v.col[..3] {
                *c = (*c as f32 * k).clamp(0.0, 255.0).round() as u8;
            }
        }
    }

    /// Darken vertex colours by contact with the ground and by nearby `occluders` (cheap baked ambient occlusion).
    /// Emissive vertices are left alone.
    pub fn bake_ao(&mut self, params: &AoParams, occluders: &[Aabb]) {
        for v in &mut self.verts {
            if v.col[3] > 0 {
                continue;
            }
            let p = v.position();
            let up = smoothstep(0.0, params.ground_height.max(1e-4), p.y - params.ground_y);
            let mut dark = (1.0 - up) * params.ground_strength;
            let n = v.normal();
            for b in occluders {
                if b.contains(p) {
                    continue;
                }
                let d = b.distance_to(p);
                if d >= params.occluder_radius {
                    continue;
                }
                // Only surfaces turned towards the occluder are hidden by it.
                let to = (b.center() - p).normalized();
                let facing = n.dot(to).max(0.0);
                dark += (1.0 - d / params.occluder_radius) * params.occluder_strength * facing;
            }
            let k = 1.0 - dark.min(0.85);
            for c in &mut v.col[..3] {
                *c = (*c as f32 * k).round() as u8;
            }
        }
    }
}

fn det3(m: &Mat4) -> f32 {
    m.at(0, 0) * (m.at(1, 1) * m.at(2, 2) - m.at(1, 2) * m.at(2, 1))
        - m.at(0, 1) * (m.at(1, 0) * m.at(2, 2) - m.at(1, 2) * m.at(2, 0))
        + m.at(0, 2) * (m.at(1, 0) * m.at(2, 1) - m.at(1, 1) * m.at(2, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle's geometric normal must agree with its stored normal and point away from `inside`.
    fn assert_outward(mesh: &MeshData, inside: Vec3) {
        for t in mesh.indices.as_chunks::<3>().0 {
            let (a, b, c) = (
                mesh.verts[t[0] as usize].position(),
                mesh.verts[t[1] as usize].position(),
                mesh.verts[t[2] as usize].position(),
            );
            let n = (b - a).cross(c - a);
            assert!(n.length() > 1e-9, "degenerate triangle {a:?} {b:?} {c:?}");
            let centroid = (a + b + c) * (1.0 / 3.0);
            assert!(
                n.dot(centroid - inside) > 0.0,
                "inward face at {centroid:?}"
            );
            let stored = mesh.verts[t[0] as usize].normal();
            assert!(stored.dot(n.normalized()) > 0.98, "stored normal disagrees");
        }
    }

    #[test]
    fn box_has_12_triangles_all_outward() {
        let mut b = MeshBuilder::new();
        b.add_box(Vec3::new(-1.0, 0.0, -2.0), Vec3::new(1.0, 2.0, 2.0));
        let m = b.finish();
        assert_eq!((m.verts.len(), m.triangle_count()), (24, 12));
        assert_outward(&m, Vec3::new(0.0, 1.0, 0.0));
        let bb = m.bounds();
        assert_eq!(
            (bb.min, bb.max),
            (Vec3::new(-1.0, 0.0, -2.0), Vec3::new(1.0, 2.0, 2.0))
        );
    }

    #[test]
    fn cylinder_cone_and_lathe_are_outward() {
        let mut b = MeshBuilder::new();
        b.add_cylinder(Vec3::ZERO, 2.0, 1.0, 0.5, 8, true);
        let m = b.finish();
        // 8 side quads (16) + 8 bottom + 8 top wedges.
        assert_eq!(m.triangle_count(), 16 + 8 + 8);
        assert_outward(&m, Vec3::new(0.0, 1.0, 0.0));

        let mut b = MeshBuilder::new();
        b.add_cone(Vec3::ZERO, 3.0, 1.0, 6, true);
        let m = b.finish();
        assert_eq!(m.triangle_count(), 6 + 6);
        assert_outward(&m, Vec3::new(0.0, 0.5, 0.0));

        let mut b = MeshBuilder::new();
        b.add_cylinder(Vec3::ZERO, 1.0, 1.0, 1.0, 3, false);
        assert_eq!(b.triangle_count(), 6);
    }

    #[test]
    fn icosphere_counts_and_outward() {
        for (n, tris) in [(0, 20), (1, 80), (2, 320)] {
            let mut b = MeshBuilder::new();
            b.add_icosphere(Vec3::new(1.0, 2.0, 3.0), 2.0, n);
            let m = b.finish();
            assert_eq!(m.triangle_count(), tris);
            assert_outward(&m, Vec3::new(1.0, 2.0, 3.0));
            for v in &m.verts {
                assert!((v.position().distance(Vec3::new(1.0, 2.0, 3.0)) - 2.0).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn prism_of_concave_polygon_is_outward() {
        let l = [
            Vec2::new(0.0, 0.0),
            Vec2::new(3.0, 0.0),
            Vec2::new(3.0, 1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 3.0),
            Vec2::new(0.0, 3.0),
        ];
        for outline in [l.to_vec(), l.iter().rev().copied().collect::<Vec<_>>()] {
            let mut b = MeshBuilder::new();
            b.add_prism(&outline, 0.0, 2.0, true);
            let m = b.finish();
            // 6 wall quads (12 tris) + 4 top + 4 bottom.
            assert_eq!(m.triangle_count(), 12 + 8);
            // The L is concave, so check face orientation per face against the nearest interior point.
            for t in m.indices.as_chunks::<3>().0 {
                let (a, b2, c) = (
                    m.verts[t[0] as usize].position(),
                    m.verts[t[1] as usize].position(),
                    m.verts[t[2] as usize].position(),
                );
                let n = (b2 - a).cross(c - a).normalized();
                let centroid = (a + b2 + c) * (1.0 / 3.0);
                // A point just behind the face must be inside the solid; just in front must be outside.
                let inside = |p: Vec3| {
                    p.y > 0.0
                        && p.y < 2.0
                        && ((p.x > 0.0 && p.x < 3.0 && p.z > 0.0 && p.z < 1.0)
                            || (p.x > 0.0 && p.x < 1.0 && p.z > 0.0 && p.z < 3.0))
                };
                assert!(
                    inside(centroid - n * 0.01) && !inside(centroid + n * 0.01),
                    "bad face {centroid:?} {n:?}"
                );
            }
        }
    }

    #[test]
    fn plane_faces_up() {
        let mut b = MeshBuilder::new();
        b.add_plane(Vec2::new(-2.0, -2.0), Vec2::new(4.0, 4.0), 1.0, 4, 4);
        let m = b.finish();
        assert_eq!(m.triangle_count(), 32);
        assert!(m.verts.iter().all(|v| v.normal().y > 0.99));
    }

    #[test]
    fn transform_stack_moves_and_mirror_keeps_outward() {
        let mut b = MeshBuilder::new();
        b.with_transform(&Mat4::translation(Vec3::new(10.0, 0.0, 0.0)), |b| {
            b.with_transform(&Mat4::scale(Vec3::new(-2.0, 1.0, 1.0)), |b| {
                b.add_box(Vec3::ZERO, Vec3::ONE)
            });
            // Transform restored after the inner closure.
            b.add_box(Vec3::ZERO, Vec3::ONE);
        });
        b.add_box(Vec3::ZERO, Vec3::ONE);
        let m = b.finish();
        assert_eq!(m.triangle_count(), 36);
        let first = MeshData {
            verts: m.verts[..24].to_vec(),
            indices: m.indices[..36].to_vec(),
        };
        assert_outward(&first, Vec3::new(9.0, 0.5, 0.5));
        assert!(m.verts[24].position().x >= 10.0 && m.verts[48].position().x <= 1.0);
    }

    #[test]
    fn style_jitter_is_seeded_and_per_face() {
        let build = |seed| {
            let mut b = MeshBuilder::with_seed(seed);
            b.color(0x808080).jitter(0.2);
            b.add_box(Vec3::ZERO, Vec3::ONE);
            b.finish()
        };
        let (a, a2, c) = (build(1), build(1), build(2));
        assert_eq!(a.content_hash(), a2.content_hash());
        assert_ne!(a.content_hash(), c.content_hash());
        let face_colors: std::collections::HashSet<[u8; 3]> = a
            .verts
            .iter()
            .map(|v| [v.col[0], v.col[1], v.col[2]])
            .collect();
        assert!(face_colors.len() > 1 && face_colors.len() <= 6);
        for f in a.verts.chunks(4) {
            assert!(f.iter().all(|v| v.col == f[0].col));
        }
        assert!(a.verts.iter().all(|v| v.col[0] >= 102 && v.col[0] <= 154));
    }

    #[test]
    fn ranges_set_material_emissive_and_color() {
        let mut b = MeshBuilder::new();
        b.add_box(Vec3::ZERO, Vec3::ONE);
        let mark = b.vertex_count();
        b.color(0x404040)
            .add_box(Vec3::splat(2.0), Vec3::splat(3.0));
        b.set_material_range(mark..b.vertex_count(), material::GLASS);
        b.set_emissive_range(mark..b.vertex_count(), 220);
        b.scale_color_range(mark..b.vertex_count(), 2.0);
        let m = b.finish();
        assert!(m.verts[..mark]
            .iter()
            .all(|v| v.material() == 0 && v.emissive() == 0));
        assert!(m.verts[mark..]
            .iter()
            .all(|v| v.material() == 4 && v.emissive() == 220 && v.col[0] == 128));
    }

    #[test]
    fn ao_darkens_near_ground_and_occluders_but_not_emissive() {
        let mut b = MeshBuilder::new();
        b.color(0xFFFFFF);
        b.add_box(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 3.0, 1.0));
        let mark = b.vertex_count();
        b.emissive(255)
            .add_box(Vec3::new(5.0, 0.0, 0.0), Vec3::new(6.0, 0.1, 1.0));
        let wall = Aabb::new(Vec3::new(1.2, 0.0, -5.0), Vec3::new(1.4, 3.0, 5.0));
        b.bake_ao(&AoParams::default(), &[wall]);
        let m = b.finish();
        let low = m.verts[..mark]
            .iter()
            .filter(|v| v.pos[1] < 0.01)
            .map(|v| v.col[0])
            .max()
            .unwrap();
        let high = m.verts[..mark]
            .iter()
            .filter(|v| v.pos[1] > 2.9 && v.normal().x < 0.5)
            .map(|v| v.col[0])
            .min()
            .unwrap();
        assert!(low < 200 && high > 240, "low {low} high {high}");
        // The +x face of the first box looks at the wall and is darker than the -x face at the same height.
        let toward = m.verts[..mark]
            .iter()
            .find(|v| v.normal().x > 0.9 && v.pos[1] > 2.9)
            .unwrap()
            .col[0];
        let away = m.verts[..mark]
            .iter()
            .find(|v| v.normal().x < -0.9 && v.pos[1] > 2.9)
            .unwrap()
            .col[0];
        assert!(toward < away, "{toward} {away}");
        assert!(m.verts[mark..].iter().all(|v| v.col[0] == 255));
    }

    #[test]
    fn merge_applies_current_transform() {
        let mut part = MeshBuilder::new();
        part.add_box(Vec3::ZERO, Vec3::ONE);
        let part = part.finish();
        let mut b = MeshBuilder::new();
        b.with_transform(&Mat4::translation(Vec3::new(0.0, 5.0, 0.0)), |b| {
            b.merge(&part)
        });
        b.merge(&part);
        let m = b.finish();
        assert_eq!(m.triangle_count(), 24);
        assert_eq!(m.bounds().max.y, 6.0);
        assert!(m.indices[36..].iter().all(|&i| i >= 24));
    }

    #[test]
    fn degenerate_inputs_are_skipped_not_panicking() {
        let mut b = MeshBuilder::new();
        b.add_triangle(Vec3::ZERO, Vec3::ZERO, Vec3::ONE);
        b.add_polygon(&[Vec3::ZERO]);
        b.add_cylinder(Vec3::ZERO, 1.0, 0.0, 0.0, 8, false);
        b.add_prism(&[Vec2::ZERO, Vec2::ONE], 0.0, 1.0, true);
        b.add_prism(
            &[Vec2::ZERO, Vec2::new(1.0, 0.0), Vec2::new(2.0, 0.0)],
            0.0,
            1.0,
            true,
        );
        b.add_lathe(&[], 4);
        b.add_lathe(&[Vec2::ONE], 4);
        b.add_icosphere(Vec3::ZERO, 0.0, 9);
        assert_eq!(b.triangle_count(), 0);
    }
}
