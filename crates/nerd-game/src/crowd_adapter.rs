//! The eight cast NPCs as one [`Crowd`], anchored to their CAST homes.
//!
//! Each slot is seeded at the same home `actor_view.rs` draws, owns a
//! personality-perturbed copy of the bundled trained steering network, and
//! wanders a dry circle no wider than [`HOME_RADIUS`] around that home. Time of
//! day shortens the circle and lengthens the dwell at night. Movement is
//! resolved through [`WorldAdapter::resolve_move`], never through the raw
//! integration, so a boulder or a building wall stops an NPC like it stops the
//! player.
//!
//! The caller may override one slot for an offered encounter: `Some((slot,
//! position, engaged))` sends that NPC to the encounter's point of interest.
//! With `engaged` the NPC stands there facing the player; without it the NPC
//! walks over and waits. The override suspends the home circle; when it ends the
//! NPC walks home before wandering again.
//!
//! Everything is fixed-capacity: no allocation happens in [`CrowdDirector::update`].

use std::f32::consts::TAU;

use nerd_brain::crowd::{Crowd, CrowdEvent, WorldQuery};
use nerd_brain::Rng;
use nerd_math::{DVec3, Vec2};

use crate::world::{Surface, WorldSource};
use crate::world_adapter::WorldAdapter;

/// Live NPC slots in the crowd. The order matches the CAST list in `actor_view.rs`.
pub const NPC_COUNT: usize = 8;

/// Furthest an NPC may wander from its home, in metres.
pub const HOME_RADIUS: f64 = 15.0;
/// NPCs whose post is farther than this from the player are not simulated (metres).
const ACTIVE_RANGE: f64 = 110.0;

/// Nothing draws a person beyond this from the camera, so one may be moved there unseen.
const UNSEEN_RANGE: f64 = 80.0;
/// A person called to an encounter from farther off than this enters from here, in metres.
const ENTER_RANGE: f64 = 35.0;

/// Distance at which an NPC counts as standing at its goal, in metres.
const ARRIVE_RADIUS: f32 = 0.6;

/// A goal kept this long without an arrival is dropped, in seconds.
const GOAL_TIMEOUT: f32 = 30.0;

/// Collision size of an NPC body, in metres.
const NPC_RADIUS: f32 = 0.35;
const NPC_HEIGHT: f32 = 1.7;
const STEP_UP: f32 = 0.45;

/// A terrain rise above this along a whisker counts as a wall, in metres.
const TERRAIN_WALL: f32 = 0.6;

/// Whisker samples per ray; enough to notice a wall without allocation.
const RAY_SAMPLES: u8 = 1;

/// Home positions, copied in order from `actor_view.rs`, which owns the CAST list.
const CAST_HOMES: [(f64, f64); NPC_COUNT] = [
    (-20.0, -110.0), // Prof. Amara Okonkwo
    (-145.0, 90.0),  // Dr. Kenji Arai
    (10.0, 70.0),    // Dr. Leyla Demir
    (135.0, -90.0),  // Dr. Sofia Reyes
    (140.0, 70.0),   // Tobias Lindqvist
    (4.5, -267.0),   // Mika Aoyama
    (-5.0, -265.0),  // Dara Whitfield
    (1.5, -252.0),   // Gauss
];

/// The world as the steering nets see it: terrain height and obstacle rays.
struct AdapterQuery<'a> {
    world: &'a WorldAdapter,
}

impl WorldQuery for AdapterQuery<'_> {
    fn ground_height(&self, x: f64, z: f64) -> f32 {
        self.world.height_at(x, z)
    }

    fn ray(&self, origin: Vec2, direction: Vec2, range: f32) -> f32 {
        let len = direction.x.hypot(direction.y);
        if !(len.is_finite() && len > 1e-3 && origin.x.is_finite() && origin.y.is_finite()) {
            return range;
        }
        let (dx, dz) = (direction.x / len, direction.y / len);
        let base = self.world.height_at(origin.x as f64, origin.y as f64);
        let step = range / f32::from(RAY_SAMPLES);
        for i in 1..=RAY_SAMPLES {
            let t = step * f32::from(i);
            let x = origin.x + dx * t;
            let z = origin.y + dz * t;
            let h = self.world.height_at(x as f64, z as f64);
            let blocked = h - base > TERRAIN_WALL
                || self
                    .world
                    .interior_at(DVec3::new(x as f64, h as f64, z as f64));
            if blocked {
                return (t - step).max(0.0);
            }
        }
        range
    }
}

