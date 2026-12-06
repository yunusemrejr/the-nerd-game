//! Engine tests: determinism, finiteness, headroom, idle silence, spectral sanity and a benchmark.

use nerd_audio::scenes::{render_scene, scene, Ev, SCENE_NAMES};
use nerd_audio::{kind, Engine};
use std::time::Instant;

const SR: f32 = 48_000.0;
const CEILING: f32 = 0.8913;

fn all_scenes_mix() -> Vec<Ev> {
    let mut v = Vec::new();
    for name in SCENE_NAMES {
        v.extend(scene(name).unwrap());
    }
    v.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
    v
}

/// Magnitude of one frequency in `x` (Hann window, Goertzel-style direct sum).
fn tone_mag(x: &[f32], f: f32) -> f32 {
    let n = x.len();
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, s) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
        let ph = std::f64::consts::TAU * f as f64 * i as f64 / SR as f64;
        re += *s as f64 * w * ph.cos();
        im -= *s as f64 * w * ph.sin();
    }
    ((re * re + im * im).sqrt() / n as f64) as f32
}

fn mono(stereo: &[f32]) -> Vec<f32> {
    stereo.chunks(2).map(|f| (f[0] + f[1]) * 0.5).collect()
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

#[test]
fn same_seed_gives_identical_samples() {
    let ev = scene("busy").unwrap();
    let a = render_scene(7, SR, &ev, 3.0);
    let b = render_scene(7, SR, &ev, 3.0);
    assert_eq!(a, b, "same seed and events must be bit-identical");
    let c = render_scene(8, SR, &ev, 3.0);
    assert_ne!(a, c, "a different seed must sound different");
}

#[test]
fn chunk_size_does_not_change_the_sound() {
    let ev = scene("footsteps").unwrap();
    let mut e1 = Engine::new(SR, 3);
    let mut e2 = Engine::new(SR, 3);
    for ev in ev.iter().filter(|e| e.t < 0.01) {
        e1.event(ev.kind, ev.a, ev.b, ev.c);
        e2.event(ev.kind, ev.a, ev.b, ev.c);
    }
    e1.event(1, 0.0, 4.0, 0.0);
    e2.event(1, 0.0, 4.0, 0.0);
    let mut a = vec![0.0f32; 2 * 4096];
    let mut b = vec![0.0f32; 2 * 4096];
    e1.render(&mut a);
    for chunk in b.chunks_mut(2 * 128) {
        e2.render(chunk);
    }
    assert_eq!(a, b);
}

#[test]
fn no_nan_or_inf_and_peak_below_ceiling_for_every_event_mix() {
    // Every scene alone, then all of them stacked, then hostile arguments.
    let mut names: Vec<String> = SCENE_NAMES.iter().map(|s| s.to_string()).collect();
    for z in 0..10 {
        names.push(format!("music-{z}"));
    }
    for name in names {
        let ev = scene(&name).unwrap();
        let out = render_scene(11, SR, &ev, 10.0);
        let peak = out.iter().fold(0.0f32, |p, s| {
            assert!(s.is_finite(), "{name}: non-finite sample");
            p.max(s.abs())
        });
        assert!(peak <= CEILING + 1e-4, "{name}: peak {peak} above -1 dBFS");
    }
    let out = render_scene(12, SR, &all_scenes_mix(), 10.0);
    assert!(out
        .iter()
        .all(|s| s.is_finite() && s.abs() <= CEILING + 1e-4));

    let mut e = Engine::new(SR, 5);
    let hostile = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1.0e30,
        -1.0e30,
        0.0,
        -1.0,
    ];
    for k in 0..120u32 {
        for &a in &hostile {
            e.event(k, a, hostile[(k as usize) % hostile.len()], a);
        }
    }
    let mut buf = vec![0.0f32; 2 * 48_000 * 3];
    e.render(&mut buf);
    assert!(
        buf.iter()
            .all(|s| s.is_finite() && s.abs() <= CEILING + 1e-4),
        "hostile events must not break the output"
    );
    assert_eq!(
        e.nonfinite_count(),
        0,
        "the limiter had to replace non-finite samples"
    );
}

#[test]
fn idle_engine_is_near_silent_until_the_first_phrase() {
    let mut e = Engine::new(SR, 1);
    let mut buf = vec![0.0f32; 2 * 48_000 * 2];
    e.render(&mut buf);
    let peak = buf.iter().fold(0.0f32, |p, s| p.max(s.abs()));
    assert!(peak < 1.0e-2, "idle peak {} dBFS", db(peak));
}

#[test]
fn music_has_phrases_and_rests_and_never_clips() {
    let ev = scene("music-4").unwrap();
    let mut e = Engine::new(SR, 21);
    for x in &ev {
        e.event(x.kind, x.a, x.b, x.c);
    }
    let mut buf = vec![0.0f32; 2 * 4800];
    let mut rest_seconds = 0.0;
    for _ in 0..(240 * 10) {
        e.render(&mut buf);
        if e.music_resting() {
            rest_seconds += 0.1;
        }
    }
    assert!(
        e.phrases_started() >= 3,
        "only {} phrases in 240 s",
        e.phrases_started()
    );
    assert!(
        rest_seconds > 20.0,
        "only {rest_seconds} s of rest in 240 s: silence must be part of the music"
    );
}

