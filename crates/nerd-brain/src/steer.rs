//! Allocation-free NPC steering over a shared trained network.
use crate::{Activation, BlobError, Mlp, Rng};

/// Goal direction (0..2), distance (2), five whiskers (3..8), speed (8),
/// angular velocity (9), personality (10..13), urgency (13), player proximity
/// (14), and a reserved zero (15). Ranges are half-open.
#[derive(Clone, Copy, Debug, Default)]
pub struct SteerInput(pub [f32; 16]);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SteerOutput {
    pub turn: f32,
    pub speed: f32,
    pub interact: f32,
    pub speak: f32,
}

#[derive(Clone, Debug)]
pub struct SteerBrain {
    net: Mlp,
}

impl SteerBrain {
    pub fn from_base(blob: &[u8], personality: [f32; 3], seed: u64) -> Result<Self, BlobError> {
        let mut net = Mlp::from_blob(blob)?;
        if net.sizes != [16, 12, 8, 4]
            || net.acts != [Activation::Tanh, Activation::Tanh, Activation::Tanh]
        {
            return Err(BlobError::Shape);
        }
        let mut rng = Rng::new(seed);
        for layer in &mut net.layers {
            for weight in &mut layer.w {
                *weight += 0.015 * rng.gauss();
            }
            for (i, bias) in layer.b.iter_mut().enumerate() {
                let p = personality[i % 3];
                *bias += if p.is_finite() {
                    p.clamp(-1.0, 1.0) * 0.025
                } else {
                    0.0
                };
            }
        }
        Ok(Self { net })
    }

    pub fn step(&mut self, input: &SteerInput) -> SteerOutput {
        let mut out = [0.0; 4];
        self.net.forward(&input.0, &mut out);
        SteerOutput {
            turn: out[0].clamp(-1.0, 1.0),
            speed: (out[1] * 0.5 + 0.5).clamp(0.0, 1.0),
            interact: (out[2] * 0.5 + 0.5).clamp(0.0, 1.0),
            speak: (out[3] * 0.5 + 0.5).clamp(0.0, 1.0),
        }
    }
}
