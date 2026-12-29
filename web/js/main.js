// Boot, frame loop and bridges of The Nerd Game. The Rust core (or the dev fixture) simulates; this file
// moves bytes: input in, packet out to the WebGL2 renderer, UI JSON and audio events to their modules.
import { Mem, INPUT, FLAG, HDR, AUDIO_WORDS } from './gl/abi.js';
import { Renderer } from './gl/renderer.js';
import { GLError } from './gl/glutil.js';
import { showError, StatsOverlay } from './gl/overlay.js';
import { loadCore, LoadError } from './loader.js';
import { attachInput } from './app/input.js';
import { attachTouch } from './app/touch.js';
import { createSaves } from './app/saves.js';
import { CORE_KEYS, createSettings } from './app/settings.js';

const params = new URLSearchParams(location.search);
const QUALITY_NAMES = { auto: 0, low: 1, medium: 2, high: 3 };
const parseQuality = (v) => {
  if (v == null) return 0;
  const n = typeof v === 'number' ? v : (QUALITY_NAMES[String(v).toLowerCase()] ?? Number(v));
  return n >= 0 && n <= 3 ? n | 0 : 0;
};
const MASTER_LEVEL = 0.8; // gain of the finished mix at 100 percent
const root = document.documentElement;
const useFixture = (params.get('fixture') ?? root.dataset.nerdFixture) === '1';
const useUi = root.dataset.nerdUi !== '0' && params.get('ui') !== '0';

