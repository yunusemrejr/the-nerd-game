// AudioWorkletProcessor that runs nerd_audio.wasm. The module bytes arrive over the port, the module is
// instantiated here, and each 128-frame quantum is rendered by Rust and copied into the output channels.

class NerdAudioProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.ex = null;
    this.view = null;
    this.viewBuffer = null;
    this.pending = [];
    this.now = typeof performance !== 'undefined' && performance.now ? () => performance.now() : null;
    this.sum = 0;
    this.max = 0;
    this.count = 0;
    this.nextReport = 0.5;
    this.port.onmessage = (e) => this.onMessage(e.data);
  }

  onMessage(m) {
    if (!m || typeof m !== 'object') return;
    if (m.type === 'init') this.init(m.bytes);
    else if (m.type === 'event') {
      if (this.ex) this.ex.audio_event(m.kind >>> 0, +m.a || 0, +m.b || 0, +m.c || 0);
      else if (this.pending.length < 256) this.pending.push(m);
    } else if (m.type === 'seed' && this.ex) {
      this.ex.audio_set_seed(m.lo >>> 0, m.hi >>> 0);
    }
  }

  async init(bytes) {
    try {
      const { instance } = await WebAssembly.instantiate(bytes, {});
      const ex = instance.exports;
      ex.audio_init(sampleRate);
      // AudioWorkletGlobalScope has no performance.now() in some browsers; without a fine clock, time a silent
      // burst of a busy scene once with Date.now() before the node starts producing sound.
      const bench = this.now ? null : this.calibrate(ex);
      this.ex = ex;
      for (const m of this.pending) ex.audio_event(m.kind >>> 0, +m.a || 0, +m.b || 0, +m.c || 0);
      this.pending.length = 0;
      this.port.postMessage({ type: 'ready', sampleRate, timed: this.now !== null });
      if (bench) this.port.postMessage({ type: 'cpu', ...bench });
    } catch (err) {
      this.port.postMessage({ type: 'error', message: `wasm instantiate failed in the worklet: ${err && err.message ? err.message : err}` });
    }
  }

  /** Mean render time per quantum of a busy scene, measured over about 1000 quanta, then the engine is reset. */
  calibrate(ex) {
    const quanta = 1000;
    ex.audio_set_seed(1, 0);
    ex.audio_init(sampleRate);
    ex.audio_event(2, 0.7, 0.4, 0.6);
    ex.audio_event(3, 4, 20, 0);
    ex.audio_event(4, 0.7, 0.4, 0.8);
    ex.audio_event(9, 9, 0, 0);
    ex.audio_event(10, 0.3, 0, 0);
    const t0 = Date.now();
    for (let i = 0; i < quanta; i++) {
      if (i % 40 === 0) ex.audio_event(1, i % 7, 4.5, 0.1);
      ex.audio_render(128);
    }
    const ms = (Date.now() - t0) / quanta;
    ex.audio_init(sampleRate);
    return { avgMs: ms, maxMs: ms, quantumMs: (128 / sampleRate) * 1000, measured: 'benchmark' };
  }

  process(_inputs, outputs) {
    const out = outputs[0];
    const ex = this.ex;
    if (!ex || !out || out.length < 2) return true;
    const frames = out[0].length;
    const t0 = this.now ? this.now() : 0;
    ex.audio_render(frames);
    // The wasm memory can grow and replace its buffer; rebuild the view only then.
    const buf = ex.memory.buffer;
    if (buf !== this.viewBuffer || this.view.length < frames * 2) {
      this.viewBuffer = buf;
      this.view = new Float32Array(buf, ex.audio_out_ptr(), 4096 * 2);
    }
    const v = this.view;
    const l = out[0];
    const r = out[1];
    for (let i = 0, j = 0; i < frames; i++, j += 2) {
      l[i] = v[j];
      r[i] = v[j + 1];
    }
    if (this.now) {
      const dt = this.now() - t0;
      this.sum += dt;
      if (dt > this.max) this.max = dt;
      this.count++;
      if (currentTime >= this.nextReport) {
        this.nextReport = currentTime + 0.5;
        this.port.postMessage({ type: 'cpu', avgMs: this.sum / this.count, maxMs: this.max, quantumMs: (frames / sampleRate) * 1000 });
        this.sum = 0;
        this.max = 0;
        this.count = 0;
      }
    }
    return true;
  }
}

registerProcessor('nerd-audio', NerdAudioProcessor);
