//! Vertex, instance and mesh containers.

use crate::bytes::as_bytes;
use nerd_math::{Aabb, Mat4, Vec3};

/// Material ids stored in `Vertex::nrm[3]`; the uber-shader switches on them.
pub mod material {
    pub const MATTE: u8 = 0;
    pub const SNOW: u8 = 1;
    pub const ICE: u8 = 2;
    pub const METAL: u8 = 3;
    /// Emissive glass: windows and screens.
    pub const GLASS: u8 = 4;
    /// Wind-swayed leaves and needles.
    pub const FOLIAGE: u8 = 5;
    pub const CLOTH: u8 = 6;
    pub const SKIN: u8 = 7;
    pub const WATER: u8 = 8;
    /// Flat dark ink.
    pub const INK: u8 = 9;
    /// Graph grid that lights up under the Margin.
    pub const GRID: u8 = 10;
    pub const FUR: u8 = 11;
    pub const STONE: u8 = 12;
}

/// GPU vertex, 20 bytes: position, snorm normal with material id in `w`, sRGB colour with emissive in `a`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub nrm: [i8; 4],
    pub col: [u8; 4],
}

impl Vertex {
    /// Build a vertex from a unit normal (quantised to snorm8) and its attributes.
    pub fn new(pos: Vec3, normal: Vec3, material: u8, rgb: [u8; 3], emissive: u8) -> Vertex {
        let q = |v: f32| (v.clamp(-1.0, 1.0) * 127.0).round() as i8;
        Vertex {
            pos: pos.to_array(),
            nrm: [
                q(normal.x),
                q(normal.y),
                q(normal.z),
                material.min(127) as i8,
            ],
            col: [rgb[0], rgb[1], rgb[2], emissive],
        }
    }

    /// Position as a vector.
    pub fn position(&self) -> Vec3 {
        Vec3::new(self.pos[0], self.pos[1], self.pos[2])
    }

    /// Decoded unit-ish normal.
    pub fn normal(&self) -> Vec3 {
        Vec3::new(
            self.nrm[0] as f32 / 127.0,
            self.nrm[1] as f32 / 127.0,
            self.nrm[2] as f32 / 127.0,
        )
    }

    /// Material id.
    pub fn material(&self) -> u8 {
        self.nrm[3] as u8
    }

    /// Emissive amount, 0 to 255.
    pub fn emissive(&self) -> u8 {
        self.col[3]
    }
}

/// Per-instance data, 64 bytes: column-major 3x4 transform, tint (rgb multiply, a free) and three shader params.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub m: [f32; 12],
    pub tint: [u8; 4],
    pub params: [f32; 3],
}

impl Instance {
    /// Identity transform, white tint, zero params.
    pub const IDENTITY: Instance = Instance {
        m: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        tint: [255; 4],
        params: [0.0; 3],
    };

    /// Instance with the given transform.
    pub fn from_mat4(m: &Mat4) -> Instance {
        Instance {
            m: m.to_3x4(),
            ..Instance::IDENTITY
        }
    }

    /// Replace the tint.
    pub fn with_tint(mut self, tint: [u8; 4]) -> Instance {
        self.tint = tint;
        self
    }

    /// Replace the params (`params[0]` is the dither-fade amount for fade draws).
    pub fn with_params(mut self, params: [f32; 3]) -> Instance {
        self.params = params;
        self
    }
}

impl Default for Instance {
    fn default() -> Self {
        Instance::IDENTITY
    }
}