async function boot() {
  const canvas = document.getElementById('game') || Object.assign(document.createElement('canvas'), { id: 'game' });
  if (!canvas.isConnected) document.body.prepend(canvas);
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  let renderer;
  try {
    renderer = new Renderer(canvas, { quality: parseQuality(params.get('quality')), onContextRestored: () => onRestored() });
  } catch (e) { fatal(e); return; }

  let core;
  try {
    if (useFixture) {
      const { createFixtureCore } = await import('./gl/dev-fixture.js');
      core = createFixtureCore(Object.fromEntries(params));
    } else core = await loadCore('dist/');
    core.mem = new Mem(core.memory);
  } catch (e) { fatal(e); return; }
  const ex = core.exports;
  const mem = core.mem;

  const seed = BigInt(params.get('seed') ?? Date.now()) & 0xffffffffffffffffn;
  const initRes = ex.nerd_init(Number(seed & 0xffffffffn), Number(seed >> 32n), parseQuality(params.get('quality')));
  if (initRes !== 0) { showError('The game core refused to start', `nerd_init returned ${initRes}.`); return; }

  // ---- size ---------------------------------------------------------------------------------
  const dprCap = Number(params.get('dpr')) || 2;
  let cssW = 1, cssH = 1;
  const applySize = () => {
    const r = canvas.getBoundingClientRect();
    cssW = Math.max(1, r.width || innerWidth); cssH = Math.max(1, r.height || innerHeight);
    const dpr = Math.min(window.devicePixelRatio || 1, dprCap);
    const w = Math.max(1, Math.round(cssW * dpr)), h = Math.max(1, Math.round(cssH * dpr));
    renderer.resize(w, h);
    ex.nerd_resize(w, h, Math.round(dpr * 1000));
  };
  applySize();
  new ResizeObserver(applySize).observe(canvas);
  matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`).addEventListener?.('change', applySize, { once: true });
  if (params.has('scale')) renderer.setRenderScale(params.get('scale'));

  // ---- bridges ------------------------------------------------------------------------------
  const send = (k, a = 0, b = 0, c = 0) => ex.nerd_input(k, a, b, c);
  const uiHandlers = [];
  const labelHandlers = [];
  let saves = null;
  let inGame = false; // false while the core still flies over the title
  const forwardUi = (cmd) => {
    const bytes = encoder.encode(JSON.stringify(cmd));
    const ptr = ex.nerd_alloc(bytes.length);
    mem.refresh();
    mem.u8.set(bytes, ptr);
    ex.nerd_ui_send(ptr, bytes.length);
    ex.nerd_dealloc(ptr, bytes.length);
  };
  const uiSend = (cmd) => {
    if (cmd && cmd.c === 'setting') { settings.set(cmd.key, cmd.value); return; }
    if (cmd && cmd.c === 'quit' && window.ipc) { settings.flush().finally(() => window.ipc.postMessage('quit')); return; }
    if (cmd && cmd.c === 'quit') saves?.autosave?.();
    if (saves && saves.handleCommand(cmd)) return;
    forwardUi(cmd);
  };
  // Settings live in the page. A quality or scale in the address (benchmarks, screenshots) wins for this visit.
  function applySetting(key, value) {
    if (key === 'quality' && !params.has('quality')) renderer.setQuality(parseQuality(value));
    else if (key === 'render_scale' && !params.has('scale')) renderer.setRenderScale(value >= 1 ? 'auto' : value);
    else if (key === 'master') audio?.setMasterVolume?.(value * MASTER_LEVEL);
    else if (key === 'music') audio?.setMusicVolume?.(value);
    else if (key === 'effects') audio?.setEffectsVolume?.(value);
    if (CORE_KEYS.includes(key)) forwardUi({ c: 'setting', key, value });
  }
  const settings = createSettings({ shell: !!window.__NERD_SHELL__, apply: applySetting });
  addEventListener('pagehide', () => { settings.flush(); });

  let ui = null;
  let audio = null;
  const audioApi = { event() {}, resume() {} };
  if (useUi) {
    import('./ui/ui.js').then((m) => {
      ui = m.initUI({
        send: uiSend,
        onMessage: (fn) => uiHandlers.push(fn),
        onLabels: (fn) => labelHandlers.push(fn),
        onSurface: setSurface,
      });
      dispatchUi(settings.message());
      saves?.start();
    }).catch((e) => console.info('UI module not loaded:', e.message));
    import('./ui/sound.js').then((m) => {
      uiHandlers.push(m.attachSounds((kind, a, b, c) => audio?.event(kind, a, b, c)));
    });
    import('./audio/audio.js').then(async (m) => {
      const ret = await m.initAudio(audioApi);
      audio = ret && typeof ret.event === 'function' ? ret : audioApi;
      for (const key of ['master', 'music', 'effects']) applySetting(key, settings.values[key]);
    }).catch((e) => console.info('Audio module not loaded:', e.message));
  }

  const stats = new StatsOverlay();
  if (params.get('stats') === '1') stats.toggle();
  const input = attachInput(canvas, send, {
    onF3: () => stats.toggle(),
    onFirstGesture: () => { audio?.resume?.(); },
    lockAllowed: () => !surface,
    onLockLost: () => { if (!surface) { ui?.pointerFreed(); relock = true; } },
  });

  // What the interface has open: '' (the world), 'talk' (a conversation: the player may still walk away) or
  // 'panel' (a menu, the notebook, the Margin, a device: the keyboard belongs to it). The pointer is free in
  // both, and goes back to looking around when the surface closes.
  let surface = '';
  let relock = false;
  function setSurface(next) {
    if (next === surface) return;
    const opening = !surface;
    surface = next;
    if (opening) relock = input.locked;
    input.setMuted(next === 'panel');
    if (next) input.exitLock();
    else if (relock) { relock = false; input.requestLock(); }
  }

  const touch = attachTouch(canvas, send, { onFirstGesture: () => { audio?.resume?.(); } });
  uiHandlers.push(touch.onMessage);

  function onRestored() {
    // meshes are gone: ask the core to list them again, and fall back to a reload if it does not
    send(INPUT.GL_RESTORED, 0, 0, 0);
    renderer.setQuality(renderer.requestedQuality);
  }

  function dispatchUi(msg) {
    if (msg.t === 'error') console.error('[core]', msg.message);
    for (const h of uiHandlers) { try { h(msg); } catch (e) { console.error(e); } }
  }
  const handleUi = (raw) => {
    let msg;
    try { msg = JSON.parse(raw); } catch (e) { console.warn('bad UI message', raw); return; }
    // A new or loaded game brings the core's defaults: hand it the player's settings again.
    if (msg.t === 'settings') {
      for (const key of CORE_KEYS) forwardUi({ c: 'setting', key, value: settings.values[key] });
      dispatchUi(settings.message());
      return;
    }
    // The page owns the save slots: the core's one-slot list is replaced by the store's.
    if (msg.t === 'saved' && saves) { saves.noteCoreSaved(); return; }
    if (msg.t === 'autosave') { saves?.autosave(); return; }
    if (msg.t === 'hud') inGame = msg.mode !== 'title';
    dispatchUi(msg);
  };

  if (!useFixture) {
    const coreSaves = {
      readSave: () => {
        const ptr = ex.nerd_save_ptr();
        const len = ex.nerd_save_len();
        mem.refresh();
        if (!len || ptr > mem.u8.length || len > mem.u8.length - ptr) return new Uint8Array(0);
        return mem.u8.slice(ptr, ptr + len);
      },
      loadSave: (bytes) => {
        const ptr = ex.nerd_alloc(bytes.length);
        if (!ptr) return 3;
        try {
          mem.refresh();
          mem.u8.set(bytes, ptr);
          return ex.nerd_save_load(ptr, bytes.length);
        } finally {
          ex.nerd_dealloc(ptr, bytes.length);
        }
      },
    };
    saves = createSaves({ core: coreSaves, send: dispatchUi, forward: forwardUi, shell: !!window.__NERD_SHELL__ });
  }

  settings.load().then(() => dispatchUi(settings.message()));

  // labels: preallocated objects, text decoded only when its bytes change
  const labelOut = Array.from({ length: 48 }, () => ({ id: 0, kind: 0, x: 0, y: 0, depth: 0, text: '', aux: 0 }));
  const labelList = [];
  const labelText = new Map();
  const decodeLabel = (id, ptr, len) => {
    let c = labelText.get(id);
    if (c && c.len === len) {
      let same = true;
      for (let i = 0; i < len; i++) if (c.bytes[i] !== mem.u8[ptr + i]) { same = false; break; }
      if (same) return c.text;
    }
    const bytes = mem.u8.slice(ptr, ptr + len);
    c = { len, bytes, text: decoder.decode(bytes) };
    labelText.set(id, c);
    return c.text;
  };

  // ---- loop ---------------------------------------------------------------------------------
  let last = performance.now(), rafId = 0, running = true;
  const extra = { chunks: 0, memMb: 0 };

  function step(now, frameMs) {
    const dtMs = Math.min(frameMs, 50);
    ex.nerd_frame(now, dtMs);
    mem.refresh();
    const ptr = ex.nerd_packet_ptr();
    const u32 = mem.u32, h = ptr >> 2;
    const flags = u32[h + HDR.flags];
    if (flags & FLAG.PAUSED) input.exitLock();
    const t0 = performance.now();
    if (flags & FLAG.RENDER) renderer.draw(mem, ptr, frameMs);
    const cpu = performance.now() - t0;
    for (let i = 0; i < renderer.ackCount; i++) ex.nerd_mesh_ack(renderer.ackKeys[i]);
    renderer.stats.cpuMs = cpu;

    // UI messages (drain), audio events, labels
    for (let guard = 0; guard < 64; guard++) {
      const n = ex.nerd_ui_poll();
      if (n <= 0) break;
      mem.refresh();
      const p = ex.nerd_ui_msg_ptr();
      handleUi(decoder.decode(mem.u8.subarray(p, p + n)));
    }
    if (audio) {
      const ac = u32[h + HDR.audioCount];
      for (let i = 0, a = u32[h + HDR.audioPtr] >> 2; i < ac; i++, a += AUDIO_WORDS) audio.event(u32[a], mem.f32[a + 1], mem.f32[a + 2], mem.f32[a + 3]);
    }
    if (labelHandlers.length && (flags & FLAG.RENDER)) {
      const n = renderer.projectLabels(mem, ptr, labelOut, cssW, cssH, decodeLabel);
      labelList.length = n;
      for (let i = 0; i < n; i++) labelList[i] = labelOut[i];
      for (const fn of labelHandlers) fn(labelList);
    }
    const sp = u32[h + HDR.statsPtr] >> 2;
    extra.chunks = mem.f32[sp + 3]; extra.memMb = mem.f32[sp + 12] || mem.buffer.byteLength / 1048576;
  }

  function frame(now) {
    if (!running) return;
    rafId = requestAnimationFrame(frame);
    const frameMs = now - last;
    last = now;
    try {
      input.poll();
      step(now, frameMs);
      stats.push(frameMs, frameMs / 1000);
      stats.refresh(renderer, extra);
    } catch (e) { running = false; fatal(e); }
    if (renderer.missingFrames > 180) location.reload();
  }
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      running = false; cancelAnimationFrame(rafId);
      if (inGame) saves?.autosave(); // the tab may never come back
    }
    else if (!running) { running = true; last = performance.now(); rafId = requestAnimationFrame(frame); }
  });

  // ---- debug hook and benchmark (only with ?debug) ---------------------------------------------
  if (params.has('debug') || params.has('bench')) {
    const bench = async (n) => {
      running = false; cancelAnimationFrame(rafId);
      const times = new Float32Array(n);
      let t = performance.now();
      const gl = renderer.gl;
      for (let i = 0; i < n; i++) {
        step(t, 16.7);
        gl.finish();
        const now = performance.now();
        times[i] = now - t; t = now;
        if (i % 20 === 19) await new Promise((r) => setTimeout(r, 0));
      }
      const sorted = Array.from(times).sort((a, b) => a - b);
      const q = (p) => sorted[Math.min(n - 1, Math.floor(p * n))];
      const res = { frames: n, p50: q(0.5), p99: q(0.99), mean: sorted.reduce((a, b) => a + b, 0) / n, max: sorted[n - 1], draws: renderer.stats.drawCalls, tris: renderer.stats.triangles, rw: renderer.stats.rw, rh: renderer.stats.rh, scale: renderer.stats.scale, gpu: renderer.stats.gpu, msaa: renderer.stats.msaa, hdr: renderer.stats.hdr };
      window.__nerdBench = res;
      console.log('BENCH ' + JSON.stringify(res));
      return res;
    };
    window.__nerd = { renderer, core, send, bench, stats };
    if (params.has('bench')) setTimeout(() => bench(Number(params.get('bench')) || 600), 1500);
  }

  rafId = requestAnimationFrame(frame);
}

function fatal(e) {
  if (e instanceof GLError || e instanceof LoadError) showError(e.title, e.detail, e instanceof LoadError ? 'The page can still be used for development with dev.html?fixture=1.' : '');
  else showError('Something went wrong', `${e && e.stack ? e.stack : e}`);
}

boot().catch(fatal);
