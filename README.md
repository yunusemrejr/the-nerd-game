<p align="center">
  <img src="assets/banner.png" alt="The Nerd Game: a winter research island, a notebook and a red parabola" width="100%">
</p>

<h1 align="center">The Nerd Game</h1>

<p align="center">
  <b>A winter island where the math, physics and computer science are the terrain.</b><br>
  Free and open source. Rust + WebAssembly + WebGL2. Every shape, sound and letter is made by code.
</p>

<p align="center">
  <a href="https://yunusemrejr.github.io/the-nerd-game/"><b>Play in your browser</b></a> ·
  <a href="https://github.com/yunusemrejr/the-nerd-game/releases">Desktop downloads</a> ·
  <a href="docs/ARCHITECTURE.md">Architecture</a> ·
  <a href="CONTRIBUTING.md">Contribute</a>
</p>

<p align="center">
  <a href="https://github.com/yunusemrejr/the-nerd-game/actions/workflows/ci.yml"><img src="https://github.com/yunusemrejr/the-nerd-game/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2457E6" alt="MIT license"></a>
</p>

![Title screen: a snowy island at dusk, the title drawn in code with a red parabola](assets/screenshots/title.png)

## The idea

You are **Yunoko Vurogu**, a half Turkish, half Japanese student in round glasses, a baseball cap and a grey coat, arriving by ferry at **Kelvin Island**. It is winter here all year: snow, sleet and rain over a research station of labs, a greenhouse, an observatory and a reserve of animals that move like simple laws.

Your notebook is the **Margin**. Sketch a line, parabola, circle, sine wave or exponential over the snow and it becomes real physics for a while: a bridge, an arc over a gap, an orbit, a wave that cancels another. Every puzzle is a function, every solved puzzle opens a **Eureka card** that explains the idea from intuition first and the exact statement second.

There is no lecture screen and no "formula again". The island asks, you sketch, and the notebook fills up.

![Yunoko on the island with the compass, quest card and controls visible](assets/screenshots/playing.png)

## What you learn

**194 concepts** (66 math, 64 physics, 64 computer science) on a ten-tier ladder, each with its own Eureka card and at least one encounter, 261 encounters in all.

| Tier | Examples, named the way the game names them |
| --- | --- |
| 0 | Speed is distance per time · Position: where something is · Waves carry a pattern, not water |
| 2 | A thrown thing draws an arc · Push harder, accelerate more · Friction eats motion |
| 5 | Standing waves stay in place · A curved lens bends light to a focus · Heat spreads and does not gather |
| 7 | Fast clocks run slow · A moving charge feels a sideways push · Signing with a private key |
| 9 | You cannot know both exactly · Every symmetry keeps something · Kolmogorov complexity |

Encounters come in six kinds: sketching on the Margin, tuning a device in a lab, talking to someone who needs a hand, taming a creature by matching its law, exploring a place, and discovering something by chance.

![The Margin: a verified parabola clearing an obstacle](assets/screenshots/margin.png)

*A solved arc in the Margin, captured from the running game: the green curve is the verified path, the dotted line the projectile's run.*

## Small neural nets, all local

Nothing in the game calls a server. Three small networks are trained offline by a dependency-free Rust trainer ([`nerd-train`](crates/nerd-train)), checked in as a few kilobytes of weights, and run inside the game's own frame loop.

| Net | Size | Job | Cost |
| --- | --- | --- | --- |
| Curriculum | 1,190 bytes, 16 → 16 → 1 | Picks the next concept from your mastery, hints used, forgetting, field balance and where you are on the island. Never the same thing twice in a row, never a field starved. | about 44 µs per offer |
| Steering | 1,419 bytes | Moves the cast around their homes: goal, five whiskers, personality, time of day, how close you are. Collisions are resolved against the real world each step. | about 14 µs per step for 64 agents |
| Speech | 2,754 + 326 bytes | Chooses what a character says: act, topic and tone, then ranks candidate lines. | microseconds |

The curriculum net drives the offers you see ([`net_selector.rs`](crates/nerd-game/src/net_selector.rs)); the rule-based selector stays as a fallback if the weights ever fail to load. The steering net walks the eight people of the cast ([`crowd_adapter.rs`](crates/nerd-game/src/crowd_adapter.rs)), and the speech nets choose the lines they say, in conversation and as the short remarks you see above their heads.

## Made entirely in code

No image, font, model or sound file ships with the game. The island is generated geometry. The title typeface is an SVG glyph grid. Wind, footsteps, music and interface sounds come from a Rust synthesiser in an AudioWorklet. The banner and icons come from [`tools/gen-assets.mjs`](tools/gen-assets.mjs). The only third-party code is the native window (`tao` and `wry`) in the desktop shell.

## Fast by construction

Rust owns the world, the game loop, the networks and the audio. JavaScript only draws the packet Rust hands it and runs the interface.

| Measure | Result | How it was taken |
| --- | --- | --- |
| Rust frame cost | about 3 to 4 ms mean, p99 under 7 ms (budget 4 ms) | `node tools/wasm-smoke.mjs`, 600 frames; it moves with whatever else the laptop is doing |
| Per frame | about 35,000 triangles, 168 draw calls, 121 chunks | same run |
| Frame pacing | 300 frames at 59.8 fps, p99 16.8 ms | `node tools/bench.mjs`, headless Chrome on an AMD Renoir iGPU |
| Size | game 1.41 MB, audio 129 KB (WebAssembly) | `node tools/build-web.mjs` |

