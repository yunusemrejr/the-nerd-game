#[path = "../curriculum.rs"]
mod curriculum;

use curriculum::{episode, graph, Policy};
use nerd_brain::es::EsOptimizer;
use nerd_brain::nn::Params;
use nerd_brain::rng::Rng;
use nerd_tutor::{CurriculumNet, FEATURES};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut generations = 100usize;
    let mut seed = 42u64;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--generations" => {
                generations = args.next().ok_or("missing generation count")?.parse()?
            }
            "--seed" => seed = args.next().ok_or("missing seed")?.parse()?,
            _ => return Err(format!("unknown argument: {arg}").into()),
        }
    }
    if generations == 0 {
        return Err("generations must be positive".into());
    }
    let graph = graph()?;
    println!("graph: {} concepts", graph.len());
    let mut net = CurriculumNet::new(seed);
    let mut params = vec![0.0; net.mlp.param_count()];
    net.mlp.write_params(&mut params);
    let mut es = EsOptimizer::new(params.len(), 0.12, 0.025, 48, seed);
    es.set_mean(&params);
    println!("calibration: frustration threshold 5.0..7.0, failure increment 0.08, success decay 0.6; boredom threshold 2.0..3.0, increment 0.08, decay 0.7; zone bonus 0.03");
    let training_start = Instant::now();
    let mut best_so_far = f32::NEG_INFINITY;
    let mut stale = 0usize;
    for generation in 0..generations {
        let started = Instant::now();
        let mut fitness = [0.0f32; 48];
        for (fit, weights) in fitness.iter_mut().zip(es.ask()) {
            net.mlp.read_params(weights);
            for learner in 0..30u64 {
                let learner_seed = seed.wrapping_add(learner).wrapping_add(0x1000);
                for temperature in [0.7, 0.0] {
                    *fit += episode(&graph, &mut net, Policy::Net(temperature), learner_seed)
                        .reward
                        / 60.0;
                }
            }
        }
        let best = fitness.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        es.tell(&fitness);
        println!(
            "generation {} best {:.3}, {:.2}s",
            generation + 1,
            best,
            started.elapsed().as_secs_f32()
        );
        if best > best_so_far + 0.1 {
            best_so_far = best;
            stale = 0;
        } else {
            stale += 1;
        }
        if stale >= 10 || training_start.elapsed().as_secs() >= 210 {
            println!(
                "stopping: {}",
                if stale >= 10 {
                    "fitness plateau"
                } else {
                    "time cap"
                }
            );
            break;
        }
    }
    net.mlp.read_params(es.mean());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../nerd-tutor/models/curriculum.nnw");
    let blob = net.to_blob();
    std::fs::write(&path, &blob)?;
    println!("model: {} bytes at {}", blob.len(), path.display());
    for (label, policy) in [
        ("net argmax", Policy::Net(0.0)),
        ("net sampled", Policy::Net(0.7)),
        ("rule", Policy::Rule),
        ("random", Policy::Random),
    ] {
        let mut reward = 0.0;
        let mut offers = [0usize; 3];
        let mut successes = 0usize;
        let mut quits = 0usize;
        for learner in 0..200u64 {
            let r = episode(
                &graph,
                &mut net,
                policy,
                seed.wrapping_add(0x8000_0000).wrapping_add(learner),
            );
            reward += r.reward;
            successes += r.successes;
            quits += usize::from(r.quit);
            for (total, count) in offers.iter_mut().zip(r.offers) {
                *total += count;
            }
        }
        let total = offers.iter().sum::<usize>().max(1) as f32;
        println!(
            "{label}: reward {:.3}, shares [{:.3}, {:.3}, {:.3}], success {:.3}, quit {:.3}",
            reward / 200.0,
            offers[0] as f32 / total,
            offers[1] as f32 / total,
            offers[2] as f32 / total,
            successes as f32 / total,
            quits as f32 / 200.0
        );
    }
    let mut rng = Rng::new(seed);
    let candidates: Vec<[f32; FEATURES]> = (0..64)
        .map(|_| std::array::from_fn(|_| rng.next_f32()))
        .collect();
    let start = Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(net.pick(&candidates, 0.7, &mut rng));
    }
    println!("pick 64: {:.2} us", start.elapsed().as_secs_f64() * 1000.0);
    Ok(())
}
