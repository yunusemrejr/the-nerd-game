//! Points of interest and the encounter runtimes that open from them.
//!
//! A POI is one place in the world with a beacon, a prompt and a label. It is
//! created for each director offer and carries the authored (or generated)
//! encounter. Pressing interact within [`INTERACT_RADIUS`] starts an
//! [`EncounterRuntime`]; the runtime reports an [`Outcome`] when the player
//! acts, walks away or gives up, and the game records it.
//!
//! Other workers add runtimes for margin, npc, device and creature behind the
//! same trait and the registry in [`make_runtime`]. Until they land, those
//! kinds use [`NotYetRuntime`], which shows the scene and resolves exactly like
//! a discovery find, so the loop never stalls.

use crate::bridge;
use crate::content::Encounter;
use crate::director::EncounterKind;
use crate::ui::UiBridge;
use crate::world::WorldSource;
use nerd_brain::speech::Grammar;
use nerd_gfx::{
    material, DrawFlags, Instance, MeshBuilder, MeshData, MeshKey, PassMask, RenderSink,
};
use nerd_json::Value;
use nerd_math::{DVec2, DVec3, Pcg32, Vec3};

/// The prompt appears and interact works inside this distance in metres.
pub const INTERACT_RADIUS: f32 = 2.5;
/// Walking this far from an open encounter abandons it as a soft failure.
pub const ABANDON_RADIUS: f32 = 12.0;
/// Explore destinations accept the player inside the ring this much earlier.
const ARRIVAL_SLACK: f32 = 0.8;

/// What one encounter produced, for `PlayerModel::record` and the Eureka flow.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub success: bool,
    pub hints_used: u8,
    pub seconds: f32,
    /// The player left instead of finishing: recorded as a soft failure.
    pub abandoned: bool,
    /// An optional line for the UI toast.
    pub message: Option<String>,
}

impl Outcome {
    pub fn success(seconds: f32, hints_used: u8) -> Self {
        Outcome {
            success: true,
            hints_used,
            seconds,
            abandoned: false,
            message: None,
        }
    }

    pub fn failure(seconds: f32, hints_used: u8) -> Self {
        Outcome {
            success: false,
            hints_used,
            seconds,
            abandoned: false,
            message: None,
        }
    }

    pub fn abandoned(seconds: f32) -> Self {
        Outcome {
            success: false,
            hints_used: 0,
            seconds,
            abandoned: true,
            message: None,
        }
    }
}

/// State every runtime may use while it runs.
pub struct RuntimeCtx<'a> {
    pub ui: &'a mut UiBridge,
    pub player: DVec3,
    /// The authored dialogue (`dlg.*` groups); `None` in tests that need none.
    pub grammar: Option<&'a Grammar>,
}

