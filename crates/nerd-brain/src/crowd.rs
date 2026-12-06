//! Crowd simulation for NPC agents.
//!
//! Up to [`MAX_AGENTS`] (64) agents live in structure-of-arrays storage: every
//! per-agent value is a fixed array indexed by slot, so the movement loop walks
//! contiguous memory and nothing allocates per frame. Each agent owns a
//! [`SteerBrain`]. Decisions are taken at 10 Hz and staggered across slots, so
//! 64 neural steps spread over ten 60 Hz frames instead of landing in one.
//! Between decisions, turn and speed ease toward the last decision, so movement
//! stays smooth at any frame rate.
//!
//! The world is read through [`WorldQuery`], which this module only defines;
//! `nerd-world` supplies the implementation (ground height, and obstacle rays
//! for the five whiskers). The steering input layout matches `nerd-brain::sim`:
//!
//! ```text
//! [0..2]   goal direction in the agent's frame (forward, left)
//! [2]      goal distance / 12 m, clamped to 1
//! [3..8]   whisker clearance at -0.8, -1.4, 0, 1.4, 0.8 rad / 4 m
//! [8]      current speed (0..1)
//! [9]      current angular rate (-1..1)
//! [10..13] personality (three values, -1..1)
//! [13]     need (0..1)
//! [14]     time of day (0..1)
//! [15]     player proximity (0 at 8 m or farther, 1 at the player)
//! ```
//!
//! Events (goal reached, interact, speak) go into one buffer that is cleared,
//! not freed, at the start of every [`Crowd::update`], so a frame allocates
//! nothing once the crowd is warm.
//!
//! Wiring: `nerd-brain/src/lib.rs` must declare `pub mod crowd;`.

use std::fmt;

use nerd_math::{wrap, Vec2, PI};

use crate::steer::{SteerBrain, SteerInput};
use crate::{Activation, Mlp, Rng};

/// Hard cap on agents in one crowd; slots are fixed at construction.
pub const MAX_AGENTS: usize = 64;

/// Steering decisions per second for every agent.
pub const STEER_HZ: f32 = 10.0;

/// Walk speed at a speed output of 1.0, in metres per second.
pub const MAX_SPEED: f32 = 2.2;

/// Range of the five whiskers, in metres.
pub const WHISKER_RANGE: f32 = 4.0;

/// Distance at which the goal counts as reached, in metres.
pub const ARRIVE_RADIUS: f32 = 0.6;

/// Player proximity is fully felt at this distance, in metres.
pub const PLAYER_NEAR: f32 = 1.5;

/// Player proximity has faded out at this distance, in metres.
pub const PLAYER_FAR: f32 = 8.0;

/// Fastest the turn rate may change, in units of the turn output per second.
const TURN_RESPONSE: f32 = 8.0;

/// Fastest the speed may change, in units of the speed output per second.
const SPEED_RESPONSE: f32 = 6.0;

/// Whisker angles in the agent's frame; order matches `nerd-brain::sim`.
const WHISKER_ANGLES: [f32; 5] = [-0.8, -1.4, 0.0, 1.4, 0.8];

/// A point in the horizontal plane, f64 for world coordinates.
pub type Point = [f64; 2];

/// What the crowd needs from the world, implemented by `nerd-world`.
pub trait WorldQuery {
    /// Ground height under a horizontal point.
    fn ground_height(&self, x: f64, z: f64) -> f32;

    /// Free distance from `origin` along `direction` before an obstacle, up to
    /// `range` metres. Return `range` when the ray hits nothing.
    fn ray(&self, origin: Vec2, direction: Vec2, range: f32) -> f32;
}

/// One event produced by the crowd, valid for the frame it appears in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CrowdEvent {
    /// An agent reached its goal; the goal is cleared.
    Arrived { agent: u16 },
    /// An agent wants to interact with whatever is at its goal.
    Interact { agent: u16 },
    /// An agent wants to speak.
    Speak { agent: u16 },
}

/// Why a crowd could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrowdError {
    /// More agents were requested than [`MAX_AGENTS`].
    TooManyAgents,
    /// The steering blob was rejected (see `nerd_brain::BlobError`).
    BadBrain,
}

