![The Nerd Game banner](assets/banner.png)

# The Nerd Game

A free, open-source 3D adventure where student Yunoko sketches the mathematics, physics and computer science hidden in a winter research island.

![Title screen over the snowy island](assets/screenshots/title.png)

## What you do

Wander Kelvin Island, meet a problem in the world and sketch a solution on the Margin, your field notebook. A successful encounter opens a Eureka card and adds it to the notebook. The planned tutor uses a small trained network to choose the order of concepts; the current director uses a rule-based selector. This loop is being built out; see [Status](#status) for its current state.

![Yunoko on the island with the compass, quest and controls visible](assets/screenshots/playing.png)

The Margin can fit lines, parabolas, circles, sine waves and exponentials.

![Margin UI gallery showing a verified parabola clearing an obstacle](assets/screenshots/margin.png)

*The Margin image is from the UI gallery, not a live encounter.*

## Play

Install stable Rust, the `wasm32-unknown-unknown` target and Node.js 22. From the repository root:

```sh
rustup target add wasm32-unknown-unknown
node tools/build-web.mjs
node tools/serve.mjs
```

Open <http://127.0.0.1:5173> in a browser with WebGL2. For the native window, build the web bundle first, then run:

```sh
cargo run -p nerd-shell --release
```

Linux builds of the native shell need WebKitGTK 4.1 and GTK development packages; see [Contributing](CONTRIBUTING.md).

## How it works

```text
Browser or native shell (tao + wry, loopback server)
  └─ HTML/CSS/JS UI + WebGL2 executor
       ↕ input, UI messages and draw packets
     Rust game WebAssembly: world, game state, tutor, Margin
       └─ audio events → AudioWorklet → Rust audio WebAssembly
```

Rust produces the game state and render packets; JavaScript runs the WebGL2 draw commands, presents the interface and forwards input. Audio is generated in Rust. See [Architecture](docs/ARCHITECTURE.md) for the interfaces and budgets.

## In the repository

- A winter island and a third-person player, with generated geometry and weather.
- Margin curve fitting and physics puzzle code in [`nerd-margin`](crates/nerd-margin).
- A concept graph, Eureka cards and encounters in [`content/`](content/). The content validator currently counts 194 concepts, 194 cards and 261 encounters; these are content records, not a count of finished playable encounters.
- Small local networks for steering, speech and tutoring in [`nerd-brain`](crates/nerd-brain) and [`nerd-tutor`](crates/nerd-tutor), with training code in [`nerd-train`](crates/nerd-train). The checked-in weight files are 1,419 bytes for steering, 2,754 and 326 bytes for speech policy and ranking, and 1,190 bytes for the curriculum policy. These weights are not yet loaded in gameplay.
- Generated art and sound; no third-party art, font or sound assets.

## Status

This is an early playable slice, not a finished game. The island, player movement and interface can be explored; encounter integration, the full teaching loop and the wider world are still in progress. Encounter coverage remains incomplete. The Margin screenshot above is a gallery demonstration. The [gameplay plan](docs/GAMEPLAY.md) and [goal registry](docs/GOALS.md) describe intended behavior, not a guarantee that every encounter works in play.

The performance target is 60 frames per second on an AMD Renoir integrated GPU under load. The [render budget](docs/ARCHITECTURE.md#render-contract) sets limits of 500,000 visible triangles, 300 draw calls and 4 ms average Rust work per frame; these are targets, not benchmark results.

## Platforms

The release workflow is configured to build the targets below. A configured build is not a tested release; only Linux has been run by hand so far.

| Platform | Release workflow targets |
| --- | --- |
| Linux | x86-64, ARM64 |
| Windows | x86-64, ARM64 (optional) |
| macOS | Intel, Apple silicon |

See the [CI](.github/workflows/ci.yml) and [release workflow](.github/workflows/release.yml) for the actual build matrix.

## Contributing

See [Contributing](CONTRIBUTING.md) for setup and checks, the [code of conduct](CODE_OF_CONDUCT.md) for community expectations and the [security policy](SECURITY.md) for vulnerability reports. The [world](docs/WORLD.md), [design](docs/DESIGN.md) and [content](docs/CONTENT.md) documents explain the project's direction.

## License and credits

[MIT](LICENSE). All code was written with AI assistance.