/// One encounter's state machine. Implementations send their own UI messages
/// through `ctx.ui` and return an [`Outcome`] exactly once.
pub trait EncounterRuntime {
    /// Called once when the encounter opens.
    fn start(&mut self, encounter: &Encounter, ctx: &mut RuntimeCtx<'_>);
    /// A UI command forwarded while this encounter is open; `None` when the
    /// command is not this runtime's business.
    fn command(
        &mut self,
        _command: &str,
        _value: &Value,
        _ctx: &mut RuntimeCtx<'_>,
    ) -> Option<Outcome> {
        None
    }
    /// Per-frame time step; returns the outcome when the encounter finishes.
    fn update(&mut self, _dt: f32, _ctx: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        None
    }
    /// The success already earned while its closing moment is still on show: leaving
    /// then keeps it. `None` while there is nothing to keep.
    fn earned(&self) -> Option<Outcome> {
        None
    }
    /// Called when the player walks away or closes the surface.
    fn close(&mut self, _ctx: &mut RuntimeCtx<'_>) {}
    /// An extra place the world should mark, with a radius in metres.
    fn marker(&self) -> Option<(DVec3, f32)> {
        None
    }
    /// How far from the POI the player may go before the encounter counts as
    /// abandoned. An encounter whose goal lies away from the POI widens it.
    fn leash(&self) -> f32 {
        ABANDON_RADIUS
    }
}

/// One place the island has marked, with its prompt verb and label.
#[derive(Clone, Debug, PartialEq)]
pub struct Poi {
    pub id: u32,
    pub pos: DVec3,
    pub verb: &'static str,
    pub label: String,
}

/// The verb shown for an encounter kind's prompt.
pub fn verb_for(kind: EncounterKind) -> &'static str {
    match kind {
        EncounterKind::Margin => "Sketch",
        EncounterKind::Npc => "Talk to",
        EncounterKind::Device => "Use",
        EncounterKind::Creature => "Watch",
        EncounterKind::Discovery => "Inspect",
        EncounterKind::Explore => "Go to",
    }
}

/// A short label for the prompt, from the encounter and the concept title.
pub fn prompt_label(encounter: &Encounter, concept_title: &str, kind: EncounterKind) -> String {
    match kind {
        EncounterKind::Npc => encounter
            .talk
            .as_ref()
            .map_or_else(|| "someone".to_owned(), |talk| talk.addressed()),
        EncounterKind::Explore => "the ring".to_owned(),
        EncounterKind::Discovery => "the find".to_owned(),
        _ if !concept_title.is_empty() => concept_title.to_owned(),
        _ => "the place".to_owned(),
    }
}

/// Candidate POI positions for a zone, metres from its centre. The world
/// adapter has no authored sites yet, so this default ring is used: around the
/// spawn for Landing Cove, around each zone centre elsewhere.
pub fn poi_sites(world: &dyn WorldSource, zone: u8, rng: &mut Pcg32) -> Vec<DVec2> {
    let (cx, cz, inner, outer) = match zone {
        0 => {
            let spawn = world.spawn_point();
            (spawn.x, spawn.y, 3.5, 14.0)
        }
        1..=7 => {
            let zone = &nerd_world::zones::ZONES[usize::from(zone)];
            let reach = (zone.radius * 0.35).clamp(10.0, 26.0);
            (zone.center.0, zone.center.1, reach * 0.55, reach)
        }
        _ => {
            let spawn = world.spawn_point();
            (spawn.x, spawn.y, 3.5, 14.0)
        }
    };
    let mut sites = Vec::with_capacity(8);
    for _ in 0..8 {
        let angle = rng.range(0.0, std::f32::consts::TAU);
        let distance = rng.range(inner as f32, outer as f32);
        let x = cx + f64::from(angle.cos() * distance);
        let z = cz + f64::from(angle.sin() * distance);
        if world.height_at(x, z) > -1.0 {
            sites.push(DVec2::new(x, z));
        }
    }
    if sites.is_empty() {
        let spawn = world.spawn_point();
        sites.push(spawn);
    }
    sites
}

/// The runtime for an encounter kind. Margin, npc, device and creature use the
/// graceful not-yet runtime until their own modules are registered here.
pub fn make_runtime(
    kind: EncounterKind,
    encounter: &Encounter,
    origin: DVec3,
    seed: u64,
    ground: &dyn Fn(f64, f64) -> f32,
) -> Box<dyn EncounterRuntime> {
    match kind {
        EncounterKind::Discovery => Box::new(DiscoveryRuntime::new()),
        EncounterKind::Explore => Box::new(ExploreRuntime::new(encounter, origin, seed, ground)),
        other => crate::encounters::make(other, encounter, seed)
            .unwrap_or_else(|| Box::new(NotYetRuntime::new())),
    }
}

/// A found object: a short scene line, then the Eureka card unlocks.
#[derive(Default)]
pub struct DiscoveryRuntime {
    scene: String,
    elapsed: f32,
    finished: bool,
}

impl DiscoveryRuntime {
    pub fn new() -> Self {
        Self::default()
    }
}

impl EncounterRuntime for DiscoveryRuntime {
    fn start(&mut self, encounter: &Encounter, ctx: &mut RuntimeCtx<'_>) {
        self.scene = if encounter.setup.trim().is_empty() {
            "Something half-buried in the snow catches the eye.".to_owned()
        } else {
            encounter.setup.clone()
        };
        self.elapsed = 0.0;
        self.finished = false;
        bridge::send_toast(ctx.ui, &self.scene);
    }

