# ABI between `nerd_game.wasm` and the JS side (v1, authoritative)

Both sides implement exactly this. A change needs a line in `.coord/CHAT.md` first and an edit here by the lane owner (core). All integers are little-endian; offsets are byte addresses in wasm linear memory; "word" = 4 bytes. JS must re-create typed-array views whenever `memory.buffer` changes identity (memory growth detaches old views).

## Exports of `nerd_game.wasm` (all `extern "C"`, no unwinding: `panic = "abort"`, a panic hook writes a message to the UI queue as `{"t":"error"}` first)

| Export | Signature | Meaning |
| --- | --- | --- |
| `nerd_init` | `(seed_lo: u32, seed_hi: u32, quality: u32) -> u32` | 0 = ok. quality 0 auto, 1 low, 2 medium, 3 high |
| `nerd_resize` | `(w: u32, h: u32, dpr_milli: u32)` | framebuffer size in device pixels |
| `nerd_input` | `(kind: u32, a: f32, b: f32, c: f32)` | see Input |
| `nerd_frame` | `(now_ms: f64, dt_ms: f32)` | simulate one step and rebuild the packet |
| `nerd_packet_ptr` | `() -> u32` | address of the header; valid until the next `nerd_frame` |
| `nerd_mesh_ack` | `(key: u32)` | JS has copied that mesh into GL; Rust may free its staging bytes |
| `nerd_alloc` / `nerd_dealloc` | `(len: u32) -> u32` / `(ptr: u32, len: u32)` | scratch memory for JS to pass strings |
| `nerd_ui_poll` | `() -> u32` | length in bytes of the next outbound UI JSON message, 0 if none; the bytes are at `nerd_ui_msg_ptr()` until the next poll |
| `nerd_ui_msg_ptr` | `() -> u32` | |
| `nerd_ui_send` | `(ptr: u32, len: u32)` | inbound UI command (JSON, UTF-8) |
| `nerd_save_ptr` / `nerd_save_len` / `nerd_save_load` | `() -> u32` / `() -> u32` / `(ptr: u32, len: u32) -> u32` | opaque save blob (JSON) |
| `memory` | exported | |

## Packet header (u32 words at `nerd_packet_ptr()`)

| Word | Name | Meaning |
| --- | --- | --- |
| 0 | magic | `0x4452454E` (`NERD` little-endian) |
| 1 | version | 1 |
| 2 | frame | frame counter |
| 3 | flags | bit0 render enabled, bit1 loading, bit2 paused, bit3 interior (roof dissolve active) |
| 4 | uniforms_ptr | f32 array, `uniforms_len` floats |
| 5 | uniforms_len | 112 |
| 6 | mesh_ops_ptr | `MeshOp` records, 12 words each |
| 7 | mesh_ops_count | |
| 8 | draws_ptr | `DrawCmd` records, 8 words each, already sorted: SHADOW draws first, then MAIN opaque, OUTLINE, TRANSPARENT |
| 9 | draws_count | |
| 10 | inst_ptr | `Instance` arena (64 bytes each) for the whole frame |
| 11 | inst_count | |
| 12 | labels_ptr | `Label` records, 8 words each |
| 13 | labels_count | |
| 14 | stats_ptr | f32 array, 16 floats (see Stats) |
| 15 | stats_len | 16 |
| 16 | audio_ptr | `AudioEvent` records, 4 words each |
| 17 | audio_count | |

## FrameUniforms (f32 index ranges inside `uniforms_ptr`)

| Range | Content |
| --- | --- |
| 0..16 | viewProj (column-major; camera-relative, i.e. the view matrix carries rotation only) |
| 16..32 | view |
| 32..48 | proj |
| 48..64 | lightViewProj (shadow map, camera-relative) |
| 64..68 | shadow params: map size, bias, normal bias, strength |
| 68..72 | sunDir xyz (towards the sun, normalised), w = sun intensity |
| 72..76 | sunColor rgb, w = ambient intensity |
| 76..80 | skyTop rgb, w = time of day in [0,1) (0.5 = noon) |
| 80..84 | skyHorizon rgb, w = aurora strength |
| 84..88 | fogColor rgb, w = fog density |
| 88..92 | weather: snow amount, rain amount, wind speed, wind angle (rad) |
| 92..96 | time seconds, dt seconds, resolution scale, dpr |
| 96..100 | margin patch: centre x, centre z (camera-relative), radius, strength (graph-grid glow; 0 = off) |
| 100..104 | player camera-relative position xyz, w = footprint strength |
| 104..108 | screen: width, height, near, far |
| 108..112 | reserved (zero) |

## MeshOp (12 words)

`op` (1 create, 2 destroy), `key`, `indexed` (0/1), `vptr`, `vbytes`, `iptr`, `icount` (u32 indices), `vcount`, `pad x4`.
Vertices are `Vertex` (20 bytes, see ARCHITECTURE.md). JS processes ops in order under its upload budget (default 1.5 MB per frame); creates it did not reach stay pending and Rust lists them again next frame until `nerd_mesh_ack(key)`. A destroy op is listed once.