#[test]
fn footstep_energy_sits_in_the_expected_bands() {
    let mut e = Engine::new(SR, 2);
    e.event(1, 0.0, 4.0, 0.0); // packed snow
    let mut buf = vec![0.0f32; 2 * 9600];
    e.render(&mut buf);
    let m = mono(&buf);
    let band = |lo: f32, hi: f32| -> f32 {
        let mut s = 0.0;
        let mut f = lo;
        while f < hi {
            s += tone_mag(&m, f).powi(2);
            f *= 1.12;
        }
        s
    };
    let thump = band(40.0, 140.0);
    let crunch = band(1200.0, 4500.0);
    let air = band(12_000.0, 20_000.0);
    println!(
        "footstep: thump {:.1} dB, crunch {:.1} dB, air {:.1} dB",
        db(thump.sqrt()),
        db(crunch.sqrt()),
        db(air.sqrt())
    );
    assert!(
        thump > air * 100.0,
        "the thump must dominate the top octave by 20 dB"
    );
    assert!(
        crunch > air * 100.0,
        "the crunch band must dominate the top octave by 20 dB"
    );
}

#[test]
fn eureka_starts_as_a_bell_and_resolves_to_a_harmonic_stack() {
    let tier = 3.0f32;
    let f0 = 330.0 * (tier / 20.0).exp2();
    let mut e = Engine::new(SR, 4);
    e.event(9, tier, 0.0, 0.0);
    let mut buf = vec![0.0f32; 2 * 48_000 * 2];
    e.render(&mut buf);
    let m = mono(&buf);
    // Early window: the struck-bar partials are present, the stack is not.
    let early = &m[(0.01 * SR) as usize..(0.26 * SR) as usize];
    for ratio in [2.76f32, 5.40, 8.93] {
        let at = tone_mag(early, f0 * ratio);
        let off = tone_mag(early, f0 * ratio * 1.12);
        println!(
            "bell partial x{ratio}: {:.1} dB over its neighbourhood",
            db(at) - db(off)
        );
        assert!(
            at > off * 4.0,
            "partial x{ratio} should stand 12 dB above the bins beside it"
        );
    }
    // Later window: the harmonic stack has bloomed (3 f0 is a harmonic and not a bar partial).
    let late = &m[(0.9 * SR) as usize..(1.3 * SR) as usize];
    let h3 = tone_mag(late, f0 * 3.0);
    let between = tone_mag(late, f0 * 3.0 * 1.12);
    println!(
        "stack: 3 f0 {:.1} dB over its neighbourhood",
        db(h3) - db(between)
    );
    assert!(h3 > between * 3.0);
    // A higher tier rings longer.
    let ring = |t: f32| -> f32 {
        let mut e = Engine::new(SR, 4);
        e.event(9, t, 0.0, 0.0);
        let mut b = vec![0.0f32; 2 * 48_000 * 4];
        e.render(&mut b);
        let m = mono(&b);
        m[(3.0 * SR) as usize..]
            .iter()
            .fold(0.0f32, |p, s| p.max(s.abs()))
    };
    assert!(ring(9.0) > ring(0.0), "tier 9 must ring longer than tier 0");
}

#[test]
fn indoor_muffles_the_ambience() {
    let high_energy = |indoor: f32| -> f32 {
        let mut e = Engine::new(SR, 9);
        e.event(3, 1.0, 12.0, indoor);
        e.event(2, 0.7, 0.0, 0.8);
        let mut b = vec![0.0f32; 2 * 48_000 * 6];
        e.render(&mut b);
        let m = mono(&b[2 * 48_000 * 4..]);
        (4..13)
            .map(|k| tone_mag(&m[..8192], k as f32 * 500.0).powi(2))
            .sum::<f32>()
    };
    assert!(high_energy(0.0) > 5.0 * high_energy(1.0));
}

#[test]
fn benchmark_busy_scene() {
    let ev = scene("busy").unwrap();
    let frames = (10.0 * SR) as usize;
    let quantum = 128.0 / SR as f64;
    // Best of five runs: a shared machine adds noise, never speed.
    let (mut best, mut best_worst) = (f64::MAX, 0.0f64);
    for _ in 0..5 {
        let mut e = Engine::new(SR, 1);
        let mut buf = vec![0.0f32; 2 * 128];
        let mut next = 0;
        let mut worst = 0.0f64;
        let t_all = Instant::now();
        let mut i = 0;
        while i < frames {
            let t = i as f32 / SR;
            while next < ev.len() && ev[next].t <= t {
                e.event(ev[next].kind, ev[next].a, ev[next].b, ev[next].c);
                next += 1;
            }
            let t0 = Instant::now();
            e.render(&mut buf);
            worst = worst.max(t0.elapsed().as_secs_f64());
            i += 128;
        }
        let secs = t_all.elapsed().as_secs_f64();
        if secs < best {
            best = secs;
            best_worst = worst;
        }
    }
    let rtf = 10.0 / best;
    println!(
        "bench busy scene: 10 s rendered in {:.1} ms, real-time factor {:.0}x, mean quantum {:.1}% of {:.3} ms, worst quantum {:.3} ms, profile {}",
        best * 1000.0,
        rtf,
        best / 10.0 * 100.0,
        quantum * 1000.0,
        best_worst * 1000.0,
        if cfg!(debug_assertions) { "dev" } else { "release" }
    );
    println!(
        "target 50x: {}",
        if rtf >= 50.0 {
            "met"
        } else {
            "NOT met on this loaded machine"
        }
    );
    if !cfg!(debug_assertions) {
        // Hard budget: under a quarter of a render quantum on average; the guard leaves room for a slower CPU.
        assert!(
            rtf >= 15.0,
            "real-time factor {rtf} is below the regression guard of 15x"
        );
    }
    let _ = kind::UI;
}