    fn update(&mut self, dt: f32, _ctx: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        if self.finished {
            return None;
        }
        self.elapsed += dt;
        if self.elapsed >= 1.0 {
            self.finished = true;
            return Some(Outcome::success(self.elapsed, 0));
        }
        None
    }
}

/// A destination: a drawn ring, a quest line, and success on arrival.
pub struct ExploreRuntime {
    destination: DVec3,
    distance: f32,
    radius: f32,
    elapsed: f32,
    finished: bool,
}

impl ExploreRuntime {
    pub fn new(
        encounter: &Encounter,
        origin: DVec3,
        seed: u64,
        ground: &dyn Fn(f64, f64) -> f32,
    ) -> Self {
        let mut rng = Pcg32::new(seed ^ 0x4558_504C_4F52_4501, 0x4558_504C);
        let distance = encounter
            .range("distance")
            .map(|(low, high)| rng.range(low, high))
            .unwrap_or(16.0)
            .clamp(4.0, 45.0);
        let radius = encounter
            .range("radius")
            .map(|(low, high)| rng.range(low, high))
            .unwrap_or(2.0)
            .clamp(1.0, 4.0);
        let angle = rng.range(0.0, std::f32::consts::TAU);
        let x = origin.x + f64::from(angle.cos() * distance);
        let z = origin.z + f64::from(angle.sin() * distance);
        let y = f64::from(ground(x, z));
        ExploreRuntime {
            destination: DVec3::new(x, y, z),
            distance,
            radius,
            elapsed: 0.0,
            finished: false,
        }
    }

    pub fn destination(&self) -> DVec3 {
        self.destination
    }
}

impl EncounterRuntime for ExploreRuntime {
    fn start(&mut self, _encounter: &Encounter, _ctx: &mut RuntimeCtx<'_>) {
        // The game sends the quest line when it opens the encounter.
    }

    fn update(&mut self, dt: f32, ctx: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        if self.finished {
            return None;
        }
        self.elapsed += dt;
        let dx = ctx.player.x - self.destination.x;
        let dz = ctx.player.z - self.destination.z;
        if dx.hypot(dz) <= f64::from(self.radius + ARRIVAL_SLACK) {
            self.finished = true;
            let mut outcome = Outcome::success(self.elapsed, 0);
            outcome.message = Some("You reach the ring.".to_owned());
            return Some(outcome);
        }
        None
    }

    fn marker(&self) -> Option<(DVec3, f32)> {
        Some((self.destination, self.radius.max(1.5)))
    }

    fn leash(&self) -> f32 {
        ABANDON_RADIUS + self.distance + self.radius
    }
}

/// A kind whose own runtime has not landed yet: it shows the scene and
/// resolves like a discovery find, so no offer ever blocks the loop.
pub struct NotYetRuntime {
    scene: String,
    elapsed: f32,
    finished: bool,
}

impl Default for NotYetRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl NotYetRuntime {
    pub fn new() -> Self {
        NotYetRuntime {
            scene: String::new(),
            elapsed: 0.0,
            finished: false,
        }
    }
}

impl EncounterRuntime for NotYetRuntime {
    fn start(&mut self, encounter: &Encounter, ctx: &mut RuntimeCtx<'_>) {
        self.scene = if encounter.setup.trim().is_empty() {
            "You take a closer look.".to_owned()
        } else {
            encounter.setup.clone()
        };
        self.elapsed = 0.0;
        self.finished = false;
        bridge::send_toast(ctx.ui, &self.scene);
    }

