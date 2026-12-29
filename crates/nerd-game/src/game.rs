//! The game object behind the C ABI: owns every subsystem and runs one frame per `frame` call.

use crate::actor_view::ActorView;
use crate::bridge;
use crate::camera::OrbitCamera;
use crate::content::{Content, Encounter};
use crate::crowd_adapter::CrowdDirector;
use crate::director::{Director, EncounterKind, OfferReason};
use crate::input::{Input, Key};
use crate::interact::{
    make_runtime, poi_sites, prompt_label, verb_for, EncounterRuntime, MarkerView, Outcome, Poi,
    RuntimeCtx, INTERACT_RADIUS,
};
use crate::notebook::Notebook;
use crate::packet::{Packet, UNIFORM_LEN};
use crate::player::Player;
use crate::sky::{Atmosphere, Sky};
use crate::ui::UiBridge;
use crate::world::{FrameCtx, WorldSource, ZONES};
use crate::world_adapter::WorldAdapter;
use nerd_brain::rng::Rng;
use nerd_brain::speech::{SpeechContext, SpeechNet};
use nerd_json::{parse, JsonWriter, Value};
use nerd_math::{DVec2, DVec3, Frustum, Mat4, Pcg32, Vec3};
use nerd_tutor::player::PlayerModel;

mod save;

/// The loaded curriculum and the two systems that read it.
struct Curriculum {
    content: Content,
    director: Director,
    notebook: Notebook,
}

/// The offer whose POI stands in the world.
struct ActiveOffer {
    concept: usize,
    encounter: Encounter,
    title: String,
    seed: u64,
}

/// One encounter in progress.
struct ActiveEncounter {
    runtime: Box<dyn EncounterRuntime>,
    concept: usize,
    encounter: Encounter,
    title: String,
    seed: u64,
    poi_pos: DVec3,
    elapsed: f32,
}

/// Graphics quality; `Auto` resolves to medium until the host reports otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Auto,
    Low,
    Medium,
    High,
}

impl Quality {
    fn from_u32(v: u32) -> Quality {
        match v {
            1 => Quality::Low,
            2 => Quality::Medium,
            3 => Quality::High,
            _ => Quality::Auto,
        }
    }
    fn level(self) -> u32 {
        match self {
            Quality::Low => 1,
            Quality::High => 3,
            _ => 2,
        }
    }
}

/// Player-adjustable settings forwarded by the `setting` command.
#[derive(Clone, Debug)]
pub struct Settings {
    pub quality: Quality,
    pub render_scale: f32,
    pub invert_y: bool,
    pub sensitivity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Title,
    Playing,
    Paused,
}

const FOV: f32 = 0.96;
const NEAR: f32 = 0.2;
const FAR: f32 = 2400.0;
const SHADOW_HALF: f32 = 60.0;
const SHADOW_MAP: f32 = 2048.0;
const START_TOD: f32 = 0.31;
const EYE: f64 = 1.5;
/// Label id of the quest marker.
const QUEST_LABEL: u32 = 0x8000_0002;
/// Names show on people and creatures this close to the player, in metres.
const NAME_RANGE: f64 = 14.0;
/// Reach of the ring map, in metres.
const MAP_RADIUS: f64 = 60.0;
/// Simulated seconds the loading screen may wait for the first terrain to stream in.
const LOADING_TIMEOUT_S: f32 = 20.0;

/// The whole simulation.
pub struct Game {
    seed: u64,
    settings: Settings,
    mode: Mode,
    input: Input,
    player: Player,
    camera: OrbitCamera,
    sky: Sky,
    world: WorldAdapter,
    actors: ActorView,
    crowd: CrowdDirector,
    speech: SpeechNet,
    speech_rng: Rng,
    bubble: Option<(usize, String, f32)>,
    speech_cooldown: f32,
    /// Crowd slot of the character in the open conversation.
    speaker: Option<usize>,
    packet: Packet,
    pub ui: UiBridge,
    size: (u32, u32, f32),
    time: f64,
    frame: u32,
    fps: f32,
    hud_timer: f32,
    ambience_timer: f32,
    music_timer: f32,
    /// Seconds until the nearest creature may call again.
    call_timer: f32,
    /// Its own dice, so that a hare's call never changes what somebody says next.
    call_rng: Rng,
    /// True while the player is under a roof: rooms sound different.
    indoors: bool,
    /// Where the player stood the last time `indoors` was looked at.
    heard_at: Option<DVec3>,
    last_zone: u8,
    memory_mb: f32,
    margin: Option<(nerd_math::DVec2, f32)>,
    margin_strength: f32,
    save_blob: Vec<u8>,
    init_failed: bool,
    curriculum: Option<Curriculum>,
    offer: Option<ActiveOffer>,
    poi: Option<Poi>,
    active: Option<ActiveEncounter>,
    markers: MarkerView,
    prompt_visible: bool,
    offer_cooldown: f32,
    map_dirty: bool,
    map_at: f32,
    map_anchor: DVec3,
    next_poi_id: u32,
    loading_step: u8,
    loading_time: f32,
}