/// An indexed triangle list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub verts: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    /// Number of triangles.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// True when there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Bounding box of all vertices (`Aabb::EMPTY` for no vertices).
    pub fn bounds(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        for v in &self.verts {
            b.expand(v.position());
        }
        b
    }

    /// Vertex buffer bytes for upload.
    pub fn vertex_bytes(&self) -> &[u8] {
        as_bytes(&self.verts)
    }

    /// Index buffer bytes for upload (u32 little-endian).
    pub fn index_bytes(&self) -> &[u8] {
        as_bytes(&self.indices)
    }

    /// Total bytes the renderer must upload.
    pub fn byte_size(&self) -> usize {
        self.vertex_bytes().len() + self.index_bytes().len()
    }

    /// Append `other` (indices are rebased).
    pub fn merge(&mut self, other: &MeshData) {
        let base = self.verts.len() as u32;
        self.verts.extend_from_slice(&other.verts);
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// Transform positions by `m` and normals by its inverse transpose; mirroring flips the winding back.
    pub fn transform(&mut self, m: &Mat4) {
        let nm = m.inverse().map(|i| i.transpose()).unwrap_or(Mat4::IDENTITY);
        for v in &mut self.verts {
            let p = m.transform_point(v.position());
            let n = nm.transform_vector(v.normal()).normalized();
            let mat = v.material();
            *v = Vertex {
                pos: p.to_array(),
                nrm: Vertex::new(p, n, mat, [0; 3], 0).nrm,
                col: v.col,
            };
        }
        let det = m.at(0, 0) * (m.at(1, 1) * m.at(2, 2) - m.at(1, 2) * m.at(2, 1))
            - m.at(0, 1) * (m.at(1, 0) * m.at(2, 2) - m.at(1, 2) * m.at(2, 0))
            + m.at(0, 2) * (m.at(1, 0) * m.at(2, 1) - m.at(1, 1) * m.at(2, 0));
        if det < 0.0 {
            let (triangles, _) = self.indices.as_chunks_mut::<3>();
            for t in triangles {
                t.swap(1, 2);
            }
        }
    }

    /// FNV-1a over vertex and index bytes: a cheap fingerprint for determinism tests.
    pub fn content_hash(&self) -> u64 {
        let mut h: u64 = 0xCBF2_9CE4_8422_2325;
        for &b in self.vertex_bytes().iter().chain(self.index_bytes()) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01B3);
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_matches_the_abi() {
        assert_eq!(std::mem::size_of::<Vertex>(), 20);
        assert_eq!(std::mem::size_of::<Instance>(), 64);
        assert_eq!(std::mem::align_of::<Vertex>(), 4);
        let v = Vertex::new(Vec3::new(1.0, 2.0, 3.0), Vec3::Y, 5, [10, 20, 30], 200);
        let mesh = MeshData {
            verts: vec![v],
            indices: vec![0, 0, 0],
        };
        let b = mesh.vertex_bytes();
        assert_eq!(b.len(), 20);
        assert_eq!(&b[0..4], &1.0f32.to_ne_bytes());
        assert_eq!(&b[12..16], &[0, 127, 0, 5]);
        assert_eq!(&b[16..20], &[10, 20, 30, 200]);
        assert_eq!(mesh.index_bytes().len(), 12);
    }

    #[test]
    fn instance_layout_is_column_major_3x4() {
        let i = Instance::from_mat4(&Mat4::translation(Vec3::new(4.0, 5.0, 6.0)));
        assert_eq!(&i.m[9..], &[4.0, 5.0, 6.0]);
        let arr = [i];
        let bytes = crate::bytes::as_bytes(&arr);
        assert_eq!(&bytes[48..52], &[255; 4]);
        assert_eq!(bytes.len(), 64);
    }

    #[test]
    fn merge_rebases_indices_and_accessors_decode() {
        let mut a = MeshData {
            verts: vec![Vertex::default(); 3],
            indices: vec![0, 1, 2],
        };
        let b = a.clone();
        a.merge(&b);
        assert_eq!(a.indices, [0, 1, 2, 3, 4, 5]);
        assert_eq!(a.triangle_count(), 2);
        let v = Vertex::new(Vec3::ZERO, Vec3::Z, 12, [0; 3], 7);
        assert_eq!((v.material(), v.emissive()), (12, 7));
        assert!((v.normal() - Vec3::Z).length() < 1e-6);
    }

    #[test]
    fn transform_moves_positions_and_rotates_normals() {
        let mut m = MeshData {
            verts: vec![Vertex::new(Vec3::X, Vec3::X, 3, [1, 2, 3], 4)],
            indices: vec![0, 0, 0],
        };
        m.transform(&Mat4::rotation_y(std::f32::consts::FRAC_PI_2));
        assert!((m.verts[0].position() - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-5);
        assert!((m.verts[0].normal() - Vec3::new(0.0, 0.0, -1.0)).length() < 0.01);
        assert_eq!(m.verts[0].col, [1, 2, 3, 4]);
        assert_eq!(m.verts[0].material(), 3);
    }

    #[test]
    fn mirroring_transform_keeps_front_faces() {
        let mut m = MeshData {
            verts: vec![Vertex::default(); 3],
            indices: vec![0, 1, 2],
        };
        m.transform(&Mat4::scale(Vec3::new(-1.0, 1.0, 1.0)));
        assert_eq!(m.indices, [0, 2, 1]);
    }

    #[test]
    fn hash_changes_with_content() {
        let a = MeshData::default();
        let mut b = MeshData::default();
        b.verts.push(Vertex::default());
        assert_ne!(a.content_hash(), b.content_hash());
        assert_eq!(b.content_hash(), b.clone().content_hash());
    }
}