The budgets are in [ARCHITECTURE.md](docs/ARCHITECTURE.md#render-contract): 500,000 triangles, 300 draw calls and 4 ms of Rust per frame.

The world is generated per chunk from a seed. The Floe Sea beyond the coast has no edge, and a test walks the player 250 km out and checks that every frame stays valid.

## Play

**In a browser**: <https://yunusemrejr.github.io/the-nerd-game/> (any browser with WebGL2).

**One command on Linux and macOS** (Rust from [rustup.rs](https://rustup.rs) and Node.js 22 or newer):

```sh
./run.sh              # builds everything, then opens the game in its own small window
./run.sh --browser    # the same build, served at http://127.0.0.1:5173 and opened in your browser
```

The script adds the WebAssembly target for you. On Linux it needs the WebKitGTK 4.1 and GTK 3 development packages for the window (see [CONTRIBUTING.md](CONTRIBUTING.md)) and starts in the browser if they are missing.

**Step by step** (stable Rust, the `wasm32-unknown-unknown` target and Node.js 22 or newer):

```sh
rustup target add wasm32-unknown-unknown
node tools/build-web.mjs      # builds the two wasm modules into web/dist
node tools/serve.mjs          # http://127.0.0.1:5173
```

**Desktop window** (a small native window, no browser needed):

```sh
node tools/build-web.mjs
cargo run -p nerd-shell --release
```

Linux needs WebKitGTK 4.1 and the GTK development packages (see [CONTRIBUTING.md](CONTRIBUTING.md)).

| Key | Action |
| --- | --- |
| W A S D | Move (Shift to run, Space to jump) |
| Mouse or arrow keys | Look |
| E | Talk, use, sketch |
| N | Notebook and Eureka cards |
| Q | Quest card |
| Esc | Pause, settings, save and load |
| F3 | Frame statistics |

On a phone or tablet, the left thumb walks (push to the rim to run), a drag on the right looks around, and buttons jump, open the notebook and pause. A gamepad moves and looks with the sticks; A runs, B jumps, X interacts, Y opens the notebook, Back folds the quest card and Start pauses.

## Platforms

| Platform | Architectures | State |
| --- | --- | --- |
| Linux | x86-64, ARM64 | CI builds and tests the shell on Ubuntu; the x86-64 shell was started and checked on a virtual display |
| Windows | x86-64, ARM64 (optional) | CI builds and tests the shell on Windows |
| macOS | Intel, Apple silicon | CI builds and tests the shell on macOS |

Tagged releases build all six targets ([release workflow](.github/workflows/release.yml)). The browser build has been played from the title screen through the first Margin sketches by an automated headless-Chrome run (`node tools/playthrough.mjs`); no person has played the desktop builds on Windows or macOS yet, and they are checked by CI only.

## How it fits together

```text
Desktop shell (tao + wry, loopback server)  or  any browser
  └─ HTML / CSS / JS: interface, input, WebGL2 draw executor
       ↕ input, UI messages, draw packets (a small C ABI, docs/ABI.md)
     nerd-game (WebAssembly): world, director, encounters, notebook, networks
       └─ audio events → AudioWorklet → nerd-audio (WebAssembly)
```

| Crate | What it holds |
| --- | --- |
| [`nerd-game`](crates/nerd-game) | The loop: director, encounters, notebook, UI bridge, render packet |
| [`nerd-world`](crates/nerd-world) | Island geography, terrain, chunk streaming, buildings |
| [`nerd-actors`](crates/nerd-actors) | Yunoko, the cast and the creatures: models and animation |
| [`nerd-margin`](crates/nerd-margin) | Sketch fitting and the 16 physics goals |
| [`nerd-brain`](crates/nerd-brain), [`nerd-tutor`](crates/nerd-tutor), [`nerd-train`](crates/nerd-train) | Networks, the learner model and the offline trainer |
| [`nerd-audio`](crates/nerd-audio), [`nerd-audio-wasm`](crates/nerd-audio-wasm) | The synthesiser and its WebAssembly wrapper |
| [`nerd-gfx`](crates/nerd-gfx), [`nerd-math`](crates/nerd-math), [`nerd-json`](crates/nerd-json) | Meshes and draw lists, vectors and noise, a small JSON reader |
| [`nerd-wasm`](crates/nerd-wasm), [`nerd-shell`](crates/nerd-shell) | The WebAssembly entry points and the desktop window |

Core crates have no third-party dependencies, and `unsafe` is confined to the WebAssembly entry points and the shell. Start with [ARCHITECTURE](docs/ARCHITECTURE.md), then [WORLD](docs/WORLD.md), [DESIGN](docs/DESIGN.md) and [CONTENT](docs/CONTENT.md).

## Status

An early playable slice. You start at Landing Cove, a short walk teaches the controls, and the first sketches (a straight line, then an arc) are played in the Margin; the cast walks and talks around the cove, the notebook fills with Eureka cards, the curriculum net chooses what the island asks next, and three save slots plus an autosave keep your place and everything you have learned. The wider island, the interiors, the music and most of the 261 encounters have content but have not been played through yet; the [gameplay plan](docs/GAMEPLAY.md) and [goal registry](docs/GOALS.md) describe where it is going.

## Contributing

Issues and pull requests are welcome: [CONTRIBUTING.md](CONTRIBUTING.md) covers setup and checks, the [code of conduct](CODE_OF_CONDUCT.md) the community rules and the [security policy](SECURITY.md) how to report a vulnerability.

## License

[MIT](LICENSE). All code was written with AI assistance.
