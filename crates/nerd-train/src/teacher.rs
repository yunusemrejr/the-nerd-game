//! The synthetic teachers for the speech nets: who says what, and which line wins.
//!
//! Everything here is a pure function over the runtime's own types
//! (`nerd_brain::speech`), so the trainer, its held-out report and the
//! integration test in `nerd-brain` all judge the nets by the same rules.
//! The `nerd-brain` test includes this file by path; keep it free of
//! dependencies other than `nerd_brain`.
//!
//! # Policy teacher
//!
//! With `m` the mean of the three mastery values and `night` meaning
//! `hour < 0.2 || hour > 0.85`, the rules, in priority order, are:
//!
//! | act | fires when |
//! |-----|------------|
//! | greet | no last act, distance < 6, talk_fatigue < 0.5 |
//! | farewell | talk_fatigue > 0.7 |
//! | worry | weather > 0.7 and urgency > 0.4 |
//! | hint | urgency > 0.6 and m < 0.5 |
//! | explain | m < 0.35, talk_fatigue < 0.6, urgency <= 0.6 |
//! | ask | m > 0.6 and urgency <= 0.6 |
//! | gossip | night and urgency < 0.4 |
//!
//! `joke` is the "otherwise" act: it follows every rule that fired. After it come
//! the acts whose rule did not fire, low stakes first
//! (gossip, ask, explain, hint, worry, farewell, greet). That gives every context
//! a full ranking of all eight acts. The teacher's act is the first of the
//! ranking that differs from `last_act`.
//!
//! # Tone and topic
//!
//! Tone follows the teacher's act: joke is playful; worry is worried (the
//! runtime has no "grave" tone, `Tone::Worried` is its closest); a hint under
//! urgency > 0.8 is worried too; greet and farewell are warm; ask is dry;
//! everything else is warm.
//!
//! Topic follows the act: the grammar has no single "concept" topic, so explain,
//! hint and ask name the learner's weakest subject (`Math`, `Physics` or `Cs`,
//! the first of the lowest mastery value); worry in weather > 0.7 is `Weather`;
//! every other case is `General`.
//!
//! # Ranker teacher
//!
//! `1.0*tone_match + 0.8*topic_match + 0.6*voice + 0.5*novelty
//!  - 0.7*repeats_act + 0.3*weight - 0.3*|length - 0.4|`, over the seven values
//! of `rank_features`.

use nerd_brain::speech::{
    rank_features, Act, Candidate, SpeechContext, SpeechIntent, Tone, Topic, MAX_LINE, RANK_IN,
};
use nerd_brain::Rng;

/// Candidates one ranking group offers the ranker.
pub const GROUP_SIZE: usize = 4;

/// Longest distance a context may carry; `SpeechContext::features` divides by 20.
const MAX_DISTANCE: f32 = 20.0;
const NIGHT_BEFORE: f32 = 0.2;
const NIGHT_AFTER: f32 = 0.85;

/// Speakers with lines in the shipped grammar, used for ranker groups.
const SPEAKERS: [&str; 8] = [
    "amara", "kenji", "leyla", "sofia", "tobias", "mika", "dara", "gauss",
];

// ---------------------------------------------------------------------------
// Policy teacher
// ---------------------------------------------------------------------------

/// A random but valid context: every field in its documented range, `last_act`
/// absent about a quarter of the time.
pub fn sample_context(rng: &mut Rng) -> SpeechContext {
    SpeechContext {
        hour: rng.next_f32(),
        weather: rng.next_f32(),
        distance: rng.range(0.0, MAX_DISTANCE),
        mastery: [rng.next_f32(), rng.next_f32(), rng.next_f32()],
        urgency: rng.next_f32(),
        talk_fatigue: rng.next_f32(),
        last_act: if rng.next_f32() < 0.25 {
            None
        } else {
            Some(Act::ALL[rng.below(Act::ALL.len())])
        },
    }
}

fn mean_mastery(context: &SpeechContext) -> f32 {
    context.mastery.iter().sum::<f32>() / 3.0
}

/// All eight acts, best first. See the module docs for the rules and the tail.
pub fn act_ranking(context: &SpeechContext) -> [Act; 8] {
    let m = mean_mastery(context);
    let night = context.hour < NIGHT_BEFORE || context.hour > NIGHT_AFTER;
    let fires = |act: Act| match act {
        Act::Greet => {
            context.last_act.is_none() && context.distance < 6.0 && context.talk_fatigue < 0.5
        }
        Act::Farewell => context.talk_fatigue > 0.7,
        Act::Worry => context.weather > 0.7 && context.urgency > 0.4,
        Act::Hint => context.urgency > 0.6 && m < 0.5,
        Act::Explain => m < 0.35 && context.talk_fatigue < 0.6 && context.urgency <= 0.6,
        Act::Ask => m > 0.6 && context.urgency <= 0.6,
        Act::Gossip => night && context.urgency < 0.4,
        Act::Joke => false,
    };
    const RULES: [Act; 7] = [
        Act::Greet,
        Act::Farewell,
        Act::Worry,
        Act::Hint,
        Act::Explain,
        Act::Ask,
        Act::Gossip,
    ];
    const TAIL: [Act; 7] = [
        Act::Gossip,
        Act::Ask,
        Act::Explain,
        Act::Hint,
        Act::Worry,
        Act::Farewell,
        Act::Greet,
    ];
    let mut ranking = [Act::Joke; 8];
    let mut placed = 0;
    for act in RULES {
        if fires(act) {
            ranking[placed] = act;
            placed += 1;
        }
    }
    ranking[placed] = Act::Joke;
    placed += 1;
    for act in TAIL {
        if !ranking[..placed].contains(&act) {
            ranking[placed] = act;
            placed += 1;
        }
    }
    debug_assert_eq!(placed, 8);
    ranking
}

