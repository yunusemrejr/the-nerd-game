# Architecture

The Nerd Game is a third-person 3D adventure on a winter research island. The whole thing is code: Rust, HTML, JavaScript, CSS. No models, textures, fonts, samples or third-party engines.

```
 native window (tao + wry, system webview)           any browser (dev, GitHub Pages demo)
              \                                         /
               loopback HTTP server (127.0.0.1:0, embedded assets)
                                  |
   web/  HTML + CSS + JS  ── input, HUD, dialogue, notebook, Margin overlay, WebGL2 executor
                                  |  raw C ABI, linear memory, no wasm-bindgen
   nerd_game.wasm (Rust)  ── world, meshes, culling, animation, physics, NPC nets, tutor net
   nerd_audio.wasm (Rust) ── DSP in an AudioWorklet (fallback: scheduled AudioBuffers)
```

Rust decides everything that is simulated or drawn. JS only (1) executes the draw list with WebGL2, (2) shows HTML/CSS UI, (3) forwards input, (4) moves bytes between wasm and the audio device.

## Repo map and ownership

One owner per file at a time. When several contributors work in one checkout, owners are listed in the local `.coord/LANES.md` (git ignores it); read it before you edit.

| Path | Purpose |
| --- | --- |
| `crates/nerd-math` | Vec2/3/4, Mat4, Quat, PCG rng, hashing, value/simplex/worley/fbm noise, easing, AABB, frustum. No deps. |
| `crates/nerd-json` | Minimal JSON parser and writer (no serde). No deps. |
| `crates/nerd-gfx` | `Vertex`, `Instance`, `MeshData`, `MeshBuilder` (box, cylinder, cone, icosphere, extrude, faceted normals, colour jitter, AO bake), `RenderSink`, packet structs. |
| `crates/nerd-world` | Terrain, biomes and zones, chunk streaming and meshing, props, buildings, interiors, collision queries, weather and time of day. |
| `crates/nerd-actors` | Character kit (Yunoko and NPCs), creature kit, procedural animation. |
| `crates/nerd-brain` | MLP and GRU nets, NPC steering and speech nets, neuroevolution, grammar realiser. |
| `crates/nerd-tutor` | Concept graph, knowledge tracing, tutor policy net, encounter scheduler, Eureka unlocks. |
| `crates/nerd-margin` | Stroke fitting (line, parabola, circle, sine, exponential), 2D physics sandbox, puzzle generators. |
| `crates/nerd-audio` | DSP blocks, synths, soundscape and music generators. |
| `crates/nerd-train` | std-only trainer binaries that write weight blobs into `crates/*/models/`. |
| `crates/nerd-game` | Glue (rlib, native-testable): state machine, player controller, camera, interaction, event bridge. |
| `crates/nerd-wasm` | cdylib, thin C ABI over `nerd-game`. |
| `crates/nerd-audio-wasm` | cdylib, thin C ABI over `nerd-audio`. |
| `crates/nerd-shell` | Native app: tao + wry + loopback server. Bin name `the-nerd-game`. |
| `web/` | `index.html`, `css/`, `js/loader.js`, `js/gl/` (renderer, shaders), `js/ui/`, `js/audio/`. |
| `content/` | JSON data: concepts, Eureka cards, encounters, dialogue grammar. |
| `tools/` | Node scripts: `build-web.mjs`, `serve.mjs`, `gen-assets.mjs`, `shot.mjs`. |
| `docs/` | This file, `DESIGN.md`, `CONTENT.md`, `ABI.md`, `BRIDGE.md`. |

Dependency direction: math, json → gfx → world, actors, margin → game → wasm. brain and tutor depend on math and json only. Core crates have zero third-party dependencies (fast builds, small wasm). Only `nerd-shell` and CI may pull crates (tao, wry).

## Commands

```
node tools/build-web.mjs          # cargo build wasm (release) + copy to web/dist + hash names
node tools/serve.mjs [port]       # static server for web/ on 127.0.0.1 (default 5173)
cargo test -p <crate>             # every pure crate must be testable natively
cargo run -p nerd-shell --release # native window (needs web/dist built first)
```

