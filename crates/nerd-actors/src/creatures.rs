//! Cryo-fauna geometry and deterministic motion laws.
use nerd_gfx::{material, AoParams, MeshBuilder, MeshData};
use nerd_math::{DVec3, Vec3};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreatureSpecies {
    SineHare,
    OrbitFox,
    PendulumElk,
    BounceBoar,
}
pub struct CreatureMeshes {
    pub parts: Vec<MeshData>,
}
fn make(seed: u64, f: impl FnOnce(&mut MeshBuilder)) -> MeshData {
    let mut b = MeshBuilder::with_seed(seed);
    b.jitter(0.035);
    f(&mut b);
    b.bake_ao(&AoParams::default(), &[]);
    b.finish()
}
impl CreatureMeshes {
    pub fn build(species: CreatureSpecies) -> Self {
        let s = species as u64;
        let body = make(s, |b| {
            b.color(match species {
                CreatureSpecies::SineHare => 0xc0b9af,
                CreatureSpecies::OrbitFox => 0xb87952,
                CreatureSpecies::PendulumElk => 0x827466,
                CreatureSpecies::BounceBoar => 0x766459,
            })
            .material(material::FUR);
            b.add_icosphere(Vec3::new(0.0, 0.4, 0.0), 0.35, 1);
        });
        let head = make(s + 10, |b| {
            b.color(0xb9a99a).material(material::FUR);
            b.add_icosphere(Vec3::new(0.0, 0.0, 0.0), 0.19, 1);
            match species {
                CreatureSpecies::SineHare => {
                    for x in [-0.09, 0.09] {
                        b.add_cylinder(Vec3::new(x, 0.1, 0.0), 0.4, 0.055, 0.015, 6, true);
                    }
                }
                CreatureSpecies::OrbitFox => {
                    for x in [-0.11, 0.11] {
                        b.add_cone(Vec3::new(x, 0.1, 0.0), 0.18, 0.08, 5, true);
                    }
                }
                CreatureSpecies::BounceBoar => {
                    b.color(0xd8e7e9).material(material::ICE);
                    for x in [-0.13, 0.13] {
                        b.add_cone(Vec3::new(x, -0.08, 0.17), 0.15, 0.035, 5, true);
                    }
                }
                CreatureSpecies::PendulumElk => {}
            }
        });
        // Each leg is modeled around its own shoulder/hip pivot.
        let legs: Vec<_> = (0..4)
            .map(|i| {
                make(s + 20 + i, |b| {
                    b.color(0x665b54).material(material::FUR);
                    b.add_cylinder(Vec3::new(0.0, -0.32, 0.0), 0.32, 0.06, 0.07, 6, true);
                })
            })
            .collect();
        let extra = make(s + 30, |b| {
            b.color(0xb6d6dd).material(material::ICE);
            match species {
                CreatureSpecies::PendulumElk => {
                    for x in [-0.14, 0.14] {
                        b.add_cylinder(Vec3::new(x, 0.0, 0.0), 0.45, 0.045, 0.02, 6, true);
                        b.add_cone(Vec3::new(x * 1.7, 0.23, 0.0), 0.25, 0.04, 5, true);
                    }
                }
                CreatureSpecies::OrbitFox => {
                    b.color(0xad7350).material(material::FUR);
                    b.add_icosphere(Vec3::new(0.0, 0.0, -0.2), 0.24, 1);
                    b.color(0xc6e1e5).material(material::ICE);
                    b.add_icosphere(Vec3::new(0.0, 0.04, -0.4), 0.11, 0);
                }
                _ => {
                    b.add_icosphere(Vec3::ZERO, 0.045, 0);
                }
            }
        });
        Self {
            parts: [vec![body, head, extra], legs].concat(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct CreatureActor {
    pub species: CreatureSpecies,
    pub position: DVec3,
    pub anchor: DVec3,
    pub velocity: DVec3,
    pub amplitude: f64,
    pub frequency: f64,
    pub phase: f64,
    pub radius: f64,
    pub eccentricity: f64,
    pub restitution: f64,
    pub bounds: f64,
    pub antler_angle: f64,
    /// Turn of the model about the vertical axis: 0 faces +z, towards +x positive.
    pub yaw: f32,
}
impl CreatureActor {
    pub fn new(species: CreatureSpecies, anchor: DVec3) -> Self {
        // The hare's hop is low and quick; the antlers of the elk swing wide.
        let (amplitude, frequency, bounds) = match species {
            CreatureSpecies::SineHare => (0.22, 2.4, 5.0),
            _ => (0.5, 1.0, 4.0),
        };
        Self {
            species,
            position: anchor,
            anchor,
            velocity: DVec3::new(1.0, 0.0, 0.7),
            amplitude,
            frequency,
            phase: 0.0,
            radius: 3.0,
            eccentricity: 0.3,
            restitution: 1.0,
            bounds,
            antler_angle: 0.0,
            yaw: 0.0,
        }
    }

    /// Turn towards where the last step went, over about a tenth of a second.
    fn face_motion(&mut self, before: DVec3, dt: f64) {
        let (dx, dz) = (self.position.x - before.x, self.position.z - before.z);
        let moved = dx.hypot(dz);
        // A creature that stands keeps its direction; so does one put somewhere else.
        if !(1e-6..2.0).contains(&moved) {
            return;
        }
        let tau = std::f64::consts::TAU;
        let turn = (dx.atan2(dz) - f64::from(self.yaw)).rem_euclid(tau);
        let turn = if turn > tau / 2.0 { turn - tau } else { turn };
        let eased = f64::from(self.yaw) + turn * (1.0 - (-10.0 * dt).exp());
        self.yaw = eased.rem_euclid(tau) as f32;
    }

    pub fn step(&mut self, dt: f64, time: f64) {
        if !dt.is_finite()
            || dt < 0.0
            || !time.is_finite()
            || !self.anchor.is_finite()
            || !self.position.is_finite()
            || !self.velocity.is_finite()
            || ![
                self.amplitude,
                self.frequency,
                self.phase,
                self.radius,
                self.eccentricity,
                self.restitution,
                self.bounds,
            ]
            .iter()
            .all(|x| x.is_finite())
        {
            return;
        }
        let before = self.position;
        self.position.y = self.anchor.y;
        match self.species {
            CreatureSpecies::SineHare => {
                // Up and down one lane of the reserve, 1.6 m/s, height a sine of the way gone.
                // The wave is lifted by its amplitude: a hop starts and lands on the snow.
                let bound = self.bounds.abs();
                let lane = (time * 1.6).rem_euclid(4.0 * bound.max(1e-3));
                let along = if lane < 2.0 * bound {
                    lane - bound
                } else {
                    3.0 * bound - lane
                };
                let wave = (self.frequency * along + self.phase).sin();
                self.position = DVec3::new(
                    self.anchor.x + along,
                    self.anchor.y + self.amplitude * (1.0 + wave),
                    self.anchor.z,
                );
            }
            CreatureSpecies::OrbitFox => {
                let e = self.eccentricity.clamp(0.0, 0.9);
                let mean = self.frequency * time + self.phase;
                let mut anomaly = mean;
                for _ in 0..8 {
                    anomaly -= (anomaly - e * anomaly.sin() - mean) / (1.0 - e * anomaly.cos());
                }
                let angle = 2.0 * ((((1.0 + e) / (1.0 - e)).sqrt()) * (anomaly * 0.5).tan()).atan();
                self.position = DVec3::new(
                    self.anchor.x + self.radius * angle.cos(),
                    self.anchor.y,
                    self.anchor.z + self.radius * angle.sin(),
                );
            }
            CreatureSpecies::PendulumElk => {
                self.antler_angle = self.amplitude * (self.frequency * time + self.phase).cos();
            }
            CreatureSpecies::BounceBoar => {
                let bound = self.bounds.abs();
                if bound <= 0.0 || !bound.is_finite() {
                    return;
                }
                let e = self.restitution.clamp(0.0, 1.0);
                for axis in 0..2 {
                    let (p, v, c) = if axis == 0 {
                        (&mut self.position.x, &mut self.velocity.x, self.anchor.x)
                    } else {
                        (&mut self.position.z, &mut self.velocity.z, self.anchor.z)
                    };
                    let mut remaining = dt;
                    *p = (*p).clamp(c - bound, c + bound);
                    for _ in 0..1024 {
                        if remaining <= 0.0 || v.abs() < 1e-12 {
                            break;
                        }
                        let wall = if *v > 0.0 { c + bound } else { c - bound };
                        let hit = (wall - *p) / *v;
                        if hit >= remaining {
                            *p += *v * remaining;
                            break;
                        }
                        *p = wall;
                        remaining -= hit.max(0.0);
                        *v = -*v * e;
                    }
                }
            }
        }
        self.face_motion(before, dt);
    }
}
