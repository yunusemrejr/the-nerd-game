#!/usr/bin/env node
/**
 * Runs the built game wasm the way the browser host does, and checks every
 * packet it writes against docs/ABI.md.
 *
 *   node tools/wasm-smoke.mjs [path-to-wasm]
 *
 * Without a path it reads web/dist/manifest.json. A scripted player walks for
 * 600 frames; every frame is validated. Exit 0 only when there is no violation.
 */

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';

const ROOT = path.resolve(import.meta.dirname, '..');
const DIST = path.join(ROOT, 'web', 'dist');
const FRAMES = 600;
const STEADY_FROM = 120;
const DT_MS = 16.6667;
const MAGIC = 0x4452454e; // "NERD" read as a little-endian u32
const PACKET_WORDS = 18;
const UNIFORM_LEN = 112;
const STATS_LEN = 16;
const RECORD_BYTES = { uniform: 4, meshOp: 48, draw: 32, instance: 64, label: 32, stat: 4, audio: 16 };
const MESH_VERTEX_BYTES = 20;
const PASS_MASKS = new Set([1, 2, 4, 8]);
const AUDIO_KIND_MAX = 10;
const MAX_UI_MESSAGES_PER_FRAME = 1000;
const MAX_STEADY_GROWTH_BYTES = 64 * 1048576;
const MIN_MOVE_METRES = 5;
const SHOWN_VIOLATIONS = 10;
const MB = 1048576;
const REQUIRED_EXPORTS = [
  'memory', 'nerd_init', 'nerd_resize', 'nerd_input', 'nerd_frame', 'nerd_packet_ptr',
  'nerd_mesh_ack', 'nerd_alloc', 'nerd_dealloc', 'nerd_ui_poll', 'nerd_ui_msg_ptr', 'nerd_ui_send',
];
const KEY = { W: 1, A: 2, S: 3, D: 4, Shift: 5, Space: 6 };
const INPUT = { keyDown: 1, keyUp: 2, mouseMove: 3, wheel: 5, pointerLock: 10 };

// Input script: each entry is the nerd_input arguments [kind, a, b, c] for one frame.
function buildScript() {
  const events = new Map();
  const at = (frame, args) => {
    if (!events.has(frame)) events.set(frame, []);
    events.get(frame).push(args);
  };
  const hold = (key, from, to) => {
    at(from, [INPUT.keyDown, KEY[key], 0, 0]);
    at(to, [INPUT.keyUp, KEY[key], 0, 0]);
  };
  hold('W', 20, 330);
  hold('Shift', 100, 200);
  hold('D', 200, 320);
  for (const f of [60, 150, 260]) hold('Space', f, f + 5);
  hold('A', 400, 460);
  hold('S', 460, 520);
  for (let f = 120; f <= 220; f++) at(f, [INPUT.mouseMove, 3, 0, 0]);
  at(300, [INPUT.wheel, -2, 0, 0]);
  at(100, [INPUT.pointerLock, 1, 0, 0]);
  return events;
}

// Violations: the first SHOWN_VIOLATIONS are kept for printing, all are counted.
const violations = [];
let violationTotal = 0;
let where = 'setup';
function violate(msg) {
  violationTotal += 1;
  if (violations.length < SHOWN_VIOLATIONS) violations.push(`${where}: ${msg}`);
}

function fail(msg, code = 1) {
  console.error(`wasm-smoke: ${msg}`);
  process.exit(code);
}

let ex = null; // the wasm exports, set once the module is instantiated
const live = new Set(); // mesh keys created and not destroyed yet
let prevFrame = null;
const uiCounts = {};
const utf8Encoder = new TextEncoder();
const utf8Decoder = new TextDecoder('utf-8', { fatal: true });

function resolveWasmPath(arg) {
  if (arg) return path.resolve(arg);
  const manifestPath = path.join(DIST, 'manifest.json');
  let manifest;
  try {
    manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
  } catch (err) {
    fail(`cannot read ${manifestPath}: ${err.message} (build first, or pass a .wasm path)`);
  }
  if (typeof manifest.game !== 'string') fail(`${manifestPath} has no "game" entry`);
  return path.join(DIST, path.basename(manifest.game));
}

