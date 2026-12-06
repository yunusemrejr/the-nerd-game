//! Integration tests through the public API.

use nerd_brain::{evolve_mlp, softmax_temp, Activation, BlobError, Dense, Gru, Mlp, Params, Rng};

#[test]
fn dense_forward_matches_hand_computed_two_layer_chain() {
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
    let mut hidden = [0.0f32; 2];
    layer1.forward(&[1.0, 2.0], &mut hidden);
    assert_eq!(hidden, [5.5, -1.0]);
    let mut out = [0.0f32];
    layer2.forward(&hidden, &mut out);
    assert_eq!(out[0], 3.5);
}

#[test]
fn softmax_temp_sums_to_one_with_huge_logits() {
    let mut probs = [f32::MAX, 7.0e37, -f32::MAX, 0.0, -3.0e38];
    softmax_temp(&mut probs, 0.05);
    assert!(probs.iter().all(|v| v.is_finite()));
    let sum: f32 = probs.iter().sum();
    assert!((sum - 1.0).abs() < 1e-5, "sum {sum}");
    assert!(probs[0] > 0.99, "largest logit dominates: {probs:?}");

    let mut gentle = [0.0f32, 1.0, 2.0];
    softmax_temp(&mut gentle, 10.0);
    assert!((gentle.iter().sum::<f32>() - 1.0).abs() < 1e-6);
}

#[test]
fn gru_output_stays_inside_open_unit_interval() {
    let mut rng = Rng::new(1234);
    let mut gru = Gru::new(4, 7, &mut rng);
    let mut state = vec![0.0f32; 7];
    for step in 0..500 {
        let input = match step % 3 {
            0 => [1.0e9, -1.0e9, 0.0, 0.5],
            1 => [-7.0, 2.0, 3.0, -4.0],
            _ => [0.0, 0.0, 0.0, 0.0],
        };
        gru.step(&input, &mut state);
        for &h in &state {
            assert!(h.is_finite(), "non-finite GRU state");
            assert!(h > -1.0 && h < 1.0, "GRU state {h} at step {step}");
        }
    }
}

#[test]
fn mlp_blob_roundtrip_is_bit_exact() {
    let mut rng = Rng::new(77);
    let mlp = Mlp::new(
        &[4, 6, 5, 3],
        &[Activation::Tanh, Activation::Relu, Activation::Sigmoid],
        &mut rng,
    );
    let blob = mlp.to_blob();
    assert_eq!(&blob[..4], b"NNW1");
    let loaded = Mlp::from_blob(&blob).expect("valid blob");
    assert_eq!(loaded.to_blob(), blob);

    let mut original = vec![0.0f32; mlp.param_count()];
    let mut copy = vec![0.0f32; loaded.param_count()];
    mlp.write_params(&mut original);
    loaded.write_params(&mut copy);
    let bits_equal = original
        .iter()
        .zip(copy.iter())
        .all(|(a, b)| a.to_bits() == b.to_bits());
    assert!(bits_equal, "parameters differ bit-wise after roundtrip");
}

#[test]
fn mlp_blob_detects_a_flipped_byte() {
    let mut rng = Rng::new(5);
    let mlp = Mlp::new(
        &[3, 4, 2],
        &[Activation::Tanh, Activation::Linear],
        &mut rng,
    );
    let mut blob = mlp.to_blob();
    let middle = blob.len() / 2;
    blob[middle] ^= 0x40;
    assert_eq!(Mlp::from_blob(&blob).err(), Some(BlobError::BadChecksum));
}

