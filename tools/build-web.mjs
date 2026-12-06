#!/usr/bin/env node
/**
 * Builds the game wasm and the audio module, then publishes them to web/dist
 * with a content hash in the file name, so a browser never runs a stale copy.
 *
 *   node tools/build-web.mjs              build both, then publish
 *   node tools/build-web.mjs --no-build   publish the artifacts already built
 *
 * Builds use $CARGO_TARGET_DIR, or a per-user cache folder, so this build does
 * not block other builds on the shared laptop.
 */

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';

const ROOT = path.resolve(import.meta.dirname, '..');
const DIST = path.join(ROOT, 'web', 'dist');
const WASM_TARGET = 'wasm32-unknown-unknown';
const HASH_CHARS = 8;
const GAME_BUDGET_BYTES = 1572864; // 1.5 MB

const args = process.argv.slice(2);
const unknown = args.filter((a) => a !== '--no-build');
if (unknown.length > 0) {
  console.error(`build-web: unknown argument "${unknown[0]}"`);
  console.error('usage: node tools/build-web.mjs [--no-build]');
  process.exit(2);
}
const noBuild = args.includes('--no-build');

const targetDir = path.resolve(
  ROOT,
  process.env.CARGO_TARGET_DIR || path.join(os.homedir(), '.cache', 'nerdgame-target', 'core'),
);

function cargoBuild(pkg, stdio) {
  const cargoArgs = ['build', '--release', '--target', WASM_TARGET, '-p', pkg];
  // nice keeps the build from starving the desktop; Windows has no nice.
  const [cmd, argv] = process.platform === 'win32'
    ? ['cargo', cargoArgs]
    : ['nice', ['-n', '10', 'cargo', ...cargoArgs]];
  return spawnSync(cmd, argv, {
    cwd: ROOT,
    env: { ...process.env, CARGO_TARGET_DIR: targetDir },
    stdio,
  });
}

function artifact(name) {
  return path.join(targetDir, WASM_TARGET, 'release', `${name}.wasm`);
}

// The hash names the file, so an old browser cache entry can never match a new build.
function publish(src, prefix) {
  const bytes = fs.readFileSync(src);
  const hash = createHash('sha256').update(bytes).digest('hex').slice(0, HASH_CHARS);
  const name = `${prefix}.${hash}.wasm`;
  fs.writeFileSync(path.join(DIST, name), bytes);
  return { name, size: bytes.length };
}

// A reader never sees a half-written manifest: write a temp file, then rename it.
function writeAtomic(file, text) {
  const tmp = `${file}.${process.pid}.tmp`;
  try {
    fs.writeFileSync(tmp, text);
    fs.renameSync(tmp, file);
  } catch (err) {
    fs.rmSync(tmp, { force: true });
    throw err;
  }
}

function pruneOld(keep) {
  for (const entry of fs.readdirSync(DIST)) {
    if (/^nerd_(game|audio)\..+\.wasm$/.test(entry) && !keep.has(entry)) {
      fs.rmSync(path.join(DIST, entry));
    }
  }
}

function main() {
  if (!noBuild) {
    console.log(`building nerd-wasm into ${targetDir}`);
    const game = cargoBuild('nerd-wasm', 'inherit');
    if (game.error) throw new Error(`cannot run cargo: ${game.error.message}`);
    if (game.status !== 0) {
      console.error('build-web: the game build (nerd-wasm) failed');
      process.exit(game.status ?? 1);
    }
  }

  const gameSrc = artifact('nerd_wasm');
  if (!fs.existsSync(gameSrc)) {
    throw new Error(`game wasm not found at ${gameSrc}${noBuild ? ' (build it first without --no-build)' : ''}`);
  }

  // The audio module is optional: a failed build is skipped, not fatal.
  let audioOk = true;
  if (!noBuild) {
    const audio = cargoBuild('nerd-audio-wasm', 'pipe');
    audioOk = !audio.error && audio.status === 0;
  }
  const audioSrc = artifact('nerd_audio_wasm');

  fs.mkdirSync(DIST, { recursive: true });
  const game = publish(gameSrc, 'nerd_game');
  const audio = audioOk && fs.existsSync(audioSrc) ? publish(audioSrc, 'nerd_audio') : null;
  if (!audio) console.log('audio module not built (skipped)');

  const manifest = {
    game: game.name,
    ...(audio ? { audio: audio.name } : {}),
    built: new Date().toISOString(),
  };
  writeAtomic(path.join(DIST, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);

  const current = new Set([game.name, audio?.name].filter(Boolean));
  pruneOld(current);

  for (const f of [game, audio]) {
    if (f) console.log(`  web/dist/${f.name}  ${(f.size / 1024).toFixed(1)} KB`);
  }
  console.log('  web/dist/manifest.json');

  // Published anyway, so the oversized build can be inspected; the exit code still fails.
  if (game.size > GAME_BUDGET_BYTES) {
    console.error(`build-web: game wasm is ${game.size} bytes, over the 1.5 MB budget (${GAME_BUDGET_BYTES} bytes)`);
    process.exitCode = 1;
  }
}

try {
  main();
} catch (err) {
  console.error(`build-web: ${err.message}`);
  process.exit(1);
}
