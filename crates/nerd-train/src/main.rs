mod backprop;
mod speech;
mod teacher;

use nerd_brain::sim::{baseline, fitness, network_output};
use nerd_brain::{evolve_mlp, Activation, Mlp, Rng};
use std::{env, error::Error, fs, path::PathBuf};

const USAGE: &str =
    "usage: nerd-train steer [positive generations] | nerd-train speech [--generations N] [--seed S]";

fn steer(generations: usize) -> Result<(), Box<dyn Error>> {
    let mut rng = Rng::new(7);
    let mut net = Mlp::new(
        &[16, 12, 8, 4],
        &[Activation::Tanh, Activation::Tanh, Activation::Tanh],
        &mut rng,
    );
    let mut random = net.clone();
    let mut evaluations = 0_u64;
    let history = evolve_mlp(
        &mut net,
        generations,
        48,
        0.08,
        0.015,
        1234,
        |candidate, _random| {
            let generation = evaluations / 48;
            evaluations += 1;
            (0..4)
                .map(|i| {
                    fitness(100 + generation * 4 + i, |input| {
                        network_output(candidate, input)
                    })
                })
                .sum::<f32>()
                / 4.0
        },
    );
    for (i, value) in history.iter().enumerate() {
        if (i + 1) % 10 == 0 || i + 1 == generations {
            println!("generation {} best fitness {:.3}", i + 1, value);
        }
    }
    let (mut trained, mut hand, mut initial) = (0.0, 0.0, 0.0);
    for seed in 10_000..10_050 {
        trained += fitness(seed, |input| network_output(&mut net, input));
        hand += fitness(seed, baseline);
        initial += fitness(seed, |input| network_output(&mut random, input));
    }
    println!(
        "held-out mean: trained {:.3}, baseline {:.3}, random {:.3}",
        trained / 50.0,
        hand / 50.0,
        initial / 50.0
    );
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../nerd-brain/models/steer_base.nnw");
    fs::create_dir_all(path.parent().ok_or("invalid model path")?)?;
    let blob = net.to_blob();
    fs::write(&path, &blob)?;
    println!("wrote {} bytes to {}", blob.len(), path.display());
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("steer") => {
            let generations = args
                .next()
                .map(|s| s.parse::<usize>())
                .transpose()?
                .unwrap_or(200);
            if generations == 0 || args.next().is_some() {
                return Err(USAGE.into());
            }
            steer(generations)
        }
        Some("speech") => speech::run(args),
        _ => Err(USAGE.into()),
    }
}
