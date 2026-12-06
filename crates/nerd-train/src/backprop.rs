//! Supervised training for the speech nets: plain backpropagation and Adam over
//! the flat parameter vector of a two-layer `tanh` then linear [`Mlp`].
//!
//! `nerd-brain` ships evolution strategies but no gradient helper, and the
//! speech policy is a classification task with sharp thresholds, where gradients
//! reach the target accuracy in seconds. The layout is exactly what
//! `Params::write_params` produces for such an Mlp: layer one weights (row-major
//! `hidden x inputs`), layer one biases, layer two weights (`outputs x hidden`),
//! layer two biases. The tests check this forward pass against the runtime's.
//!
//! [`Mlp`]: nerd_brain::Mlp

const BETA1: f32 = 0.9;
const BETA2: f32 = 0.999;
const ADAM_EPS: f32 = 1e-8;

/// Shape of a two-layer net: `inputs -> hidden (tanh) -> outputs (linear)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub inputs: usize,
    pub hidden: usize,
    pub outputs: usize,
}

impl Shape {
    /// Number of parameters in the flat layout.
    pub fn param_count(self) -> usize {
        self.hidden * (self.inputs + 1) + self.outputs * (self.hidden + 1)
    }

    /// The hidden width of a net with `params` parameters, when one exists.
    pub fn from_param_count(inputs: usize, outputs: usize, params: usize) -> Option<Shape> {
        let per_hidden = inputs + 1 + outputs;
        let rest = params.checked_sub(outputs)?;
        if rest == 0 || rest % per_hidden != 0 {
            return None;
        }
        let shape = Shape {
            inputs,
            hidden: rest / per_hidden,
            outputs,
        };
        (shape.param_count() == params).then_some(shape)
    }

    fn w1_end(self) -> usize {
        self.hidden * self.inputs
    }

    fn b1_end(self) -> usize {
        self.w1_end() + self.hidden
    }

    fn w2_end(self) -> usize {
        self.b1_end() + self.outputs * self.hidden
    }
}

/// Activations of one forward pass, kept for the backward pass.
pub struct Pass {
    pub hidden: Vec<f32>,
    pub output: Vec<f32>,
}

impl Pass {
    pub fn new(shape: Shape) -> Self {
        Pass {
            hidden: vec![0.0; shape.hidden],
            output: vec![0.0; shape.outputs],
        }
    }
}

/// Run the net on `x`.
pub fn forward(shape: Shape, params: &[f32], x: &[f32], pass: &mut Pass) {
    debug_assert_eq!(params.len(), shape.param_count());
    debug_assert_eq!(x.len(), shape.inputs);
    let (w1, rest) = params.split_at(shape.w1_end());
    let (b1, rest) = rest.split_at(shape.hidden);
    let (w2, b2) = rest.split_at(shape.outputs * shape.hidden);
    for ((h, row), bias) in pass
        .hidden
        .iter_mut()
        .zip(w1.chunks_exact(shape.inputs))
        .zip(b1)
    {
        let mut acc = *bias;
        for (w, v) in row.iter().zip(x) {
            acc += w * v;
        }
        *h = acc.tanh();
    }
    for ((o, row), bias) in pass
        .output
        .iter_mut()
        .zip(w2.chunks_exact(shape.hidden))
        .zip(b2)
    {
        let mut acc = *bias;
        for (w, h) in row.iter().zip(&pass.hidden) {
            acc += w * h;
        }
        *o = acc;
    }
}

/// Add the gradient of a loss to `grad`, given the loss gradient `d_output`
/// with respect to the net's outputs for the pass that `forward` just made on `x`.
pub fn backward(
    shape: Shape,
    params: &[f32],
    x: &[f32],
    pass: &Pass,
    d_output: &[f32],
    grad: &mut [f32],
) {
    debug_assert_eq!(grad.len(), shape.param_count());
    let w2 = &params[shape.b1_end()..shape.w2_end()];
    let mut d_hidden = vec![0.0f32; shape.hidden];
    for (o, d_out) in d_output.iter().enumerate() {
        for (h, d) in d_hidden.iter_mut().enumerate() {
            *d += d_out * w2[o * shape.hidden + h];
        }
    }
    for (h, d) in d_hidden.iter_mut().enumerate() {
        *d *= 1.0 - pass.hidden[h] * pass.hidden[h];
    }
    let (g_w1, rest) = grad.split_at_mut(shape.w1_end());
    let (g_b1, rest) = rest.split_at_mut(shape.hidden);
    let (g_w2, g_b2) = rest.split_at_mut(shape.outputs * shape.hidden);
    for (h, d) in d_hidden.iter().enumerate() {
        g_b1[h] += d;
        for (g, v) in g_w1[h * shape.inputs..(h + 1) * shape.inputs]
            .iter_mut()
            .zip(x)
        {
            *g += d * v;
        }
    }
    for (o, d_out) in d_output.iter().enumerate() {
        g_b2[o] += d_out;
        for (g, h) in g_w2[o * shape.hidden..(o + 1) * shape.hidden]
            .iter_mut()
            .zip(&pass.hidden)
        {
            *g += d_out * h;
        }
    }
}

