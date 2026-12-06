//! Offline training of the NPC speech nets: the dialogue policy and the line ranker.
//!
//! The runtime (`nerd_brain::speech`) is the contract. Both nets start from
//! `SpeechNet::new`, so their shapes are the runtime's by construction, and the
//! trained weights leave through `SpeechNet::to_blobs`, so the blob format and
//! sizes are the runtime's too. Training data is made of real `SpeechContext`
//! values (inputs from `SpeechContext::features`) and real `Candidate` values
//! (inputs from `rank_features`), labelled by the teachers in [`crate::teacher`].
//!
//! The policy learns three labels per context from one 24-wide output (eight act
//! logits, eight topic logits, eight tone logits) with a cross-entropy per block.
//! The ranker learns to reproduce the teacher's preference inside a group of four
//! candidates with a listwise softmax loss.
//!
//! Reports use a held-out set drawn from a different seed, unfiltered and without
//! label noise.

use std::error::Error;
use std::f32::consts::PI;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use nerd_brain::speech::{Act, SpeechContext, SpeechNet, POLICY_IN, RANK_IN};
use nerd_brain::{argmax, Mlp, Params, Rng};

use crate::backprop::{backward, forward, softmax, Adam, Pass, Shape};
use crate::teacher::{sample_context, sample_rank_group, teacher_intent, RankGroup, GROUP_SIZE};

/// The policy output holds one block each for act, topic and tone, in this order.
const BLOCK: usize = 8;
const POLICY_OUT: usize = 3 * BLOCK;
const RANK_OUT: usize = 1;

const BATCH: usize = 128;
const WEIGHT_DECAY: f32 = 1e-4;
const LR_MAX: f32 = 0.02;
const LR_FLOOR: f32 = 0.03;
/// Share of training act labels replaced by a random act.
const LABEL_NOISE: f32 = 0.05;
/// Temperature of the teacher's softmax the ranker imitates. The runtime samples
/// the ranker at temperature 1, so this sets how decisive a trained pick is.
const RANK_TARGET_TEMPERATURE: f32 = 0.5;

const ACT_TARGET: f32 = 0.85;
const RANK_TARGET: f32 = 0.85;

/// Default seed for `nerd-train speech`.
pub const DEFAULT_SEED: u64 = 0x5EEC_0001;
/// Default number of passes over the training data.
pub const DEFAULT_GENERATIONS: usize = 300;

/// Seed offsets so the training data, the shuffles and the held-out set never share a stream.
const TRAIN_STREAM: u64 = 0x7261_696E;
const SHUFFLE_STREAM: u64 = 0x5348_5546;
const HELD_OUT_STREAM: u64 = 0x0048_454C_444F_5554;

/// How much to train and test.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub seed: u64,
    /// Passes over the data, for both nets.
    pub generations: usize,
    pub policy_examples: usize,
    pub rank_groups: usize,
    pub held_out_contexts: usize,
    pub held_out_groups: usize,
}

impl Config {
    pub fn new(seed: u64, generations: usize) -> Self {
        Config {
            seed,
            generations,
            policy_examples: 30_000,
            rank_groups: 8_000,
            held_out_contexts: 5_000,
            held_out_groups: 2_000,
        }
    }
}

/// Teacher agreement on the held-out set, each in `0..=1`.
#[derive(Clone, Debug)]
pub struct Report {
    pub act: f32,
    pub topic: f32,
    pub tone: f32,
    /// Act agreement per teacher act, in `Act::ALL` order, with the count of such contexts.
    pub act_by_teacher: [(usize, usize); 8],
    pub rank: f32,
    /// Contexts where the runtime net and the trainer's own forward pass chose different acts.
    pub forward_mismatches: usize,
}

/// The trained blobs and how they scored.
pub struct Trained {
    pub policy_blob: Vec<u8>,
    pub rank_blob: Vec<u8>,
    pub report: Report,
}

#[derive(Debug)]
pub enum TrainError {
    /// A net's parameter count does not fit the two-layer shape the trainer knows.
    Shape(&'static str),
    /// The runtime rejected the blobs the trainer produced.
    Runtime(String),
    BadArgs(String),
}

impl fmt::Display for TrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TrainError::Shape(which) => write!(f, "{which} is not a two-layer tanh/linear net"),
            TrainError::Runtime(message) => write!(f, "runtime rejected the blobs: {message}"),
            TrainError::BadArgs(message) => f.write_str(message),
        }
    }
}

impl Error for TrainError {}

struct PolicyExample {
    x: [f32; POLICY_IN],
    labels: [usize; 3],
}