/// Owns the NPC crowd, their homes and their wandering schedule.
pub struct CrowdDirector {
    crowd: Crowd,
    rng: Rng,
    /// Seconds left standing still before a new goal is chosen, per slot.
    dwell_left: [f32; NPC_COUNT],
    /// Base dwell drawn at construction, per slot.
    dwell_base: [f32; NPC_COUNT],
    /// Seconds since the current goal was set, per slot.
    goal_age: [f32; NPC_COUNT],
    /// Slots walking home after an override ended.
    returning: [bool; NPC_COUNT],
    /// The slot the caller currently overrides, if any.
    override_slot: Option<usize>,
    /// Last position each NPC's movement was collision-checked at.
    anchor: [(f64, f64); NPC_COUNT],
}

impl CrowdDirector {
    /// A crowd of [`NPC_COUNT`] agents at their CAST homes, driven by the
    /// trained steering network bundled in `nerd-brain`.
    pub fn new(seed: u64) -> CrowdDirector {
        let crowd = Crowd::new(
            include_bytes!("../../nerd-brain/models/steer_base.nnw"),
            NPC_COUNT,
            seed,
        )
        .expect("bundled steering network must be valid");
        let mut rng = Rng::new(seed ^ 0x4352_4F57_4400_0001);
        let mut director = CrowdDirector {
            crowd,
            rng: Rng::new(seed ^ 0x4352_4F57_4400_0001),
            dwell_left: [0.0; NPC_COUNT],
            dwell_base: [3.0; NPC_COUNT],
            goal_age: [0.0; NPC_COUNT],
            returning: [false; NPC_COUNT],
            override_slot: None,
            anchor: [(0.0, 0.0); NPC_COUNT],
        };
        for (slot, &(x, z)) in CAST_HOMES.iter().enumerate() {
            let heading = rng.range(0.0, TAU);
            director.crowd.place(slot, [x, z], heading);
            director.anchor[slot] = (x, z);
            director.dwell_base[slot] = rng.range(2.5, 6.0);
            director.dwell_left[slot] = rng.range(0.5, 2.0);
        }
        director
    }

