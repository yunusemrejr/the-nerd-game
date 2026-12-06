// Error panel and F3 statistics overlay, both owned by the renderer lane. Self-contained: they carry their own
// style element so they still show when the page CSS failed to load. Colours follow docs/DESIGN.md.

const STYLE = `
.nerd-error{position:fixed;inset:0;z-index:100;display:grid;place-items:center;background:#0F1B3D;padding:16px}
.nerd-error__panel{max-width:min(720px,100%);max-height:90vh;overflow:auto;background:#EEF3FA;color:#0F1B3D;border:2px solid #0F1B3D;
  clip-path:polygon(12px 0,100% 0,100% 100%,0 100%,0 12px);padding:24px;font:16px/1.5 system-ui,"Segoe UI",Roboto,"Helvetica Neue",Arial,sans-serif}
.nerd-error__title{margin:0 0 8px;font-size:25px;font-weight:700}
.nerd-error__detail{margin:0;white-space:pre-wrap;word-break:break-word;font-size:13px;color:#3A4A78}
.nerd-error__hint{margin:16px 0 0;font-size:16px}
.nerd-stats{position:fixed;top:8px;right:8px;z-index:90;background:#EEF3FA;color:#0F1B3D;border:2px solid #0F1B3D;
  clip-path:polygon(12px 0,100% 0,100% 100%,0 100%,0 12px);padding:8px 12px 8px 16px;font:13px/1.35 system-ui,"Segoe UI",Roboto,Arial,sans-serif;
  font-variant-numeric:tabular-nums;pointer-events:none;min-width:208px}
.nerd-stats[hidden]{display:none}
.nerd-stats canvas{display:block;width:192px;height:36px;margin-top:4px}
.nerd-stats b{font-weight:700}
`;

let styled = false;
function ensureStyle() {
  if (styled) return;
  const s = document.createElement('style');
  s.textContent = STYLE;
  document.head.append(s);
  styled = true;
}

export function showError(title, detail, hint = '') {
  ensureStyle();
  let root = document.querySelector('.nerd-error');
  if (!root) {
    root = document.createElement('div');
    root.className = 'nerd-error';
    root.setAttribute('role', 'alert');
    root.innerHTML = '<div class="nerd-error__panel"><h1 class="nerd-error__title"></h1><pre class="nerd-error__detail"></pre><p class="nerd-error__hint"></p></div>';
    document.body.append(root);
  }
  root.querySelector('.nerd-error__title').textContent = title;
  root.querySelector('.nerd-error__detail').textContent = detail;
  root.querySelector('.nerd-error__hint').textContent = hint;
  console.error(`${title}\n${detail}`);
}

/** F3 overlay: frame time p50 and p99 over the last 240 frames, a frame-time strip, renderer counters. */
export class StatsOverlay {
  constructor() {
    ensureStyle();
    this.el = document.createElement('div');
    this.el.className = 'nerd-stats';
    this.el.hidden = true;
    this.text = document.createElement('div');
    this.cv = document.createElement('canvas');
    this.cv.width = 192; this.cv.height = 36;
    this.ctx = this.cv.getContext('2d');
    this.el.append(this.text, this.cv);
    document.body.append(this.el);
    this.ring = new Float32Array(240);
    this.sorted = new Float32Array(240);
    this.n = 0; this.idx = 0; this.acc = 0;
  }

  toggle() { this.el.hidden = !this.el.hidden; }
  get visible() { return !this.el.hidden; }

  /** Per frame: record only (no allocation). */
  push(ms, dt) {
    this.ring[this.idx] = ms;
    this.idx = (this.idx + 1) % 240;
    if (this.n < 240) this.n++;
    this.acc += dt;
  }

  percentile(p) {
    const n = this.n;
    if (!n) return 0;
    for (let i = 0; i < n; i++) this.sorted[i] = this.ring[i];
    this.sorted.subarray(0, n).sort();
    return this.sorted[Math.min(n - 1, Math.floor(p * n))];
  }

  /** At 4 Hz when visible. */
  refresh(r, extra) {
    if (this.acc < 0.25 || this.el.hidden) return;
    this.acc = 0;
    const s = r.stats;
    const p50 = this.percentile(0.5), p99 = this.percentile(0.99);
    this.text.innerHTML = `<b>${(1000 / Math.max(p50, 0.1)).toFixed(0)} fps</b> &nbsp; p50 ${p50.toFixed(1)} ms &nbsp; p99 ${p99.toFixed(1)} ms<br>` +
      `GPU ${s.gpuMs ? s.gpuMs.toFixed(1) + ' ms' : 'n/a'} &nbsp; ${s.rw}x${s.rh} (${Math.round(s.scale * 100)}%)<br>` +
      `${s.drawCalls} draws &nbsp; ${(s.triangles / 1000).toFixed(0)}k tris &nbsp; ${s.instances} inst<br>` +
      `${s.meshes} meshes &nbsp; ${extra.chunks | 0} chunks &nbsp; ${s.pending} pending<br>` +
      `MSAA ${s.msaa || 'off'} &nbsp; ${s.hdr ? 'HDR' : 'LDR'} &nbsp; Q${s.quality} &nbsp; wasm ${extra.memMb.toFixed(1)} MB`;
    const c = this.ctx;
    c.clearRect(0, 0, 192, 36);
    c.fillStyle = '#DCE5F2'; c.fillRect(0, 0, 192, 36);
    c.strokeStyle = '#B8C7E0'; c.lineWidth = 1;
    const y16 = 36 - (16.7 / 33.4) * 36;
    c.beginPath(); c.moveTo(0, y16); c.lineTo(192, y16); c.stroke();
    c.fillStyle = '#0F1B3D';
    for (let i = 0; i < this.n; i++) {
      const v = this.ring[(this.idx + 240 - this.n + i) % 240];
      const hgt = Math.min(36, (v / 33.4) * 36);
      c.fillRect((i / 240) * 192, 36 - hgt, 0.8, hgt);
    }
  }
}
