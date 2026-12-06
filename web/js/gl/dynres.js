// Dynamic resolution and GPU timing.
//
// Heuristic (all numbers are the defaults below, quantised in 0.05 steps, range 0.5 .. 1.0):
//  * Pressure signal: GPU time from EXT_disjoint_timer_query_webgl2 when it exists (an EMA over frames),
//    otherwise the rAF interval. A capped rAF interval sits at 16.7 ms while healthy, so it can only tell
//    "missed vsync" (> 17.9 ms), never how much headroom there is.
//  * Drop: when 8 of the last 12 frames are over budget (GPU > 14.0 ms, or interval > 17.9 ms) and 0.6 s have
//    passed since the last change, scale *= 0.92 (proportionally more when the GPU time is far over).
//  * Raise: only after 2.5 s of continuous headroom (GPU < 9.5 ms) and 4 s since the last drop, by +0.05.
//    Without a GPU timer there is no headroom signal, so the controller probes upward every `probe` seconds.
//  * Hysteresis: a drop within 6 s of a raise doubles the wait before the next raise (4 s up to 32 s); a long calm
//    period halves it again. The 14.0 / 9.5 ms gap is wider than one step costs (5% of pixels ~ 5% of time).

const BUDGET_OVER_GPU = 14.0;
const BUDGET_UNDER_GPU = 9.5;
const BUDGET_OVER_FRAME = 17.9;
const STEP = 0.05;
const MIN_SCALE = 0.5;

export class DynamicResolution {
  constructor(initial = 1) {
    this.scale = initial;
    this.auto = true;
    this.min = MIN_SCALE;
    this.max = 1;
    this.over = new Uint8Array(12);
    this.overIdx = 0;
    this.sinceChange = 0;      // seconds
    this.sinceDrop = 99;       // seconds
    this.sinceRaise = 99;
    this.headroom = 0;         // seconds of continuous headroom
    this.raiseWait = 4;        // seconds
    this.calm = 0;
    this.gpuEma = 0;
    this.frameEma = 16.7;
    this.changed = false;
  }

  /** @param dt seconds, @param frameMs rAF interval, @param gpuMs GPU time in ms or 0 when unknown. Returns the scale. */
  update(dt, frameMs, gpuMs) {
    this.changed = false;
    if (!this.auto) return this.scale;
    this.sinceChange += dt; this.sinceDrop += dt; this.sinceRaise += dt;
    this.frameEma += (Math.min(frameMs, 100) - this.frameEma) * 0.1;
    const haveGpu = gpuMs > 0;
    if (haveGpu) this.gpuEma = this.gpuEma ? this.gpuEma + (gpuMs - this.gpuEma) * 0.15 : gpuMs;
    const over = haveGpu ? this.gpuEma > BUDGET_OVER_GPU : frameMs > BUDGET_OVER_FRAME;
    this.over[this.overIdx] = over ? 1 : 0;
    this.overIdx = (this.overIdx + 1) % 12;
    let overCount = 0;
    for (let i = 0; i < 12; i++) overCount += this.over[i];

    if (overCount >= 8 && this.sinceChange > 0.6 && this.scale > this.min) {
      const k = haveGpu ? Math.min(0.95, Math.max(0.8, (BUDGET_OVER_GPU - 1.5) / this.gpuEma)) : 0.92;
      this._set(Math.max(this.min, Math.floor(this.scale * k / STEP) * STEP));
      if (this.sinceRaise < 6) this.raiseWait = Math.min(32, this.raiseWait * 2);
      this.sinceDrop = 0; this.headroom = 0; this.over.fill(0);
      return this.scale;
    }

    const headroomNow = haveGpu ? this.gpuEma < BUDGET_UNDER_GPU : !over;
    this.headroom = headroomNow ? this.headroom + dt : 0;
    if (this.headroom > 30 && this.raiseWait > 4) { this.raiseWait = Math.max(4, this.raiseWait / 2); this.headroom = 0; }
    const needed = haveGpu ? 2.5 : this.raiseWait + 2;
    if (this.scale < this.max && this.headroom > needed && this.sinceDrop > this.raiseWait && this.sinceChange > 1) {
      this._set(Math.min(this.max, Math.round((this.scale + STEP) / STEP) * STEP));
      this.sinceRaise = 0; this.headroom = 0;
    }
    return this.scale;
  }

  _set(s) {
    if (s === this.scale) return;
    this.scale = Math.round(s * 100) / 100;
    this.sinceChange = 0;
    this.changed = true;
  }

  force(s) { this.scale = Math.min(this.max, Math.max(this.min, s)); this.changed = true; }
}

/** GPU time per frame from EXT_disjoint_timer_query_webgl2, polled a few frames late. Zero when unavailable. */
export class GpuTimer {
  constructor(gl) {
    this.gl = gl;
    this.ext = gl.getExtension('EXT_disjoint_timer_query_webgl2');
    this.queries = [];
    this.pending = [];
    this.pendingCount = 0;
    this.active = null;
    this.ms = 0;
    if (this.ext) for (let i = 0; i < 4; i++) { this.queries.push(gl.createQuery()); this.pending.push(false); }
    this.next = 0;
  }

  get available() { return !!this.ext; }

  begin() {
    if (!this.ext) return;
    const i = this.next;
    if (this.pending[i]) return;                    // ring full: skip this frame
    this.gl.beginQuery(this.ext.TIME_ELAPSED_EXT, this.queries[i]);
    this.active = i;
  }

  end() {
    if (!this.ext || this.active === null) return;
    this.gl.endQuery(this.ext.TIME_ELAPSED_EXT);
    this.pending[this.active] = true;
    this.next = (this.active + 1) % this.queries.length;
    this.active = null;
  }

  poll() {
    if (!this.ext) return this.ms;
    const gl = this.gl;
    const disjoint = gl.getParameter(this.ext.GPU_DISJOINT_EXT);
    for (let i = 0; i < this.queries.length; i++) {
      if (!this.pending[i]) continue;
      if (!gl.getQueryParameter(this.queries[i], gl.QUERY_RESULT_AVAILABLE)) continue;
      this.pending[i] = false;
      if (disjoint) continue;
      this.ms = gl.getQueryParameter(this.queries[i], gl.QUERY_RESULT) / 1e6;
    }
    return this.ms;
  }
}