    fn update(&mut self, dt: f32, _ctx: &mut RuntimeCtx<'_>) -> Option<Outcome> {
        if self.finished {
            return None;
        }
        self.elapsed += dt;
        if self.elapsed >= 1.2 {
            self.finished = true;
            return Some(Outcome::success(self.elapsed, 0));
        }
        None
    }
}

/// The beacon and destination ring meshes, uploaded lazily and shared by all POIs.
pub struct MarkerView {
    beacon: bool,
    ring: bool,
}

const BEACON_KEY: MeshKey = MeshKey(0x4000_0001);
const RING_KEY: MeshKey = MeshKey(0x4000_0002);
const BEACON_AMBER: u32 = 0xFFB347;

impl Default for MarkerView {
    fn default() -> Self {
        Self::new()
    }
}

impl MarkerView {
    pub fn new() -> Self {
        MarkerView {
            beacon: false,
            ring: false,
        }
    }

    /// Drop the meshes (a new world starts over).
    pub fn reset(&mut self, sink: &mut dyn RenderSink) {
        if self.beacon {
            sink.drop_mesh(BEACON_KEY);
            self.beacon = false;
        }
        if self.ring {
            sink.drop_mesh(RING_KEY);
            self.ring = false;
        }
    }

    /// Draw the offer beacon and the explore ring, if either is present.
    pub fn draw(
        &mut self,
        sink: &mut dyn RenderSink,
        cam: DVec3,
        beacon: Option<DVec3>,
        ring: Option<(DVec3, f32)>,
        time: f32,
    ) {
        if beacon.is_some() && !self.beacon {
            sink.upload_mesh(BEACON_KEY, beacon_mesh());
            self.beacon = true;
        }
        if ring.is_some() && !self.ring {
            sink.upload_mesh(RING_KEY, ring_mesh());
            self.ring = true;
        }
        if let Some(pos) = beacon {
            if sink.is_resident(BEACON_KEY) {
                let pulse = 1.0 + 0.06 * (time * 2.2).sin();
                let rel = (pos - cam).to_f32();
                let transform = nerd_math::Mat4::translation(rel)
                    * nerd_math::Mat4::scale(Vec3::new(pulse, 1.0, pulse));
                let instance = Instance::from_mat4(&transform);
                sink.draw_ex(
                    BEACON_KEY,
                    PassMask::MAIN,
                    DrawFlags::NO_SHADOW,
                    0.0,
                    &[instance],
                );
            }
        }
        if let Some((pos, radius)) = ring {
            if sink.is_resident(RING_KEY) {
                let rel = (pos - cam).to_f32();
                let transform = nerd_math::Mat4::translation(rel)
                    * nerd_math::Mat4::scale(Vec3::new(radius, 1.0, radius));
                let instance = Instance::from_mat4(&transform);
                sink.draw_ex(
                    RING_KEY,
                    PassMask::MAIN,
                    DrawFlags::NO_SHADOW,
                    0.0,
                    &[instance],
                );
            }
        }
    }
}

fn beacon_mesh() -> MeshData {
    let mut b = MeshBuilder::with_seed(0xBEA_C04);
    b.jitter(0.0);
    b.color(0x8A5A18).material(material::METAL);
    b.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.24, 0.26, 0.18, 8, true);
    b.color(BEACON_AMBER)
        .material(material::GLASS)
        .emissive(220);
    b.add_cylinder(Vec3::new(0.0, 0.2, 0.0), 1.45, 0.055, 0.045, 6, false);
    b.add_icosphere(Vec3::new(0.0, 1.78, 0.0), 0.17, 1);
    b.finish()
}

fn ring_mesh() -> MeshData {
    let mut b = MeshBuilder::with_seed(0x819_C1EC);
    b.color(BEACON_AMBER)
        .material(material::GLASS)
        .emissive(170);
    let segments = 40u32;
    let (inner, outer) = (0.84f32, 1.0f32);
    let point = |radius: f32, index: u32| {
        let angle = index as f32 / segments as f32 * std::f32::consts::TAU;
        Vec3::new(radius * angle.cos(), 0.03, radius * angle.sin())
    };
    for i in 0..segments {
        let j = (i + 1) % segments;
        // Counter-clockwise from above (outer, inner, inner, outer).
        b.add_quad(
            point(outer, i),
            point(inner, i),
            point(inner, j),
            point(outer, j),
        );
    }
    b.finish()
}
