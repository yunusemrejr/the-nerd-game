//! Scripted event timelines used by the WAV example, the tests and the benchmark.

use crate::engine::kind;

/// One scripted event at `t` seconds.
#[derive(Clone, Copy, Debug)]
pub struct Ev {
    pub t: f32,
    pub kind: u32,
    pub a: f32,
    pub b: f32,
    pub c: f32,
}

fn ev(t: f32, kind: u32, a: f32, b: f32, c: f32) -> Ev {
    Ev { t, kind, a, b, c }
}

/// Names understood by [`scene`] (`music-<zone>` also takes any zone 0..9).
pub const SCENE_NAMES: &[&str] = &[
    "footsteps",
    "wind",
    "snow",
    "rain",
    "indoor",
    "pen",
    "eureka0",
    "eureka5",
    "eureka9",
    "ui",
    "creatures",
    "doors",
    "thunder",
    "music-0",
    "music-4",
    "busy",
];

/// Timeline for a named scene, or `None` for an unknown name.
pub fn scene(name: &str) -> Option<Vec<Ev>> {
    let mut v: Vec<Ev> = Vec::new();
    match name {
        "footsteps" => {
            v.push(ev(0.0, kind::AMBIENCE, 0.0, 0.0, 0.0));
            for s in 0..7 {
                for i in 0..4 {
                    v.push(ev(
                        s as f32 * 2.4 + i as f32 * 0.5,
                        kind::FOOTSTEP,
                        s as f32,
                        3.0 + i as f32 * 0.6,
                        if i % 2 == 0 { -0.2 } else { 0.2 },
                    ));
                }
            }
        }
        "wind" => {
            for i in 0..12 {
                v.push(ev(i as f32 * 0.25, kind::AMBIENCE, 0.8, 0.0, 0.0));
            }
        }
        "snow" => v.push(ev(0.0, kind::AMBIENCE, 0.15, 0.9, 0.0)),
        "rain" => v.push(ev(0.0, kind::AMBIENCE, 0.2, 0.0, 0.8)),
        "indoor" => {
            v.push(ev(0.0, kind::AMBIENCE, 0.4, 0.2, 0.7));
            v.push(ev(0.0, kind::ZONE, 1.0, 12.0, 0.0));
            v.push(ev(6.0, kind::ZONE, 1.0, 12.0, 1.0));
            for i in 0..4 {
                v.push(ev(7.0 + i as f32 * 0.5, kind::FOOTSTEP, 3.0, 3.0, 0.0));
            }
        }
        "pen" => {
            let mut t = 0.2;
            while t < 2.2 {
                let x = (t - 0.2) / 2.0;
                v.push(ev(
                    t,
                    kind::INK,
                    0.3 + 0.6 * (x * 6.0).sin().abs(),
                    0.2 + 0.7 * x,
                    0.0,
                ));
                t += 1.0 / 30.0;
            }
            v.push(ev(2.25, kind::INK, 0.0, 0.0, 0.0));
        }
        "eureka0" => v.push(ev(0.2, kind::EUREKA, 0.0, 0.0, 0.0)),
        "eureka5" => v.push(ev(0.2, kind::EUREKA, 5.0, 0.0, 0.0)),
        "eureka9" => v.push(ev(0.2, kind::EUREKA, 9.0, 0.0, 0.0)),
        "ui" => {
            for i in 0..6 {
                v.push(ev(0.2 + i as f32 * 0.8, kind::UI, i as f32, 0.0, 0.0));
            }
        }
        "creatures" => {
            for i in 0..5 {
                v.push(ev(
                    0.2 + i as f32 * 1.4,
                    kind::CREATURE,
                    i as f32,
                    0.2,
                    -0.3,
                ));
            }
            v.push(ev(7.4, kind::CREATURE, 2.0, 0.9, 0.5));
        }
        "doors" => {
            v.push(ev(0.2, kind::DOOR, 1.0, 0.0, 0.0));
            v.push(ev(1.6, kind::DOOR, 0.0, 0.0, 0.0));
            v.push(ev(3.0, kind::DOOR, 1.0, 1.0, 0.0));
            v.push(ev(4.4, kind::DOOR, 0.0, 1.0, 0.0));
        }
        "thunder" => {
            v.push(ev(0.2, kind::THUNDER, 0.1, 0.0, 0.0));
            v.push(ev(8.0, kind::THUNDER, 0.8, 0.0, 0.0));
        }
        "busy" => {
            v.push(ev(0.0, kind::AMBIENCE, 0.7, 0.4, 0.6));
            v.push(ev(0.0, kind::ZONE, 4.0, 20.0, 0.0));
            v.push(ev(0.0, kind::MOOD, 0.7, 0.4, 0.8));
            let mut t = 0.3;
            while t < 10.0 {
                v.push(ev(
                    t,
                    kind::FOOTSTEP,
                    ((t * 2.0) as u32 % 7) as f32,
                    4.5,
                    0.1,
                ));
                t += 0.35;
            }
            for i in 0..8 {
                let t0 = 0.5 + i as f32 * 1.2;
                v.push(ev(t0, kind::CREATURE, (i % 5) as f32, 0.3, 0.2));
                v.push(ev(t0 + 0.2, kind::UI, (i % 6) as f32, 0.0, 0.0));
            }
            v.push(ev(1.0, kind::EUREKA, 9.0, 0.0, 0.0));
            v.push(ev(5.0, kind::EUREKA, 6.0, 0.0, 0.0));
            v.push(ev(3.0, kind::THUNDER, 0.3, 0.0, 0.0));
            v.push(ev(6.0, kind::DOOR, 1.0, 1.0, 0.0));
            let mut t = 2.0;
            while t < 4.0 {
                v.push(ev(t, kind::INK, 0.7, 0.8, 0.0));
                t += 1.0 / 30.0;
            }
            v.push(ev(4.05, kind::INK, 0.0, 0.0, 0.0));
        }
        other => {
            let zone: usize = other.strip_prefix("music-")?.parse().ok()?;
            if zone > 9 {
                return None;
            }
            v.push(ev(0.0, kind::ZONE, zone as f32, 12.0, 0.0));
            v.push(ev(0.0, kind::MOOD, 0.45, 0.25, 0.5));
            v.push(ev(0.0, kind::AMBIENCE, 0.0, 0.0, 0.0));
        }
    }
    v.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    Some(v)
}

/// Render `seconds` of a scripted scene into interleaved stereo samples, in 128-frame quanta.
pub fn render_scene(seed: u64, sample_rate: f32, events: &[Ev], seconds: f32) -> Vec<f32> {
    let mut e = crate::Engine::new(sample_rate, seed);
    let frames = (seconds * sample_rate) as usize;
    let mut out = vec![0.0f32; frames * 2];
    let mut i = 0;
    let mut next = 0;
    while i < frames {
        let n = 128.min(frames - i);
        let t = i as f32 / sample_rate;
        while next < events.len() && events[next].t <= t {
            let ev = events[next];
            e.event(ev.kind, ev.a, ev.b, ev.c);
            next += 1;
        }
        e.render(&mut out[i * 2..(i + n) * 2]);
        i += n;
    }
    out
}
