//! The frame packet: double-buffered arenas the JS side reads through raw offsets, plus the mesh staging store.
//! Arenas are cleared, never freed, so a steady-state frame allocates nothing.

use nerd_gfx::{
    DrawFlags, Instance, MeshData, MeshKey, PassMask, RenderSink, DEFAULT_OUTLINE_WIDTH,
};
use std::collections::BTreeMap;

/// `NERD` little-endian.
pub const MAGIC: u32 = 0x4452_454E;
/// Number of u32 words in the header.
pub const HEADER_WORDS: usize = 18;
/// Floats in the uniform block.
pub const UNIFORM_LEN: usize = 112;
/// Bytes of new mesh data the packet lists per frame (JS uploads at most this much).
pub const UPLOAD_BUDGET: usize = 1_500_000;

const PASS_ORDER: [u8; 4] = [1, 2, 4, 8];

struct Entry {
    mesh: Option<MeshData>,
    listed: bool,
    tris: u32,
    bytes: usize,
}

#[derive(Default)]
struct Buf {
    header: [u32; HEADER_WORDS],
    uniforms: Vec<f32>,
    mesh_ops: Vec<u32>,
    draws: Vec<u32>,
    instances: Vec<Instance>,
    labels: Vec<u32>,
    label_text: Vec<u8>,
    stats: [f32; 16],
    audio: Vec<u32>,
}

/// Borrowed read-only view of the packet just finished, for tests and the smoke tool.
pub struct PacketView<'a> {
    pub header: &'a [u32; HEADER_WORDS],
    pub uniforms: &'a [f32],
    pub mesh_ops: &'a [u32],
    pub draws: &'a [u32],
    pub instances: &'a [Instance],
    pub stats: &'a [f32; 16],
    pub audio: &'a [u32],
}

/// Frame packet writer and `RenderSink` in one: meshes stage here until the host acknowledges them.
#[derive(Default)]
pub struct Packet {
    bufs: [Buf; 2],
    cur: usize,
    frame: u32,
    entries: BTreeMap<u32, Entry>,
    resident: BTreeMap<u32, u32>,
    destroys: Vec<u32>,
    by_pass: [Vec<u32>; 4],
    staged_this_frame: usize,
    tris_main: u64,
}

impl Packet {
    /// Start a frame: flip buffers and reset the arenas (capacity is kept).
    pub fn begin_frame(&mut self) {
        self.cur ^= 1;
        self.frame = self.frame.wrapping_add(1);
        let b = &mut self.bufs[self.cur];
        b.mesh_ops.clear();
        b.draws.clear();
        b.instances.clear();
        b.labels.clear();
        b.label_text.clear();
        b.audio.clear();
        for v in &mut self.by_pass {
            v.clear();
        }
        self.staged_this_frame = 0;
        self.tris_main = 0;
    }

    /// Add a world-anchored label (camera-relative position).
    pub fn push_label(&mut self, id: u32, kind: u32, pos: [f32; 3], text: &str, aux: f32) {
        let b = &mut self.bufs[self.cur];
        let off = b.label_text.len() as u32;
        b.label_text.extend_from_slice(text.as_bytes());
        b.labels.extend_from_slice(&[
            id,
            kind,
            pos[0].to_bits(),
            pos[1].to_bits(),
            pos[2].to_bits(),
            off,
            text.len() as u32,
            aux.to_bits(),
        ]);
    }

    /// Add an audio event.
    pub fn push_audio(&mut self, kind: u32, a: f32, b: f32, c: f32) {
        self.bufs[self.cur]
            .audio
            .extend_from_slice(&[kind, a.to_bits(), b.to_bits(), c.to_bits()]);
    }

    /// Draw calls, instances and main-pass triangles recorded so far this frame.
    pub fn draw_counts(&self) -> (u32, u32, u64) {
        let draws = self.by_pass.iter().map(|v| v.len() as u32 / 8).sum();
        (
            draws,
            self.bufs[self.cur].instances.len() as u32,
            self.tris_main,
        )
    }

    /// Meshes the host has not acknowledged yet, and their bytes.
    pub fn pending(&self) -> (u32, u64) {
        let it = self.entries.values();
        let n = it.clone().count() as u32;
        (n, it.map(|e| e.bytes as u64).sum())
    }

    /// Bytes staged this frame (new meshes only).
    pub fn staged_bytes(&self) -> usize {
        self.staged_this_frame
    }

    /// The host copied `key` to the GPU; free the staging bytes.
    pub fn ack(&mut self, key: u32) {
        if let Some(e) = self.entries.remove(&key) {
            self.resident.insert(key, e.tris);
        }
    }