/// Learning rate at `progress` in `0..1`: cosine from [`LR_MAX`] down to a floor.
fn learning_rate(progress: f32) -> f32 {
    LR_MAX * (LR_FLOOR + (1.0 - LR_FLOOR) * 0.5 * (1.0 + (PI * progress).cos()))
}

fn shuffle(order: &mut [usize], rng: &mut Rng) {
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i + 1));
    }
}

fn labels_for(context: &SpeechContext) -> [usize; 3] {
    let intent = teacher_intent(context);
    [
        intent.act as usize,
        intent.topic as usize,
        intent.tone as usize,
    ]
}

fn policy_set(count: usize, noise: f32, rng: &mut Rng) -> Vec<PolicyExample> {
    (0..count)
        .map(|_| {
            let context = sample_context(rng);
            let mut labels = labels_for(&context);
            if rng.next_f32() < noise {
                labels[0] = rng.below(Act::ALL.len());
            }
            PolicyExample {
                x: context.features(),
                labels,
            }
        })
        .collect()
}

fn init_params(blob: &[u8]) -> Result<(Vec<f32>, usize), TrainError> {
    let mlp = Mlp::from_blob(blob).map_err(|e| TrainError::Runtime(e.to_string()))?;
    let mut params = vec![0.0; mlp.param_count()];
    mlp.write_params(&mut params);
    let count = params.len();
    Ok((params, count))
}

fn train_policy(
    shape: Shape,
    mut params: Vec<f32>,
    examples: &[PolicyExample],
    generations: usize,
    rng: &mut Rng,
) -> Vec<f32> {
    let mut adam = Adam::new(params.len(), WEIGHT_DECAY);
    let mut grad = vec![0.0; params.len()];
    let mut pass = Pass::new(shape);
    let mut order: Vec<usize> = (0..examples.len()).collect();
    let mut d_output = vec![0.0f32; POLICY_OUT];
    let mut probs = [0.0f32; BLOCK];
    for generation in 0..generations {
        let lr = learning_rate(generation as f32 / generations as f32);
        shuffle(&mut order, rng);
        for batch in order.chunks(BATCH) {
            grad.iter_mut().for_each(|g| *g = 0.0);
            for &index in batch {
                let example = &examples[index];
                forward(shape, &params, &example.x, &mut pass);
                for (block, &label) in example.labels.iter().enumerate().take(3) {
                    let range = block * BLOCK..(block + 1) * BLOCK;
                    softmax(&pass.output[range.clone()], &mut probs);
                    for (k, d) in d_output[range].iter_mut().enumerate() {
                        let target = if k == label { 1.0 } else { 0.0 };
                        *d = probs[k] - target;
                    }
                }
                backward(shape, &params, &example.x, &pass, &d_output, &mut grad);
            }
            let scale = 1.0 / batch.len() as f32;
            grad.iter_mut().for_each(|g| *g *= scale);
            adam.step(&mut params, &grad, lr);
        }
    }
    params
}

fn train_ranker(
    shape: Shape,
    mut params: Vec<f32>,
    groups: &[RankGroup],
    generations: usize,
    rng: &mut Rng,
) -> Vec<f32> {
    let mut adam = Adam::new(params.len(), WEIGHT_DECAY);
    let mut grad = vec![0.0; params.len()];
    let mut pass = Pass::new(shape);
    let mut order: Vec<usize> = (0..groups.len()).collect();
    for generation in 0..generations {
        let lr = learning_rate(generation as f32 / generations as f32);
        shuffle(&mut order, rng);
        for batch in order.chunks(BATCH / 2) {
            grad.iter_mut().for_each(|g| *g = 0.0);
            for &index in batch {
                let group = &groups[index];
                let mut scores = [0.0f32; GROUP_SIZE];
                for (slot, features) in group.features.iter().enumerate() {
                    forward(shape, &params, features, &mut pass);
                    scores[slot] = pass.output[0];
                }
                let mut p = [0.0f32; GROUP_SIZE];
                let mut q = [0.0f32; GROUP_SIZE];
                softmax(&scores, &mut p);
                let scaled = group.teacher.map(|t| t / RANK_TARGET_TEMPERATURE);
                softmax(&scaled, &mut q);
                for (slot, features) in group.features.iter().enumerate() {
                    forward(shape, &params, features, &mut pass);
                    backward(
                        shape,
                        &params,
                        features,
                        &pass,
                        &[p[slot] - q[slot]],
                        &mut grad,
                    );
                }
            }
            let scale = 1.0 / batch.len() as f32;
            grad.iter_mut().for_each(|g| *g *= scale);
            adam.step(&mut params, &grad, lr);
        }
    }
    params
}

