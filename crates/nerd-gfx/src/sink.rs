//! The render contract between world/actor code and the frame packet.

use crate::mesh::{Instance, MeshData};
use std::ops::BitOr;

/// Handle of an uploaded mesh. Keys are chosen by the caller and must be unique while alive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshKey(pub u32);

/// Set of render passes a draw takes part in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PassMask(pub u8);

impl PassMask {
    /// Depth-only shadow map pass.
    pub const SHADOW: PassMask = PassMask(1);
    /// Main opaque colour pass.
    pub const MAIN: PassMask = PassMask(2);
    /// Inverted-hull ink contour pass.
    pub const OUTLINE: PassMask = PassMask(4);
    /// Blended pass after the opaque ones.
    pub const TRANSPARENT: PassMask = PassMask(8);
    /// Typical opaque prop: casts shadow and draws in the main pass.
    pub const SHADOW_MAIN: PassMask = PassMask(3);

    /// True when every bit of `other` is set.
    pub const fn contains(self, other: PassMask) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for PassMask {
    type Output = PassMask;
    fn bitor(self, o: PassMask) -> PassMask {
        PassMask(self.0 | o.0)
    }
}

/// Per-draw flags carried in `DrawCmd.flags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct DrawFlags(pub u8);

impl DrawFlags {
    /// Inverted-hull ink outline: cull front faces and push vertices along their normal by the draw's `param` metres.
    pub const OUTLINE_HULL: DrawFlags = DrawFlags(1);
    /// Render both faces.
    pub const DOUBLE_SIDED: DrawFlags = DrawFlags(2);
    /// Dither-fade by `Instance.params[0]` in 0..1 (roofs when the player is indoors).
    pub const DITHER_FADE: DrawFlags = DrawFlags(4);
    /// Do not cast a shadow.
    pub const NO_SHADOW: DrawFlags = DrawFlags(8);
}

impl BitOr for DrawFlags {
    type Output = DrawFlags;
    fn bitor(self, o: DrawFlags) -> DrawFlags {
        DrawFlags(self.0 | o.0)
    }
}

/// Default outline thickness in metres for draws that only name the OUTLINE pass.
pub const DEFAULT_OUTLINE_WIDTH: f32 = 0.03;

/// Where world and actor code sends meshes and draws.
pub trait RenderSink {
    /// Register a static mesh. The renderer uploads it under a per-frame byte budget.
    fn upload_mesh(&mut self, key: MeshKey, mesh: MeshData);
    /// Release a mesh; later draws of the key are ignored.
    fn drop_mesh(&mut self, key: MeshKey);
    /// Draw `instances` of `key` this frame in the given passes. A draw of a mesh the GPU does not hold yet is skipped.
    fn draw(&mut self, key: MeshKey, pass: PassMask, instances: &[Instance]);
    /// Like [`draw`](RenderSink::draw) with explicit flags and the outline thickness / flag parameter.
    /// The default ignores the extras, so simple sinks stay valid.
    fn draw_ex(
        &mut self,
        key: MeshKey,
        pass: PassMask,
        _flags: DrawFlags,
        _param: f32,
        instances: &[Instance],
    ) {
        self.draw(key, pass, instances);
    }
    /// True once the GPU holds the mesh (draws only show then).
    fn is_resident(&self, _key: MeshKey) -> bool {
        true
    }
    /// Bytes of new meshes that may still be uploaded this frame without breaking the upload budget.
    fn upload_budget_left(&self) -> usize {
        usize::MAX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pass_mask_bits() {
        let m = PassMask::SHADOW | PassMask::MAIN;
        assert_eq!(m, PassMask::SHADOW_MAIN);
        assert!(m.contains(PassMask::MAIN) && !m.contains(PassMask::OUTLINE));
        assert!(PassMask::default().contains(PassMask(0)));
    }
}
