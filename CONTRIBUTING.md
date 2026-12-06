# Contributing

Thanks for helping. The game is built entirely in code: Rust (simulation, rendering logic, neural nets, audio DSP) compiled to WebAssembly, a WebGL2 executor and UI in plain HTML, CSS and JavaScript, and a small native shell. No third-party art, fonts, sounds or music; if the game needs a picture or a sound, write the code that makes it.

## Set up

You need Rust (stable) with the `wasm32-unknown-unknown` target and Node 22.

```
rustup target add wasm32-unknown-unknown
node tools/build-web.mjs        # builds the wasm modules into web/dist
node tools/serve.mjs            # http://127.0.0.1:5173
cargo run -p nerd-shell --release   # the native window
```

On Linux the native window needs the WebKitGTK 4.1 development packages (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libsoup-3.0-dev`).

## Before you open a pull request

- `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `node tools/check-content.mjs` when you touch `content/`
- Core crates (`nerd-*` except `nerd-shell`) have zero third-party dependencies. `unsafe` is allowed only in `nerd-wasm`, `nerd-audio-wasm` and `nerd-shell`.
- Teaching content must be correct. Explain from intuition first, then the exact statement; see `docs/CONTENT.md`.
- A visible change comes with a screenshot at phone and desktop width.

The architecture is in `docs/ARCHITECTURE.md`; start there.