impl Game {
    /// New game in the title flyover.
    pub fn new(seed: u64, quality: u32) -> Game {
        let world = WorldAdapter::new(seed);
        let spawn = world.spawn_point();
        let player = Player::new(spawn.x, spawn.y, std::f32::consts::PI, &world);
        let mut camera = OrbitCamera::new(player.pos, std::f32::consts::PI);
        camera.snap(player.pos, &world);
        let mut packet = Packet::default();
        let actors = ActorView::new(&mut packet);
        let mut ui = UiBridge::default();
        let mut init_failed = false;
        let curriculum = match Content::load() {
            Ok(content) => {
                let director = Director::from_content(&content, seed);
                match Notebook::new(content.eureka.clone(), &content.graph) {
                    Ok(notebook) => Some(Curriculum {
                        content,
                        director,
                        notebook,
                    }),
                    Err(error) => {
                        bridge::send_error(&mut ui, &format!("content: {error}"));
                        init_failed = true;
                        None
                    }
                }
            }
            Err(error) => {
                bridge::send_error(&mut ui, &format!("content: {error}"));
                init_failed = true;
                None
            }
        };
        Game {
            seed,
            settings: Settings {
                quality: Quality::from_u32(quality),
                render_scale: 1.0,
                invert_y: false,
                sensitivity: 1.0,
            },
            mode: Mode::Title,
            input: Input::default(),
            player,
            camera,
            sky: Sky::new(seed, START_TOD),
            world,
            actors,
            crowd: CrowdDirector::new(seed),
            speech: SpeechNet::from_blobs(
                include_bytes!("../../nerd-brain/models/speech_policy.nnw"),
                include_bytes!("../../nerd-brain/models/speech_rank.nnw"),
            )
            .expect("bundled speech networks must be valid"),
            speech_rng: Rng::new(seed),
            bubble: None,
            speech_cooldown: 0.0,
            speaker: None,
            packet,
            ui,
            size: (1280, 720, 1.0),
            time: 0.0,
            frame: 0,
            fps: 60.0,
            hud_timer: 0.0,
            ambience_timer: 0.0,
            music_timer: 0.0,
            call_timer: 6.0,
            call_rng: Rng::new(seed ^ 0x0063_616c_6c73),
            indoors: false,
            heard_at: None,
            last_zone: 255,
            memory_mb: 0.0,
            margin: None,
            margin_strength: 0.0,
            save_blob: Vec::new(),
            init_failed,
            curriculum,
            offer: None,
            poi: None,
            active: None,
            markers: MarkerView::new(),
            prompt_visible: false,
            offer_cooldown: 0.0,
            map_dirty: true,
            map_at: 0.0,
            map_anchor: DVec3::ZERO,
            next_poi_id: 1,
            loading_step: 0,
            loading_time: 0.0,
        }
    }

    /// Framebuffer size in device pixels and the device pixel ratio.
    pub fn resize(&mut self, w: u32, h: u32, dpr_milli: u32) {
        self.size = (
            w.clamp(1, 16384),
            h.clamp(1, 16384),
            (dpr_milli as f32 / 1000.0).clamp(0.5, 8.0),
        );
    }

    /// One input event (see docs/ABI.md).
    pub fn input(&mut self, kind: u32, a: f32, b: f32, c: f32) {
        self.input.event(kind, a, b, c);
    }

    /// The host copied a mesh to the GPU.
    pub fn mesh_ack(&mut self, key: u32) {
        self.packet.ack(key);
    }

    /// Address of the newest packet header.
    pub fn packet_ptr(&self) -> u32 {
        self.packet.header_ptr()
    }

    /// Next outbound UI message length (0 when none).
    pub fn ui_poll(&mut self) -> u32 {
        self.ui.poll()
    }

    /// Address of the message returned by the last `ui_poll`.
    pub fn ui_msg_ptr(&self) -> u32 {
        self.ui.msg_ptr()
    }

    /// Wasm memory in MB, supplied by the host wrapper for the stats array.
    pub fn set_memory_mb(&mut self, mb: f32) {
        self.memory_mb = mb;
    }

    /// Show the Margin grid glow over a circle (world metres) or hide it with `None`.
    pub fn set_margin_patch(&mut self, patch: Option<(nerd_math::DVec2, f32)>) {
        self.margin = patch;
    }

    /// The packet, for native tests acting as the host.
    pub fn packet(&mut self) -> &mut Packet {
        &mut self.packet
    }

    /// The world, for native tests.
    pub fn world(&self) -> &WorldAdapter {
        &self.world
    }

    /// Player position (world metres).
    pub fn player_pos(&self) -> DVec3 {
        self.player.pos
    }

    /// Camera position (world metres).
    pub fn camera_pos(&self) -> DVec3 {
        self.camera.position()
    }

    /// True while the world around the player is still streaming in for the first time.
    pub fn loading(&self) -> bool {
        self.world.stats().coverage < 1.0
    }

    /// True from `new_game` until the "Ready" step has been sent: the page keeps its loading screen up.
    fn loading_screen_up(&self) -> bool {
        self.loading_step > 0 && self.loading_step < 4
    }

    /// Start (or restart) a game: new world from `seed`, player at the spawn point.
    pub fn new_game(&mut self, seed: u64) {
        self.seed = seed;
        self.world.reset(seed, &mut self.packet);
        self.actors.reset(&mut self.packet);
        self.crowd = CrowdDirector::new(seed);
        self.speech_rng = Rng::new(seed);
        self.bubble = None;
        self.speech_cooldown = 0.0;
        let spawn = self.world.spawn_point();
        self.player = Player::new(spawn.x, spawn.y, std::f32::consts::PI, &self.world);
        self.camera = OrbitCamera::new(self.player.pos, std::f32::consts::PI);
        self.camera.snap(self.player.pos, &self.world);
        self.sky = Sky::new(seed, START_TOD);
        self.time = 0.0;
        self.last_zone = 255;
        self.mode = Mode::Playing;
        self.markers.reset(&mut self.packet);
        self.offer = None;
        self.poi = None;
        self.active = None;
        self.prompt_visible = false;
        self.offer_cooldown = 0.25;
        self.map_dirty = true;
        self.map_anchor = self.player.pos;
        self.next_poi_id = 1;
        self.loading_step = 1;
        self.loading_time = 0.0;
        if let Some(cur) = self.curriculum.as_mut() {
            cur.director = Director::from_content(&cur.content, seed);
            if let Ok(notebook) = Notebook::new(cur.content.eureka.clone(), &cur.content.graph) {
                cur.notebook = notebook;
            }
        }
        self.send_notebook();
        bridge::send_loading(&mut self.ui, 1, 4, "Landing on Kelvin Island");
        let quality = match self.settings.quality {
            Quality::Low => "low",
            Quality::High => "high",
            Quality::Medium => "medium",
            Quality::Auto => "auto",
        };
        bridge::send_settings(
            &mut self.ui,
            quality,
            self.settings.render_scale,
            self.settings.invert_y,
            1.0,
            false,
        );
        bridge::send_prompt(&mut self.ui, None);
        bridge::close_quest(&mut self.ui);
    }

    fn resolved_quality(&self) -> u32 {
        self.settings.quality.level()
    }