## DrawCmd (8 words)

`key`, `pass_mask` (SHADOW=1, MAIN=2, OUTLINE=4, TRANSPARENT=8), `first_instance`, `instance_count`, `flags` (bit0 inverted-hull outline: cull front faces and push vertices along their normal by `param` metres; bit1 double sided; bit2 dither-fade by `Instance.params[0]` in 0..1; bit3 no shadow cast), `param` (f32), `pad x2`.

## Label (8 words)

`id`, `kind` (see below), `x`, `y`, `z` (f32, camera-relative world metres), `text_ptr`, `text_len` (UTF-8), `aux` (f32, meaning per kind, see below). JS projects with viewProj and passes `[{id, kind, x, y, depth, text, aux}]` (screen px, only visible ones) to the UI each frame.

Kinds:

| Kind | Meaning | `aux` |
| --- | --- | --- |
| 0 | reserved, never emit | - |
| 1 | name tag | 0 |
| 2 | dialogue anchor: where the open conversation's speech bubble points | 0 |
| 3 | interaction prompt | 0 |
| 4 | quest marker: over the offer, or over the place an open encounter points to | distance from the player in metres |
| 5 | creature tag | 0 |
| 6 | ambient speech chip: a short spoken line above a speaker | display strength in 0..1: 0 hidden, 1 fully shown |

Kinds 1 and 5 are listed within 14 m of the player, with the same `id` for the same actor on every frame.

Kind 6 renders as a white paper chip above `(x, y, z)`, at most 12 at once. The core lists the label while the line should be visible and sets `aux`; after the label stops being listed, the UI dissolves it over 3 s (within the intended 2.5-4 s range) before removing it. With the player's reduce-motion setting or the system `prefers-reduced-motion`, the chip appears and disappears without the fade. Lines are plain text; keep them short enough to read in one glance (about 60 characters). The UI holds no speech state: a line that ends and starts again with the same `id` restarts the chip.

## Stats (16 floats)

0 cpu ms frame, 1 sim ms, 2 mesh ms, 3 chunks loaded, 4 triangles, 5 draw calls, 6 instances, 7 pending mesh uploads, 8 bytes staged, 9 npc count, 10 brain ms, 11 tutor ms, 12 wasm memory MB, 13 world x, 14 world z, 15 reserved.

## AudioEvent (4 words)

`kind` (u32), `a`, `b`, `c` (f32). Kinds: 1 footstep (surface id, speed, pan), 2 ambience mix (wind, snow, rain), 3 zone change (zone id, hour, indoor 0/1), 4 music mood (energy, tension, wonder), 5 ui sound (id), 6 creature call (species: 0 Sine-hare, 1 Orbit-fox, 2 Pendulum-elk, 3 Bounce-boar; distance 0 to 1 of earshot; pan), 7 door (open/close, material), 8 margin ink (pressure, speed), 9 eureka (tier), 10 thunder (distance). JS forwards unchanged to the audio worklet.

## Input (`nerd_input(kind, a, b, c)`)

1 key down (`a` = code id), 2 key up, 3 mouse move delta (`a` = dx, `b` = dy, CSS px), 4 mouse button (`a` = button, `b` = 1 down / 0 up), 5 wheel (`a` = dy), 6 pointer absolute (`a` = x, `b` = y in CSS px of the canvas, for the Margin), 7 gamepad axis (`a` = axis, `b` = value), 8 gamepad button (`a` = index, `b` = 0/1), 9 focus lost (release all), 10 pointer lock state (`a` = 0/1).
Key code ids: 1 W, 2 A, 3 S, 4 D, 5 Shift, 6 Space, 7 E, 8 Q, 9 M, 10 Esc, 11 Tab, 12 F3, 13 Up, 14 Down, 15 Left, 16 Right, 17 Enter, 18 Ctrl, 19 R, 20 F, 21 Z, 22 digit 1, 23 digit 2, 24 digit 3, 25 digit 4, 26 C, 27 N, 28 I. JS maps `KeyboardEvent.code`.

## JS loader rules

`WebAssembly.instantiateStreaming` with fallback to `fetch` + `instantiate` on any error (custom MIME, Safari/WebKit quirks). Cache-bust by content hash in the file name (`nerd_game.<hash>.wasm`, listed in `web/dist/manifest.json`). Fail loudly: if wasm, WebGL2 or a shader fails, show an error panel with the reason.

## Audio module

`nerd_audio.wasm` exports `audio_init(sample_rate: f32)`, `audio_event(kind: u32, a: f32, b: f32, c: f32)`, `audio_out_ptr() -> u32`, `audio_render(frames: u32)` (stereo, interleaved f32 at `audio_out_ptr`), `audio_set_seed(lo: u32, hi: u32)`. Owner: audio lane. The same event kinds as above.