function sendUi(obj) {
  const data = utf8Encoder.encode(JSON.stringify(obj));
  const ptr = ex.nerd_alloc(data.length);
  if (ptr + data.length > ex.memory.buffer.byteLength) fail('nerd_alloc returned memory outside the wasm buffer');
  // Re-create the view after nerd_alloc: memory may have grown and detached the old one.
  new Uint8Array(ex.memory.buffer, ptr, data.length).set(data);
  ex.nerd_ui_send(ptr, data.length);
  ex.nerd_dealloc(ptr, data.length);
}

// Drains the outbound UI queue as the browser host would, checking each message.
function drainUi() {
  for (let i = 0; ; i++) {
    const n = ex.nerd_ui_poll();
    if (n === 0) return;
    if (i >= MAX_UI_MESSAGES_PER_FRAME) {
      violate(`more than ${MAX_UI_MESSAGES_PER_FRAME} UI messages in one frame`);
      return;
    }
    const ptr = ex.nerd_ui_msg_ptr();
    if (ptr + n > ex.memory.buffer.byteLength) {
      violate(`UI message at ${ptr} (${n} bytes) is outside memory`);
      return;
    }
    let msg;
    try {
      msg = JSON.parse(utf8Decoder.decode(new Uint8Array(ex.memory.buffer, ptr, n)));
    } catch (err) {
      violate(`UI message is not valid UTF-8 JSON: ${err.message}`);
      continue;
    }
    if (msg === null || typeof msg !== 'object' || typeof msg.t !== 'string') {
      violate('UI message has no string field "t"');
      continue;
    }
    uiCounts[msg.t] = (uiCounts[msg.t] ?? 0) + 1;
  }
}

function regionInside(buf, ptr, count, size) {
  return ptr % 4 === 0 && ptr + count * size <= buf.byteLength;
}