fn evaluate(
    policy_shape: Shape,
    policy_params: &[f32],
    net: &mut SpeechNet,
    contexts: &[SpeechContext],
    groups: &[RankGroup],
) -> Report {
    let mut pass = Pass::new(policy_shape);
    let (mut act_hits, mut topic_hits, mut tone_hits, mut mismatches) = (0, 0, 0, 0);
    let mut by_teacher = [(0usize, 0usize); 8];
    for context in contexts {
        let labels = labels_for(context);
        let probabilities = net.act_probabilities(context, 1.0);
        let chosen = argmax(&probabilities);
        forward(policy_shape, policy_params, &context.features(), &mut pass);
        let own = argmax(&pass.output[..BLOCK]);
        mismatches += usize::from(own != chosen);
        let topic = argmax(&pass.output[BLOCK..2 * BLOCK]);
        let tone = argmax(&pass.output[2 * BLOCK..]);
        by_teacher[labels[0]].1 += 1;
        if chosen == labels[0] {
            act_hits += 1;
            by_teacher[labels[0]].0 += 1;
        }
        topic_hits += usize::from(topic == labels[1]);
        tone_hits += usize::from(tone == labels[2]);
    }
    let rank_hits = groups
        .iter()
        .filter(|group| {
            let scores: Vec<f32> = group.features.iter().map(|f| net.score(f)).collect();
            argmax(&scores) == group.best()
        })
        .count();
    let share = |hits: usize, total: usize| hits as f32 / total.max(1) as f32;
    Report {
        act: share(act_hits, contexts.len()),
        topic: share(topic_hits, contexts.len()),
        tone: share(tone_hits, contexts.len()),
        act_by_teacher: by_teacher,
        rank: share(rank_hits, groups.len()),
        forward_mismatches: mismatches,
    }
}

/// Train both nets and score them on a fresh held-out set. Deterministic in `config`.
pub fn train(config: &Config) -> Result<Trained, TrainError> {
    let initial = SpeechNet::new(config.seed);
    let (policy_init, rank_init) = initial.to_blobs();
    let (policy_params, policy_count) = init_params(&policy_init)?;
    let (rank_params, rank_count) = init_params(&rank_init)?;
    let policy_shape = Shape::from_param_count(POLICY_IN, POLICY_OUT, policy_count)
        .ok_or(TrainError::Shape("the speech policy"))?;
    let rank_shape = Shape::from_param_count(RANK_IN, RANK_OUT, rank_count)
        .ok_or(TrainError::Shape("the speech ranker"))?;

    let mut data_rng = Rng::new(config.seed ^ TRAIN_STREAM);
    let mut shuffle_rng = Rng::new(config.seed ^ SHUFFLE_STREAM);
    let examples = policy_set(config.policy_examples, LABEL_NOISE, &mut data_rng);
    let groups: Vec<RankGroup> = (0..config.rank_groups)
        .map(|_| sample_rank_group(&mut data_rng))
        .collect();

    let policy_params = train_policy(
        policy_shape,
        policy_params,
        &examples,
        config.generations,
        &mut shuffle_rng,
    );
    let rank_params = train_ranker(
        rank_shape,
        rank_params,
        &groups,
        config.generations,
        &mut shuffle_rng,
    );

    let mut policy =
        Mlp::from_blob(&policy_init).map_err(|e| TrainError::Runtime(e.to_string()))?;
    let mut ranker = Mlp::from_blob(&rank_init).map_err(|e| TrainError::Runtime(e.to_string()))?;
    policy.read_params(&policy_params);
    ranker.read_params(&rank_params);
    let mut net = SpeechNet::from_blobs(&policy.to_blob(), &ranker.to_blob())
        .map_err(|e| TrainError::Runtime(e.to_string()))?;

    let mut held_out_rng = Rng::new(config.seed ^ HELD_OUT_STREAM);
    let contexts: Vec<SpeechContext> = (0..config.held_out_contexts)
        .map(|_| sample_context(&mut held_out_rng))
        .collect();
    let held_out_groups: Vec<RankGroup> = (0..config.held_out_groups)
        .map(|_| sample_rank_group(&mut held_out_rng))
        .collect();
    let report = evaluate(
        policy_shape,
        &policy_params,
        &mut net,
        &contexts,
        &held_out_groups,
    );

    let (policy_blob, rank_blob) = net.to_blobs();
    Ok(Trained {
        policy_blob,
        rank_blob,
        report,
    })
}