impl fmt::Display for CrowdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CrowdError::TooManyAgents => "crowd exceeds 64 agents",
            CrowdError::BadBrain => "steering network blob was rejected",
        })
    }
}

impl std::error::Error for CrowdError {}

/// A fixed-capacity crowd of NPC agents.
///
/// Slot `i` below [`Crowd::len`] is live; the arrays are sized for
/// [`MAX_AGENTS`] so the type never reallocates as agents are added.
pub struct Crowd {
    len: usize,
    // Structure of arrays: every field is indexed by agent slot.
    pos: [Point; MAX_AGENTS],
    y: [f32; MAX_AGENTS],
    heading: [f32; MAX_AGENTS],
    speed: [f32; MAX_AGENTS],
    angular: [f32; MAX_AGENTS],
    target_turn: [f32; MAX_AGENTS],
    target_speed: [f32; MAX_AGENTS],
    goal: [Option<Point>; MAX_AGENTS],
    personality: [[f32; 3]; MAX_AGENTS],
    need: [f32; MAX_AGENTS],
    // Staggered decision clock per agent, in seconds since the last decision.
    clock: [f32; MAX_AGENTS],
    brains: Vec<SteerBrain>,
    // Reused every frame; cleared at the start of `update`.
    events: Vec<CrowdEvent>,
    time_of_day: f32,
    player: Option<Point>,
    seed: u64,
}

impl Crowd {
    /// Build a crowd from a shared steering blob (an `Mlp` blob of shape
    /// `[16, 12, 8, 4]`). Each agent gets a personality-perturbed brain, so the
    /// crowd differs from the base while staying deterministic for `seed`.
    pub fn new(blob: &[u8], count: usize, seed: u64) -> Result<Crowd, CrowdError> {
        if count > MAX_AGENTS {
            return Err(CrowdError::TooManyAgents);
        }
        let mut rng = Rng::new(seed);
        let mut brains = Vec::with_capacity(count);
        let mut personality = [[0.0f32; 3]; MAX_AGENTS];
        for (slot, stored) in personality[..count].iter_mut().enumerate() {
            let p = [
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
            ];
            *stored = p;
            let brain = SteerBrain::from_base(blob, p, seed ^ (slot as u64 + 1))
                .map_err(|_| CrowdError::BadBrain)?;
            brains.push(brain);
        }
        let mut crowd = Crowd {
            len: count,
            pos: [[0.0; 2]; MAX_AGENTS],
            y: [0.0; MAX_AGENTS],
            heading: [0.0; MAX_AGENTS],
            speed: [0.0; MAX_AGENTS],
            angular: [0.0; MAX_AGENTS],
            target_turn: [0.0; MAX_AGENTS],
            target_speed: [0.0; MAX_AGENTS],
            goal: [None; MAX_AGENTS],
            personality,
            need: [0.5; MAX_AGENTS],
            clock: [0.0; MAX_AGENTS],
            brains,
            events: Vec::with_capacity(MAX_AGENTS),
            time_of_day: 0.0,
            player: None,
            seed,
        };
        // Spread the decision clocks evenly so the 10 Hz ticks stagger.
        let tick = 1.0 / STEER_HZ;
        let n = count.max(1) as f32;
        for (slot, clock) in crowd.clock[..count].iter_mut().enumerate() {
            *clock = slot as f32 * tick / n;
        }
        Ok(crowd)
    }

    /// A crowd of `count` agents with freshly randomised brains. Intended for
    /// tests and the offline benchmark; a shipped game loads a trained blob.
    pub fn random(count: usize, seed: u64) -> Result<Crowd, CrowdError> {
        if count > MAX_AGENTS {
            return Err(CrowdError::TooManyAgents);
        }
        let mut rng = Rng::new(seed ^ 0x5EED_1234);
        let net = Mlp::new(
            &[16, 12, 8, 4],
            &[Activation::Tanh, Activation::Tanh, Activation::Tanh],
            &mut rng,
        );
        let blob = net.to_blob();
        Crowd::new(&blob, count, seed)
    }

    /// Number of live agents.
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    /// True when the crowd holds no agents.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Set where every agent heads for. `None` clears all goals.
    pub fn set_goal_all(&mut self, goal: Option<Point>) {
        for slot in self.goal[..self.len].iter_mut() {
            *slot = goal;
        }
    }

