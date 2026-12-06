//! Dense layers, MLPs, GRUs and the sampling helpers they share.
//!
//! Every `forward`, `step` and `softmax_temp` call is allocation-free; scratch
//! space is reserved by the constructors. Pre-activations are clamped to
//! `[-30, 30]` so a stray weight cannot produce an infinity or a NaN.

use crate::rng::Rng;

const LIMIT: f32 = 30.0;
/// Largest f32 strictly below 1.0, so tanh gates stay inside `(-1, 1)`.
const BELOW_ONE: f32 = f32::from_bits(0x3F7F_FFFF);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    Linear,
    Tanh,
    Relu,
    Sigmoid,
}

impl Activation {
    pub(crate) fn id(self) -> u8 {
        match self {
            Activation::Linear => 0,
            Activation::Tanh => 1,
            Activation::Relu => 2,
            Activation::Sigmoid => 3,
        }
    }

    pub(crate) fn from_id(id: u8) -> Option<Self> {
        match id {
            0 => Some(Activation::Linear),
            1 => Some(Activation::Tanh),
            2 => Some(Activation::Relu),
            3 => Some(Activation::Sigmoid),
            _ => None,
        }
    }

    fn apply(self, x: f32) -> f32 {
        match self {
            Activation::Linear => x,
            Activation::Tanh => x.tanh(),
            Activation::Relu => x.max(0.0),
            Activation::Sigmoid => sigmoid(x),
        }
    }
}

/// Clamp a value into the finite range the nets work in; NaN becomes 0.
fn sane(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-LIMIT, LIMIT)
    } else {
        0.0
    }
}

fn sigmoid(x: f32) -> f32 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let e = x.exp();
        e / (1.0 + e)
    }
}

/// tanh that never reaches exactly +-1.
fn tanh_open(x: f32) -> f32 {
    sane(x).tanh().clamp(-BELOW_ONE, BELOW_ONE)
}

#[derive(Clone, Debug)]
pub struct Dense {
    pub n_in: usize,
    pub n_out: usize,
    /// Row-major `n_out x n_in`.
    pub w: Vec<f32>,
    pub b: Vec<f32>,
}

impl Dense {
    /// Uniform Glorot/Xavier weights, zero biases.
    pub fn xavier(n_in: usize, n_out: usize, rng: &mut Rng) -> Self {
        assert!(n_in > 0 && n_out > 0);
        let limit = (6.0 / (n_in + n_out) as f32).sqrt();
        let mut w = Vec::with_capacity(n_in * n_out);
        for _ in 0..n_in * n_out {
            w.push(rng.range(-limit, limit));
        }
        Self {
            n_in,
            n_out,
            w,
            b: vec![0.0; n_out],
        }
    }

    pub fn forward(&self, x: &[f32], out: &mut [f32]) {
        assert_eq!(x.len(), self.n_in, "Dense input width");
        assert_eq!(out.len(), self.n_out, "Dense output width");
        for ((o, row), bias) in out
            .iter_mut()
            .zip(self.w.chunks_exact(self.n_in))
            .zip(self.b.iter())
        {
            let mut acc = *bias;
            for (&wi, &xi) in row.iter().zip(x.iter()) {
                acc += wi * sane(xi);
            }
            *o = sane(acc);
        }
    }

    fn forward_act(&self, x: &[f32], out: &mut [f32], act: Activation) {
        self.forward(x, out);
        for o in out.iter_mut() {
            *o = sane(act.apply(*o));
        }
    }
}

#[derive(Clone, Debug)]
pub struct Mlp {
    pub(crate) sizes: Vec<usize>,
    pub(crate) acts: Vec<Activation>,
    pub(crate) layers: Vec<Dense>,
    scratch_a: Vec<f32>,
    scratch_b: Vec<f32>,
}

impl Mlp {
    pub fn new(sizes: &[usize], acts: &[Activation], rng: &mut Rng) -> Self {
        assert!(sizes.len() >= 2, "Mlp needs at least one layer");
        assert_eq!(acts.len(), sizes.len() - 1, "one activation per layer");
        assert!(
            sizes.iter().all(|&s| s > 0),
            "layer widths must be positive"
        );
        let layers = sizes
            .windows(2)
            .map(|pair| Dense::xavier(pair[0], pair[1], rng))
            .collect();
        Self::from_parts(sizes.to_vec(), acts.to_vec(), layers)
    }

