//! Evolution strategies: antithetic Gaussian sampling, centered-rank fitness
//! shaping and an Adam ascent on the mean.

use crate::nn::{Mlp, Params};
use crate::rng::Rng;

const BETA1: f32 = 0.9;
const BETA2: f32 = 0.999;
const ADAM_EPS: f32 = 1e-8;

pub struct EsOptimizer {
    mean: Vec<f32>,
    sigma: f32,
    lr: f32,
    population: usize,
    half: usize,
    rng: Rng,
    eps: Vec<Vec<f32>>,
    candidates: Vec<Vec<f32>>,
    m: Vec<f32>,
    v: Vec<f32>,
    t: u32,
    generation: usize,
}

impl EsOptimizer {
    pub fn new(param_count: usize, sigma: f32, lr: f32, population: usize, seed: u64) -> Self {
        assert!(param_count > 0, "EsOptimizer needs at least one parameter");
        assert!(
            sigma.is_finite() && sigma > 0.0,
            "sigma must be finite and positive"
        );
        assert!(lr.is_finite() && lr >= 0.0, "lr must be finite and >= 0");
        assert!(
            population >= 2 && population & 1 == 0,
            "population must be even and at least 2"
        );
        let half = population / 2;
        Self {
            mean: vec![0.0; param_count],
            sigma,
            lr,
            population,
            half,
            rng: Rng::new(seed),
            eps: vec![vec![0.0; param_count]; half],
            candidates: vec![vec![0.0; param_count]; population],
            m: vec![0.0; param_count],
            v: vec![0.0; param_count],
            t: 0,
            generation: 0,
        }
    }

    /// Replace the mean with `theta` and clear the Adam moments.
    pub fn set_mean(&mut self, theta: &[f32]) {
        assert_eq!(theta.len(), self.mean.len(), "mean length");
        for (dst, &v) in self.mean.iter_mut().zip(theta.iter()) {
            *dst = if v.is_finite() { v } else { 0.0 };
        }
        self.m.iter_mut().for_each(|v| *v = 0.0);
        self.v.iter_mut().for_each(|v| *v = 0.0);
        self.t = 0;
    }

    pub fn mean(&self) -> &[f32] {
        &self.mean
    }

    /// The current population: `theta + sigma*eps` at even indices and
    /// `theta - sigma*eps` at odd ones, in antithetic pairs.
    pub fn ask(&mut self) -> &[Vec<f32>] {
        for k in 0..self.half {
            for j in 0..self.mean.len() {
                let e = self.rng.gauss();
                self.eps[k][j] = e;
                let delta = self.sigma * e;
                self.candidates[2 * k][j] = self.mean[j] + delta;
                self.candidates[2 * k + 1][j] = self.mean[j] - delta;
            }
        }
        &self.candidates
    }

    /// Rank the population, estimate the gradient and take one Adam step.
    pub fn tell(&mut self, fitness: &[f32]) {
        assert_eq!(fitness.len(), self.population, "fitness length");

        let n = self.population;
        let clean = |v: f32| if v.is_nan() { f32::NEG_INFINITY } else { v };
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_unstable_by(|&a, &b| clean(fitness[b]).total_cmp(&clean(fitness[a])));

        let rank_span = (n - 1) as f32;
        let mut shaped = vec![0.0f32; n];
        for (rank, &idx) in order.iter().enumerate() {
            shaped[idx] = rank as f32 / rank_span - 0.5;
        }

        let scale = 1.0 / (n as f32 * self.sigma);
        self.t = self.t.saturating_add(1);
        let t = self.t.min(1_000_000) as i32;
        let bias1 = 1.0 - BETA1.powi(t);
        let bias2 = 1.0 - BETA2.powi(t);

        for j in 0..self.mean.len() {
            let mut grad = 0.0f32;
            for k in 0..self.half {
                grad += (shaped[2 * k] - shaped[2 * k + 1]) * self.eps[k][j];
            }
            grad *= scale;

            self.m[j] = BETA1 * self.m[j] + (1.0 - BETA1) * grad;
            self.v[j] = BETA2 * self.v[j] + (1.0 - BETA2) * grad * grad;
            let m_hat = self.m[j] / bias1;
            let v_hat = self.v[j] / bias2;
            self.mean[j] -= self.lr * m_hat / (v_hat.sqrt() + ADAM_EPS);
        }
        self.generation += 1;
    }

    pub fn generation(&self) -> usize {
        self.generation
    }
}

/// Evolve `mlp` toward higher `fitness` and return the best fitness of each
/// generation. The final mean is written back into `mlp`.
pub fn evolve_mlp<F>(
    mlp: &mut Mlp,
    generations: usize,
    population: usize,
    sigma: f32,
    lr: f32,
    seed: u64,
    mut fitness: F,
) -> Vec<f32>
where
    F: FnMut(&mut Mlp, &mut Rng) -> f32,
{
    let count = mlp.param_count();
    let mut theta = vec![0.0f32; count];
    mlp.write_params(&mut theta);

    let mut optimizer = EsOptimizer::new(count, sigma, lr, population, seed);
    optimizer.set_mean(&theta);
    let mut fitness_rng = Rng::new(seed ^ 0x9E37_79B9_7F4A_7C15);

    let mut fits = vec![0.0f32; population];
    let mut best = Vec::with_capacity(generations);
    for _ in 0..generations {
        {
            let candidates = optimizer.ask();
            for (fit, candidate) in fits.iter_mut().zip(candidates.iter()) {
                mlp.read_params(candidate);
                *fit = fitness(mlp, &mut fitness_rng);
            }
        }
        let generation_best = fits
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(f32::NEG_INFINITY, f32::max);
        optimizer.tell(&fits);
        best.push(generation_best);
    }

    mlp.read_params(optimizer.mean());
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ask_is_antithetic_and_generation_counts() {
        let mut es = EsOptimizer::new(3, 0.5, 0.1, 8, 1);
        es.set_mean(&[1.0, -2.0, 0.5]);
        let candidates = es.ask().to_vec();
        assert_eq!(candidates.len(), 8);
        for k in 0..4 {
            let plus = &candidates[2 * k];
            let minus = &candidates[2 * k + 1];
            for j in 0..3 {
                assert!(plus[j].is_finite() && minus[j].is_finite());
                assert!(((plus[j] + minus[j]) / 2.0 - es.mean()[j]).abs() < 1e-6);
            }
        }
        es.tell(&[0.0; 8]);
        assert_eq!(es.generation(), 1);
    }
}
