//! The Floe Sea has no edge: far from the island the world keeps streaming and every frame stays valid.

use nerd_game::{Game, WorldSource};

const KEY_W: f32 = 1.0;
const FRAME_MS: f64 = 16.667;

/// Acknowledge every upload the packet asks for, as a host with unlimited bandwidth would.
fn ack_uploads(g: &mut Game) {
    let keys: Vec<u32> = {
        let v = g.packet().view();
        v.mesh_ops
            .as_chunks::<12>()
            .0
            .iter()
            .filter(|op| op[0] == 1)
            .map(|op| op[1])
            .collect()
    };
    for key in keys {
        g.mesh_ack(key);
    }
}

#[test]
fn walking_far_into_the_floe_sea_stays_valid() {
    for &(x, z) in &[
        (4_000.0, -4_000.0),
        (-60_000.0, 25_000.0),
        (250_000.0, 250_000.0),
    ] {
        let mut g = Game::new(5, 2);
        g.resize(1280, 720, 1000);
        g.ui_command(br#"{"c":"new_game","seed":5}"#);
        let mut f = 0u32;
        while f < 30 {
            g.frame(f as f64 * FRAME_MS, FRAME_MS as f32);
            ack_uploads(&mut g);
            f += 1;
        }
        g.teleport(x, z);
        g.input(1, KEY_W, 0.0, 0.0);
        let start = g.player_pos();
        let mut drawn = 0.0f32;
        while f < 330 {
            g.frame(f as f64 * FRAME_MS, FRAME_MS as f32);
            ack_uploads(&mut g);
            f += 1;
            let p = g.player_pos();
            assert!(
                p.x.is_finite() && p.y.is_finite() && p.z.is_finite(),
                "frame {f} at ({x}, {z}): player left the finite world: {p:?}"
            );
            assert!(
                p.y >= g.world().height_at(p.x, p.z) as f64 - 0.05,
                "frame {f} at ({x}, {z}): player under the ground"
            );
            let v = g.packet().view();
            assert!(
                v.uniforms.iter().all(|u| u.is_finite()),
                "frame {f} at ({x}, {z}): non-finite uniform"
            );
            drawn = drawn.max(v.stats[5]);
        }
        let end = g.player_pos();
        assert!(
            (end.x - start.x).hypot(end.z - start.z) > 5.0,
            "the player could not walk at ({x}, {z}): {start:?} -> {end:?}"
        );
        assert!(drawn > 0.0, "nothing was drawn near ({x}, {z})");
    }
}
