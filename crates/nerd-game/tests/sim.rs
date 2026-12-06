//! End-to-end frame loop against a fake host: acknowledges uploads, scripts input, checks every packet.

use nerd_game::{Game, WorldSource, HEADER_WORDS, MAGIC, UNIFORM_LEN, UPLOAD_BUDGET};
use std::collections::BTreeSet;

const KEY_W: f32 = 1.0;
const KEY_SHIFT: f32 = 5.0;
const KEY_SPACE: f32 = 6.0;

/// What the host does with one packet: apply mesh ops under its budget, return the creates it uploaded.
fn host_frame(g: &mut Game, live: &mut BTreeSet<u32>) -> (usize, Vec<u32>) {
    let (ops, draws, inst_len) = {
        let v = g.packet().view();
        assert_eq!(v.header.len(), HEADER_WORDS);
        assert_eq!(v.header[0], MAGIC);
        assert_eq!(v.header[1], 1);
        assert_eq!(v.uniforms.len(), UNIFORM_LEN);
        assert!(
            v.uniforms.iter().all(|f| f.is_finite()),
            "non-finite uniform"
        );
        assert!(v.stats.iter().all(|f| f.is_finite()), "non-finite stat");
        assert_eq!(v.header[5] as usize, UNIFORM_LEN);
        assert_eq!(v.header[7] as usize * 12, v.mesh_ops.len());
        assert_eq!(v.header[9] as usize * 8, v.draws.len());
        assert_eq!(v.header[11] as usize, v.instances.len());
        assert_eq!(v.header[17] as usize * 4, v.audio.len());
        (v.mesh_ops.to_vec(), v.draws.to_vec(), v.instances.len())
    };
    let mut uploaded = 0usize;
    let mut acked = Vec::new();
    for op in ops.as_chunks::<12>().0 {
        match op[0] {
            1 => {
                let bytes = (op[4] + op[6] * 4) as usize;
                if uploaded > 0 && uploaded + bytes > UPLOAD_BUDGET {
                    break;
                }
                uploaded += bytes;
                live.insert(op[1]);
                acked.push(op[1]);
            }
            2 => {
                assert!(
                    live.remove(&op[1]),
                    "destroy of a mesh the host never had: {}",
                    op[1]
                );
            }
            other => panic!("unknown mesh op {other}"),
        }
    }
    for key in &acked {
        g.mesh_ack(*key);
    }
    for d in draws.as_chunks::<8>().0 {
        assert!(live.contains(&d[0]), "draw of non-resident mesh {}", d[0]);
        assert!([1, 2, 4, 8].contains(&d[1]), "draw has {} pass bits", d[1]);
        assert!(
            d[2] as usize + d[3] as usize <= inst_len,
            "instance range out of the buffer"
        );
        assert!(d[3] > 0, "empty draw listed");
    }
    // 1.5 MB is a soft cap per frame: one mesh may exceed it so progress is always possible.
    assert!(
        uploaded <= UPLOAD_BUDGET + 400_000,
        "uploaded {uploaded} bytes in one frame"
    );
    (uploaded, acked)
}

fn drain_ui(g: &mut Game) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        let n = g.ui_poll();
        if n == 0 {
            return out;
        }
        out.push(format!("len {n}"));
    }
}