// Validates the packet of frame f. Returns what the host needs, or null when the
// layout is unusable (later reads would be out of bounds).
function checkPacket(f) {
  const buf = ex.memory.buffer;
  const dv = new DataView(buf);
  const p = ex.nerd_packet_ptr();
  if (p % 4 !== 0 || p + PACKET_WORDS * 4 > buf.byteLength) {
    violate(`packet header at ${p} is outside memory`);
    return null;
  }
  const [
    magic, version, frame, , uniformsPtr, uniformsLen, meshPtr, meshCount, drawPtr, drawCount,
    instPtr, instCount, labelPtr, labelCount, statsPtr, statsLen, audioPtr, audioCount,
  ] = Array.from({ length: PACKET_WORDS }, (_, i) => dv.getUint32(p + i * 4, true));

  if (magic !== MAGIC) violate(`magic 0x${magic.toString(16)} is not NERD`);
  if (version !== 1) violate(`version ${version}, expected 1`);
  if (prevFrame !== null && frame <= prevFrame) violate(`frame ${frame} does not follow ${prevFrame}`);
  prevFrame = frame;
  if (uniformsLen !== UNIFORM_LEN) violate(`uniforms_len ${uniformsLen}, expected 112`);
  if (statsLen !== STATS_LEN) violate(`stats_len ${statsLen}, expected 16`);

  const regions = [
    ['uniforms', uniformsPtr, uniformsLen, RECORD_BYTES.uniform],
    ['mesh_ops', meshPtr, meshCount, RECORD_BYTES.meshOp],
    ['draws', drawPtr, drawCount, RECORD_BYTES.draw],
    ['instances', instPtr, instCount, RECORD_BYTES.instance],
    ['labels', labelPtr, labelCount, RECORD_BYTES.label],
    ['stats', statsPtr, statsLen, RECORD_BYTES.stat],
    ['audio', audioPtr, audioCount, RECORD_BYTES.audio],
  ];
  const badRegions = regions.filter(([, ptr, count, size]) => !regionInside(buf, ptr, count, size));
  for (const [name, ptr, count] of badRegions) {
    violate(`${name} at ${ptr} (${count} records) is unaligned or outside memory`);
  }
  if (badRegions.length > 0) return null;

  for (let i = 0; i < UNIFORM_LEN; i++) {
    if (!Number.isFinite(dv.getFloat32(uniformsPtr + i * 4, true))) {
      violate(`uniform ${i} is not finite`);
      break;
    }
  }

  const stats = Array.from({ length: STATS_LEN }, (_, i) => dv.getFloat32(statsPtr + i * 4, true));
  stats.forEach((v, i) => {
    if (!Number.isFinite(v)) violate(`stats[${i}] is not finite`);
  });

  // Mesh ops run first, in order, so draws below see the keys that are live after them.
  const created = [];
  for (let i = 0; i < meshCount; i++) {
    const b = meshPtr + i * RECORD_BYTES.meshOp;
    const [op, key, , vptr, vbytes, iptr, icount, vcount] =
      Array.from({ length: 8 }, (_, k) => dv.getUint32(b + k * 4, true));
    if (op === 2) {
      if (!live.delete(key)) violate(`destroy of mesh ${key}, which is not live`);
      continue;
    }
    if (op !== 1) {
      violate(`mesh op ${op} is neither create (1) nor destroy (2)`);
      continue;
    }
    if (live.has(key)) violate(`create of mesh ${key}, which is already live`);
    if (vbytes !== vcount * MESH_VERTEX_BYTES) violate(`mesh ${key}: vbytes ${vbytes} != vcount ${vcount} * 20`);
    if (icount % 3 !== 0) violate(`mesh ${key}: icount ${icount} is not a multiple of 3`);
    if (vptr + vbytes > buf.byteLength) violate(`mesh ${key}: vertex bytes are outside memory`);
    if (iptr + icount * 4 > buf.byteLength) violate(`mesh ${key}: index bytes are outside memory`);
    live.add(key);
    created.push(key);
  }

  let lastPass = 0;
  for (let i = 0; i < drawCount; i++) {
    const b = drawPtr + i * RECORD_BYTES.draw;
    const key = dv.getUint32(b, true);
    const pass = dv.getUint32(b + 4, true);
    const firstInstance = dv.getUint32(b + 8, true);
    const instanceCount = dv.getUint32(b + 12, true);
    if (!PASS_MASKS.has(pass)) violate(`draw ${i}: pass_mask ${pass} is not 1, 2, 4 or 8`);
    if (pass < lastPass) violate(`draw ${i}: pass_mask ${pass} after ${lastPass} breaks the pass order`);
    lastPass = pass;
    if (firstInstance + instanceCount > instCount) {
      violate(`draw ${i}: instances ${firstInstance}+${instanceCount} exceed inst_count ${instCount}`);
    }
    if (!live.has(key)) violate(`draw ${i}: mesh ${key} was never created or is already destroyed`);
  }

  // An instance is 16 floats; the first 12 are the transform, which must be finite.
  for (let i = 0; i < instCount; i++) {
    const b = instPtr + i * RECORD_BYTES.instance;
    for (let k = 0; k < 12; k++) {
      if (!Number.isFinite(dv.getFloat32(b + k * 4, true))) {
        violate(`instance ${i}: transform float ${k} is not finite`);
        break;
      }
    }
  }

  for (let i = 0; i < labelCount; i++) {
    const b = labelPtr + i * RECORD_BYTES.label;
    const textPtr = dv.getUint32(b + 20, true);
    const textLen = dv.getUint32(b + 24, true);
    if (textPtr + textLen > buf.byteLength) violate(`label ${i}: text is outside memory`);
  }

  for (let i = 0; i < audioCount; i++) {
    const kind = dv.getUint32(audioPtr + i * RECORD_BYTES.audio, true);
    if (kind < 1 || kind > AUDIO_KIND_MAX) violate(`audio event ${i}: kind ${kind} is not 1..10`);
  }

  return { statsPtr, stats, created, audioCount };
}

function summarize(xs) {
  if (xs.length === 0) return 'no frames';
  const sorted = [...xs].sort((a, b) => a - b);
  const at = (p) => sorted[Math.ceil((p / 100) * sorted.length) - 1];
  const mean = xs.reduce((s, x) => s + x, 0) / xs.length;
  return `mean ${mean.toFixed(2)}  p50 ${at(50).toFixed(2)}  p99 ${at(99).toFixed(2)}  max ${sorted.at(-1).toFixed(2)} ms`;
}

const mb = (bytes) => (bytes === null ? 'n/a' : `${(bytes / MB).toFixed(1)} MB`);

