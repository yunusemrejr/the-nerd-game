// Audio front end: owns the AudioContext, starts it only after a user gesture, and drives nerd_audio.wasm either
// inside an AudioWorklet or, when that is unavailable or fails, on the main thread in 2048-frame chunks.

const QUANTUM = 128;
const CHUNK = 2048;
const AHEAD_S = 0.3;
const READY_TIMEOUT_MS = 6000;
// Event kinds that describe a standing state; they are replayed once the engine starts so none is lost before the first gesture.
const STICKY = new Set([2, 3, 4, 100, 101, 102]);

async function fetchWasm(url) {
  const res = await fetch(url, { cache: 'no-cache' });
  if (!res.ok) throw new Error(`audio wasm: HTTP ${res.status} for ${url}`);
  const bytes = await res.arrayBuffer();
  const magic = new Uint8Array(bytes, 0, 4);
  if (magic[0] !== 0 || magic[1] !== 0x61 || magic[2] !== 0x73 || magic[3] !== 0x6d) throw new Error('audio wasm: not a WebAssembly module');
  return bytes;
}

/** @returns {{resume, event, setMasterVolume, setMusicVolume, setEffectsVolume, setMuted, suspend}} */
export function createAudio({ wasmUrl, onState = () => {} } = {}) {
  let ctx = null;
  let master = null;
  let backend = null; // { event(kind,a,b,c), close() }
  let starting = null;
  let masterVolume = 0.8;
  let muted = false;
  const sticky = new Map();

  const emit = (msg) => {
    try { onState(msg); } catch (e) { console.error(e); }
  };

  function applyGain() {
    if (master) master.gain.setTargetAtTime(muted ? 0 : masterVolume, ctx.currentTime, 0.03);
  }

  async function startWorklet() {
    const bytes = await fetchWasm(wasmUrl);
    await ctx.audioWorklet.addModule(new URL('./worklet.js', import.meta.url));
    const node = new AudioWorkletNode(ctx, 'nerd-audio', { numberOfInputs: 0, numberOfOutputs: 1, outputChannelCount: [2] });
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('audio worklet did not answer')), READY_TIMEOUT_MS);
      node.port.onmessage = (e) => {
        const m = e.data;
        if (m.type === 'ready') { clearTimeout(timer); resolve(); }
        else if (m.type === 'error') { clearTimeout(timer); reject(new Error(m.message)); }
      };
      node.onprocessorerror = () => reject(new Error('audio worklet processor error'));
      node.port.postMessage({ type: 'init', bytes: bytes.slice(0) });
    });
    node.port.onmessage = (e) => {
      const m = e.data;
      if (m.type === 'cpu') emit({ type: 'cpu', avgMs: m.avgMs, maxMs: m.maxMs, quantumMs: m.quantumMs, percent: (m.avgMs / m.quantumMs) * 100, measured: m.measured || 'live' });
      else if (m.type === 'error') emit({ type: 'error', message: m.message });
    };
    node.onprocessorerror = () => emit({ type: 'error', message: 'audio worklet processor error' });
    node.connect(master);
    return {
      mode: 'worklet',
      event: (kind, a, b, c) => node.port.postMessage({ type: 'event', kind, a, b, c }),
      close: () => { node.disconnect(); node.port.close(); },
    };
  }

  async function startFallback() {
    const bytes = await fetchWasm(wasmUrl);
    const { instance } = await WebAssembly.instantiate(bytes, {});
    const ex = instance.exports;
    ex.audio_init(ctx.sampleRate);
    let nextTime = ctx.currentTime + 0.05;
    let view = null;
    let viewBuffer = null;
    let sum = 0;
    let max = 0;
    let n = 0;
    let lastReport = performance.now();
    const fill = () => {
      while (nextTime - ctx.currentTime < AHEAD_S) {
        const t0 = performance.now();
        ex.audio_render(CHUNK);
        const dt = performance.now() - t0;
        const buf = ex.memory.buffer;
        if (buf !== viewBuffer) { viewBuffer = buf; view = new Float32Array(buf, ex.audio_out_ptr(), 4096 * 2); }
        const ab = ctx.createBuffer(2, CHUNK, ctx.sampleRate);
        const l = ab.getChannelData(0);
        const r = ab.getChannelData(1);
        for (let i = 0, j = 0; i < CHUNK; i++, j += 2) { l[i] = view[j]; r[i] = view[j + 1]; }
        const src = ctx.createBufferSource();
        src.buffer = ab;
        src.connect(master);
        src.start(Math.max(nextTime, ctx.currentTime));
        nextTime += CHUNK / ctx.sampleRate;
        sum += dt / (CHUNK / QUANTUM); // per 128-frame quantum
        max = Math.max(max, dt / (CHUNK / QUANTUM));
        n++;
      }
      const now = performance.now();
      if (now - lastReport >= 500 && n > 0) {
        const q = (QUANTUM / ctx.sampleRate) * 1000;
        emit({ type: 'cpu', avgMs: sum / n, maxMs: max, quantumMs: q, percent: (sum / n / q) * 100, measured: 'live' });
        sum = 0; max = 0; n = 0; lastReport = now;
      }
    };
    const timer = setInterval(fill, 40);
    fill();
    return {
      mode: 'fallback',
      event: (kind, a, b, c) => ex.audio_event(kind >>> 0, a, b, c),
      close: () => clearInterval(timer),
    };
  }

  async function start() {
    if (!wasmUrl) throw new Error('createAudio: wasmUrl is required');
    if (!ctx) {
      const Ctx = window.AudioContext || window.webkitAudioContext;
      if (!Ctx) throw new Error('Web Audio is not available in this browser');
      ctx = new Ctx({ latencyHint: 'interactive' });
      ctx.onstatechange = () => emit({ type: 'context', state: ctx.state });
      master = ctx.createGain();
      master.connect(ctx.destination);
      applyGain();
    }
    await ctx.resume();
    let b = null;
    if (ctx.audioWorklet) {
      try {
        b = await startWorklet();
      } catch (err) {
        console.warn('Audio worklet unavailable, using the main-thread fallback:', err.message);
      }
    }
    if (!b) b = await startFallback();
    backend = b;
    emit({ type: 'mode', mode: b.mode, sampleRate: ctx.sampleRate });
    emit({ type: 'context', state: ctx.state });
    for (const [kind, args] of sticky) b.event(kind, ...args);
  }

  return {
    /** Start or resume audio. Call from a user gesture. */
    async resume() {
      try {
        if (!backend) {
          starting ??= start().finally(() => { starting = null; });
          await starting;
        } else if (ctx.state !== 'running') {
          await ctx.resume();
        }
      } catch (err) {
        emit({ type: 'error', message: String(err && err.message ? err.message : err) });
        throw err;
      }
    },
    event(kind, a = 0, b = 0, c = 0) {
      if (STICKY.has(kind)) sticky.set(kind, [a, b, c]);
      if (backend) backend.event(kind, a, b, c);
    },
    setMasterVolume(v) { masterVolume = Math.min(1, Math.max(0, Number(v) || 0)); applyGain(); },
    setMusicVolume(v) { this.event(100, Math.min(1, Math.max(0, Number(v) || 0)), 0, 0); },
    setEffectsVolume(v) { this.event(101, Math.min(1, Math.max(0, Number(v) || 0)), 0, 0); },
    setMuted(m) { muted = !!m; applyGain(); },
    async suspend() { if (ctx && ctx.state === 'running') await ctx.suspend(); },
  };
}

/**
 * Entry used by main.js: builds the audio object from dist/manifest.json, starts it on the first user gesture and
 * returns it (or the stub it was given when the audio module is not built).
 */
export async function initAudio(stub) {
  let wasmUrl;
  try {
    const manifestUrl = new URL('../../dist/manifest.json', import.meta.url);
    const manifest = await (await fetch(manifestUrl, { cache: 'no-cache' })).json();
    if (!manifest.audio || /[\\/]/.test(manifest.audio)) throw new Error('manifest has no audio module');
    wasmUrl = new URL(manifest.audio, manifestUrl).href;
  } catch (err) {
    console.info('Audio module not available:', err.message);
    return stub;
  }
  const audio = createAudio({ wasmUrl, onState: (m) => { if (m.type === 'error') console.warn('audio:', m.message); } });
  const start = () => { audio.resume().catch(() => {}); };
  for (const type of ['pointerdown', 'keydown']) window.addEventListener(type, start, { once: true, capture: true });
  return audio;
}