    /// Leave the running game for the title flyover. The world stays loaded; the next game resets it.
    fn quit_to_title(&mut self) {
        if self.mode == Mode::Title {
            return;
        }
        self.close_surface();
        self.active = None;
        self.offer = None;
        self.poi = None;
        self.bubble = None;
        self.prompt_visible = false;
        bridge::send_prompt(&mut self.ui, None);
        bridge::close_quest(&mut self.ui);
        self.mode = Mode::Title;
        self.hud_timer = 0.0;
    }

    /// Close whatever surface the open encounter shows: the Margin, a device or a conversation.
    fn close_surface(&mut self) {
        if let Some(active) = self.active.as_mut() {
            let mut ctx = RuntimeCtx {
                ui: &mut self.ui,
                player: self.player.pos,
                grammar: self.curriculum.as_ref().map(|cur| &cur.content.grammar),
            };
            active.runtime.close(&mut ctx);
        }
    }

    /// The notebook as it is now: its cards, the ladders and what is fading.
    fn send_notebook(&mut self) {
        if let Some(cur) = self.curriculum.as_ref() {
            bridge::send_notebook(
                &mut self.ui,
                &cur.notebook,
                &cur.content.graph,
                cur.director.model(),
                cur.director.day(),
            );
        }
    }

    /// Handle a JSON command from the page. Bad input produces an `error` message, never a panic.
    pub fn ui_command(&mut self, bytes: &[u8]) {
        let parsed = std::str::from_utf8(bytes)
            .map_err(|_| "command is not UTF-8".to_string())
            .and_then(|t| parse(t).map_err(|e| e.to_string()));
        let v = match parsed {
            Ok(v) => v,
            Err(e) => return self.ui.send_text("error", &format!("bad command: {e}")),
        };
        let Some(cmd) = v.get("c").and_then(Value::as_str) else {
            return self.ui.send_text("error", "bad command: missing \"c\"");
        };
        match cmd {
            "pause" => {
                if self.mode == Mode::Playing {
                    self.mode = Mode::Paused;
                    // Notes fade while the player walks; whatever opens now shows today's.
                    self.send_notebook();
                }
            }
            "resume" => match self.mode {
                Mode::Paused => self.mode = Mode::Playing,
                Mode::Title => self.new_game(self.seed),
                Mode::Playing => {}
            },
            "new_game" => {
                let seed = v
                    .get("seed")
                    .and_then(Value::as_f64)
                    .filter(|s| *s >= 0.0 && *s < 9.0e15)
                    .map_or(self.seed, |s| s as u64);
                self.new_game(seed);
            }
            "setting" => self.apply_setting(&v),
            "save" => {
                self.build_save();
                let zone = self.world.zone_at(self.player.pos.x, self.player.pos.z);
                let label = ZONES[usize::from(zone) % ZONES.len()].to_owned();
                bridge::send_saved(&mut self.ui, Some(&label));
            }
            "load" => {
                if self.save_blob.is_empty() {
                    self.ui.send_text("toast", "No saved game in memory");
                } else {
                    let blob = self.save_blob.clone();
                    if self.load_blob(&blob) != 0 {
                        self.ui.send_text("error", "saved game is invalid");
                    }
                }
            }
            "interact" => {
                if self.active.is_some() {
                    self.forward_command("interact", &v);
                } else {
                    let id = v
                        .get("id")
                        .and_then(Value::as_f64)
                        .filter(|n| n.is_finite() && *n >= 0.0 && *n < 4.3e9)
                        .map(|n| n as u32);
                    if let Some(poi) = self.poi.clone() {
                        if id.is_none_or(|id| id == poi.id) {
                            self.try_start(&poi);
                        }
                    }
                }
            }
            "device_hint" => self.forward_command(cmd, &v),
            "close" => self.abandon_encounter(),
            "choose" | "device_set" => self.forward_command(cmd, &v),
            "quit" => self.quit_to_title(),
            other if other.starts_with("margin_") => self.forward_command(other, &v),
            // Unknown or newer commands are ignored; the page may outrun the core.
            _ => {}
        }
    }

    fn apply_setting(&mut self, v: &Value) {
        let (Some(k), Some(val)) = (v.get("key").and_then(Value::as_str), v.get("value")) else {
            return self
                .ui
                .send_text("error", "setting needs \"key\" and \"value\"");
        };
        match (k, val) {
            ("quality", Value::Str(name)) => match name.as_str() {
                "auto" => self.settings.quality = Quality::Auto,
                "low" => self.settings.quality = Quality::Low,
                "medium" => self.settings.quality = Quality::Medium,
                "high" => self.settings.quality = Quality::High,
                _ => self
                    .ui
                    .send_text("error", &format!("unknown quality: {name}")),
            },
            ("render_scale", Value::Num(n)) => {
                self.settings.render_scale = (*n as f32).clamp(0.5, 1.0)
            }
            ("invert_y", Value::Bool(b)) => self.settings.invert_y = *b,
            ("sensitivity", Value::Num(n)) => {
                self.settings.sensitivity = (*n as f32).clamp(0.2, 4.0)
            }
            // Audio levels, text size and reduced motion belong to the page and the audio module.
            ("master" | "music" | "effects" | "reduce_motion" | "text_size", _) => {}
            _ => self.ui.send_text("error", &format!("unknown setting: {k}")),
        }
    }

    /// Queue an `error` message for the page (used by the panic hook before the instance aborts).
    pub fn report_error(&mut self, msg: &str) {
        self.ui.send_text("error", msg);
    }

    /// Length of the save blob last built by `save_bytes`.
    pub fn save_len(&self) -> u32 {
        self.save_blob.len() as u32
    }

    /// Save blob bytes, rebuilt from the current state.
    pub fn save_bytes(&mut self) -> &[u8] {
        self.build_save();
        &self.save_blob
    }

    fn matrices(&self) -> (Mat4, Mat4, Mat4) {
        let (w, h, _) = self.size;
        let proj = Mat4::perspective(FOV, w as f32 / h as f32, NEAR, FAR);
        let view = self.camera.view_rotation();
        (proj * view, view, proj)
    }