    pub(crate) fn from_parts(sizes: Vec<usize>, acts: Vec<Activation>, layers: Vec<Dense>) -> Self {
        assert!(sizes.len() >= 2, "Mlp needs at least one layer");
        assert_eq!(acts.len(), sizes.len() - 1, "one activation per layer");
        assert_eq!(layers.len(), acts.len(), "layers match activations");
        for (i, layer) in layers.iter().enumerate() {
            assert_eq!(layer.n_in, sizes[i], "layer input width");
            assert_eq!(layer.n_out, sizes[i + 1], "layer output width");
            assert_eq!(layer.w.len(), layer.n_in * layer.n_out, "weight count");
            assert_eq!(layer.b.len(), layer.n_out, "bias count");
        }
        let width = *sizes.iter().max().expect("non-empty sizes");
        Self {
            sizes,
            acts,
            layers,
            scratch_a: vec![0.0; width],
            scratch_b: vec![0.0; width],
        }
    }

    /// Run the network. `out` receives the last layer after its activation.
    pub fn forward(&mut self, x: &[f32], out: &mut [f32]) {
        assert_eq!(x.len(), self.sizes[0], "Mlp input width");
        assert_eq!(
            out.len(),
            *self.sizes.last().expect("non-empty sizes"),
            "Mlp output width"
        );
        let Self {
            sizes,
            acts,
            layers,
            scratch_a,
            scratch_b,
            ..
        } = self;

        for (dst, &v) in scratch_a.iter_mut().zip(x.iter()) {
            *dst = sane(v);
        }

        let mut use_a = true;
        for i in 0..layers.len() {
            let n_in = sizes[i];
            let n_out = sizes[i + 1];
            let act = acts[i];
            if i + 1 == layers.len() {
                if use_a {
                    layers[i].forward_act(&scratch_a[..n_in], out, act);
                } else {
                    layers[i].forward_act(&scratch_b[..n_in], out, act);
                }
            } else if use_a {
                layers[i].forward_act(&scratch_a[..n_in], &mut scratch_b[..n_out], act);
            } else {
                layers[i].forward_act(&scratch_b[..n_in], &mut scratch_a[..n_out], act);
            }
            use_a = !use_a;
        }
    }
}

/// Gated recurrent unit with PyTorch-style gates:
/// `z = sigmoid(Wz x + Uz h + bz)`, `r = sigmoid(Wr x + Ur h + br)`,
/// `n = tanh(Wn x + bn + r * (Un h))`, `h' = (1 - z) * n + z * h`.
#[derive(Clone, Debug)]
pub struct Gru {
    pub n_in: usize,
    pub n_hidden: usize,
    pub(crate) w_z: Vec<f32>,
    pub(crate) w_r: Vec<f32>,
    pub(crate) w_n: Vec<f32>,
    pub(crate) b_z: Vec<f32>,
    pub(crate) b_r: Vec<f32>,
    pub(crate) b_n: Vec<f32>,
    gate_z: Vec<f32>,
    gate_r: Vec<f32>,
    gate_n: Vec<f32>,
}

impl Gru {
    pub fn new(n_in: usize, n_hidden: usize, rng: &mut Rng) -> Self {
        assert!(n_in > 0 && n_hidden > 0);
        let width = n_hidden * (n_in + n_hidden);
        let limit = (6.0 / ((n_in + n_hidden) + n_hidden) as f32).sqrt();
        let mut weights = || {
            let mut v = Vec::with_capacity(width);
            for _ in 0..width {
                v.push(rng.range(-limit, limit));
            }
            v
        };
        let w_z = weights();
        let w_r = weights();
        let w_n = weights();
        let biases = || vec![0.0f32; n_hidden];
        let b_z = biases();
        let b_r = biases();
        let b_n = biases();
        Self::from_weights(n_in, n_hidden, [w_z, w_r, w_n], [b_z, b_r, b_n])
    }

    pub(crate) fn from_weights(
        n_in: usize,
        n_hidden: usize,
        gates: [Vec<f32>; 3],
        biases: [Vec<f32>; 3],
    ) -> Self {
        assert!(n_in > 0 && n_hidden > 0);
        let width = n_hidden * (n_in + n_hidden);
        assert!(gates.iter().all(|g| g.len() == width), "GRU gate weights");
        assert!(
            biases.iter().all(|b| b.len() == n_hidden),
            "GRU gate biases"
        );
        let [w_z, w_r, w_n] = gates;
        let [b_z, b_r, b_n] = biases;
        Self {
            n_in,
            n_hidden,
            w_z,
            w_r,
            w_n,
            b_z,
            b_r,
            b_n,
            gate_z: vec![0.0; n_hidden],
            gate_r: vec![0.0; n_hidden],
            gate_n: vec![0.0; n_hidden],
        }
    }