/// The act the teacher wants: the best ranked act that is not the last one.
pub fn teacher_act(context: &SpeechContext) -> Act {
    act_ranking(context)
        .into_iter()
        .find(|act| Some(*act) != context.last_act)
        .expect("a ranking holds eight distinct acts")
}

/// The tone the teacher pairs with `act` in `context`.
pub fn teacher_tone(context: &SpeechContext, act: Act) -> Tone {
    match act {
        Act::Joke => Tone::Playful,
        Act::Worry => Tone::Worried,
        Act::Hint if context.urgency > 0.8 => Tone::Worried,
        Act::Ask => Tone::Dry,
        _ => Tone::Warm,
    }
}

/// The topic the teacher pairs with `act` in `context`.
pub fn teacher_topic(context: &SpeechContext, act: Act) -> Topic {
    match act {
        Act::Explain | Act::Hint | Act::Ask => {
            let mut weakest = 0;
            for (i, value) in context.mastery.iter().enumerate() {
                if *value < context.mastery[weakest] {
                    weakest = i;
                }
            }
            [Topic::Math, Topic::Physics, Topic::Cs][weakest]
        }
        Act::Worry if context.weather > 0.7 => Topic::Weather,
        _ => Topic::General,
    }
}

/// The full intent the teacher wants for `context`.
pub fn teacher_intent(context: &SpeechContext) -> SpeechIntent {
    let act = teacher_act(context);
    SpeechIntent {
        act,
        topic: teacher_topic(context, act),
        tone: teacher_tone(context, act),
    }
}

// ---------------------------------------------------------------------------
// Ranker teacher
// ---------------------------------------------------------------------------

/// The teacher's preference for one candidate, from its `rank_features`.
pub fn rank_teacher_score(f: &[f32; RANK_IN]) -> f32 {
    let [weight, tone_match, topic_match, voice, length, novelty, repeats_act] = *f;
    1.0 * tone_match + 0.8 * topic_match + 0.6 * voice + 0.5 * novelty - 0.7 * repeats_act
        + 0.3 * weight
        - 0.3 * (length - 0.4).abs()
}

/// One ranking problem: the ranker's inputs for four candidates and the
/// teacher's score for each.
#[derive(Clone, Debug)]
pub struct RankGroup {
    pub features: [[f32; RANK_IN]; GROUP_SIZE],
    pub teacher: [f32; GROUP_SIZE],
}

impl RankGroup {
    /// Index of the candidate the teacher prefers.
    pub fn best(&self) -> usize {
        let mut best = 0;
        for i in 1..GROUP_SIZE {
            if self.teacher[i] > self.teacher[best] {
                best = i;
            }
        }
        best
    }
}

fn random_text(rng: &mut Rng, length: usize) -> String {
    (0..length)
        .map(|_| char::from(b'a' + rng.below(26) as u8))
        .collect()
}

/// A random, valid candidate for `intent`; about a third echo the start of a
/// line in `recent`, so novelty varies.
fn sample_candidate(
    rng: &mut Rng,
    intent: SpeechIntent,
    speaker: &str,
    recent: &[String],
) -> Candidate {
    let length = 8 + rng.below(MAX_LINE - 8 + 1);
    let mut text = String::new();
    if !recent.is_empty() && rng.next_f32() < 0.35 {
        let echoed = &recent[rng.below(recent.len())];
        let keep = rng.below(echoed.chars().count().min(length) + 1);
        text.extend(echoed.chars().take(keep));
    }
    let fresh = length - text.chars().count();
    text.push_str(&random_text(rng, fresh));

    // Features the real grammar leaves open (no tag) stay open here too.
    let tone = match rng.below(4) {
        0 => None,
        1 => Some(intent.tone),
        _ => Some(Tone::ALL[rng.below(Tone::ALL.len())]),
    };
    let topic = match rng.below(4) {
        0 => None,
        1 => Some(intent.topic),
        _ => Some(Topic::ALL[rng.below(Topic::ALL.len())]),
    };
    let voice = match rng.below(5) {
        0..=1 => speaker.to_string(),
        2..=3 => "resident".to_string(),
        _ => "someone-else".to_string(),
    };
    let weight = if rng.next_f32() < 0.5 {
        1.0
    } else {
        (rng.range(0.1f32.ln(), 10.0f32.ln())).exp()
    };
    Candidate {
        length: text.chars().count(),
        text,
        act: Act::ALL[rng.below(Act::ALL.len())],
        speaker: speaker.to_string(),
        voice,
        tone,
        topic,
        weight,
    }
}