    fn light_matrix(&self, atm: &Atmosphere, centre: DVec3, cam: DVec3) -> Mat4 {
        let l = atm.sun_dir;
        let up = if l.y.abs() > 0.98 { Vec3::X } else { Vec3::Y };
        let basis = Mat4::look_at(Vec3::ZERO, -l, up);
        let right = DVec3::new(basis.m[0] as f64, basis.m[4] as f64, basis.m[8] as f64);
        let upv = DVec3::new(basis.m[1] as f64, basis.m[5] as f64, basis.m[9] as f64);
        // Snap the shadow window to whole shadow-map texels in world space so shadows do not shimmer.
        let texel = (2.0 * SHADOW_HALF / SHADOW_MAP) as f64;
        let (u, v) = (right.dot(centre), upv.dot(centre));
        let snapped = centre
            + right * ((u / texel).round() * texel - u)
            + upv * ((v / texel).round() * texel - v);
        let rel = (snapped - cam).to_f32();
        let view = Mat4::look_at(rel + l * 150.0, rel, up);
        Mat4::ortho(
            -SHADOW_HALF,
            SHADOW_HALF,
            -SHADOW_HALF,
            SHADOW_HALF,
            1.0,
            300.0,
        ) * view
    }

    /// Simulate one step and rebuild the packet.
    pub fn frame(&mut self, _now_ms: f64, dt_ms: f32) {
        let dt = if dt_ms.is_finite() {
            (dt_ms / 1000.0).clamp(0.0, 0.1)
        } else {
            0.0
        };
        self.frame = self.frame.wrapping_add(1);
        self.packet.begin_frame();
        if dt > 0.0 {
            self.fps += (1.0 / dt - self.fps) * 0.05;
        }

        if self.mode == Mode::Title
            && [Key::W, Key::A, Key::S, Key::D]
                .iter()
                .any(|k| self.input.just_pressed(*k))
        {
            self.new_game(self.seed);
        }
        let mut step = false;
        match self.mode {
            Mode::Playing => {
                let sens = 0.0024 * self.settings.sensitivity;
                let (dx, dy) = self.input.look_delta(dt);
                let dy = if self.settings.invert_y { -dy } else { dy };
                let ev = self.player.update(
                    dt,
                    self.input.move_axes(),
                    self.camera.yaw,
                    self.input.run(),
                    self.input.jump_pressed(),
                    &self.world,
                );
                let target = self.player.pos + DVec3::new(0.0, EYE, 0.0);
                self.camera.update(
                    dt,
                    target,
                    (dx * sens, dy * sens),
                    self.input.wheel() * 0.01,
                    &self.world,
                );
                step = ev.step;
                if ev.landed {
                    self.packet
                        .push_audio(1, self.player.surface.footstep_id(), 2.0, 0.0);
                }
            }
            Mode::Title => {
                let c = DVec3::new(0.0, 6.0, -205.0);
                self.camera.flyover(self.time, c, 85.0, &self.world);
                self.time += dt as f64;
            }
            Mode::Paused => {}
        }
        if self.mode != Mode::Paused {
            self.sky.update(dt);
            if self.mode == Mode::Playing {
                self.time += dt as f64;
            }
        }
        let atm = self.sky.atmosphere();
        if step {
            self.packet
                .push_audio(1, self.player.surface.footstep_id(), self.player.speed, 0.0);
        }
        if self.mode == Mode::Playing && dt > 0.0 {
            self.tick_gameplay(dt);
            self.tick_crowd(dt, atm.tod);
        }

        let (vp, view, proj) = self.matrices();
        let cam = self.camera.position();
        let ctx = FrameCtx {
            cam,
            frustum: Frustum::from_view_proj(&vp),
            time: self.time,
            dt,
            quality: self.resolved_quality(),
            wind: (atm.wind, atm.wind_angle),
        };
        self.world.set_player(self.player.pos);
        self.world.set_focus(if self.mode == Mode::Title {
            DVec3::new(0.0, 6.0, -205.0)
        } else {
            self.player.pos
        });
        self.world.update(&ctx, &mut self.packet);
        if self.mode != Mode::Title {
            self.actors.draw_player(
                &mut self.packet,
                self.player.pos,
                self.player.heading,
                self.player.speed,
                self.player.grounded,
                dt,
                cam,
                self.margin.is_some(),
            );
        }
        let world = &self.world;
        self.actors.draw_npcs_and_creatures(
            &mut self.packet,
            cam,
            self.time,
            dt,
            &self.crowd,
            |x, z| world.height_at(x, z),
        );
        for tag in self.actors.label_anchors() {
            if self.flat_distance(tag.pos) > NAME_RANGE {
                continue;
            }
            let rel = (tag.pos - cam).to_f32();
            self.packet
                .push_label(tag.id, tag.kind, [rel.x, rel.y, rel.z], &tag.name, 0.0);
        }
        if let Some((pos, label)) = self.quest_place() {
            let away = self.flat_distance(pos);
            let rel = (pos + DVec3::new(0.0, 2.3, 0.0) - cam).to_f32();
            self.packet
                .push_label(QUEST_LABEL, 4, [rel.x, rel.y, rel.z], &label, away as f32);
        }
        if let Some((slot, text, remaining)) = &self.bubble {
            let pos = self.crowd.position(*slot) + DVec3::new(0.0, 2.8, 0.0) - cam;
            self.packet.push_label(
                0x8000_0000,
                6,
                [pos.x as f32, pos.y as f32, pos.z as f32],
                text,
                remaining.min(1.0),
            );
        }
        if let Some(slot) = self.speaker.filter(|_| self.active.is_some()) {
            let pos = self.crowd.position(slot) + DVec3::new(0.0, 2.1, 0.0) - cam;
            self.packet.push_label(
                crate::encounters::npc::SPEAKER_LABEL,
                2,
                [pos.x as f32, pos.y as f32, pos.z as f32],
                "",
                0.0,
            );
        }
        if self.mode != Mode::Title {
            let beacon = self.poi.as_ref().map(|poi| poi.pos);
            let ring = self.active.as_ref().and_then(|a| a.runtime.marker());
            self.markers
                .draw(&mut self.packet, cam, beacon, ring, self.time as f32);
        }

        let focus = if self.mode == Mode::Title {
            cam
        } else {
            self.player.pos
        };
        let light = self.light_matrix(&atm, focus, cam);
        let mut u = [0.0f32; UNIFORM_LEN];
        u[0..16].copy_from_slice(&vp.m);
        u[16..32].copy_from_slice(&view.m);
        u[32..48].copy_from_slice(&proj.m);
        u[48..64].copy_from_slice(&light.m);
        let (w, h, dpr) = self.size;
        let quality = self.resolved_quality();
        u[64..68].copy_from_slice(&[
            if quality == 1 { 1024.0 } else { SHADOW_MAP },
            0.0015,
            0.04,
            atm.shadow_strength,
        ]);
        let put3 = |u: &mut [f32; UNIFORM_LEN], at: usize, v: Vec3, w: f32| {
            u[at..at + 4].copy_from_slice(&[v.x, v.y, v.z, w])
        };
        put3(&mut u, 68, atm.sun_dir, atm.sun_intensity);
        put3(&mut u, 72, atm.sun_color, atm.ambient);
        put3(&mut u, 76, atm.sky_top, atm.tod);
        put3(&mut u, 80, atm.sky_horizon, atm.aurora);
        put3(&mut u, 84, atm.fog_color, atm.fog_density);
        u[88..92].copy_from_slice(&[atm.snow, atm.rain, atm.wind, atm.wind_angle]);
        u[92..96].copy_from_slice(&[self.time as f32, dt, self.settings.render_scale, dpr]);
        let target = if self.margin.is_some() { 1.0 } else { 0.0 };
        self.margin_strength += (target - self.margin_strength) * (1.0 - (-6.0 * dt).exp());
        if let Some((c, r)) = self.margin {
            u[96..100].copy_from_slice(&[
                (c.x - cam.x) as f32,
                (c.y - cam.z) as f32,
                r,
                self.margin_strength,
            ]);
        } else {
            u[96..100].copy_from_slice(&[0.0, 0.0, 0.0, self.margin_strength.min(0.0)]);
        }
        let pr = (self.player.pos - cam).to_f32();
        let foot = if self.player.speed > 0.3 && self.player.grounded {
            1.0
        } else {
            0.0
        };
        u[100..104].copy_from_slice(&[pr.x, pr.y, pr.z, foot]);
        u[104..108].copy_from_slice(&[w as f32, h as f32, NEAR, FAR]);

        let (draws, instances, tris) = self.packet.draw_counts();
        let (pending, _) = self.packet.pending();
        let stats = [
            0.0,
            0.0,
            0.0,
            self.world.stats().loaded as f32,
            tris as f32,
            draws as f32,
            instances as f32,
            pending as f32,
            self.packet.staged_bytes() as f32,
            0.0,
            0.0,
            0.0,
            self.memory_mb,
            self.player.pos.x as f32,
            self.player.pos.z as f32,
            0.0,
        ];
        let loading = self.loading();
        let flags = 1
            | (loading as u32) << 1
            | ((self.mode == Mode::Paused) as u32) << 2
            | (self.world.interior_at(self.player.pos) as u32) << 3;
        self.emit_events(dt, &atm);
        self.packet.finish_frame(flags, &u, stats);
        self.input.end_frame();
        let _ = self.init_failed;
    }