    /// Acknowledge everything pending (tests act as the host).
    pub fn ack_all(&mut self) {
        let keys: Vec<u32> = self.entries.keys().copied().collect();
        for k in keys {
            self.ack(k);
        }
    }

    /// Finish the frame: list mesh ops, sort draws by pass, write uniforms, stats and the header.
    pub fn finish_frame(&mut self, flags: u32, uniforms: &[f32; UNIFORM_LEN], stats: [f32; 16]) {
        let b = &mut self.bufs[self.cur];
        b.uniforms.clear();
        b.uniforms.extend_from_slice(uniforms);
        b.stats = stats;

        for key in self.destroys.drain(..) {
            b.mesh_ops
                .extend_from_slice(&[2, key, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        }
        let mut listed_bytes = 0usize;
        for (&key, e) in self.entries.iter_mut() {
            let Some(mesh) = &e.mesh else { continue };
            if listed_bytes > 0 && listed_bytes + e.bytes > UPLOAD_BUDGET {
                break;
            }
            listed_bytes += e.bytes;
            e.listed = true;
            b.mesh_ops.extend_from_slice(&[
                1,
                key,
                1,
                mesh.verts.as_ptr() as usize as u32,
                mesh.vertex_bytes().len() as u32,
                mesh.indices.as_ptr() as usize as u32,
                mesh.indices.len() as u32,
                mesh.verts.len() as u32,
                0,
                0,
                0,
                0,
            ]);
        }

        b.draws.clear();
        for v in &self.by_pass {
            b.draws.extend_from_slice(v);
        }
        let text_base = b.label_text.as_ptr() as usize as u32;
        let (records, _) = b.labels.as_chunks_mut::<8>();
        for rec in records {
            rec[5] = rec[5].wrapping_add(text_base);
        }

        let p = |ptr: *const u8| ptr as usize as u32;
        b.header = [
            MAGIC,
            1,
            self.frame,
            flags,
            p(b.uniforms.as_ptr().cast()),
            UNIFORM_LEN as u32,
            p(b.mesh_ops.as_ptr().cast()),
            b.mesh_ops.len() as u32 / 12,
            p(b.draws.as_ptr().cast()),
            b.draws.len() as u32 / 8,
            p(b.instances.as_ptr().cast()),
            b.instances.len() as u32,
            p(b.labels.as_ptr().cast()),
            b.labels.len() as u32 / 8,
            p(b.stats.as_ptr().cast()),
            16,
            p(b.audio.as_ptr().cast()),
            b.audio.len() as u32 / 4,
        ];
    }

    /// Address of the finished header (valid until the frame after next).
    pub fn header_ptr(&self) -> u32 {
        self.bufs[self.cur].header.as_ptr() as usize as u32
    }

    /// Read-only view of the finished packet.
    pub fn view(&self) -> PacketView<'_> {
        let b = &self.bufs[self.cur];
        PacketView {
            header: &b.header,
            uniforms: &b.uniforms,
            mesh_ops: &b.mesh_ops,
            draws: &b.draws,
            instances: &b.instances,
            stats: &b.stats,
            audio: &b.audio,
        }
    }
}

impl RenderSink for Packet {
    fn upload_mesh(&mut self, key: MeshKey, mesh: MeshData) {
        let bytes = mesh.byte_size();
        self.staged_this_frame += bytes;
        self.entries.insert(
            key.0,
            Entry {
                tris: mesh.triangle_count() as u32,
                bytes,
                mesh: Some(mesh),
                listed: false,
            },
        );
    }

    fn drop_mesh(&mut self, key: MeshKey) {
        let was_listed = match self.entries.remove(&key.0) {
            Some(e) => e.listed,
            None => self.resident.remove(&key.0).is_some(),
        };
        if was_listed {
            self.destroys.push(key.0);
        }
    }

    fn draw(&mut self, key: MeshKey, pass: PassMask, instances: &[Instance]) {
        let flags = if pass.contains(PassMask::OUTLINE) {
            DrawFlags::OUTLINE_HULL
        } else {
            DrawFlags::default()
        };
        self.draw_ex(key, pass, flags, DEFAULT_OUTLINE_WIDTH, instances);
    }

    fn draw_ex(
        &mut self,
        key: MeshKey,
        pass: PassMask,
        flags: DrawFlags,
        param: f32,
        instances: &[Instance],
    ) {
        let Some(&tris) = self.resident.get(&key.0) else {
            return;
        };
        if instances.is_empty() {
            return;
        }
        let b = &mut self.bufs[self.cur];
        let first = b.instances.len() as u32;
        b.instances.extend_from_slice(instances);
        for (i, bit) in PASS_ORDER.iter().enumerate() {
            if pass.0 & bit == 0 {
                continue;
            }
            // One pass bit per command keeps every pass a contiguous range for the renderer.
            let f = if *bit == PassMask::OUTLINE.0 {
                flags.0 | DrawFlags::OUTLINE_HULL.0
            } else {
                flags.0 & !DrawFlags::OUTLINE_HULL.0
            };
            self.by_pass[i].extend_from_slice(&[
                key.0,
                *bit as u32,
                first,
                instances.len() as u32,
                f as u32,
                param.to_bits(),
                0,
                0,
            ]);
            if *bit == 2 || *bit == 8 {
                self.tris_main += tris as u64 * instances.len() as u64;
            }
        }
    }

