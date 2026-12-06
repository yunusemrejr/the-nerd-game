//! Render a scripted scene to a 16-bit stereo WAV.
//!
//! `cargo run -p nerd-audio --release --example render_wav -- <scene> <seconds> <out.wav> [seed]`

use nerd_audio::scenes::{render_scene, scene, SCENE_NAMES};
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!(
            "usage: render_wav <scene> <seconds> <out.wav> [seed]\nscenes: {}",
            SCENE_NAMES.join(", ")
        );
        std::process::exit(2);
    }
    let Some(events) = scene(&args[0]) else {
        eprintln!(
            "unknown scene {:?}; scenes: {} (music-0 .. music-9)",
            args[0],
            SCENE_NAMES.join(", ")
        );
        std::process::exit(2);
    };
    let seconds: f32 = args[1].parse().unwrap_or_else(|_| {
        eprintln!("seconds must be a number");
        std::process::exit(2);
    });
    let seed: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
    let sr = 48_000u32;
    let samples = render_scene(seed, sr as f32, &events, seconds.clamp(0.1, 600.0));
    let bytes = samples.len() * 2;
    let mut data = Vec::with_capacity(44 + bytes);
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + bytes as u32).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&sr.to_le_bytes());
    data.extend_from_slice(&(sr * 4).to_le_bytes());
    data.extend_from_slice(&4u16.to_le_bytes());
    data.extend_from_slice(&16u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&(bytes as u32).to_le_bytes());
    let mut peak = 0.0f32;
    for s in &samples {
        peak = peak.max(s.abs());
        data.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    let mut f = std::fs::File::create(&args[2]).unwrap_or_else(|e| {
        eprintln!("cannot create {}: {e}", args[2]);
        std::process::exit(1);
    });
    f.write_all(&data).expect("write wav");
    println!(
        "{} {:.1}s peak {:.1} dBFS -> {}",
        args[0],
        seconds,
        20.0 * peak.max(1e-9).log10(),
        args[2]
    );
}