    fn tick_crowd(&mut self, dt: f32, tod: f32) {
        const SPEAKERS: [&str; 8] = [
            "amara", "kenji", "leyla", "sofia", "tobias", "mika", "dara", "gauss",
        ];
        let target = self
            .active
            .as_ref()
            .filter(|a| a.encounter.kind == EncounterKind::Npc)
            .map(|a| (&a.encounter, a.poi_pos, true))
            .or_else(|| {
                self.offer
                    .as_ref()
                    .filter(|o| o.encounter.kind == EncounterKind::Npc)
                    .and_then(|o| self.poi.as_ref().map(|p| (&o.encounter, p.pos, false)))
            })
            .map(|(encounter, pos, open)| {
                let voice = encounter.talk.as_ref().map(|talk| talk.speaker.as_str());
                let slot = voice
                    .and_then(|v| SPEAKERS.iter().position(|name| *name == v))
                    .unwrap_or_else(|| {
                        (0..SPEAKERS.len())
                            .min_by(|&a, &b| {
                                let (_, ax, az) = crate::actor_view::CAST[a];
                                let (_, bx, bz) = crate::actor_view::CAST[b];
                                (ax - pos.x)
                                    .hypot(az - pos.z)
                                    .total_cmp(&(bx - pos.x).hypot(bz - pos.z))
                            })
                            .unwrap_or(0)
                    });
                (slot, pos, open)
            });
        self.speaker = target.and_then(|(slot, _, open)| open.then_some(slot));
        self.crowd
            .update(dt, &self.world, tod, self.player.pos, target);
        self.speech_cooldown = (self.speech_cooldown - dt).max(0.0);
        if let Some((_, _, remaining)) = &mut self.bubble {
            *remaining -= dt;
        }
        if self
            .bubble
            .as_ref()
            .is_some_and(|(_, _, remaining)| *remaining <= 0.0)
            || self.active.is_some()
        {
            self.bubble = None;
        }
        if self.speech_cooldown > 0.0 || self.bubble.is_some() || self.active.is_some() {
            return;
        }
        for event in self.crowd.events() {
            let nerd_brain::crowd::CrowdEvent::Speak { agent } = *event else {
                continue;
            };
            let slot = usize::from(agent);
            let Some(speaker) = SPEAKERS.get(slot) else {
                continue;
            };
            let distance = (self.crowd.position(slot) - self.player.pos).length() as f32;
            if distance > 12.0 {
                continue;
            }
            let Some(cur) = &self.curriculum else {
                continue;
            };
            let context = SpeechContext {
                hour: tod,
                distance,
                ..SpeechContext::default()
            };
            match self.speech.respond(
                &cur.content.grammar,
                speaker,
                &context,
                0.7,
                &[],
                &mut self.speech_rng,
            ) {
                Ok(Some(line)) => {
                    self.bubble = Some((slot, line.text, 3.5));
                    self.speech_cooldown = 8.0;
                    break;
                }
                Ok(None) => {}
                Err(error) => {
                    self.ui.send_text("error", &format!("speech: {error}"));
                    break;
                }
            }
        }
    }