    fn is_resident(&self, key: MeshKey) -> bool {
        self.resident.contains_key(&key.0)
    }

    fn upload_budget_left(&self) -> usize {
        UPLOAD_BUDGET.saturating_sub(self.staged_this_frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nerd_gfx::MeshBuilder;
    use nerd_math::Vec3;

    fn cube() -> MeshData {
        let mut b = MeshBuilder::new();
        b.add_box(Vec3::ZERO, Vec3::ONE);
        b.finish()
    }

    #[test]
    fn mesh_lifecycle_pending_list_ack_draw_destroy() {
        let mut p = Packet::default();
        p.begin_frame();
        p.upload_mesh(MeshKey(7), cube());
        p.draw(MeshKey(7), PassMask::MAIN, &[Instance::IDENTITY]);
        p.finish_frame(1, &[0.0; UNIFORM_LEN], [0.0; 16]);
        let v = p.view();
        assert_eq!(v.header[0], MAGIC);
        assert_eq!(v.header[7], 1, "create listed");
        assert_eq!(v.header[9], 0, "draw skipped until resident");
        assert_eq!(v.mesh_ops[1], 7);
        assert_eq!(v.mesh_ops[4], 24 * 20);
        p.ack(7);
        p.begin_frame();
        assert!(p.is_resident(MeshKey(7)));
        p.draw(
            MeshKey(7),
            PassMask::SHADOW | PassMask::MAIN | PassMask::OUTLINE,
            &[Instance::IDENTITY; 2],
        );
        p.finish_frame(1, &[0.0; UNIFORM_LEN], [0.0; 16]);
        let v = p.view();
        assert_eq!((v.header[7], v.header[9], v.header[11]), (0, 3, 2));
        let passes: Vec<u32> = v.draws.chunks(8).map(|d| d[1]).collect();
        assert_eq!(passes, [1, 2, 4]);
        assert_eq!(v.draws[4] & 1, 0);
        assert_eq!(
            v.draws[8 * 2 + 4] & 1,
            1,
            "outline pass carries the hull flag"
        );
        assert_eq!(p.draw_counts().2, 12 * 2);
        p.drop_mesh(MeshKey(7));
        p.begin_frame();
        p.finish_frame(1, &[0.0; UNIFORM_LEN], [0.0; 16]);
        assert_eq!((p.view().mesh_ops[0], p.view().mesh_ops[1]), (2, 7));
        p.begin_frame();
        p.finish_frame(1, &[0.0; UNIFORM_LEN], [0.0; 16]);
        assert_eq!(p.view().header[7], 0, "destroy is listed once");
    }

    #[test]
    fn draws_sort_by_pass_and_listing_respects_budget() {
        let mut p = Packet::default();
        for k in 0..40 {
            let mut m = cube();
            m.verts.resize(20_000, m.verts[0]); // about 400 KB each
            p.upload_mesh(MeshKey(k), m);
        }
        p.begin_frame();
        p.finish_frame(1, &[0.0; UNIFORM_LEN], [0.0; 16]);
        let n = p.view().header[7] as usize;
        assert!(
            n >= 1 && n * 400_000 <= UPLOAD_BUDGET + 400_000,
            "listed {n}"
        );
        let (pending, _) = p.pending();
        assert_eq!(pending, 40);
    }

    #[test]
    fn dropping_a_never_listed_mesh_emits_no_destroy() {
        let mut p = Packet::default();
        p.begin_frame();
        p.upload_mesh(MeshKey(1), cube());
        p.drop_mesh(MeshKey(1));
        p.finish_frame(1, &[0.0; UNIFORM_LEN], [0.0; 16]);
        assert_eq!(p.view().header[7], 0);
    }

    #[test]
    fn labels_and_audio_are_recorded() {
        let mut p = Packet::default();
        p.begin_frame();
        p.push_label(1, 3, [1.0, 2.0, 3.0], "Talk", 0.5);
        p.push_audio(1, 0.0, 3.0, 0.0);
        p.finish_frame(0, &[0.0; UNIFORM_LEN], [0.0; 16]);
        let v = p.view();
        assert_eq!((v.header[13], v.header[17]), (1, 1));
    }
}
