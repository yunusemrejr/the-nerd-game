//! Winter weather and a twenty-minute day.
use nerd_math::{simplex2, Vec3};

#[derive(Clone, Copy)]
struct DayKey {
    e: f32,
    top: u32,
    hor: u32,
    fog: u32,
    sun: u32,
    intensity: f32,
    ambient: f32,
    density: f32,
}
const DAY_KEYS: [DayKey; 6] = [
    DayKey {
        e: -0.35,
        top: 0x070C28,
        hor: 0x1B2A5C,
        fog: 0x16224A,
        sun: 0x9DB4FF,
        intensity: 0.55,
        ambient: 0.55,
        density: 0.0075,
    },
    DayKey {
        e: -0.10,
        top: 0x17205C,
        hor: 0x4C4488,
        fog: 0x322F6C,
        sun: 0x9DB4FF,
        intensity: 0.35,
        ambient: 0.50,
        density: 0.0085,
    },
    DayKey {
        e: 0.02,
        top: 0x3E4A94,
        hor: 0xE58F7A,
        fog: 0xC98A98,
        sun: 0xFF9A5A,
        intensity: 1.9,
        ambient: 0.62,
        density: 0.0090,
    },
    DayKey {
        e: 0.13,
        top: 0x8FA3D9,
        hor: 0xF3C9B8,
        fog: 0xE3C6D0,
        sun: 0xFFC48A,
        intensity: 2.5,
        ambient: 0.78,
        density: 0.0075,
    },
    DayKey {
        e: 0.32,
        top: 0x7D9CDA,
        hor: 0xDCE5F3,
        fog: 0xCCD9EC,
        sun: 0xFFE8CE,
        intensity: 2.8,
        ambient: 0.88,
        density: 0.0062,
    },
    DayKey {
        e: 0.60,
        top: 0x6C93D6,
        hor: 0xD4E3F5,
        fog: 0xC6D7EE,
        sun: 0xFFF3E0,
        intensity: 3.0,
        ambient: 0.95,
        density: 0.0058,
    },
];
fn rgb(c: u32) -> Vec3 {
    Vec3::new(
        ((c >> 16) & 255) as f32 / 255.0,
        ((c >> 8) & 255) as f32 / 255.0,
        (c & 255) as f32 / 255.0,
    )
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn mix_color(a: u32, b: u32, t: f32) -> Vec3 {
    let a = rgb(a);
    let b = rgb(b);
    a + (b - a) * t
}
fn overcast(c: Vec3, over: f32) -> Vec3 {
    let f = |v: f32, gray: f32| mix(v, gray * (0.35 + 0.65 * (v + 0.3).min(1.0)), over);
    Vec3::new(f(c.x, 0.56), f(c.y, 0.61), f(c.z, 0.70))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    Clear,
    LightSnow,
    HeavySnow,
    Sleet,
    Rain,
    Fog,
}
#[derive(Clone, Copy, Debug)]
pub struct ClimateFrame {
    pub hour: f32,
    pub weather: Weather,
    pub sun_dir: Vec3,
    pub sun_intensity: f32,
    pub sun_color: Vec3,
    pub ambient: f32,
    pub sky_top: Vec3,
    pub sky_horizon: Vec3,
    pub aurora_strength: f32,
    pub fog_color: Vec3,
    pub fog_density: f32,
    pub snow_amount: f32,
    pub rain_amount: f32,
    pub wind_speed: f32,
    pub wind_angle: f32,
    pub slush_wetness: f32,
}
#[derive(Clone, Debug)]
pub struct Climate {
    seed: u64,
    seconds: f64,
    snow: f32,
    rain: f32,
    fog: f32,
    wet: f32,
}
impl Climate {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            seconds: 300.0,
            snow: 0.0,
            rain: 0.0,
            fog: 0.0,
            wet: 0.0,
        }
    }
    pub fn update(&mut self, dt: f32, x: f64, z: f64) -> ClimateFrame {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 10.0)
        } else {
            0.0
        };
        self.seconds += dt as f64;
        let n = simplex2(
            (x / 1500.0) as f32 + (self.seconds / 400.0) as f32,
            (z / 1500.0) as f32,
            self.seed as u32,
        );
        let weather = if n < -0.45 {
            Weather::HeavySnow
        } else if n < -0.15 {
            Weather::LightSnow
        } else if n < 0.1 {
            Weather::Clear
        } else if n < 0.28 {
            Weather::Fog
        } else if n < 0.48 {
            Weather::Sleet
        } else {
            Weather::Rain
        };
        let (snow, rain, fog) = match weather {
            Weather::Clear => (0.0, 0.0, 0.0),
            Weather::LightSnow => (0.35, 0.0, 0.1),
            Weather::HeavySnow => (1.0, 0.0, 0.6),
            Weather::Sleet => (0.5, 0.5, 0.3),
            Weather::Rain => (0.0, 1.0, 0.2),
            Weather::Fog => (0.0, 0.0, 1.0),
        };
        let t = 1.0 - (-dt / 20.0).exp();
        self.snow += (snow - self.snow) * t;
        self.rain += (rain - self.rain) * t;
        self.fog += (fog - self.fog) * t;
        self.wet += (self.rain - self.wet) * (1.0 - (-dt / 120.0).exp());
        let hour = (self.seconds.rem_euclid(1200.0) / 50.0) as f32;
        let a = (hour - 6.0) * std::f32::consts::TAU / 24.0;
        let sun_y = a.sin() * 0.62 - 0.08;
        let sun_x = a.cos() * 0.9;
        let sun = Vec3::new(sun_x, sun_y, -0.38).normalized();
        let moon = Vec3::new(
            -sun_x * 0.7 + 0.2,
            (-sun_y * 1.1 + 0.15).clamp(0.18, 0.62),
            0.45,
        )
        .normalized();
        let w = nerd_math::smoothstep(-0.12, 0.06, sun_y);
        let i = DAY_KEYS
            .windows(2)
            .position(|pair| sun_y <= pair[1].e)
            .unwrap_or(DAY_KEYS.len() - 2);
        let (lo, hi) = (DAY_KEYS[i], DAY_KEYS[i + 1]);
        let t = ((sun_y - lo.e) / (hi.e - lo.e)).clamp(0.0, 1.0);
        let over = self.snow.max(self.rain) * 0.65;
        ClimateFrame {
            hour,
            weather,
            sun_dir: (moon + (sun - moon) * w).normalized(),
            sun_intensity: mix(lo.intensity, hi.intensity, t) * (1.0 - 0.55 * over),
            sun_color: mix_color(lo.sun, hi.sun, t),
            ambient: mix(lo.ambient, hi.ambient, t) * (1.0 + 0.1 * over),
            sky_top: overcast(mix_color(lo.top, hi.top, t), over),
            sky_horizon: overcast(mix_color(lo.hor, hi.hor, t), over),
            aurora_strength: (1.0 - nerd_math::smoothstep(-0.22, -0.05, sun_y))
                * 0.9
                * (1.0 - over),
            fog_color: overcast(mix_color(lo.fog, hi.fog, t), over),
            fog_density: mix(lo.density, hi.density, t) * (1.0 + 1.6 * over * 1.3),
            snow_amount: self.snow,
            rain_amount: self.rain,
            wind_speed: 2.0 + n.abs() * 6.0,
            wind_angle: n * 3.0,
            slush_wetness: self.wet,
        }
    }
}

#[cfg(test)]
mod lighting_tests {
    use super::*;
    #[test]
    fn fixture_noon_and_midnight() {
        let mut c = Climate::new(1);
        c.seconds = 600.0;
        let noon = c.update(0.0, 0.0, 0.0);
        assert!((noon.sun_intensity - (2.8 + 0.2 * (0.54 - 0.32) / 0.28)).abs() < 0.0001);
        assert!((noon.ambient - (0.88 + 0.07 * (0.54 - 0.32) / 0.28)).abs() < 0.0001);
        assert!(
            (noon.sky_top.x - (108.0 + (125.0 - 108.0) * (0.60 - 0.54) / 0.28) / 255.0).abs()
                < 0.0001
        );
        c.seconds = 0.0;
        let night = c.update(0.0, 0.0, 0.0);
        assert_eq!(night.sky_top, rgb(0x070C28));
        assert_eq!(night.fog_color, rgb(0x16224A));
        assert!((night.sun_intensity - 0.55).abs() < 0.0001);
        assert!((night.fog_density - 0.0075).abs() < 0.0001);
    }
}