/// A random ranking group: a context's intent, a last act, a short history and
/// four random candidates, scored by [`rank_teacher_score`].
pub fn sample_rank_group(rng: &mut Rng) -> RankGroup {
    let intent = SpeechIntent {
        act: Act::ALL[rng.below(Act::ALL.len())],
        topic: Topic::ALL[rng.below(Topic::ALL.len())],
        tone: Tone::ALL[rng.below(Tone::ALL.len())],
    };
    let speaker = SPEAKERS[rng.below(SPEAKERS.len())];
    let last_act = if rng.next_f32() < 0.2 {
        None
    } else {
        Some(Act::ALL[rng.below(Act::ALL.len())])
    };
    let recent: Vec<String> = (0..rng.below(5))
        .map(|_| {
            let length = 8 + rng.below(MAX_LINE - 8 + 1);
            random_text(rng, length)
        })
        .collect();
    let recent_refs: Vec<&str> = recent.iter().map(String::as_str).collect();

    let mut group = RankGroup {
        features: [[0.0; RANK_IN]; GROUP_SIZE],
        teacher: [0.0; GROUP_SIZE],
    };
    for slot in 0..GROUP_SIZE {
        let candidate = sample_candidate(rng, intent, speaker, &recent);
        group.features[slot] = rank_features(&candidate, intent, last_act, &recent_refs);
        group.teacher[slot] = rank_teacher_score(&group.features[slot]);
    }
    group
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> SpeechContext {
        SpeechContext {
            hour: 0.5,
            weather: 0.1,
            distance: 10.0,
            mastery: [0.5; 3],
            urgency: 0.2,
            talk_fatigue: 0.1,
            last_act: Some(Act::Greet),
        }
    }

    #[test]
    fn every_ranking_holds_all_eight_acts() {
        let mut rng = Rng::new(1);
        for _ in 0..2000 {
            let ranking = act_ranking(&sample_context(&mut rng));
            for act in Act::ALL {
                assert_eq!(ranking.iter().filter(|a| **a == act).count(), 1);
            }
        }
    }

    #[test]
    fn rules_fire_as_documented() {
        let mut c = context();
        assert_eq!(teacher_act(&c), Act::Joke, "the otherwise act");
        c.last_act = None;
        c.distance = 3.0;
        assert_eq!(teacher_act(&c), Act::Greet);
        c.talk_fatigue = 0.9;
        assert_eq!(teacher_act(&c), Act::Farewell);
        c.talk_fatigue = 0.1;
        c.last_act = Some(Act::Joke);
        c.weather = 0.9;
        c.urgency = 0.5;
        assert_eq!(teacher_act(&c), Act::Worry);
        assert_eq!(teacher_topic(&c, Act::Worry), Topic::Weather);
        assert_eq!(teacher_tone(&c, Act::Worry), Tone::Worried);
        c.weather = 0.1;
        c.urgency = 0.9;
        c.mastery = [0.6, 0.2, 0.3];
        assert_eq!(teacher_act(&c), Act::Hint);
        assert_eq!(teacher_topic(&c, Act::Hint), Topic::Physics);
        assert_eq!(teacher_tone(&c, Act::Hint), Tone::Worried);
        c.urgency = 0.3;
        c.mastery = [0.2; 3];
        assert_eq!(teacher_act(&c), Act::Explain);
        c.mastery = [0.8; 3];
        assert_eq!(teacher_act(&c), Act::Ask);
        assert_eq!(teacher_tone(&c, Act::Ask), Tone::Dry);
        c.mastery = [0.5; 3];
        c.hour = 0.95;
        assert_eq!(teacher_act(&c), Act::Gossip);
    }

    #[test]
    fn the_second_best_act_replaces_a_repeat() {
        let mut c = context();
        c.last_act = Some(Act::Joke);
        let second = act_ranking(&c)[1];
        assert_eq!(teacher_act(&c), second);
        assert_ne!(Some(teacher_act(&c)), c.last_act);
    }

    #[test]
    fn every_act_appears_as_a_target() {
        let mut rng = Rng::new(2);
        let mut seen = [false; 8];
        for _ in 0..20_000 {
            seen[teacher_act(&sample_context(&mut rng)) as usize] = true;
        }
        assert!(seen.iter().all(|s| *s), "{seen:?}");
    }

    #[test]
    fn rank_groups_are_valid_and_decisive() {
        let mut rng = Rng::new(3);
        for _ in 0..500 {
            let group = sample_rank_group(&mut rng);
            for features in &group.features {
                assert!(features.iter().all(|v| (0.0..=1.0).contains(v)));
            }
            assert!(group.best() < GROUP_SIZE);
        }
    }
}