#[test]
fn title_then_play_keeps_every_invariant() {
    let mut g = Game::new(7, 2);
    g.resize(1280, 720, 1000);
    let mut live = BTreeSet::new();
    let mut max_tri = 0.0f32;
    let mut max_draws = 0.0f32;
    let mut first_playable = None;
    for f in 0..900u32 {
        if f == 20 {
            g.ui_command(br#"{"c":"new_game","seed":7}"#);
            g.input(1, KEY_W, 0.0, 0.0);
        }
        if f == 400 {
            g.input(1, KEY_SHIFT, 0.0, 0.0);
        }
        if f == 600 {
            g.input(1, KEY_SPACE, 0.0, 0.0);
        }
        if f == 604 {
            g.input(2, KEY_SPACE, 0.0, 0.0);
        }
        if f > 40 {
            g.input(3, if f % 120 < 60 { 4.0 } else { -4.0 }, 0.0, 0.0);
        }
        g.frame(f as f64 * 16.667, 16.667);
        host_frame(&mut g, &mut live);
        let v = g.packet().view();
        max_tri = max_tri.max(v.stats[4]);
        max_draws = max_draws.max(v.stats[5]);
        if first_playable.is_none() && v.header[3] & 2 == 0 && f > 20 {
            first_playable = Some(f);
        }
        // The camera never ends up inside the ground.
        let (c, p) = (g.camera_pos(), g.player_pos());
        let ground = g.world().height_at(c.x, c.z) as f64;
        assert!(
            c.y >= ground + 0.2,
            "frame {f}: camera {c:?} under ground {ground}"
        );
        assert!(
            p.y >= g.world().height_at(p.x, p.z) as f64 - 0.05,
            "frame {f}: player under ground"
        );
    }
    drain_ui(&mut g);
    assert!(max_tri <= 500_000.0, "triangles {max_tri}");
    assert!(max_draws <= 300.0, "draws {max_draws}");
    assert!(first_playable.is_some(), "never finished loading");
    let moved = g.player_pos();
    assert!(
        moved.x.hypot(moved.z - g.world().spawn_point().y) > 20.0,
        "player did not walk: {moved:?}"
    );
}

#[test]
fn same_seed_same_input_same_packets() {
    let run = || {
        let mut g = Game::new(11, 2);
        let mut live = BTreeSet::new();
        let mut h = 0xCBF2_9CE4_8422_2325u64;
        for f in 0..240u32 {
            if f == 5 {
                g.ui_command(br#"{"c":"new_game","seed":11}"#);
                g.input(1, KEY_W, 0.0, 0.0);
            }
            g.frame(f as f64 * 16.667, 16.667);
            host_frame(&mut g, &mut live);
            let v = g.packet().view();
            for x in v.uniforms.iter().chain(v.stats.iter().skip(3).take(5)) {
                h = (h ^ x.to_bits() as u64).wrapping_mul(0x100_0000_01B3);
            }
            for d in v.draws {
                h = (h ^ *d as u64).wrapping_mul(0x100_0000_01B3);
            }
        }
        h
    };
    assert_eq!(run(), run());
}

#[test]
fn steady_state_does_not_grow_the_packet_buffers() {
    let mut g = Game::new(3, 2);
    let mut live = BTreeSet::new();
    g.ui_command(br#"{"c":"new_game","seed":3}"#);
    for f in 0..400u32 {
        if f == 3 {
            g.input(1, KEY_W, 0.0, 0.0);
        }
        g.frame(f as f64 * 16.667, 16.667);
        host_frame(&mut g, &mut live);
    }
    // (Mesh-op pointers are left out: an empty list has no allocation, so its address flips with streaming.)
    // After warm-up the packet's arrays must stay where they are: remember both buffers, run on, compare.
    let ptrs = |g: &mut Game| {
        let h = g.packet().view().header;
        [h[4], h[8], h[10], h[14], h[16]]
    };
    g.frame(400.0 * 16.667, 16.667);
    host_frame(&mut g, &mut live);
    let even = ptrs(&mut g);
    g.frame(401.0 * 16.667, 16.667);
    host_frame(&mut g, &mut live);
    let odd = ptrs(&mut g);
    let mut moved = 0;
    for f in 402..800u32 {
        g.frame(f as f64 * 16.667, 16.667);
        host_frame(&mut g, &mut live);
        let want = if f % 2 == 0 { even } else { odd };
        moved += ptrs(&mut g)
            .iter()
            .zip(want)
            .filter(|(a, b)| **a != *b)
            .count();
    }
    assert!(
        moved <= 6,
        "packet arrays reallocated {moved} times in 400 steady frames"
    );
}

#[test]
fn bad_commands_become_errors_not_panics() {
    let mut g = Game::new(1, 2);
    for bad in [
        &b""[..],
        b"{",
        b"[]",
        br#"{"c":7}"#,
        br#"{"c":"nope"}"#,
        br#"{"c":"setting","key":"quality"}"#,
        b"\xff\xfe",
        br#"{"c":"new_game","seed":-5}"#,
        br#"{"c":"new_game","seed":1e300}"#,
    ] {
        g.ui_command(bad);
    }
    let mut errors = 0;
    while g.ui_poll() > 0 {
        errors += 1;
    }
    assert!(errors >= 6, "{errors} messages");
    assert_eq!(g.load_blob(b"nonsense"), 1);
    assert_eq!(g.load_blob(br#"{"v":1}"#), 2);
    assert_eq!(
        g.load_blob(br#"{"v":1,"seed_lo":-1,"seed_hi":0,"time":0,"x":0,"z":0}"#),
        2
    );
}

#[test]
fn save_round_trips() {
    let mut g = Game::new(9, 2);
    g.ui_command(br#"{"c":"new_game","seed":9}"#);
    g.input(1, KEY_W, 0.0, 0.0);
    let mut live = BTreeSet::new();
    for f in 0..200u32 {
        g.frame(f as f64 * 16.667, 16.667);
        host_frame(&mut g, &mut live);
    }
    let blob = g.save_bytes().to_vec();
    let at = g.player_pos();
    let mut h = Game::new(1, 2);
    assert_eq!(h.load_blob(&blob), 0);
    let got = h.player_pos();
    assert!((got.x - at.x).abs() < 1e-6 && (got.z - at.z).abs() < 1e-6);
}
