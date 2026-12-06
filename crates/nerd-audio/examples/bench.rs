//! Time every scene: `cargo run -p nerd-audio --release --example bench`
use nerd_audio::scenes::{render_scene, scene, SCENE_NAMES};
use std::time::Instant;

fn main() {
    for name in SCENE_NAMES {
        let ev = scene(name).unwrap();
        let t0 = Instant::now();
        let out = render_scene(1, 48_000.0, &ev, 5.0);
        let dt = t0.elapsed().as_secs_f64();
        println!(
            "{name:10} 5 s in {:7.1} ms  = {:5.0}x real time ({} samples)",
            dt * 1000.0,
            5.0 / dt,
            out.len()
        );
    }
    let t0 = Instant::now();
    let _ = render_scene(1, 48_000.0, &[], 5.0);
    println!(
        "empty      5 s in {:7.1} ms",
        t0.elapsed().as_secs_f64() * 1000.0
    );
}