    /// Advance one step: read `x` and the previous state in `h`, write the new
    /// state into `h`.
    pub fn step(&mut self, x: &[f32], h: &mut [f32]) {
        assert_eq!(x.len(), self.n_in, "GRU input width");
        assert_eq!(h.len(), self.n_hidden, "GRU state width");
        let n_in = self.n_in;
        let n_hidden = self.n_hidden;
        let stride = n_in + n_hidden;

        for j in 0..n_hidden {
            let row = j * stride;
            let mut z_acc = self.b_z[j];
            let mut r_acc = self.b_r[j];
            let mut n_acc = self.b_n[j];
            for (k, &xv) in x.iter().enumerate() {
                let xv = sane(xv);
                z_acc += self.w_z[row + k] * xv;
                r_acc += self.w_r[row + k] * xv;
                n_acc += self.w_n[row + k] * xv;
            }
            let mut n_hidden_acc = 0.0;
            for (k, &hv) in h.iter().enumerate() {
                let hv = sane(hv);
                let idx = row + n_in + k;
                z_acc += self.w_z[idx] * hv;
                r_acc += self.w_r[idx] * hv;
                n_hidden_acc += self.w_n[idx] * hv;
            }
            let z = sigmoid(sane(z_acc));
            let r = sigmoid(sane(r_acc));
            self.gate_z[j] = z;
            self.gate_r[j] = r;
            self.gate_n[j] = tanh_open(n_acc + r * n_hidden_acc);
        }

        for (j, hj) in h.iter_mut().enumerate() {
            let prev = sane(*hj);
            let next = (1.0 - self.gate_z[j]) * self.gate_n[j] + self.gate_z[j] * prev;
            *hj = next.clamp(-BELOW_ONE, BELOW_ONE);
        }
    }
}

/// In-place softmax scaled by `temp`, clamped to at least 0.05. Stable for any
/// finite logits: the max is subtracted before the exponential.
pub fn softmax_temp(logits: &mut [f32], temp: f32) {
    if logits.is_empty() {
        return;
    }
    let temp = if temp.is_finite() {
        temp.max(0.05)
    } else {
        1.0
    };

    let mut max = f32::NEG_INFINITY;
    for &v in logits.iter() {
        let v = if v.is_nan() { f32::NEG_INFINITY } else { v };
        if v > max {
            max = v;
        }
    }

    if max == f32::INFINITY {
        let count = logits.iter().filter(|&&v| v == f32::INFINITY).count() as f32;
        let p = 1.0 / count;
        for v in logits.iter_mut() {
            *v = if *v == f32::INFINITY { p } else { 0.0 };
        }
        return;
    }

    if !max.is_finite() {
        let p = 1.0 / logits.len() as f32;
        logits.fill(p);
        return;
    }

    let mut sum = 0.0f32;
    for v in logits.iter_mut() {
        let scaled = (*v - max) / temp;
        let e = scaled.clamp(-80.0, 0.0).exp();
        *v = e;
        sum += e;
    }

    if sum > 0.0 && sum.is_finite() {
        let inv = 1.0 / sum;
        for v in logits.iter_mut() {
            *v = (*v * inv).clamp(0.0, 1.0);
        }
    } else {
        let p = 1.0 / logits.len() as f32;
        logits.fill(p);
    }
}

/// Draw an index with probability proportional to `probs`. Non-positive and
/// non-finite entries weigh nothing; a degenerate vector falls back to `argmax`.
pub fn sample_categorical(probs: &[f32], rng: &mut Rng) -> usize {
    if probs.is_empty() {
        return 0;
    }
    let total: f32 = probs
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .sum();
    if !total.is_finite() || total <= 0.0 {
        return argmax(probs);
    }
    let target = rng.next_f32() * total;
    let mut acc = 0.0f32;
    for (i, &p) in probs.iter().enumerate() {
        if p.is_finite() && p > 0.0 {
            acc += p;
            if target < acc {
                return i;
            }
        }
    }
    probs
        .iter()
        .rposition(|&p| p.is_finite() && p > 0.0)
        .unwrap_or(0)
}

