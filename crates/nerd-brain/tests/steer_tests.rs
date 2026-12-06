use nerd_brain::sim::{baseline, fitness, network_output};
use nerd_brain::steer::{SteerBrain, SteerInput};
use nerd_brain::{Activation, Mlp, Rng};

#[test]
fn steering_is_deterministic_and_bounded() {
    let mut rng = Rng::new(3);
    let net = Mlp::new(
        &[16, 12, 8, 4],
        &[Activation::Tanh, Activation::Tanh, Activation::Tanh],
        &mut rng,
    );
    let blob = net.to_blob();
    let mut a = SteerBrain::from_base(&blob, [0.2, 0.4, 0.6], 5).unwrap();
    let mut b = SteerBrain::from_base(&blob, [0.2, 0.4, 0.6], 5).unwrap();
    let input = SteerInput([0.5; 16]);
    let out = a.step(&input);
    assert_eq!(out, b.step(&input));
    assert!((-1.0..=1.0).contains(&out.turn));
    assert!((0.0..=1.0).contains(&out.speed));
    assert!((0.0..=1.0).contains(&out.interact));
    assert!((0.0..=1.0).contains(&out.speak));
    assert!(SteerBrain::from_base(&[1, 2, 3], [0.0; 3], 1).is_err());
}

#[test]
fn simulator_is_seeded_and_finite() {
    assert_eq!(fitness(23, baseline), fitness(23, baseline));
    assert!(fitness(24, baseline).is_finite());
}

#[test]
fn saved_model_performs_on_held_out_worlds() {
    let mut trained = Mlp::from_blob(include_bytes!("../models/steer_base.nnw")).unwrap();
    let mut rng = Rng::new(7);
    let mut random = Mlp::new(
        &[16, 12, 8, 4],
        &[Activation::Tanh, Activation::Tanh, Activation::Tanh],
        &mut rng,
    );
    let (mut score, mut hand, mut initial) = (0.0, 0.0, 0.0);
    for seed in 10_000..10_050 {
        score += fitness(seed, |input| network_output(&mut trained, input));
        hand += fitness(seed, baseline);
        initial += fitness(seed, |input| network_output(&mut random, input));
    }
    assert!(score > initial + 20.0 * 50.0);
    assert!(score > hand * 0.7);
}
