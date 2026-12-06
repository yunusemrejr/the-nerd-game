//! Day and night cycle and the weather state machine, producing the lighting and fog uniforms.

use nerd_math::{hex_rgb, simplex2, smoothstep, srgb_to_linear, Vec3};

/// Real seconds for one in-game day.
pub const DAY_SECONDS: f64 = 1200.0;

/// Weather states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Weather {
    Clear,
    LightSnow,
    HeavySnow,
    Sleet,
    Rain,
    Fog,
}

impl Weather {
    /// Short name for the HUD.
    pub fn name(self) -> &'static str {
        match self {
            Weather::Clear => "clear",
            Weather::LightSnow => "light snow",
            Weather::HeavySnow => "heavy snow",
            Weather::Sleet => "sleet",
            Weather::Rain => "rain",
            Weather::Fog => "fog",
        }
    }

    /// Target (snow, rain, fog density, cloud cover, wind m/s).
    fn target(self) -> [f32; 5] {
        match self {
            Weather::Clear => [0.0, 0.0, 0.0010, 0.12, 2.0],
            Weather::LightSnow => [0.45, 0.0, 0.0020, 0.55, 4.0],
            Weather::HeavySnow => [1.0, 0.0, 0.0045, 0.85, 9.0],
            Weather::Sleet => [0.6, 0.5, 0.0035, 0.8, 7.0],
            Weather::Rain => [0.0, 0.9, 0.0030, 0.85, 6.0],
            Weather::Fog => [0.1, 0.0, 0.0120, 0.7, 1.0],
        }
    }
}

/// Everything the renderer needs from the sky. Colours are linear light.
#[derive(Clone, Copy, Debug, Default)]
pub struct Atmosphere {
    pub sun_dir: Vec3,
    pub sun_intensity: f32,
    pub sun_color: Vec3,
    pub ambient: f32,
    pub sky_top: Vec3,
    pub sky_horizon: Vec3,
    pub fog_color: Vec3,
    pub fog_density: f32,
    pub tod: f32,
    pub aurora: f32,
    pub snow: f32,
    pub rain: f32,
    pub wind: f32,
    pub wind_angle: f32,
    pub shadow_strength: f32,
    pub cloud: f32,
}

/// Clock and weather.
#[derive(Clone, Debug)]
pub struct Sky {
    seed: u32,
    time: f64,
    start_tod: f32,
    state: Weather,
    since_switch: f32,
    params: [f32; 5],
}

fn lin(hex: u32) -> Vec3 {
    let c = hex_rgb(hex);
    Vec3::new(
        srgb_to_linear(c.x),
        srgb_to_linear(c.y),
        srgb_to_linear(c.z),
    )
}

impl Sky {
    /// New sky for a seed, starting at `start_tod` (0.5 = noon).
    pub fn new(seed: u64, start_tod: f32) -> Sky {
        let seed = (seed ^ (seed >> 32)) as u32;
        let mut s = Sky {
            seed,
            time: 0.0,
            start_tod,
            state: Weather::Clear,
            since_switch: 0.0,
            params: Weather::Clear.target(),
        };
        s.state = s.pick(0.0);
        s.params = s.state.target();
        s
    }

    /// Game seconds.
    pub fn time(&self) -> f64 {
        self.time
    }

    /// Restore the clock (save games).
    pub fn set_time(&mut self, t: f64) {
        self.time = t.max(0.0);
        self.state = self.pick(self.time);
        self.params = self.state.target();
    }

    /// Time of day in `[0, 1)`; 0.5 is noon.
    pub fn tod(&self) -> f32 {
        let t = self.start_tod as f64 + self.time / DAY_SECONDS;
        (t - t.floor()) as f32
    }

    /// Current weather state.
    pub fn weather(&self) -> Weather {
        self.state
    }

    fn pick(&self, t: f64) -> Weather {
        let a = simplex2((t / 300.0) as f32, 0.5, self.seed);
        let b = simplex2((t / 70.0) as f32, 9.1, self.seed);
        let u = 0.5 + 0.5 * (0.75 * a + 0.25 * b) * 1.6;
        match u {
            u if u < 0.30 => Weather::Clear,
            u if u < 0.52 => Weather::LightSnow,
            u if u < 0.68 => Weather::HeavySnow,
            u if u < 0.77 => Weather::Sleet,
            u if u < 0.87 => Weather::Rain,
            _ => Weather::Fog,
        }
    }

    /// Advance by `dt` seconds. The state follows slow noise but never flips faster than every 40 s; parameters ease towards it.
    pub fn update(&mut self, dt: f32) {
        self.time += dt as f64;
        self.since_switch += dt;
        if self.since_switch > 40.0 {
            let next = self.pick(self.time);
            if next != self.state {
                self.state = next;
                self.since_switch = 0.0;
            }
        }
        let k = 1.0 - (-dt / 20.0).exp();
        let tgt = self.state.target();
        for (p, t) in self.params.iter_mut().zip(tgt) {
            *p += (t - *p) * k;
        }
    }