    /// Advance the crowd. Invalid or non-positive `dt` is ignored.
    ///
    /// `time_of_day` is a fraction of the day, wrapped into `0..1`. `player` is
    /// the player's world position, used only for proximity and for an
    /// overridden NPC to face. `target` is `(slot, position, engaged)`.
    pub fn update(
        &mut self,
        dt: f32,
        world: &WorldAdapter,
        time_of_day: f32,
        player: DVec3,
        target: Option<(usize, DVec3, bool)>,
    ) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.25);
        let tod = if time_of_day.is_finite() {
            time_of_day.rem_euclid(1.0)
        } else {
            0.5
        };
        let night_scale = if is_night(tod) { 0.45 } else { 1.0 };
        self.crowd.set_time_of_day(tod);
        self.crowd.set_player(Some([player.x, player.z]));

        let mut held = None;
        if let Some((slot, pos, engaged)) = target {
            if slot < NPC_COUNT && pos.is_finite() {
                if self.override_slot != Some(slot) {
                    self.release_override(tod);
                    self.override_slot = Some(slot);
                }
                self.enter_unseen(slot, pos, player, world);
                let here = self.position(slot);
                if engaged {
                    let ground = world.height_at(pos.x, pos.z) as f64;
                    let spot = DVec3::new(pos.x, ground, pos.z);
                    self.crowd
                        .place(slot, [pos.x, pos.z], face_heading(pos, player));
                    self.anchor[slot] = (pos.x, pos.z);
                    held = Some(spot);
                    self.returning[slot] = false;
                    self.goal_age[slot] = 0.0;
                } else if flat(here, pos) <= f64::from(ARRIVE_RADIUS + 0.2) {
                    // Already at the point of interest: wait there, facing the player.
                    self.crowd
                        .place(slot, [here.x, here.z], face_heading(here, player));
                    self.anchor[slot] = (here.x, here.z);
                    held = Some(here);
                    self.goal_age[slot] = 0.0;
                } else {
                    self.crowd.set_goal(slot, Some([pos.x, pos.z]));
                    self.goal_age[slot] += dt;
                }
            }
        } else if self.override_slot.is_some() {
            self.release_override(tod);
            self.override_slot = None;
        }

        // Only people near the player are simulated in detail: the rest stand
        // at their posts (nothing draws beyond ~75 m), which keeps the tick cheap.
        let mut active = [false; NPC_COUNT];
        for (slot, &(hx, hz)) in CAST_HOMES.iter().enumerate() {
            active[slot] = Some(slot) == self.override_slot
                || flat(player, DVec3::new(hx, 0.0, hz)) <= ACTIVE_RANGE;
        }

        // Wandering, dwelling and walking home, one slot at a time.
        for (slot, &(hx, hz)) in CAST_HOMES.iter().enumerate() {
            if Some(slot) == self.override_slot {
                continue;
            }
            if !active[slot] {
                self.crowd.set_goal(slot, None);
                continue;
            }
            if self.returning[slot] {
                self.crowd.set_goal(slot, Some([hx, hz]));
                if flat(self.position(slot), DVec3::new(hx, 0.0, hz)) <= HOME_RADIUS {
                    self.returning[slot] = false;
                    self.crowd.set_goal(slot, None);
                    self.dwell_left[slot] = self.dwell_for(slot, tod);
                }
                continue;
            }
            self.goal_age[slot] += dt;
            if self.crowd.goal(slot).is_none() {
                if self.dwell_left[slot] > 0.0 {
                    self.dwell_left[slot] -= dt;
                } else {
                    self.pick_goal(slot, world, tod);
                }
            } else if self.goal_age[slot] > GOAL_TIMEOUT {
                self.crowd.set_goal(slot, None);
                self.goal_age[slot] = 0.0;
                self.dwell_left[slot] = 0.5;
            }
        }

        self.crowd.update(dt, &AdapterQuery { world });
        if let Some(spot) = held {
            let slot = self.override_slot.expect("held slot is the override");
            self.crowd
                .place(slot, [spot.x, spot.z], face_heading(spot, player));
        }

        // Consume arrivals so each NPC pauses before choosing another goal.
        let event_count = self.crowd.events().len();
        for index in 0..event_count {
            let event = self.crowd.events()[index];
            let CrowdEvent::Arrived { agent } = event else {
                continue;
            };
            let slot = usize::from(agent);
            if slot < NPC_COUNT && Some(slot) != self.override_slot && !self.returning[slot] {
                self.goal_age[slot] = 0.0;
                self.dwell_left[slot] = self.dwell_for(slot, tod);
            }
        }

        for (slot, &near) in active.iter().enumerate() {
            if Some(slot) == self.override_slot || !near {
                continue;
            }
            if !self.returning[slot] {
                self.keep_home(slot, night_scale);
            }
        }
        for (slot, &near) in active.iter().enumerate() {
            if near {
                self.resolve_collision(slot, world);
            } else {
                // Out of range: hold the post, no world queries.
                let (ax, az) = self.anchor[slot];
                self.crowd.place(slot, [ax, az], self.heading(slot));
            }
        }
    }

    /// The agent's world position `(x, y, z)`; zero for an unknown slot.
    pub fn position(&self, slot: usize) -> DVec3 {
        self.crowd.position(slot).map_or(DVec3::ZERO, |[x, y, z]| {
            DVec3::new(f64::from(x), f64::from(y), f64::from(z))
        })
    }

    /// The agent's heading in radians; zero for an unknown slot.
    pub fn heading(&self, slot: usize) -> f32 {
        self.crowd.heading(slot).unwrap_or(0.0)
    }

    /// The agent's speed in metres per second; zero for an unknown slot.
    pub fn speed(&self, slot: usize) -> f32 {
        self.crowd.speed(slot).unwrap_or(0.0)
    }

    /// Events from the most recent update, in slot order.
    pub fn events(&self) -> &[CrowdEvent] {
        self.crowd.events()
    }

    /// Stop overriding at `tod`: let the NPC walk home if the override carried it away.
    /// The island is half a kilometre across: somebody called from the far side would still be
    /// walking when the player arrives. While nobody can see them, bring them close, or right to
    /// the spot when that is out of sight as well.
    fn enter_unseen(&mut self, slot: usize, pos: DVec3, player: DVec3, world: &WorldAdapter) {
        let here = self.position(slot);
        let away = flat(here, pos);
        if away <= ENTER_RANGE || flat(here, player) <= UNSEEN_RANGE {
            return;
        }
        let mut spot = pos;
        if flat(pos, player) <= UNSEEN_RANGE {
            let step = ENTER_RANGE / away;
            let edge = DVec3::new(
                pos.x + (here.x - pos.x) * step,
                0.0,
                pos.z + (here.z - pos.z) * step,
            );
            let y = f64::from(world.height_at(edge.x, edge.z));
            let dry = world.surface_at(edge.x, edge.z) != Surface::Slush;
            if dry && !world.interior_at(DVec3::new(edge.x, y, edge.z)) {
                spot = edge;
            }
        }
        self.crowd
            .place(slot, [spot.x, spot.z], face_heading(spot, pos));
        // Not a step to be resolved against walls: without this the next one leads back.
        self.anchor[slot] = (spot.x, spot.z);
    }

    fn release_override(&mut self, tod: f32) {
        let Some(slot) = self.override_slot else {
            return;
        };
        self.crowd.set_goal(slot, None);
        let (hx, hz) = CAST_HOMES[slot];
        self.returning[slot] = flat(self.position(slot), DVec3::new(hx, 0.0, hz)) > HOME_RADIUS;
        self.goal_age[slot] = 0.0;
        self.dwell_left[slot] = self.dwell_for(slot, tod);
    }

    /// How long an NPC stands still at a goal, scaled by the hour.
    fn dwell_for(&self, slot: usize, tod: f32) -> f32 {
        self.dwell_base[slot] * if is_night(tod) { 1.8 } else { 1.0 }
    }

    /// Choose a dry, walkable point within the home circle and head for it.
    fn pick_goal(&mut self, slot: usize, world: &WorldAdapter, tod: f32) {
        let (hx, hz) = CAST_HOMES[slot];
        let radius = if is_night(tod) {
            HOME_RADIUS * 0.45
        } else {
            HOME_RADIUS
        };
        for _ in 0..8 {
            let angle = self.rng.range(0.0, TAU);
            let dist = (radius * f64::from(self.rng.next_f32().sqrt())) as f32;
            let x = hx + f64::from(angle.cos() * dist);
            let z = hz + f64::from(angle.sin() * dist);
            let y = world.height_at(x, z) as f64;
            if world.surface_at(x, z) == Surface::Slush {
                continue;
            }
            if world.interior_at(DVec3::new(x, y, z)) {
                continue;
            }
            self.crowd.set_goal(slot, Some([x, z]));
            self.goal_age[slot] = 0.0;
            return;
        }
        self.crowd.set_goal(slot, Some([hx, hz]));
        self.goal_age[slot] = 0.0;
    }

    /// Resolve one tick's movement using the world's collision rules.
    fn resolve_collision(&mut self, slot: usize, world: &WorldAdapter) {
        let now = self.position(slot);
        let (ax, az) = self.anchor[slot];
        let ground = world.height_at(ax, az) as f64;
        let from = DVec3::new(ax, ground, az);
        let delta = DVec3::new(now.x - ax, 0.0, now.z - az);
        let resolved = if delta.x.hypot(delta.z) > 1e-4 {
            world.resolve_move(from, delta, NPC_RADIUS, NPC_HEIGHT, STEP_UP)
        } else {
            from
        };
        let resolved =
            if resolved.is_finite() && world.surface_at(resolved.x, resolved.z) != Surface::Slush {
                resolved
            } else {
                from
            };
        if (resolved.x - now.x).hypot(resolved.z - now.z) > 1e-4 {
            self.crowd
                .place(slot, [resolved.x, resolved.z], self.heading(slot));
        }
        self.anchor[slot] = (resolved.x, resolved.z);
    }

    /// Keep a roaming NPC inside its home circle.
    fn keep_home(&mut self, slot: usize, radius_scale: f64) {
        let limit = HOME_RADIUS * radius_scale - 0.001;
        let (hx, hz) = CAST_HOMES[slot];
        let now = self.position(slot);
        let dx = now.x - hx;
        let dz = now.z - hz;
        let distance = dx.hypot(dz);
        if distance <= limit {
            return;
        }
        let scale = limit / distance;
        self.crowd
            .place(slot, [hx + dx * scale, hz + dz * scale], self.heading(slot));
    }
}