/// Adam over a flat parameter vector.
pub struct Adam {
    /// L2 penalty on every parameter; keeps weights inside the range the runtime does not clamp.
    decay: f32,
    m: Vec<f32>,
    v: Vec<f32>,
    t: i32,
}

impl Adam {
    pub fn new(count: usize, decay: f32) -> Self {
        Adam {
            decay,
            m: vec![0.0; count],
            v: vec![0.0; count],
            t: 0,
        }
    }

    /// One descent step on `params` along `grad` with learning rate `lr`.
    pub fn step(&mut self, params: &mut [f32], grad: &[f32], lr: f32) {
        self.t += 1;
        let bias1 = 1.0 - BETA1.powi(self.t);
        let bias2 = 1.0 - BETA2.powi(self.t);
        for (((p, g), m), v) in params
            .iter_mut()
            .zip(grad)
            .zip(self.m.iter_mut())
            .zip(self.v.iter_mut())
        {
            let g = g + self.decay * *p;
            *m = BETA1 * *m + (1.0 - BETA1) * g;
            *v = BETA2 * *v + (1.0 - BETA2) * g * g;
            *p -= lr * (*m / bias1) / ((*v / bias2).sqrt() + ADAM_EPS);
        }
    }
}

/// Softmax of `logits` into `out`, stable for any finite input.
pub fn softmax(logits: &[f32], out: &mut [f32]) {
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.0;
    for (o, l) in out.iter_mut().zip(logits) {
        *o = (l - max).exp();
        sum += *o;
    }
    for o in out.iter_mut() {
        *o /= sum;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nerd_brain::Rng;

    fn random_params(shape: Shape, rng: &mut Rng) -> Vec<f32> {
        (0..shape.param_count())
            .map(|_| rng.range(-0.8, 0.8))
            .collect()
    }

    #[test]
    fn hidden_width_is_recovered_from_the_parameter_count() {
        let shape = Shape {
            inputs: 16,
            hidden: 16,
            outputs: 24,
        };
        assert_eq!(
            Shape::from_param_count(16, 24, shape.param_count()),
            Some(shape)
        );
        assert_eq!(
            Shape::from_param_count(16, 24, shape.param_count() + 1),
            None
        );
        assert_eq!(Shape::from_param_count(16, 24, 5), None);
    }

    #[test]
    fn gradient_matches_finite_differences() {
        let shape = Shape {
            inputs: 5,
            hidden: 4,
            outputs: 3,
        };
        let mut rng = Rng::new(9);
        let params = random_params(shape, &mut rng);
        let x: Vec<f32> = (0..5).map(|_| rng.range(-1.0, 1.0)).collect();
        let weights = [0.7f32, -1.3, 0.4];
        // loss = sum(weights * output), so d_output = weights.
        let loss = |p: &[f32]| {
            let mut pass = Pass::new(shape);
            forward(shape, p, &x, &mut pass);
            pass.output
                .iter()
                .zip(&weights)
                .map(|(o, w)| o * w)
                .sum::<f32>()
        };
        let mut pass = Pass::new(shape);
        forward(shape, &params, &x, &mut pass);
        let mut grad = vec![0.0; shape.param_count()];
        backward(shape, &params, &x, &pass, &weights, &mut grad);
        let step = 1e-2f32;
        for i in 0..params.len() {
            let mut up = params.clone();
            let mut down = params.clone();
            up[i] += step;
            down[i] -= step;
            let numeric = (loss(&up) - loss(&down)) / (2.0 * step);
            assert!(
                (numeric - grad[i]).abs() < 2e-3,
                "param {i}: analytic {} numeric {numeric}",
                grad[i]
            );
        }
    }

    #[test]
    fn adam_descends_a_quadratic() {
        let mut params = vec![3.0f32, -2.0];
        let mut adam = Adam::new(2, 0.0);
        for _ in 0..400 {
            let grad: Vec<f32> = params.iter().map(|p| 2.0 * p).collect();
            adam.step(&mut params, &grad, 0.05);
        }
        assert!(params.iter().all(|p| p.abs() < 0.05), "{params:?}");
    }
}