fn print_report(report: &Report) {
    let pct = |v: f32| v * 100.0;
    println!(
        "held-out policy act agreement {:.1}% (target {:.0}%), topic {:.1}%, tone {:.1}%",
        pct(report.act),
        pct(ACT_TARGET),
        pct(report.topic),
        pct(report.tone)
    );
    for (act, (hits, total)) in Act::ALL.iter().zip(report.act_by_teacher) {
        println!(
            "  teacher {:<8} {:>5} contexts, agreed {:.1}%",
            act.as_str(),
            total,
            pct(hits as f32 / total.max(1) as f32)
        );
    }
    println!(
        "held-out ranker 4-way agreement {:.1}% (target {:.0}%)",
        pct(report.rank),
        pct(RANK_TARGET)
    );
    println!(
        "runtime and trainer forward pass disagree on {} contexts",
        report.forward_mismatches
    );
    if report.act < ACT_TARGET {
        println!("warning: policy act agreement is below target");
    }
    if report.rank < RANK_TARGET {
        println!("warning: ranker agreement is below target");
    }
}

/// `nerd-train speech [--generations N] [--seed S]`: train and write both blobs.
pub fn run(args: impl Iterator<Item = String>) -> Result<(), Box<dyn Error>> {
    let mut seed = DEFAULT_SEED;
    let mut generations = DEFAULT_GENERATIONS;
    let mut args = args;
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| TrainError::BadArgs(format!("{flag} needs a value")))?;
        match flag.as_str() {
            "--generations" => generations = value.parse()?,
            "--seed" => seed = value.parse()?,
            other => return Err(TrainError::BadArgs(format!("unknown option {other}")).into()),
        }
    }
    if generations == 0 {
        return Err(TrainError::BadArgs("--generations must be positive".into()).into());
    }

    let started = std::time::Instant::now();
    let trained = train(&Config::new(seed, generations))?;
    println!(
        "trained {generations} generations with seed {seed} in {:.1} s",
        started.elapsed().as_secs_f32()
    );
    print_report(&trained.report);

    let models = models_dir();
    fs::create_dir_all(&models)?;
    write_blob(&models.join("speech_policy.nnw"), &trained.policy_blob)?;
    write_blob(&models.join("speech_rank.nnw"), &trained.rank_blob)?;
    Ok(())
}

fn models_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../nerd-brain/models")
}

fn write_blob(path: &Path, blob: &[u8]) -> Result<(), Box<dyn Error>> {
    fs::write(path, blob)?;
    println!("wrote {} bytes to {}", blob.len(), path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nerd_brain::speech::{Tone, Topic};

    fn tiny(seed: u64) -> Config {
        Config {
            seed,
            generations: 2,
            policy_examples: 600,
            rank_groups: 200,
            held_out_contexts: 200,
            held_out_groups: 100,
        }
    }

    #[test]
    fn same_seed_gives_byte_identical_blobs() {
        let a = train(&tiny(5)).unwrap();
        let b = train(&tiny(5)).unwrap();
        assert_eq!(a.policy_blob, b.policy_blob);
        assert_eq!(a.rank_blob, b.rank_blob);
        let other = train(&tiny(6)).unwrap();
        assert_ne!(a.policy_blob, other.policy_blob);
    }

    #[test]
    fn blobs_load_into_the_runtime_and_the_forward_passes_agree() {
        let trained = train(&tiny(7)).unwrap();
        SpeechNet::from_blobs(&trained.policy_blob, &trained.rank_blob).unwrap();
        assert_eq!(trained.report.forward_mismatches, 0);
    }

    #[test]
    fn a_short_run_already_beats_chance() {
        let config = Config {
            generations: 12,
            policy_examples: 8_000,
            rank_groups: 2_000,
            ..tiny(11)
        };
        let report = train(&config).unwrap().report;
        // Chance is 12.5% for the act and 25% for a four-way pick.
        assert!(report.act > 0.4, "act {}", report.act);
        assert!(report.rank > 0.6, "rank {}", report.rank);
        assert!((0.0..=1.0).contains(&report.tone));
        assert!((0.0..=1.0).contains(&report.topic));
    }

    #[test]
    fn labels_are_valid_indices() {
        let mut rng = Rng::new(1);
        for _ in 0..500 {
            let labels = labels_for(&sample_context(&mut rng));
            assert!(labels.iter().all(|l| *l < BLOCK));
        }
        assert_eq!(Topic::ALL.len(), BLOCK);
        assert_eq!(Tone::ALL.len(), BLOCK);
        assert_eq!(Act::ALL.len(), BLOCK);
    }
}