    /// One gameplay step: loading progress, the open encounter, offers, prompt and map.
    fn tick_gameplay(&mut self, dt: f32) {
        // Learning runs on the island's clock: a day is twenty minutes of play.
        if let Some(cur) = self.curriculum.as_mut() {
            let day = self.sky.time() / crate::sky::DAY_SECONDS;
            cur.director.set_day(day as f32);
        }
        if self.offer_cooldown > 0.0 {
            self.offer_cooldown -= dt;
        }
        if self.loading_screen_up() {
            self.loading_time += dt;
            let coverage = self.world.stats().coverage;
            if self.loading_step == 1 && coverage > 0.3 {
                self.loading_step = 2;
                bridge::send_loading(&mut self.ui, 2, 4, "Waking the cast");
            }
            if self.loading_step <= 2
                && (coverage >= 0.999 || self.loading_time >= LOADING_TIMEOUT_S)
            {
                self.loading_step = 4;
                bridge::send_loading(&mut self.ui, 4, 4, "Ready");
            }
        }

        let mut outcome = None;
        if let Some(active) = self.active.as_mut() {
            active.elapsed += dt;
            let dx = self.player.pos.x - active.poi_pos.x;
            let dz = self.player.pos.z - active.poi_pos.z;
            if dx.hypot(dz) > f64::from(active.runtime.leash()) {
                outcome = Some(Outcome::abandoned(active.elapsed));
            } else {
                let mut ctx = RuntimeCtx {
                    ui: &mut self.ui,
                    player: self.player.pos,
                    grammar: self.curriculum.as_ref().map(|cur| &cur.content.grammar),
                };
                outcome = active.runtime.update(dt, &mut ctx);
            }
        }
        if let Some(outcome) = outcome {
            self.finish_outcome(outcome);
            return;
        }

        if self.active.is_some() {
            if self.input.just_pressed(Key::Esc) {
                self.abandon_encounter();
                return;
            }
        } else {
            if self.input.just_pressed(Key::E) {
                if let Some(poi) = self.poi.clone() {
                    self.try_start(&poi);
                }
            }
            if self.poi.is_none() && self.offer.is_none() && self.offer_cooldown <= 0.0 {
                self.spawn_offer();
            }
        }
        self.update_prompt();
        self.update_map();
    }

    fn flat_distance(&self, pos: DVec3) -> f64 {
        (self.player.pos.x - pos.x).hypot(self.player.pos.z - pos.z)
    }

    /// Start the offer's encounter at its POI when the player is close enough.
    fn try_start(&mut self, poi: &Poi) {
        if self.flat_distance(poi.pos) > f64::from(INTERACT_RADIUS) {
            return;
        }
        let Some(offer) = self.offer.take() else {
            return;
        };
        let kind = offer.encounter.kind;
        let world = &self.world;
        let ground = |x: f64, z: f64| world.height_at(x, z);
        let mut runtime = make_runtime(kind, &offer.encounter, poi.pos, offer.seed, &ground);
        {
            let mut ctx = RuntimeCtx {
                ui: &mut self.ui,
                player: self.player.pos,
                grammar: self.curriculum.as_ref().map(|cur| &cur.content.grammar),
            };
            runtime.start(&offer.encounter, &mut ctx);
        }
        if kind == EncounterKind::Explore {
            bridge::send_quest(
                &mut self.ui,
                &offer.title,
                &["Walk to the lit ring".to_owned()],
                0,
            );
        }
        self.active = Some(ActiveEncounter {
            runtime,
            concept: offer.concept,
            encounter: offer.encounter,
            title: offer.title,
            seed: offer.seed,
            poi_pos: poi.pos,
            elapsed: 0.0,
        });
        self.poi = None;
        self.prompt_visible = false;
        bridge::send_prompt(&mut self.ui, None);
        self.map_dirty = true;
    }

    /// Ask the director for the next offer and mark it in the world.
    fn spawn_offer(&mut self) {
        if self.curriculum.is_none() || self.offer.is_some() || self.poi.is_some() {
            return;
        }
        let zone = self.world.zone_at(self.player.pos.x, self.player.pos.z);
        let (offer, encounter, poi_zone) = {
            let cur = self.curriculum.as_mut().unwrap();
            let Curriculum {
                content, director, ..
            } = cur;
            director.set_player_zone(zone);
            let Some(offer) = director.next_offer(content) else {
                return;
            };
            let concept_id = content
                .graph
                .concept(offer.concept)
                .map(|c| c.id.clone())
                .unwrap_or_default();
            let encounter = content.encounter_for_offer(&offer.encounter, &concept_id);
            let poi_zone = content
                .concept_zone(offer.concept)
                .filter(|z| *z < 8)
                .unwrap_or(zone.min(7));
            (offer, encounter, poi_zone)
        };
        let mut rng = Pcg32::new(offer.seed ^ 0x504F_4900, 0x0050_4F49);
        let sites = poi_sites(&self.world, poi_zone, &mut rng);
        let title = if offer.reason == OfferReason::Onboarding {
            offer.title.clone()
        } else {
            encounter.setup.clone()
        };
        self.place_offer(offer.concept, encounter, title, offer.seed, sites[0]);
    }

    /// Stand an offer in the world: its beacon, prompt, map mark and quest card.
    fn place_offer(
        &mut self,
        concept: usize,
        encounter: Encounter,
        title: String,
        seed: u64,
        site: DVec2,
    ) {
        let concept_title = self
            .curriculum
            .as_ref()
            .and_then(|cur| cur.content.graph.concept(concept))
            .map(|c| c.title.clone())
            .unwrap_or_default();
        let y = self.world.height_at(site.x, site.y) as f64;
        let kind = encounter.kind;
        let label = prompt_label(&encounter, &concept_title, kind);
        let id = self.next_poi_id;
        self.next_poi_id = self.next_poi_id.wrapping_add(1).max(1);
        self.poi = Some(Poi {
            id,
            pos: DVec3::new(site.x, y, site.y),
            verb: verb_for(kind),
            label: label.clone(),
        });
        let steps = match kind {
            EncounterKind::Explore => vec![format!("Go to {}", label)],
            EncounterKind::Discovery => vec!["Inspect the find".to_owned()],
            EncounterKind::Margin => vec!["Sketch a solution".to_owned()],
            EncounterKind::Npc => vec![format!("Talk to {}", label)],
            EncounterKind::Device => vec!["Set the controls".to_owned()],
            EncounterKind::Creature => vec!["Sketch the creature's law".to_owned()],
        };
        bridge::send_quest(&mut self.ui, &title, &steps, 0);
        self.map_dirty = true;
        self.offer = Some(ActiveOffer {
            concept,
            encounter,
            title,
            seed,
        });
    }