#[test]
fn mlp_blob_rejects_truncated_and_malformed_bytes() {
    let mut rng = Rng::new(6);
    let mlp = Mlp::new(&[2, 3, 1], &[Activation::Tanh, Activation::Tanh], &mut rng);
    let blob = mlp.to_blob();

    assert_eq!(
        Mlp::from_blob(&blob[..blob.len() - 3]).err(),
        Some(BlobError::Truncated)
    );
    assert_eq!(
        Mlp::from_blob(&blob[..10]).err(),
        Some(BlobError::Truncated)
    );

    let mut bad_magic = blob.clone();
    bad_magic[0] = b'X';
    assert_eq!(Mlp::from_blob(&bad_magic).err(), Some(BlobError::BadMagic));

    let mut bad_version = blob.clone();
    bad_version[4] = 9;
    assert_eq!(
        Mlp::from_blob(&bad_version).err(),
        Some(BlobError::BadVersion)
    );

    let mut extra = blob.clone();
    extra.push(0);
    assert_eq!(Mlp::from_blob(&extra).err(), Some(BlobError::Shape));

    // A checksum-valid blob whose activation id is unknown must be rejected.
    let mut bad_act = blob.clone();
    let first_activation = 12 + 8;
    bad_act[first_activation] = 9;
    let body_len = bad_act.len() - 4;
    let sum = fnv1a_for_test(&bad_act[..body_len]);
    bad_act[body_len..].copy_from_slice(&sum.to_le_bytes());
    assert_eq!(Mlp::from_blob(&bad_act).err(), Some(BlobError::Shape));
}

fn fnv1a_for_test(bytes: &[u8]) -> u32 {
    let mut h = 0x811C_9DC5u32;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0019);
    }
    h
}

#[test]
fn gru_blob_roundtrip_is_bit_exact() {
    let mut rng = Rng::new(8);
    let gru = Gru::new(3, 5, &mut rng);
    let blob = gru.to_blob();
    assert_eq!(&blob[..4], b"GRU1");
    let loaded = Gru::from_blob(&blob).expect("valid GRU blob");
    assert_eq!(loaded.to_blob(), blob);
    assert_eq!(gru.n_in, loaded.n_in);
    assert_eq!(gru.n_hidden, loaded.n_hidden);

    let mut flipped = blob.clone();
    flipped[blob.len() / 2] ^= 0x01;
    assert_eq!(Gru::from_blob(&flipped).err(), Some(BlobError::BadChecksum));
    assert_eq!(
        Gru::from_blob(&blob[..blob.len() - 5]).err(),
        Some(BlobError::Truncated)
    );
}

fn xor_loss(mlp: &mut Mlp) -> f32 {
    const CASES: [([f32; 2], f32); 4] = [
        ([0.0, 0.0], -1.0),
        ([0.0, 1.0], 1.0),
        ([1.0, 0.0], 1.0),
        ([1.0, 1.0], -1.0),
    ];
    let mut out = [0.0f32];
    let mut loss = 0.0f32;
    for (input, target) in CASES {
        mlp.forward(&input, &mut out);
        let err = out[0] - target;
        loss += err * err;
    }
    loss / CASES.len() as f32
}

#[test]
fn es_fits_xor_within_300_generations() {
    let mut mlp = Mlp::new(
        &[2, 8, 1],
        &[Activation::Tanh, Activation::Linear],
        &mut Rng::new(31),
    );
    let mut out = [0.0f32];
    let best = evolve_mlp(&mut mlp, 300, 64, 0.1, 0.05, 0x5EED, |candidate, _rng| {
        -xor_loss(candidate)
    });
    let generation_best = best.last().copied().unwrap();
    let loss = xor_loss(&mut mlp);
    assert!(generation_best > -0.05, "reported best {generation_best}");
    assert!(loss < 0.05, "final XOR loss {loss} after 300 generations");
    mlp.forward(&[1.0, 0.0], &mut out);
    assert!(out[0] > 0.5, "network did not learn 1 xor 0: {}", out[0]);
}

#[test]
fn es_minimises_shifted_quadratic() {
    let mut mlp = Mlp::new(&[4, 4], &[Activation::Linear], &mut Rng::new(12));
    let shift: Vec<f32> = (0..20).map(|i| (i as f32 - 9.5) * 0.4).collect();
    let mut theta = vec![0.0f32; 20];
    let best = evolve_mlp(&mut mlp, 400, 64, 0.05, 0.02, 0xB0B, |candidate, _rng| {
        candidate.write_params(&mut theta);
        let loss: f32 = theta
            .iter()
            .zip(shift.iter())
            .map(|(p, s)| (p - s) * (p - s))
            .sum();
        -loss
    });
    assert_eq!(best.len(), 400);
    let mut final_params = vec![0.0f32; 20];
    mlp.write_params(&mut final_params);
    let squared: f32 = final_params
        .iter()
        .zip(shift.iter())
        .map(|(p, s)| (p - s) * (p - s))
        .sum();
    assert!(
        squared < 1e-2,
        "squared distance {squared} from the optimum"
    );
}