Parallel agents: always `CARGO_TARGET_DIR=$HOME/.cache/nerdgame-target/<your-lane>` and `nice -n 10`. The machine is shared and busy. Never run two heavy builds at once from one lane.

## Units and coordinates

- Metres, seconds, radians. Y up, right-handed. Chunk = 32 m x 32 m, chunk coords `(cx, cz): i32`.
- CPU positions are f64 (`x`, `z`) plus f32 height; rendering is camera-relative so distance from the origin never costs precision. The world is unbounded: terrain and zones are pure functions of `(seed, x, z)`.
- Determinism: everything procedural derives from a 64-bit seed with PCG; same seed, same world, bit for bit, native and wasm.

## Vertex, instance, materials

```rust
#[repr(C)] pub struct Vertex { pub pos: [f32; 3], pub nrm: [i8; 4], /* xyz snorm, w = material id */ pub col: [u8; 4] /* rgb, a = emissive 0..255 */ } // 20 bytes
#[repr(C)] pub struct Instance { pub m: [f32; 12], /* column-major 3x4 */ pub tint: [u8; 4], pub params: [f32; 3] }                                // 64 bytes
```

Material ids (one uber-shader switches on them): 0 matte facet, 1 snow (sparkle), 2 ice (gloss, translucency), 3 metal, 4 emissive glass (windows, screens), 5 foliage (wind sway), 6 cloth, 7 skin, 8 water, 9 ink line (flat dark), 10 grid-lit (graph grid glow, used by the Margin), 11 fur, 12 stone.

Look: flat-shaded triangles, per-face colour jitter, baked AO in vertex colour, no textures. Ink contours by inverted hull on characters, creatures and key props. A faint graph grid lies under the snow and lights up where the Margin is active.

## Render contract

`nerd-gfx::RenderSink` is the only thing world and actor code sees:

```rust
pub struct MeshKey(pub u32);
pub struct PassMask(pub u8); // SHADOW=1, MAIN=2, OUTLINE=4, TRANSPARENT=8
pub trait RenderSink {
    fn upload_mesh(&mut self, key: MeshKey, mesh: MeshData);          // static; JS uploads under a per-frame byte budget
    fn drop_mesh(&mut self, key: MeshKey);
    fn draw(&mut self, key: MeshKey, pass: PassMask, instances: &[Instance]);
}
```

`nerd-game` implements the sink by writing a frame packet into wasm linear memory; JS reads it and issues GL calls. Passes: shadow map (one directional, 2048, PCF, follows the player) → main (MSAA or FXAA) → sky and aurora → GPU weather particles (snow, rain, driven by vertex-shader maths, zero CPU) → half-res bloom → tone map, grade, vignette, light grain. Dynamic resolution keeps 60 fps.

Budgets (hard): <= 500k visible triangles, <= 300 draw calls, <= 4 ms Rust per frame on average (chunk generation time-sliced under 1.5 ms), mesh uploads <= 1.5 MB per frame, wasm memory <= 256 MB, JS heap steady (no per-frame allocations). Audio render <= 25% of a render quantum. Measure p99 frame time, not just the average.

## Wasm ABI (owner: lane core; details in docs/ABI.md)

Exports of `nerd_game.wasm`, all `extern "C"`, no panics across the boundary (`panic = "abort"` plus a logged message):

```
nerd_init(seed_lo, seed_hi, quality) -> u32        nerd_resize(w, h, dpr_milli)
nerd_frame(now_ms: f64, dt_ms: f32)                nerd_input(kind, a, b, c)       // per event
nerd_packet_ptr() -> u32                           nerd_mesh_ack(key)
nerd_alloc(len) -> u32   nerd_dealloc(ptr, len)
nerd_ui_poll() -> u32 (len of next outbound JSON message or 0)   nerd_ui_msg_ptr() -> u32
nerd_ui_send(ptr, len)                              // JSON command from UI
nerd_save_ptr() / nerd_save_load(ptr, len)          // save game blob (localStorage / file)
```

The packet is a header of u32 words with offsets and counts for: frame uniforms (matrices, sun, sky, fog, weather, time), mesh ops (create/destroy with vertex and index pointers), draw commands (mesh key, pass mask, instance pointer and count), world-anchored labels (NPC name, speech bubble anchor, prompt anchors as world positions; JS projects them with the view-projection), and debug stats. JS re-creates typed-array views whenever `memory.buffer` changes.