    /// Set one agent's goal; returns false when `slot` is not live.
    pub fn set_goal(&mut self, slot: usize, goal: Option<Point>) -> bool {
        if slot >= self.len {
            return false;
        }
        self.goal[slot] = goal;
        true
    }

    /// The agent's current goal.
    pub fn goal(&self, slot: usize) -> Option<Point> {
        self.goal.get(slot).copied().flatten()
    }

    /// Place an agent at a world point, facing `heading` radians. Returns false
    /// when `slot` is not live.
    pub fn place(&mut self, slot: usize, pos: Point, heading: f32) -> bool {
        if slot >= self.len {
            return false;
        }
        self.pos[slot] = pos;
        self.heading[slot] = wrap(heading, 2.0 * PI);
        self.speed[slot] = 0.0;
        self.angular[slot] = 0.0;
        self.target_turn[slot] = 0.0;
        self.target_speed[slot] = 0.0;
        true
    }

    /// Set an agent's need in `0..=1`; out-of-range and NaN values are clamped
    /// or zeroed. Returns false when `slot` is not live.
    pub fn set_need(&mut self, slot: usize, need: f32) -> bool {
        if slot >= self.len {
            return false;
        }
        self.need[slot] = if need.is_finite() {
            need.clamp(0.0, 1.0)
        } else {
            0.0
        };
        true
    }

    /// Time of day in `0..=1`, fed to every agent's steering input.
    pub fn set_time_of_day(&mut self, hour: f32) {
        self.time_of_day = if hour.is_finite() {
            wrap(hour, 1.0)
        } else {
            0.0
        };
    }

    /// The player's horizontal position, or `None` when absent.
    pub fn set_player(&mut self, player: Option<Point>) {
        self.player = player.filter(|p| p[0].is_finite() && p[1].is_finite());
    }

    /// The agent's world position `(x, y, z)`.
    pub fn position(&self, slot: usize) -> Option<[f32; 3]> {
        if slot >= self.len {
            return None;
        }
        let [x, z] = self.pos[slot];
        Some([x as f32, self.y[slot], z as f32])
    }

    /// The agent's heading in radians.
    pub fn heading(&self, slot: usize) -> Option<f32> {
        if slot < self.len {
            Some(self.heading[slot])
        } else {
            None
        }
    }

    /// The agent's current speed in metres per second.
    pub fn speed(&self, slot: usize) -> Option<f32> {
        if slot < self.len {
            Some(self.speed[slot])
        } else {
            None
        }
    }

    /// Events produced by the most recent [`Crowd::update`], in slot order.
    pub fn events(&self) -> &[CrowdEvent] {
        &self.events
    }