function main() {
  const wasmPath = resolveWasmPath(process.argv[2]);
  let bytes;
  try {
    bytes = fs.readFileSync(wasmPath);
  } catch (err) {
    fail(`cannot read ${wasmPath}: ${err.message}`);
  }
  let module;
  try {
    module = new WebAssembly.Module(bytes);
  } catch (err) {
    fail(`${wasmPath} is not a valid wasm module: ${err.message}`);
  }
  const imports = WebAssembly.Module.imports(module);
  if (imports.length > 0) {
    for (const imp of imports) console.error(`  import ${imp.module}.${imp.name} (${imp.kind})`);
    fail(`the module declares ${imports.length} import(s); this host provides none`);
  }
  try {
    ex = new WebAssembly.Instance(module, {}).exports;
  } catch (err) {
    fail(`instantiation failed: ${err.message}`);
  }
  const missing = REQUIRED_EXPORTS.filter((name) => !(name in ex));
  if (missing.length > 0) fail(`missing exports: ${missing.join(', ')}`);

  if (ex.nerd_init(1, 0, 2) !== 0) fail('nerd_init(1, 0, 2) did not return 0');
  ex.nerd_resize(1280, 720, 1000);
  sendUi({ c: 'new_game', seed: 12345 });
  const memStart = ex.memory.buffer.byteLength;

  const script = buildScript();
  const timings = [];
  let memSteady = null;
  let first = null;
  let last = null;
  let maxMove = 0;
  let audioEvents = 0;
  let nowMs = 0;
  for (let f = 0; f < FRAMES; f++) {
    where = `frame ${f}`;
    for (const args of script.get(f) ?? []) ex.nerd_input(...args);
    nowMs += DT_MS;
    const t0 = process.hrtime.bigint();
    try {
      ex.nerd_frame(nowMs, DT_MS);
    } catch (err) {
      violate(`nerd_frame trapped: ${err.message}`);
      drainUi(); // the panic hook queues its message before the trap
      break;
    }
    timings.push(Number(process.hrtime.bigint() - t0) / 1e6);

    const pk = checkPacket(f);
    if (pk) {
      audioEvents += pk.audioCount;
      first ??= pk.stats;
      last = pk.stats;
      maxMove = Math.max(maxMove, Math.hypot(pk.stats[13] - first[13], pk.stats[14] - first[14]));
      // The host fills stats[0] with the measured frame time, as the renderer does.
      new DataView(ex.memory.buffer).setFloat32(pk.statsPtr, timings.at(-1), true);
      for (const key of pk.created) ex.nerd_mesh_ack(key);
    }
    drainUi();
    if (f === STEADY_FROM) memSteady = ex.memory.buffer.byteLength;
  }
  const memEnd = ex.memory.buffer.byteLength;

  where = 'summary';
  if (memSteady !== null && memEnd - memSteady > MAX_STEADY_GROWTH_BYTES) {
    violate(`wasm memory grew ${mb(memEnd - memSteady)} between frame ${STEADY_FROM} and the last frame (limit 64 MB)`);
  }
  if (maxMove <= MIN_MOVE_METRES) {
    violate(`player moved ${maxMove.toFixed(2)} m from its start, expected more than ${MIN_MOVE_METRES} m`);
  }

  console.log(`wasm: ${wasmPath} (${(bytes.length / 1024).toFixed(1)} KB)`);
  console.log(`frames run: ${timings.length} of ${FRAMES}`);
  console.log(`nerd_frame, all frames:      ${summarize(timings)}`);
  console.log(`nerd_frame, frames ${STEADY_FROM}-${FRAMES - 1}: ${summarize(timings.slice(STEADY_FROM))}`);
  if (last) {
    console.log(`last frame: triangles ${last[4]}, draw calls ${last[5]}, instances ${last[6]}, chunks loaded ${last[3]}, pending uploads ${last[7]}`);
    console.log(`world x/z: frame 0 (${first[13].toFixed(2)}, ${first[14].toFixed(2)}), last (${last[13].toFixed(2)}, ${last[14].toFixed(2)}), farthest from start ${maxMove.toFixed(2)} m`);
  }
  console.log(`wasm memory: start ${mb(memStart)}, frame ${STEADY_FROM} ${mb(memSteady)}, end ${mb(memEnd)}`);
  console.log(`UI messages by type: ${JSON.stringify(uiCounts)}`);
  console.log(`audio events: ${audioEvents}`);

  if (violationTotal === 0) {
    console.log('PASS: no violations');
    return;
  }
  console.error(`FAIL: ${violationTotal} violation(s), first ${violations.length}:`);
  for (const v of violations) console.error(`  ${v}`);
  process.exitCode = 1;
}

main();
