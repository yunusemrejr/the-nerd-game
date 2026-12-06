#[allow(dead_code)]
#[path = "../../nerd-train/src/curriculum.rs"]
mod simulation;

use nerd_brain::rng::Rng;
use nerd_tutor::{CandidateView, CurriculumNet, FEATURES};

#[test]
fn feature_vector_is_normalized_and_uses_missing_defaults() {
    let view = CandidateView {
        tier: 9,
        ladder_tier: 3,
        days_since_seen: Some(21.0),
        retention: 0.4,
        attempts: 4,
        hints: 2,
        field_share: 0.1,
        zone_fit: 0.5,
        never_offered: true,
        hour: 12.0,
        same_field_streak: 2,
        ..Default::default()
    };
    let f = view.features();
    assert!(f.iter().all(|x| (0.0..=1.0).contains(x)));
    assert_eq!(f[0], 0.0);
    assert_eq!(f[2], 1.0);
    assert_eq!(f[3], 1.0);
    assert_eq!(f[4], 1.0);
    assert!((f[5] - 0.6).abs() < 1e-6);
    assert_eq!(f[7], 0.5);
    assert_eq!((f[8], f[9]), (0.5, 0.5));
    assert!((f[11] - 0.7).abs() < 1e-6);
    assert_eq!((f[12], f[13], f[14], f[15]), (0.5, 1.0, 0.5, 0.5));
}

#[test]
fn net_round_trip_and_seeded_sampling() {
    let blob = include_bytes!("../models/curriculum.nnw").to_vec();
    let mut net = CurriculumNet::from_blob(&blob).unwrap();
    let mut loaded = CurriculumNet::from_blob(&blob).unwrap();
    assert_eq!(loaded.to_blob(), blob);
    let mut input_rng = Rng::new(22);
    let candidates: Vec<[f32; FEATURES]> = (0..64)
        .map(|_| std::array::from_fn(|_| input_rng.next_f32()))
        .collect();
    let mut a = Rng::new(33);
    let mut b = Rng::new(33);
    let mut seen = [false; 64];
    for _ in 0..200 {
        let x = net.pick(&candidates, 0.7, &mut a).unwrap();
        assert_eq!(Some(x), loaded.pick(&candidates, 0.7, &mut b));
        seen[x] = true;
    }
    assert!(seen.iter().filter(|&&x| x).count() >= 5);
    let best = net.pick(&candidates, 0.0, &mut a);
    for _ in 0..20 {
        assert_eq!(best, net.pick(&candidates, 0.05, &mut a));
    }
    assert_eq!(net.pick(&[], 0.7, &mut a), None);
}

#[test]
fn simulated_quit_rates_are_calibrated() {
    let graph = simulation::graph().expect("content graph loads");
    let mut net = CurriculumNet::new(42);
    let mut quits = [0usize; 2];
    for seed in 0..200 {
        for (index, policy) in [simulation::Policy::Rule, simulation::Policy::Random]
            .into_iter()
            .enumerate()
        {
            quits[index] +=
                usize::from(simulation::episode(&graph, &mut net, policy, 0x5000 + seed).quit);
        }
    }
    println!(
        "calibration rule {}%, random {}%",
        quits[0] as f32 / 2.0,
        quits[1] as f32 / 2.0
    );
    assert!(quits[0] < 50 && quits[1] < 100, "quit counts {quits:?}");
}

#[test]
fn trained_net_beats_rule_on_fresh_learners() {
    let graph = simulation::graph().expect("content graph loads");
    let mut net = CurriculumNet::from_blob(include_bytes!("../models/curriculum.nnw")).unwrap();
    let mut trained = 0.0;
    let mut baseline = 0.0;
    for seed in 0..20 {
        let seed = 0xcafe_0000 + seed;
        trained += simulation::episode(&graph, &mut net, simulation::Policy::Net(0.7), seed).reward;
        baseline += simulation::episode(&graph, &mut net, simulation::Policy::Rule, seed).reward;
    }
    assert!(trained > baseline, "net {trained}, rule {baseline}");
}