    /// Advance the crowd by `dt` seconds.
    ///
    /// Decisions are taken for each agent once per `1 / STEER_HZ` seconds, at
    /// its staggered phase. Movement is integrated every call. Non-finite or
    /// non-positive `dt` is ignored.
    pub fn update(&mut self, dt: f32, world: &impl WorldQuery) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        // Clamp a long hitch so agents cannot tunnel through a whole room.
        let dt = dt.min(0.25);
        self.events.clear();
        let tick = 1.0 / STEER_HZ;
        for slot in 0..self.len {
            self.clock[slot] += dt;
            if self.clock[slot] >= tick {
                self.clock[slot] -= tick;
                self.decide(slot, world);
            }
            self.integrate(slot, dt, world);
        }
    }

    /// Build the 16-value steering input for one agent.
    fn input(&self, slot: usize, world: &impl WorldQuery) -> SteerInput {
        let mut input = [0.0f32; 16];
        let [x, z] = self.pos[slot];
        let heading = self.heading[slot];
        let (sin, cos) = heading.sin_cos();

        if let Some([gx, gz]) = self.goal[slot] {
            let dx = (gx - x) as f32;
            let dz = (gz - z) as f32;
            let dist = dx.hypot(dz);
            if dist > 1e-6 {
                let nx = dx / dist;
                let nz = dz / dist;
                // Goal direction in the agent's frame: forward is (cos, sin).
                input[0] = nx * cos + nz * sin;
                input[1] = nz * cos - nx * sin;
            }
            input[2] = (dist / 12.0).min(1.0);
        }

        let origin = Vec2::new(x as f32, z as f32);
        for (i, angle) in WHISKER_ANGLES.iter().enumerate() {
            let (ws, wc) = (heading + *angle).sin_cos();
            let dir = Vec2::new(wc, ws);
            let hit = world.ray(origin, dir, WHISKER_RANGE);
            let hit = if hit.is_finite() {
                hit.clamp(0.0, WHISKER_RANGE)
            } else {
                WHISKER_RANGE
            };
            input[3 + i] = hit / WHISKER_RANGE;
        }

        input[8] = (self.speed[slot] / MAX_SPEED).clamp(0.0, 1.0);
        input[9] = self.angular[slot].clamp(-1.0, 1.0);
        input[10..13].copy_from_slice(&self.personality[slot]);
        input[13] = self.need[slot];
        input[14] = self.time_of_day;

        if let Some([px, pz]) = self.player {
            let d = ((px - x) as f32).hypot((pz - z) as f32);
            let span = PLAYER_FAR - PLAYER_NEAR;
            input[15] = ((PLAYER_FAR - d) / span).clamp(0.0, 1.0);
        }
        SteerInput(input)
    }

    /// Run one steering decision for `slot` and queue its events.
    fn decide(&mut self, slot: usize, world: &impl WorldQuery) {
        let input = self.input(slot, world);
        let out = self.brains[slot].step(&input);
        self.target_turn[slot] = out.turn;
        self.target_speed[slot] = out.speed;

        let [x, z] = self.pos[slot];
        if let Some([gx, gz]) = self.goal[slot] {
            if ((gx - x) as f32).hypot((gz - z) as f32) <= ARRIVE_RADIUS {
                self.goal[slot] = None;
                self.events.push(CrowdEvent::Arrived { agent: slot as u16 });
            } else if out.interact > 0.5 {
                self.events
                    .push(CrowdEvent::Interact { agent: slot as u16 });
            }
        }
        if out.speak > 0.5 {
            self.events.push(CrowdEvent::Speak { agent: slot as u16 });
        }
        // A quiet ground query keeps the world contract honest even when the
        // agent stands still; it also lifts the body onto the terrain.
        self.y[slot] = world.ground_height(x, z);
    }

    /// Integrate one agent's motion for `dt` seconds.
    fn integrate(&mut self, slot: usize, dt: f32, world: &impl WorldQuery) {
        let turn_step = TURN_RESPONSE * dt;
        let target_turn = self.target_turn[slot];
        let turn = approach(self.angular[slot], target_turn, turn_step);
        self.angular[slot] = turn.clamp(-1.0, 1.0);

        let speed_step = SPEED_RESPONSE * dt * MAX_SPEED;
        let target_speed = self.target_speed[slot] * MAX_SPEED;
        self.speed[slot] = approach(self.speed[slot], target_speed, speed_step).max(0.0);

        // Turn rate 1.0 means a full 180 degrees per second, like `sim`.
        let heading = wrap(self.heading[slot] + self.angular[slot] * PI * dt, 2.0 * PI);
        self.heading[slot] = heading;

        let [x, z] = self.pos[slot];
        let (sin, cos) = heading.sin_cos();
        let nx = x + cos as f64 * self.speed[slot] as f64 * dt as f64;
        let nz = z + sin as f64 * self.speed[slot] as f64 * dt as f64;
        if nx.is_finite() && nz.is_finite() {
            self.pos[slot] = [nx, nz];
            self.y[slot] = world.ground_height(nx, nz);
        }
    }

    /// Deterministic fingerprint of the crowd state, for regression tests.
    pub fn state_hash(&self) -> u64 {
        use nerd_math::mix64;
        let mut h = self.seed ^ 0xC0FF_EE00_1234_5678;
        for slot in 0..self.len {
            h = mix64(h ^ self.pos[slot][0].to_bits());
            h = mix64(h ^ self.pos[slot][1].to_bits());
            h = mix64(h ^ self.heading[slot].to_bits() as u64);
            h = mix64(h ^ self.speed[slot].to_bits() as u64);
        }
        h
    }
}