    /// Forward a command to the open encounter, ignoring it when none is open.
    fn forward_command(&mut self, command: &str, value: &Value) {
        let outcome = if let Some(active) = self.active.as_mut() {
            let mut ctx = RuntimeCtx {
                ui: &mut self.ui,
                player: self.player.pos,
                grammar: self.curriculum.as_ref().map(|cur| &cur.content.grammar),
            };
            active.runtime.command(command, value, &mut ctx)
        } else {
            None
        };
        if let Some(outcome) = outcome {
            self.finish_outcome(outcome);
        }
    }

    /// Leave an open encounter: a recorded soft failure, never a block, unless it is already won.
    fn abandon_encounter(&mut self) {
        let Some(active) = self.active.as_ref() else {
            return;
        };
        let outcome = active.runtime.earned();
        self.finish_outcome(outcome.unwrap_or_else(|| Outcome::abandoned(active.elapsed)));
    }

    /// Record an outcome, unlock the Eureka card on success and free the loop for the next offer.
    fn finish_outcome(&mut self, outcome: Outcome) {
        self.close_surface();
        let Some(active) = self.active.take() else {
            return;
        };
        self.poi = None;
        self.prompt_visible = false;
        bridge::send_prompt(&mut self.ui, None);
        bridge::close_quest(&mut self.ui);
        self.map_dirty = true;
        let seconds = outcome.seconds.clamp(0.0, 86_400.0);
        let hints = outcome.hints_used;
        let concept = active.concept;
        let mut note: Option<String> = None;
        if let Some(cur) = self.curriculum.as_mut() {
            let Curriculum {
                content,
                director,
                notebook,
            } = cur;
            director.record(concept, outcome.success, hints > 0, seconds);
            if outcome.success {
                let card_title = notebook
                    .unlock_concept(&content.graph, concept)
                    .and_then(|(card, newly)| newly.then(|| card.title.clone()));
                let tier = content.graph.concept(concept).map_or(0, |c| c.tier);
                if let Some(title) = card_title {
                    note = Some(title);
                    self.packet.push_audio(9, f32::from(tier), 0.0, 0.0);
                }
                bridge::send_notebook(
                    &mut self.ui,
                    notebook,
                    &content.graph,
                    director.model(),
                    director.day(),
                );
            }
        }
        if let Some(title) = note {
            bridge::send_toast(&mut self.ui, &format!("New note: {title}"));
        }
        if !outcome.success {
            let message = if outcome.abandoned {
                "You step away.".to_owned()
            } else {
                active
                    .encounter
                    .hints
                    .get(usize::from(hints))
                    .or_else(|| active.encounter.hints.first())
                    .cloned()
                    .unwrap_or_else(|| "Not quite. The island will ask again.".to_owned())
            };
            bridge::send_toast(&mut self.ui, &message);
        } else if let Some(message) = &outcome.message {
            bridge::send_toast(&mut self.ui, message);
        }
        self.offer_cooldown = 1.2;
        bridge::send_autosave(&mut self.ui);
    }

    fn update_prompt(&mut self) {
        let player = self.player.pos;
        let want = if self.active.is_none() {
            self.poi.as_ref().filter(|poi| {
                (player.x - poi.pos.x).hypot(player.z - poi.pos.z) <= f64::from(INTERACT_RADIUS)
            })
        } else {
            None
        };
        if want.is_some() == self.prompt_visible {
            return;
        }
        self.prompt_visible = want.is_some();
        match want {
            Some(poi) => {
                let (id, verb, label) = (poi.id, poi.verb, poi.label.clone());
                bridge::send_prompt(&mut self.ui, Some((id, verb, &label)));
            }
            None => bridge::send_prompt(&mut self.ui, None),
        }
    }

    /// Where the quest is now, and what it is called: the offer, or the place an open encounter points to.
    fn quest_place(&self) -> Option<(DVec3, String)> {
        if self.mode == Mode::Title {
            return None;
        }
        self.poi
            .as_ref()
            .map(|poi| (poi.pos, poi.label.clone()))
            .or_else(|| {
                let (pos, _) = self.active.as_ref()?.runtime.marker()?;
                Some((pos, "the ring".to_owned()))
            })
    }

    fn update_map(&mut self) {
        let moved = (self.player.pos - self.map_anchor).length() > 2.0;
        if !self.map_dirty && !moved && (self.time as f32) - self.map_at <= 1.0 {
            return;
        }
        self.map_dirty = false;
        self.map_anchor = self.player.pos;
        self.map_at = self.time as f32;
        let mut pois = Vec::new();
        // Places first and the quest last: the page draws them in this order.
        for zone in &nerd_world::zones::ZONES {
            pois.push(bridge::MapPoi {
                kind: "poi",
                x: zone.center.0,
                z: zone.center.1,
                label: zone.name,
            });
        }
        for tag in self.actors.label_anchors() {
            pois.push(bridge::MapPoi {
                kind: if tag.kind == 1 { "person" } else { "creature" },
                x: tag.pos.x,
                z: tag.pos.z,
                label: &tag.name,
            });
        }
        let player = (self.player.pos.x, self.player.pos.z);
        pois.retain(|poi| (poi.x - player.0).hypot(poi.z - player.1) <= MAP_RADIUS);
        let quest = self.quest_place();
        if let Some((pos, label)) = &quest {
            pois.push(bridge::MapPoi {
                kind: "quest",
                x: pos.x,
                z: pos.z,
                label,
            });
        }
        bridge::send_map(&mut self.ui, player, MAP_RADIUS as f32, &pois);
    }