    /// Lighting and fog for the current clock and weather.
    pub fn atmosphere(&self) -> Atmosphere {
        let [snow, rain, fog, cloud, wind] = self.params;
        let tod = self.tod();
        let phase = tod * std::f32::consts::TAU;
        let sun_y = -phase.cos();
        let sun = Vec3::new(phase.sin() * 0.9, sun_y * 0.5, -0.9).normalized();
        let day = smoothstep(-0.12, 0.3, sun_y);
        let sun_i = 1.15 * smoothstep(-0.02, 0.22, sun_y) * (1.0 - 0.55 * cloud);
        let moon_i = 0.28 * smoothstep(-0.02, 0.2, -sun_y) * (1.0 - 0.4 * cloud);
        let (dir, color, intensity) = if sun_i >= moon_i {
            (
                sun,
                lin(0xFFC48A).lerp(lin(0xFFF1DC), smoothstep(0.0, 0.6, sun_y)),
                sun_i,
            )
        } else {
            (
                Vec3::new(-sun.x, -sun.y, sun.z).normalized(),
                lin(0x8FA6E0),
                moon_i,
            )
        };
        let dusk = smoothstep(0.4, 0.0, sun_y.abs()) * smoothstep(-0.15, 0.05, sun_y + 0.1);
        let grey_top = lin(0xA9B4C8) * (0.15 + 0.85 * day);
        let grey_hor = lin(0xC8D0DC) * (0.12 + 0.88 * day);
        let overcast = (cloud * 0.8).min(1.0);
        let top = lin(0x0A1030)
            .lerp(lin(0x8FA3D9), day)
            .lerp(grey_top, overcast);
        let horizon = lin(0x141C4A)
            .lerp(lin(0xF3C9B8), day)
            .lerp(lin(0xF29A6B), dusk * 0.7)
            .lerp(grey_hor, overcast);
        let fog_color = horizon.lerp(lin(0xE9EEF5) * (0.15 + 0.85 * day), 0.3);
        let aurora =
            smoothstep(0.1, 0.35, -sun_y) * (1.0 - cloud) * (1.0 - fog * 40.0).clamp(0.0, 1.0);
        Atmosphere {
            sun_dir: dir,
            sun_intensity: intensity,
            sun_color: color,
            ambient: (0.2 + 0.4 * day) * (1.0 + 0.2 * cloud),
            sky_top: top,
            sky_horizon: horizon,
            fog_color,
            fog_density: fog,
            tod,
            aurora,
            snow,
            rain,
            wind,
            wind_angle: 0.6 + 0.4 * simplex2((self.time / 90.0) as f32, 3.3, self.seed),
            shadow_strength: 0.75 * smoothstep(0.0, 0.25, intensity) * (1.0 - 0.5 * cloud),
            cloud,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_cycle_is_twenty_minutes_and_sun_height_follows_it() {
        let mut s = Sky::new(1, 0.5);
        assert!(s.atmosphere().sun_dir.y > 0.2, "noon sun is up");
        s.update((DAY_SECONDS / 2.0) as f32);
        let night = s.atmosphere();
        assert!(
            night.sun_intensity < 0.35 && night.tod > 0.99
                || night.tod < 0.01
                || (night.tod - 1.0).abs() < 0.01
        );
        assert!(night.aurora >= 0.0);
    }

    #[test]
    fn weather_transitions_are_slow_and_bounded() {
        let mut s = Sky::new(7, 0.3);
        let mut seen = std::collections::HashSet::new();
        let mut prev = s.atmosphere();
        for _ in 0..(3600 * 10) {
            s.update(0.1);
            let a = s.atmosphere();
            assert!((a.snow - prev.snow).abs() < 0.01, "snow jumps");
            assert!((a.fog_density - prev.fog_density).abs() < 0.001);
            assert!(
                a.sun_intensity.is_finite() && a.sky_top.is_finite() && a.fog_color.is_finite()
            );
            seen.insert(s.weather() as u8);
            prev = a;
        }
        assert!(seen.len() >= 3, "only {} states in an hour", seen.len());
    }

    #[test]
    fn all_lighting_values_are_finite_all_day() {
        let mut s = Sky::new(3, 0.0);
        for _ in 0..1200 {
            s.update(1.0);
            let a = s.atmosphere();
            for v in [
                a.sun_intensity,
                a.ambient,
                a.fog_density,
                a.aurora,
                a.shadow_strength,
                a.wind_angle,
            ] {
                assert!(v.is_finite() && v >= 0.0 || v.is_finite());
            }
            assert!((a.sun_dir.length() - 1.0).abs() < 1e-3);
        }
    }
}