impl std::fmt::Debug for CrowdDirector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CrowdDirector")
            .field("slots", &NPC_COUNT)
            .field("override_slot", &self.override_slot)
            .finish()
    }
}

/// Night is outside the working day, 06:00 to 20:24.
fn is_night(tod: f32) -> bool {
    !(0.25..=0.85).contains(&tod)
}

/// Horizontal distance between two world points.
fn flat(a: DVec3, b: DVec3) -> f64 {
    (a.x - b.x).hypot(a.z - b.z)
}

/// Heading that faces `toward` from `from`, in the crowd's convention (0 is +x).
fn face_heading(from: DVec3, toward: DVec3) -> f32 {
    let dx = (toward.x - from.x) as f32;
    let dz = (toward.z - from.z) as f32;
    if dx.abs() + dz.abs() < 1e-4 {
        0.0
    } else {
        dz.atan2(dx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const PLAYER: DVec3 = DVec3::new(0.0, 1.0, -275.0);

    fn world() -> WorldAdapter {
        WorldAdapter::new(7)
    }

    fn run(director: &mut CrowdDirector, world: &WorldAdapter, seconds: f32, tod: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            director.update(DT, world, tod, PLAYER, None);
        }
    }

    #[test]
    fn eight_slots_start_at_their_cast_homes() {
        let world = world();
        let mut director = CrowdDirector::new(11);
        director.update(DT, &world, 0.5, PLAYER, None);
        for (slot, &(hx, hz)) in CAST_HOMES.iter().enumerate().take(NPC_COUNT) {
            let pos = director.position(slot);
            assert!(
                flat(pos, DVec3::new(hx, 0.0, hz)) < 0.2,
                "slot {slot} started {pos:?}, home ({hx}, {hz})"
            );
            assert!(pos.y.is_finite());
            assert!(director.heading(slot).is_finite());
            assert!(director.speed(slot).is_finite());
        }
    }

    #[test]
    fn same_seed_same_walk() {
        let run_once = || {
            let world = world();
            let mut director = CrowdDirector::new(4242);
            run(&mut director, &world, 20.0, 0.4);
            let mut out = Vec::with_capacity(NPC_COUNT);
            for slot in 0..NPC_COUNT {
                let p = director.position(slot);
                out.push((
                    p.x.to_bits(),
                    p.y.to_bits(),
                    p.z.to_bits(),
                    director.heading(slot).to_bits(),
                ));
            }
            out
        };
        assert_eq!(run_once(), run_once());
    }

    #[test]
    fn crowd_moves_and_stays_within_home_radius() {
        let world = world();
        let mut director = CrowdDirector::new(9);
        let mut travelled = 0.0f64;
        let mut previous: [DVec3; NPC_COUNT] = std::array::from_fn(|slot| director.position(slot));
        // Skip the seed frame so the first update samples real ground height.
        director.update(DT, &world, 0.5, PLAYER, None);
        for _ in 0..1200 {
            director.update(DT, &world, 0.5, PLAYER, None);
            for slot in 0..NPC_COUNT {
                let now = director.position(slot);
                travelled += flat(now, previous[slot]);
                previous[slot] = now;
                let (hx, hz) = CAST_HOMES[slot];
                let distance = flat(now, DVec3::new(hx, 0.0, hz));
                assert!(
                    distance <= HOME_RADIUS + 1e-6,
                    "slot {slot} {distance:.2} m from home"
                );
                assert!(now.is_finite(), "slot {slot}: {now:?}");
                assert!(world.surface_at(now.x, now.z) != Surface::Slush);
            }
        }
        assert!(travelled > 20.0, "crowd travelled only {travelled:.2} m");
    }

    #[test]
    fn goals_stay_on_dry_land() {
        let world = world();
        let mut director = CrowdDirector::new(31);
        for _ in 0..600 {
            director.update(DT, &world, 0.5, PLAYER, None);
        }
        for slot in 0..NPC_COUNT {
            let p = director.position(slot);
            assert!(
                world.surface_at(p.x, p.z) != Surface::Slush,
                "slot {slot} stands on water at {p:?}"
            );
        }
    }

    #[test]
    fn offered_npc_walks_to_the_poi_and_waits_facing_the_player() {
        let world = world();
        let mut director = CrowdDirector::new(3);
        let (hx, hz) = CAST_HOMES[5];
        let target = DVec3::new(hx + 5.0, 0.0, hz - 3.0);
        director.update(DT, &world, 0.5, PLAYER, None);
        for _ in 0..7200 {
            director.update(DT, &world, 0.5, PLAYER, Some((5, target, false)));
            if flat(director.position(5), target) <= 1.5 {
                break;
            }
        }
        let after = flat(director.position(5), target);
        assert!(after <= 1.5, "NPC 5 ended {after:.2} m from the POI");

        for _ in 0..10 {
            director.update(DT, &world, 0.5, PLAYER, Some((5, target, true)));
        }
        let held = director.position(5);
        assert!((held.x - target.x).abs() < 1e-6 && (held.z - target.z).abs() < 1e-6);
        assert!(director.speed(5) < 1e-3, "engaged NPC still walking");
    }

    #[test]
    fn someone_called_from_far_away_enters_close_by() {
        let world = world();
        let mut director = CrowdDirector::new(3);
        let target = DVec3::new(CAST_HOMES[0].0, 0.0, CAST_HOMES[0].1 - 12.0);
        let slot = (0..NPC_COUNT)
            .max_by(|&a, &b| {
                let away = |slot| flat(director.position(slot), target);
                away(a).total_cmp(&away(b))
            })
            .unwrap_or_default();
        assert!(flat(director.position(slot), target) > UNSEEN_RANGE);
        for _ in 0..3 {
            director.update(DT, &world, 0.5, target, Some((slot, target, false)));
        }
        let away = flat(director.position(slot), target);
        assert!(away <= ENTER_RANGE + 0.1, "still {away:.0} m away");
    }

    #[test]
    fn override_can_leave_home_and_returns_home_afterwards() {
        let world = world();
        let mut director = CrowdDirector::new(17);
        let far = DVec3::new(CAST_HOMES[0].0, 0.0, CAST_HOMES[0].1 - 12.0);
        for _ in 0..600 {
            director.update(DT, &world, 0.5, PLAYER, Some((0, far, true)));
        }
        assert!(flat(director.position(0), far) < 1e-6);
        // The override ends: the NPC is back on the home circle.
        for _ in 0..1800 {
            director.update(DT, &world, 0.5, PLAYER, None);
        }
        let (hx, hz) = CAST_HOMES[0];
        let distance = flat(director.position(0), DVec3::new(hx, 0.0, hz));
        assert!(
            distance <= HOME_RADIUS + 1e-6,
            "home return ended {distance:.2} m away"
        );
    }

    #[test]
    fn night_shortens_the_circle_and_lengthens_the_dwell() {
        let world = world();
        let mut director = CrowdDirector::new(5);
        let day_dwell = director.dwell_for(0, 0.5);
        let night_dwell = director.dwell_for(0, 0.05);
        assert!(night_dwell > day_dwell);

        for _ in 0..1200 {
            director.update(DT, &world, 0.05, PLAYER, None);
        }
        for (slot, &(hx, hz)) in CAST_HOMES.iter().enumerate().take(NPC_COUNT) {
            let distance = flat(director.position(slot), DVec3::new(hx, 0.0, hz));
            assert!(
                distance <= HOME_RADIUS * 0.45 + 1e-3,
                "slot {slot} roams {distance:.2} m at night"
            );
        }
    }

    #[test]
    fn no_npc_enters_building_or_water_in_5000_ticks() {
        let world = world();
        let mut director = CrowdDirector::new(9);
        for tick in 0..5000 {
            director.update(DT, &world, 0.5, PLAYER, None);
            for slot in 0..NPC_COUNT {
                let pos = director.position(slot);
                assert_ne!(
                    world.surface_at(pos.x, pos.z),
                    Surface::Slush,
                    "slot {slot}, tick {tick}: {pos:?}"
                );
                assert!(!world.interior_at(pos), "slot {slot}, tick {tick}: {pos:?}");
            }
        }
    }

    #[test]
    fn invalid_dt_and_slots_are_safe() {
        let world = world();
        let mut director = CrowdDirector::new(2);
        director.update(DT, &world, 0.5, PLAYER, None);
        let hash = |d: &CrowdDirector| {
            (0..NPC_COUNT)
                .map(|slot| {
                    let p = d.position(slot);
                    (p.x.to_bits(), p.y.to_bits(), p.z.to_bits())
                })
                .collect::<Vec<_>>()
        };
        let before = hash(&director);
        director.update(0.0, &world, 0.5, PLAYER, None);
        director.update(-1.0, &world, 0.5, PLAYER, None);
        director.update(f32::NAN, &world, 0.5, PLAYER, None);
        assert_eq!(hash(&director), before);

        assert_eq!(director.position(99), DVec3::ZERO);
        assert_eq!(director.heading(99), 0.0);
        assert_eq!(director.speed(99), 0.0);
        // An out-of-range override slot is ignored, not fatal.
        director.update(DT, &world, 0.5, PLAYER, Some((99, DVec3::ZERO, true)));
    }

    #[test]
    fn events_buffer_is_exposed_without_regrowth() {
        let world = world();
        let mut director = CrowdDirector::new(7);
        for _ in 0..20 {
            director.update(DT, &world, 0.5, PLAYER, None);
        }
        assert!(director.events().len() <= NPC_COUNT * 4);
        let pointer = director.events().as_ptr();
        for _ in 0..600 {
            director.update(DT, &world, 0.5, PLAYER, None);
        }
        assert_eq!(director.events().as_ptr(), pointer, "event buffer moved");
    }

    #[test]
    fn update_cost_stays_inside_the_frame_budget() {
        use std::time::Instant;
        let world = world();
        let mut director = CrowdDirector::new(2024);
        for _ in 0..30 {
            director.update(DT, &world, 0.5, PLAYER, None);
        }
        let frames = 600;
        let start = Instant::now();
        for _ in 0..frames {
            director.update(DT, &world, 0.5, PLAYER, None);
        }
        let per_frame_us = start.elapsed().as_secs_f64() * 1e6 / f64::from(frames);
        // Printed, not tightly asserted: a shared laptop makes wall time noisy.
        println!("crowd adapter: 8 NPCs, {per_frame_us:.1} us/frame");
        assert!(
            per_frame_us < 3000.0,
            "crowd adapter frame took {per_frame_us:.1} us"
        );
    }
}