/// Index of the largest finite value; 0 for an empty slice.
pub fn argmax(xs: &[f32]) -> usize {
    let mut best = 0;
    let mut best_v = f32::NEG_INFINITY;
    for (i, &v) in xs.iter().enumerate() {
        if v.is_finite() && v > best_v {
            best = i;
            best_v = v;
        }
    }
    best
}

pub trait Params {
    fn param_count(&self) -> usize;
    fn write_params(&self, out: &mut [f32]);
    fn read_params(&mut self, src: &[f32]);
}

impl Params for Dense {
    fn param_count(&self) -> usize {
        self.w.len() + self.b.len()
    }

    fn write_params(&self, out: &mut [f32]) {
        assert_eq!(out.len(), self.param_count(), "Dense param slice");
        let (w, b) = out.split_at_mut(self.w.len());
        w.copy_from_slice(&self.w);
        b.copy_from_slice(&self.b);
    }

    fn read_params(&mut self, src: &[f32]) {
        assert_eq!(src.len(), self.param_count(), "Dense param slice");
        let (w, b) = src.split_at(self.w.len());
        self.w.copy_from_slice(w);
        self.b.copy_from_slice(b);
    }
}

impl Params for Mlp {
    fn param_count(&self) -> usize {
        self.layers.iter().map(|l| l.param_count()).sum()
    }

    fn write_params(&self, out: &mut [f32]) {
        assert_eq!(out.len(), self.param_count(), "Mlp param slice");
        let mut at = 0;
        for layer in &self.layers {
            let n = layer.param_count();
            layer.write_params(&mut out[at..at + n]);
            at += n;
        }
    }

    fn read_params(&mut self, src: &[f32]) {
        assert_eq!(src.len(), self.param_count(), "Mlp param slice");
        let mut at = 0;
        for layer in &mut self.layers {
            let n = layer.param_count();
            layer.read_params(&src[at..at + n]);
            at += n;
        }
    }
}

impl Params for Gru {
    fn param_count(&self) -> usize {
        self.w_z.len()
            + self.w_r.len()
            + self.w_n.len()
            + self.b_z.len()
            + self.b_r.len()
            + self.b_n.len()
    }