    /// One offer's POI, id and position, for tests driving the loop.
    pub fn active_poi(&self) -> Option<(u32, DVec3)> {
        self.poi.as_ref().map(|poi| (poi.id, poi.pos))
    }

    /// The open encounter's extra marker (an explore destination), for tests.
    pub fn encounter_marker(&self) -> Option<(DVec3, f32)> {
        self.active.as_ref().and_then(|a| a.runtime.marker())
    }

    /// The kind of encounter currently offered or open.
    pub fn offered_kind(&self) -> Option<&'static str> {
        self.active
            .as_ref()
            .map(|a| a.encounter.kind.as_str())
            .or_else(|| self.offer.as_ref().map(|o| o.encounter.kind.as_str()))
    }

    /// True while an encounter is open.
    pub fn encounter_open(&self) -> bool {
        self.active.is_some()
    }

    /// The concept id of the most recent offer.
    pub fn last_offer_concept(&self) -> Option<String> {
        let cur = self.curriculum.as_ref()?;
        let index = cur.director.last_concept()?;
        cur.content.graph.concept(index).map(|c| c.id.clone())
    }

    /// Number of unlocked Eureka cards.
    pub fn unlocked_cards(&self) -> usize {
        self.curriculum
            .as_ref()
            .map_or(0, |cur| cur.notebook.unlocked_count())
    }

    /// Attempts recorded across the whole graph.
    pub fn attempts_total(&self) -> u32 {
        let Some(cur) = self.curriculum.as_ref() else {
            return 0;
        };
        (0..cur.content.graph.len())
            .map(|index| cur.director.model().attempts(index))
            .sum()
    }

    /// Offers the director has served.
    pub fn offers_served(&self) -> u64 {
        self.curriculum
            .as_ref()
            .map_or(0, |cur| cur.director.offers_made())
    }

    /// Move the player to `(x, z)` on the ground; a test hook for walking to a POI.
    pub fn teleport(&mut self, x: f64, z: f64) {
        if !(x.is_finite() && z.is_finite()) {
            return;
        }
        self.player = Player::new(x, z, self.player.heading, &self.world);
        self.camera.snap(self.player.pos, &self.world);
    }

    /// Doors, the echo of a room, and the creatures around.
    fn emit_near_sounds(&mut self, dt: f32, zone: u8, tod: f32) {
        /// Creatures are heard from this far, in metres.
        const CALL_RANGE: f64 = 32.0;
        /// Nobody walks further than this in a frame: a loaded save, not a door.
        const STRIDE: f64 = 4.0;
        let indoors = self.world.interior_at(self.player.pos);
        if indoors != self.indoors {
            self.indoors = indoors;
            let inside = f32::from(indoors);
            if self
                .heard_at
                .is_some_and(|at| self.flat_distance(at) < STRIDE)
            {
                self.packet.push_audio(7, inside, 0.0, 0.0);
            }
            self.packet
                .push_audio(3, f32::from(zone), tod * 24.0, inside);
        }
        self.heard_at = Some(self.player.pos);
        self.call_timer -= dt;
        if self.call_timer > 0.0 {
            return;
        }
        let near = self
            .actors
            .creatures()
            .map(|(species, pos)| (self.flat_distance(pos), species, pos))
            .filter(|(away, _, _)| *away < CALL_RANGE)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((away, species, pos)) = near else {
            self.call_timer = 2.0;
            return;
        };
        // Left or right of where the camera looks.
        let (sin, cos) = f64::from(self.camera.yaw).sin_cos();
        let (dx, dz) = (pos.x - self.player.pos.x, pos.z - self.player.pos.z);
        let pan = (dx * cos + dz * sin) / away.max(1.0);
        self.packet.push_audio(
            6,
            species as f32,
            (away / CALL_RANGE) as f32,
            pan.clamp(-1.0, 1.0) as f32,
        );
        self.call_timer = self.call_rng.range(9.0, 20.0);
    }

    fn emit_events(&mut self, dt: f32, atm: &Atmosphere) {
        if self.mode == Mode::Paused {
            return;
        }
        self.ambience_timer -= dt;
        if self.ambience_timer <= 0.0 {
            self.ambience_timer = 0.25;
            self.packet
                .push_audio(2, (atm.wind / 12.0).min(1.0), atm.snow, atm.rain);
        }
        self.music_timer -= dt;
        if self.music_timer <= 0.0 {
            self.music_timer = 2.0;
            let energy = (self.player.speed / 6.5).min(1.0) * 0.6 + 0.2;
            let tension = (atm.cloud * 0.5 + atm.fog_density * 20.0).min(1.0);
            self.packet.push_audio(4, energy, tension, atm.aurora);
        }
        let zone = self.world.zone_at(self.player.pos.x, self.player.pos.z);
        if zone != self.last_zone && self.mode == Mode::Playing {
            // The first zone of a game is where it starts, not a place reached.
            if self.last_zone != 255 {
                bridge::send_autosave(&mut self.ui);
            }
            self.last_zone = zone;
            self.packet
                .push_audio(3, zone as f32, atm.tod * 24.0, f32::from(self.indoors));
        }
        if self.mode == Mode::Playing {
            self.emit_near_sounds(dt, zone, atm.tod);
        }
        self.hud_timer -= dt;
        if self.hud_timer <= 0.0 {
            self.hud_timer = 0.1;
            let weather = self.sky.weather().name();
            let zone_name = ZONES[zone as usize % ZONES.len()];
            let height = self.world.height_at(self.player.pos.x, self.player.pos.z);
            let load = self.world.stats().coverage;
            let hud = bridge::Hud {
                mode: match self.mode {
                    Mode::Title => "title",
                    Mode::Playing => "playing",
                    Mode::Paused => "paused",
                },
                heading: self.player.heading,
                view: self.camera.yaw,
                zone: zone_name,
                hour: atm.tod * 24.0,
                weather,
                fps: self.fps,
                frame_ms: 1000.0 / self.fps.max(1.0),
                x: self.player.pos.x,
                y: height,
                z: self.player.pos.z,
                // Present only while the loading screen is up: the page ends it on the first frame without it.
                load: self.loading_screen_up().then_some(load),
            };
            bridge::send_hud(&mut self.ui, &hud);
        }
    }
}