/// Move `value` toward `target` by at most `max_step`.
#[inline]
fn approach(value: f32, target: f32, max_step: f32) -> f32 {
    let delta = target - value;
    if delta.abs() <= max_step {
        target
    } else {
        value + max_step.copysign(delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flat ground with one wall at x = 2 that blocks eastward rays.
    struct FlatWorld {
        wall_x: f32,
    }

    impl WorldQuery for FlatWorld {
        fn ground_height(&self, _x: f64, _z: f64) -> f32 {
            0.0
        }

        fn ray(&self, origin: Vec2, direction: Vec2, range: f32) -> f32 {
            // Only the ray pointing mostly east is stopped by the wall.
            if direction.x > 0.9 && origin.x < self.wall_x {
                (self.wall_x - origin.x).clamp(0.0, range)
            } else {
                range
            }
        }
    }

    fn flat() -> FlatWorld {
        FlatWorld { wall_x: 1000.0 }
    }

    fn small_crowd(n: usize) -> Crowd {
        let mut crowd = Crowd::random(n, 0xA11CE).expect("crowd builds");
        for slot in 0..n {
            crowd.place(slot, [slot as f64 * 2.0, 0.0], 0.0);
            crowd.set_goal(slot, Some([slot as f64 * 2.0 + 20.0, 0.0]));
        }
        crowd
    }

    #[test]
    fn rejects_more_than_max_agents() {
        assert_eq!(
            Crowd::random(MAX_AGENTS + 1, 1).err(),
            Some(CrowdError::TooManyAgents)
        );
        assert!(Crowd::random(MAX_AGENTS, 1).is_ok());
    }

    #[test]
    fn bad_blob_is_rejected() {
        assert_eq!(
            Crowd::new(b"not a blob", 4, 1).err(),
            Some(CrowdError::BadBrain)
        );
    }

    #[test]
    fn agents_move_when_they_have_a_goal() {
        let mut crowd = small_crowd(4);
        let world = flat();
        // A random net may curve or pause, so measure the crowd's total path
        // length: movement must be happening, not one lucky agent.
        let mut travelled = 0.0f64;
        let mut prev: Vec<[f32; 3]> = (0..4).map(|s| crowd.position(s).unwrap()).collect();
        for _ in 0..600 {
            crowd.update(1.0 / 60.0, &world);
            for (slot, p) in prev.iter_mut().enumerate() {
                let now = crowd.position(slot).unwrap();
                travelled += ((now[0] - p[0]) as f64).hypot((now[2] - p[2]) as f64);
                *p = now;
            }
        }
        assert!(travelled > 4.0, "crowd travelled only {travelled} m");
    }

    #[test]
    fn decisions_are_staggered_not_synchronised() {
        // With evenly spread phases, one 60 Hz frame should not run all 64 nets.
        let mut crowd = small_crowd(MAX_AGENTS);
        let world = flat();
        let mut busiest = 0usize;
        for _ in 0..120 {
            // Count arrivals/interactions as a proxy for ticks is unreliable, so
            // measure directly: the clock only resets on a decision.
            let before: Vec<f32> = (0..MAX_AGENTS).map(|s| crowd.clock[s]).collect();
            crowd.update(1.0 / 60.0, &world);
            let decided = (0..MAX_AGENTS)
                .filter(|&s| crowd.clock[s] < before[s])
                .count();
            busiest = busiest.max(decided);
        }
        assert!(
            busiest <= MAX_AGENTS / 2,
            "too many nets in one frame: {busiest}"
        );
        assert!(busiest > 0, "no decisions ever ran");
    }

    #[test]
    fn movement_is_smooth_between_decisions() {
        let mut crowd = small_crowd(1);
        let world = flat();
        let mut prev_speed = crowd.speed(0).unwrap();
        let mut max_jump = 0.0f32;
        for _ in 0..300 {
            crowd.update(1.0 / 60.0, &world);
            let s = crowd.speed(0).unwrap();
            max_jump = max_jump.max((s - prev_speed).abs());
            prev_speed = s;
        }
        // The speed response caps acceleration at SPEED_RESPONSE * MAX_SPEED.
        let bound = SPEED_RESPONSE * MAX_SPEED / 60.0 + 1e-3;
        assert!(max_jump <= bound, "speed jumped {max_jump} in one frame");
    }

    #[test]
    fn arrival_clears_goal_and_emits_event() {
        let mut crowd = Crowd::random(1, 7).unwrap();
        crowd.place(0, [0.0, 0.0], 0.0);
        crowd.set_goal(0, Some([0.1, 0.0]));
        let world = flat();
        // One decision tick is 1 / STEER_HZ; at 60 Hz that is six frames.
        // Events live for a single frame, so watch each frame.
        let mut arrived = false;
        for _ in 0..12 {
            crowd.update(1.0 / 60.0, &world);
            if crowd
                .events()
                .iter()
                .any(|e| matches!(e, CrowdEvent::Arrived { agent: 0 }))
            {
                arrived = true;
            }
        }
        assert!(arrived, "no arrival event within two decision ticks");
        assert_eq!(crowd.goal(0), None);
    }

    #[test]
    fn set_goal_and_place_guard_dead_slots() {
        let mut crowd = Crowd::random(2, 9).unwrap();
        assert!(!crowd.set_goal(5, Some([0.0, 0.0])));
        assert!(!crowd.place(5, [0.0, 0.0], 0.0));
        assert!(crowd.position(5).is_none());
        assert!(crowd.set_goal(1, Some([1.0, 2.0])));
        assert_eq!(crowd.goal(1), Some([1.0, 2.0]));
    }

    #[test]
    fn events_buffer_is_reused_not_regrown() {
        let mut crowd = small_crowd(2);
        let world = flat();
        crowd.update(1.0 / 60.0, &world);
        let cap = crowd.events.capacity();
        for _ in 0..100 {
            crowd.update(1.0 / 60.0, &world);
        }
        assert_eq!(crowd.events.capacity(), cap, "event buffer reallocated");
    }

    #[test]
    fn invalid_dt_is_ignored() {
        let mut crowd = small_crowd(1);
        let world = flat();
        let before = crowd.state_hash();
        crowd.update(0.0, &world);
        crowd.update(-0.5, &world);
        crowd.update(f32::NAN, &world);
        assert_eq!(crowd.state_hash(), before);
    }

    #[test]
    fn simulation_is_deterministic_for_a_seed() {
        let world = flat();
        let run = || {
            let mut crowd = small_crowd(8);
            for _ in 0..300 {
                crowd.update(1.0 / 60.0, &world);
            }
            crowd.state_hash()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn state_stays_finite_under_a_wall() {
        let mut crowd = Crowd::random(4, 3).unwrap();
        let world = FlatWorld { wall_x: 2.0 };
        for slot in 0..4 {
            crowd.place(slot, [0.0, slot as f64], 0.0);
            crowd.set_goal(slot, Some([50.0, 0.0]));
        }
        for _ in 0..1200 {
            crowd.update(1.0 / 60.0, &world);
        }
        for slot in 0..4 {
            let p = crowd.position(slot).unwrap();
            assert!(p.iter().all(|v| v.is_finite()), "agent {slot}: {p:?}");
            assert!(crowd.speed(slot).unwrap().is_finite());
        }
    }

    #[test]
    fn benchmark_64_agents_600_frames() {
        use std::time::Instant;
        let mut crowd = small_crowd(MAX_AGENTS);
        let world = flat();
        let frames = 600;
        let dt = 1.0 / 60.0;
        // Warm up so the first-touch cost is not measured.
        for _ in 0..30 {
            crowd.update(dt, &world);
        }
        let start = Instant::now();
        let mut events = 0usize;
        for _ in 0..frames {
            crowd.update(dt, &world);
            events += crowd.events().len();
        }
        let elapsed = start.elapsed();
        let per_frame_us = elapsed.as_secs_f64() * 1e6 / frames as f64;
        let per_agent_us = per_frame_us / MAX_AGENTS as f64;
        println!(
            "crowd bench: {} agents x {} frames in {:?} ({:.2} us/frame, {:.3} us/agent/frame, {} events)",
            MAX_AGENTS, frames, elapsed, per_frame_us, per_agent_us, events
        );
        // Budget is loose because CI shares this laptop; it only catches a
        // catastrophic regression (e.g. an allocation per agent per frame).
        assert!(per_frame_us < 2000.0, "crowd frame took {per_frame_us} us");
    }
}
