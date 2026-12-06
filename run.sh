#!/usr/bin/env bash
# Builds and starts The Nerd Game on Linux or macOS with one command.
#
#   ./run.sh                 build, then open the game in its own small window
#   ./run.sh --browser       build, then serve it on http://127.0.0.1:5173 and open your browser
#   ./run.sh --browser --port 8080
#   ./run.sh --help
#
# Needs: Rust (https://rustup.rs) and Node.js 22 or newer. On Linux the window also needs the
# WebKitGTK 4.1 and GTK 3 development packages; without them the script falls back to the browser.
# Any other argument is passed to the game window (for example --selftest).
set -euo pipefail

cd "$(dirname "$0")"

mode=native
port=5173
passthrough=()

usage() {
  sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
  case "$1" in
    -h | --help) usage; exit 0 ;;
    --browser) mode=browser ;;
    --port)
      shift
      port="${1:-}"
      case "$port" in '' | *[!0-9]*) echo "run.sh: --port needs a number" >&2; exit 2 ;; esac
      if [ "$port" -lt 1024 ] || [ "$port" -gt 65535 ]; then
        echo "run.sh: --port must be between 1024 and 65535" >&2
        exit 2
      fi
      ;;
    *) passthrough+=("$1") ;;
  esac
  shift
done

fail() {
  echo "run.sh: $1" >&2
  exit 1
}

case "$(uname -s)" in
  Linux | Darwin) ;;
  *) fail "this script is for Linux and macOS; on Windows follow the README" ;;
esac

command -v node > /dev/null 2>&1 || fail "Node.js 22 or newer is required (https://nodejs.org)"
node -e 'process.exit(Number(process.versions.node.split(".")[0]) >= 22 ? 0 : 1)' \
  || fail "Node.js 22 or newer is required, found $(node --version)"
command -v cargo > /dev/null 2>&1 || fail "Rust is required: install it from https://rustup.rs and run this again"

# The game core and the audio engine compile to WebAssembly.
if command -v rustup > /dev/null 2>&1; then
  if ! rustup target list --installed 2> /dev/null | grep -qx 'wasm32-unknown-unknown'; then
    echo "run.sh: adding the wasm32-unknown-unknown Rust target"
    rustup target add wasm32-unknown-unknown
  fi
fi

# The window needs the system web view. Linux ships it as separate packages.
if [ "$mode" = native ] && [ "$(uname -s)" = Linux ]; then
  if ! command -v pkg-config > /dev/null 2>&1 \
    || ! pkg-config --exists gtk+-3.0 webkit2gtk-4.1 javascriptcoregtk-4.1 libsoup-3.0 2> /dev/null; then
    echo "run.sh: the window needs WebKitGTK 4.1 and GTK 3 development packages, which are missing."
    echo "        On Debian or Ubuntu: sudo apt install pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev"
    echo "        Starting in your browser instead."
    mode=browser
  fi
fi

echo "run.sh: building the game (the first build takes a few minutes)"
node tools/build-web.mjs > /dev/null

if [ "$mode" = browser ]; then
  url="http://127.0.0.1:${port}/"
  node tools/serve.mjs "$port" &
  server=$!
  trap 'kill "$server" 2> /dev/null || true' EXIT INT TERM
  # Wait until the server answers (at most 10 s), then open it.
  ready=
  for _ in $(seq 1 50); do
    if ! kill -0 "$server" 2> /dev/null; then
      fail "the local server stopped; is port ${port} already in use? Try --port"
    fi
    if node -e "fetch('${url}').then((r) => process.exit(r.ok ? 0 : 1), () => process.exit(1))" 2> /dev/null; then
      ready=1
      break
    fi
    sleep 0.2
  done
  [ -n "$ready" ] || fail "the local server did not answer on ${url}"
  echo "run.sh: The Nerd Game is running at ${url}  (press Ctrl+C to stop)"
  if command -v open > /dev/null 2>&1; then
    open "$url" || true
  elif command -v xdg-open > /dev/null 2>&1; then
    xdg-open "$url" > /dev/null 2>&1 || true
  fi
  wait "$server"
else
  exec cargo run --release --quiet -p nerd-shell -- ${passthrough[@]+"${passthrough[@]}"}
fi
