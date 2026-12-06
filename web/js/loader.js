// Loads nerd_game.wasm (hash-named through dist/manifest.json) and returns its exports plus live memory views.
import { Mem } from './gl/abi.js';

export class LoadError extends Error {
  constructor(title, detail) { super(`${title}: ${detail}`); this.title = title; this.detail = detail; }
}

/** The manifest maps logical names to hash-named files; accept the shapes build-web.mjs may write. */
function findWasmName(manifest) {
  const hit = (v) => typeof v === 'string' && /nerd_game[^/]*\.wasm$/.test(v);
  if (hit(manifest)) return manifest;
  if (Array.isArray(manifest)) { for (const v of manifest) { const r = findWasmName(v); if (r) return r; } return null; }
  if (manifest && typeof manifest === 'object') {
    for (const k of ['game', 'nerd_game', 'nerd_game.wasm', 'wasm']) if (manifest[k]) { const r = findWasmName(manifest[k]); if (r) return r; if (typeof manifest[k] === 'object' && manifest[k].file) return manifest[k].file; }
    for (const v of Object.values(manifest)) { const r = findWasmName(v); if (r) return r; }
  }
  return null;
}

async function fetchOk(url, init) {
  let res;
  try { res = await fetch(url, init); } catch (e) { throw new LoadError('Network error', `${url}: ${e.message}`); }
  if (!res.ok) throw new LoadError('Missing file', `${url} answered ${res.status}. Build the game core first (node tools/build-web.mjs).`);
  return res;
}

/** Stub every import the module asks for so a core that wants a console or a clock still starts. */
function makeImports(module, getMemory) {
  const env = {};
  const dec = new TextDecoder();
  for (const imp of WebAssembly.Module.imports(module)) {
    if (imp.kind !== 'function') throw new LoadError('Unsupported wasm import', `${imp.module}.${imp.name} is a ${imp.kind}; only functions can be provided.`);
    const n = imp.name;
    env[n] = /log|print|warn|error|trace/i.test(n)
      ? (ptr, len) => { const m = getMemory(); if (m) console.log(`[core] ${dec.decode(new Uint8Array(m.buffer, ptr, len))}`); }
      : /now|time|clock/i.test(n) ? () => performance.now()
        : /rand/i.test(n) ? () => Math.random()
          : (...a) => { console.warn(`[core] unprovided import ${imp.module}.${n}`, a); return 0; };
  }
  const out = {};
  for (const imp of WebAssembly.Module.imports(module)) (out[imp.module] ||= {})[imp.name] = env[imp.name];
  return out;
}

async function compile(url) {
  const res = await fetchOk(url);
  if (WebAssembly.compileStreaming) {
    try { return await WebAssembly.compileStreaming(res.clone()); } catch (e) { console.info('compileStreaming failed, using arrayBuffer:', e.message); }
  }
  return WebAssembly.compile(await res.arrayBuffer());
}

/** @returns {Promise<{exports, memory, mem: Mem, fixture: false}>} */
export async function loadCore(base = 'dist/') {
  const manifest = await (await fetchOk(`${base}manifest.json`, { cache: 'no-cache' })).json().catch((e) => { throw new LoadError('Bad manifest', e.message); });
  const name = findWasmName(manifest);
  if (!name) throw new LoadError('Bad manifest', `no nerd_game.<hash>.wasm entry in ${base}manifest.json`);
  let memory = null;
  let module;
  try { module = await compile(`${base}${name.replace(/^\.?\//, '')}`); } catch (e) { if (e instanceof LoadError) throw e; throw new LoadError('WebAssembly compile error', e.message); }
  let instance;
  try { instance = await WebAssembly.instantiate(module, makeImports(module, () => memory)); } catch (e) { if (e instanceof LoadError) throw e; throw new LoadError('WebAssembly instantiate error', e.message); }
  const exports = instance.exports;
  memory = exports.memory;
  for (const need of ['nerd_init', 'nerd_frame', 'nerd_packet_ptr', 'nerd_resize', 'nerd_input', 'memory']) {
    if (!exports[need]) throw new LoadError('Core is missing an export', `${name} does not export ${need} (docs/ABI.md).`);
  }
  return { exports, memory, fixture: false };
}

export function wrapMem(core) {
  core.mem = new Mem(core.memory);
  return core;
}