Audio: `nerd_audio.wasm` exposes `audio_init(sample_rate)`, `audio_event(kind, a, b, c)`, `audio_render(out_ptr, frames)` (stereo interleaved f32). The game module emits audio events (footstep surface and speed, weather mix, zone, music mood, UI sounds, creature calls); JS forwards them to the worklet port.

## UI bridge (JSON, v0; owners: lane ui + lane core; final text in docs/BRIDGE.md)

Rust → JS messages `{"t": "...", ...}`: `hud` (pos, heading, zone, hour, weather, fps hint), `prompt` (id, verb, label | null), `dialogue` (npc, name, role, lines[], choices[]), `quest` (title, steps[], current), `notebook` (eureka id unlocked), `margin` (open, puzzle spec, closed), `toast`, `settings`, `saved`, `error`.
JS → Rust commands `{"c": "...", ...}`: `choose`, `interact`, `margin_stroke` (points), `margin_submit`, `margin_clear`, `setting`, `pause`, `resume`, `save`, `load`, `new_game`.

The UI must run alone against `web/js/ui/mock-bridge.js`, which speaks the same JSON, so UI work never waits on Rust.

## The Margin (core mechanic)

Yunoko's notebook is his only tool. At a worksite the camera tilts over a gridded patch of snow; the player sketches with the mouse. `nerd-margin` fits the stroke to the nearest of line, parabola, circle, sine, exponential (least squares, forgiving), shows the fitted curve in red ink with its equation, and the 2D sandbox turns it into a ramp, a trajectory, an orbit, a wave. Pen colours carry meaning: blue = given by the world, red = yours, green = verified, yellow highlighter = hint. Creatures and lab systems follow a law; matching the law solves the encounter. Fallback input: drag curve handles.

## NPC and tutor networks

Pure Rust f32 nets, no allocation per step, fixed-size arrays, 10 to 20 Hz.

- Steering net per NPC: inputs (goal direction, distance, whisker ranges, velocity, personality, need, time of day, player proximity) → turn, speed, interact intent, speak intent. A shared base brain is trained offline by neuroevolution (`nerd-train`); each NPC gets personality-perturbed weights and slow online adaptation.
- Speech: a policy net chooses dialogue act, topic and tone from context and the player's mastery; a compositional grammar produces candidate sentences; the net ranks candidates and samples with temperature. Local, deterministic given the seed, no model download.
- Tutor net: concept embeddings + player state (mastery per concept via Bayesian knowledge tracing, forgetting curve, frustration, time since last success, location) → expected learning gain per candidate encounter; softmax with temperature and exploration so order is genuinely varied; online policy-gradient update from outcomes; prior trained offline on simulated learners. It never shows a quiz: it chooses which creature, device or person the world offers next.

## Infinite and endless parts

1. The Floe Sea beyond the coast: unbounded procedural ice floes, outposts and wrecks, generated per chunk from the seed.
2. The Archive: an endless cave library under the island (chunked 3D maze of halls, each hall a generated number-theory or algorithm puzzle; "Hilbert's Hotel" is its first room).
3. The curriculum: concepts x parameters x encounter kinds x dialogue grammar give an effectively unbounded stream.

## Interiors

Buildings are real geometry in the same world: a door opens into a shell with furniture and people. When the player is inside, roof and upper walls dissolve (dithered alpha) and the camera is pulled in. No loading screens.

## Testing

Pure crates: `cargo test`. Determinism tests (same seed, same hash). Budget tests (benchmarks printed, not asserted on shared hardware). Browser: `tools/shot.mjs` drives headless Chrome with `--use-gl=angle --use-angle=gl --enable-gpu --ignore-gpu-blocklist` for screenshots and frame-time capture. Native shell: launch, wait for the first frame message, exit.

## Rules for every contributor

- Zero third-party deps in core crates. `unsafe` only in `nerd-wasm`, `nerd-audio-wasm`, `nerd-shell`.
- No new asset files: art, fonts, sounds and icons are generated by code.
- English only in the game. Content must be correct; advanced topics are explained from intuition first, then the exact statement.
- No change logs in docs. Git history is the log.