    fn write_params(&self, out: &mut [f32]) {
        assert_eq!(out.len(), self.param_count(), "Gru param slice");
        let mut at = 0;
        for part in [
            &self.w_z, &self.w_r, &self.w_n, &self.b_z, &self.b_r, &self.b_n,
        ] {
            out[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
    }

    fn read_params(&mut self, src: &[f32]) {
        assert_eq!(src.len(), self.param_count(), "Gru param slice");
        let mut at = 0;
        for part in [
            &mut self.w_z,
            &mut self.w_r,
            &mut self.w_n,
            &mut self.b_z,
            &mut self.b_r,
            &mut self.b_n,
        ] {
            let len = part.len();
            part.copy_from_slice(&src[at..at + len]);
            at += len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mlp_matches_hand_computed_two_layer_example() {
        let layer1 = Dense {
            n_in: 2,
            n_out: 2,
            w: vec![1.0, 2.0, -1.0, 0.5],
            b: vec![0.5, -1.0],
        };
        let layer2 = Dense {
            n_in: 2,
            n_out: 1,
            w: vec![0.25, -2.0],
            b: vec![0.125],
        };
        let mut mlp = Mlp::from_parts(
            vec![2, 2, 1],
            vec![Activation::Linear, Activation::Linear],
            vec![layer1.clone(), layer2.clone()],
        );
        let mut out = [0.0f32];
        mlp.forward(&[1.0, 2.0], &mut out);
        // z1 = 0.5 + 1*1 + 2*2 = 5.5, z2 = -1 - 1 + 0.5*2 = -1
        // y  = 0.125 + 0.25*5.5 - 2*(-1) = 3.5
        assert_eq!(out[0], 3.5);

        let mut dense_out = [0.0f32; 2];
        let mut final_out = [0.0f32; 1];
        layer1.forward(&[1.0, 2.0], &mut dense_out);
        layer2.forward(&dense_out, &mut final_out);
        assert_eq!(dense_out, [5.5, -1.0]);
        assert_eq!(final_out[0], 3.5);
    }

    #[test]
    fn mlp_relu_and_tanh_forward() {
        let mut rng = Rng::new(3);
        let mut mlp = Mlp::new(&[3, 5, 2], &[Activation::Relu, Activation::Tanh], &mut rng);
        let mut out = [0.0f32; 2];
        mlp.forward(&[0.5, -0.25, 2.0], &mut out);
        assert!(out.iter().all(|v| v.is_finite()));
        assert!(out.iter().all(|v| (-1.0..=1.0).contains(v)));

        // Extreme input stays finite.
        mlp.forward(&[1.0e30, -1.0e30, f32::INFINITY], &mut out);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn softmax_sums_to_one_and_is_stable() {
        let mut logits = [1.0f32, 2.0, 3.0];
        softmax_temp(&mut logits, 1.0);
        let sum: f32 = logits.iter().sum();
        assert!((sum - 1.0).abs() < 1e-6);
        assert!(logits[2] > logits[1] && logits[1] > logits[0]);

        let mut huge = [f32::MAX, -f32::MAX, 0.0, 1.0e30];
        softmax_temp(&mut huge, 0.05);
        assert!(huge.iter().all(|v| v.is_finite() && *v >= 0.0));
        let sum: f32 = huge.iter().sum();
        assert!((sum - 1.0).abs() < 1e-5, "sum {sum}");
        assert!(huge[0] > 0.99, "max logit dominates: {:?}", huge);

        let mut uniform = [5.0f32; 4];
        softmax_temp(&mut uniform, 0.0);
        for v in uniform {
            assert!((v - 0.25).abs() < 1e-6);
        }

        let mut nans = [f32::NAN, f32::INFINITY, 1.0];
        softmax_temp(&mut nans, 1.0);
        assert!(nans.iter().all(|v| v.is_finite()));
        assert!((nans.iter().sum::<f32>() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn gru_state_stays_inside_open_unit_interval() {
        let mut rng = Rng::new(99);
        let mut gru = Gru::new(3, 6, &mut rng);
        let mut h = vec![0.0f32; 6];
        for step in 0..200 {
            let x = if step % 2 == 0 {
                [1.0e6, -1.0e6, 3.0]
            } else {
                [0.1, 0.2, -0.3]
            };
            gru.step(&x, &mut h);
            for &v in &h {
                assert!(v.is_finite());
                assert!(v > -1.0 && v < 1.0, "GRU state {v} out of range");
            }
        }
    }

    #[test]
    fn params_roundtrip_each_net() {
        let mut rng = Rng::new(5);
        let mlp = Mlp::new(
            &[4, 7, 3],
            &[Activation::Tanh, Activation::Sigmoid],
            &mut rng,
        );
        let mut buf = vec![0.0; mlp.param_count()];
        mlp.write_params(&mut buf);
        let mut other = Mlp::new(
            &[4, 7, 3],
            &[Activation::Tanh, Activation::Sigmoid],
            &mut rng,
        );
        other.read_params(&buf);
        let mut buf2 = vec![0.0; other.param_count()];
        other.write_params(&mut buf2);
        assert_eq!(buf, buf2);

        let mut gru = Gru::new(2, 5, &mut rng);
        let mut gbuf = vec![0.0; gru.param_count()];
        gru.write_params(&mut gbuf);
        assert_eq!(gbuf.len(), 3 * 5 * (2 + 5) + 3 * 5);
        let mut shifted = gbuf.clone();
        shifted[0] += 1.0;
        gru.read_params(&shifted);
        let mut gbuf2 = vec![0.0; gru.param_count()];
        gru.write_params(&mut gbuf2);
        assert_eq!(gbuf2[0], shifted[0]);
    }

    #[test]
    fn sampling_and_argmax() {
        let mut rng = Rng::new(17);
        let probs = [0.0f32, 0.5, 0.5, f32::NAN];
        let mut counts = [0usize; 4];
        for _ in 0..10_000 {
            let i = sample_categorical(&probs, &mut rng);
            assert!(i == 1 || i == 2, "sampled zero-weight index {i}");
            counts[i] += 1;
        }
        assert!(counts[1] > 4000 && counts[2] > 4000);

        assert_eq!(sample_categorical(&[0.0, 0.0], &mut rng), 0);
        assert_eq!(sample_categorical(&[], &mut rng), 0);
        assert_eq!(argmax(&[0.1, 5.0, 2.0]), 1);
        assert_eq!(argmax(&[f32::NAN, -1.0]), 1);
        assert_eq!(argmax(&[]), 0);
    }
}
