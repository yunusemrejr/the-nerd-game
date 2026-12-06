// A small JS mesh builder for the dev fixture: flat-shaded triangles, seeded colour jitter, baked vertical AO.
// Output matches nerd-gfx Vertex (20 bytes: f32x3 pos, snorm8x3 normal + material id, unorm8x3 colour + emissive).

export function hex(s) {
  const n = parseInt(s.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

export function rng(seed) {
  let s = (seed >>> 0) || 1;
  return () => {
    s = (s + 0x6D2B79F5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export class MeshKit {
  constructor(seed = 1) {
    this.r = rng(seed);
    this.v = [];                 // x y z nx ny nz mat r g b em
    this.t = { x: 0, y: 0, z: 0, yaw: 0, s: 1 };
    this.jitter = 0.05;
    this.ao = 0;                 // 0..1 darkening at the lowest y of a primitive
  }

  at(x, y, z, yaw = 0, s = 1) { this.t = { x, y, z, yaw, s }; return this; }

  _xf(p) {
    const { x, y, z, yaw, s } = this.t;
    const c = Math.cos(yaw), si = Math.sin(yaw);
    return [x + (p[0] * c + p[2] * si) * s, y + p[1] * s, z + (-p[0] * si + p[2] * c) * s];
  }

  /** One triangle, counter-clockwise from the front. col is [r,g,b] 0..255. aoY = per-vertex AO multipliers. */
  tri(a, b, c, col, mat = 0, em = 0, ao = null) {
    const A = this._xf(a), B = this._xf(b), C = this._xf(c);
    const ux = B[0] - A[0], uy = B[1] - A[1], uz = B[2] - A[2];
    const vx = C[0] - A[0], vy = C[1] - A[1], vz = C[2] - A[2];
    let nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
    const l = Math.hypot(nx, ny, nz);
    if (l < 1e-9) return;
    nx /= l; ny /= l; nz /= l;
    const j = 1 + (this.r() - 0.5) * 2 * this.jitter;
    const jr = 1 + (this.r() - 0.5) * this.jitter, jb = 1 + (this.r() - 0.5) * this.jitter;
    const base = [col[0] * j * jr, col[1] * j, col[2] * j * jb];
    const P = [A, B, C];
    for (let i = 0; i < 3; i++) {
      const k = ao ? ao[i] : 1;
      this.v.push(P[i][0], P[i][1], P[i][2], nx, ny, nz, mat, base[0] * k, base[1] * k, base[2] * k, em);
    }
  }

  quad(a, b, c, d, col, mat = 0, em = 0, ao = null) {
    this.tri(a, b, c, col, mat, em, ao ? [ao[0], ao[1], ao[2]] : null);
    this.tri(a, c, d, col, mat, em, ao ? [ao[0], ao[2], ao[3]] : null);
  }

  /** Axis-aligned box centred at (cx,cy,cz). cols: one colour or {top, side, bottom}. */
  box(cx, cy, cz, sx, sy, sz, cols, mat = 0, em = 0) {
    const c = Array.isArray(cols) ? { top: cols, side: cols, bottom: cols } : cols;
    const x0 = cx - sx / 2, x1 = cx + sx / 2, y0 = cy - sy / 2, y1 = cy + sy / 2, z0 = cz - sz / 2, z1 = cz + sz / 2;
    const lo = 1 - this.ao, e = c.em ?? em;
    this.quad([x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0], c.top, mat, e);
    this.quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1], c.bottom, mat, e);
    this.quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1], c.side, mat, e, [lo, lo, 1, 1]);
    this.quad([x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0], c.side, mat, e, [lo, lo, 1, 1]);
    this.quad([x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1], c.side, mat, e, [lo, lo, 1, 1]);
    this.quad([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0], c.side, mat, e, [lo, lo, 1, 1]);
  }

  /** Frustum of a cone along +Y from y0 with radii r0 (bottom) and r1 (top). wob jitters the rim radius. */
  cyl(cx, y0, cz, r0, r1, h, seg, col, mat = 0, em = 0, wob = 0, capTop = true, capBot = true) {
    const pts0 = [], pts1 = [];
    for (let i = 0; i < seg; i++) {
      const a = (i / seg) * Math.PI * 2, w0 = 1 + (this.r() - 0.5) * wob, w1 = 1 + (this.r() - 0.5) * wob;
      pts0.push([cx + Math.cos(a) * r0 * w0, y0, cz + Math.sin(a) * r0 * w0]);
      pts1.push([cx + Math.cos(a) * r1 * w1, y0 + h, cz + Math.sin(a) * r1 * w1]);
    }
    const lo = 1 - this.ao;
    const top = [cx, y0 + h, cz], bot = [cx, y0, cz];
    for (let i = 0; i < seg; i++) {
      const j = (i + 1) % seg;
      const colSide = Array.isArray(col) ? col : col.side;
      if (r1 < 1e-5) this.tri(pts0[j], pts0[i], top, colSide, mat, em, [lo, lo, 1]);
      else this.quad(pts0[j], pts0[i], pts1[i], pts1[j], colSide, mat, em, [lo, lo, 1, 1]);
      if (capTop && r1 > 1e-5) this.tri(top, pts1[j], pts1[i], Array.isArray(col) ? col : col.top, mat, em);
      if (capBot) this.tri(bot, pts0[i], pts0[j], Array.isArray(col) ? col : col.bottom || col.side, mat, em);
    }
  }

  /** Icosphere-like ellipsoid: octahedron subdivided `sub` times, scaled to (rx, ry, rz). */
  sphere(cx, cy, cz, rx, ry, rz, sub, col, mat = 0, em = 0, rim = null, wob = 0) {
    let tris = [
      [[0, 1, 0], [0, 0, 1], [1, 0, 0]], [[0, 1, 0], [1, 0, 0], [0, 0, -1]], [[0, 1, 0], [0, 0, -1], [-1, 0, 0]], [[0, 1, 0], [-1, 0, 0], [0, 0, 1]],
      [[0, -1, 0], [1, 0, 0], [0, 0, 1]], [[0, -1, 0], [0, 0, -1], [1, 0, 0]], [[0, -1, 0], [-1, 0, 0], [0, 0, -1]], [[0, -1, 0], [0, 0, 1], [-1, 0, 0]],
    ];
    const mid = (a, b) => { const m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2]; const l = Math.hypot(...m); return [m[0] / l, m[1] / l, m[2] / l]; };
    for (let s = 0; s < sub; s++) {
      const n = [];
      for (const [a, b, c] of tris) { const ab = mid(a, b), bc = mid(b, c), ca = mid(c, a); n.push([a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]); }
      tris = n;
    }
    const lo = 1 - this.ao;
    const sx = this.r() * 1000;
    const P = (p) => {
      const w = wob ? 1 + wob * (Math.abs(Math.sin((p[0] * 12.9898 + p[1] * 78.233 + p[2] * 37.719 + sx) * 43758.5453) % 1) - 0.5) : 1;
      return [cx + p[0] * rx * w, cy + p[1] * ry * w, cz + p[2] * rz * w];
    };
    for (const [a, b, c] of tris) {
      const cc = rim ? (a[1] + b[1] + c[1] > 1.2 ? rim : col) : col;
      this.tri(P(a), P(b), P(c), cc, mat, em, [lo + (1 - lo) * (a[1] * 0.5 + 0.5), lo + (1 - lo) * (b[1] * 0.5 + 0.5), lo + (1 - lo) * (c[1] * 0.5 + 0.5)]);
    }
  }

  /** Pack into a 20-byte vertex buffer. Optional indexing is left to callers that know their mesh is shared. */
  build() {
    const n = this.v.length / 11;
    const buf = new ArrayBuffer(n * 20);
    const f = new Float32Array(buf), u = new Uint32Array(buf);
    const q = (x) => Math.max(-127, Math.min(127, Math.round(x * 127))) & 255;
    const c8 = (x) => Math.max(0, Math.min(255, Math.round(x)));
    for (let i = 0; i < n; i++) {
      const o = i * 11, w = i * 5;
      f[w] = this.v[o]; f[w + 1] = this.v[o + 1]; f[w + 2] = this.v[o + 2];
      u[w + 3] = q(this.v[o + 3]) | (q(this.v[o + 4]) << 8) | (q(this.v[o + 5]) << 16) | ((this.v[o + 6] & 255) << 24);
      u[w + 4] = (c8(this.v[o + 7]) | (c8(this.v[o + 8]) << 8) | (c8(this.v[o + 9]) << 16) | (c8(this.v[o + 10]) << 24)) >>> 0;
    }
    return { bytes: new Uint8Array(buf), vcount: n };
  }
}

/** Pack a shared-vertex grid mesh (positions, one normal, material) with u32 indices. */
export function packIndexed(positions, normal, mat, col, em, indices) {
  const n = positions.length / 3;
  const buf = new ArrayBuffer(n * 20);
  const f = new Float32Array(buf), u = new Uint32Array(buf);
  const q = (x) => Math.max(-127, Math.min(127, Math.round(x * 127))) & 255;
  const packN = q(normal[0]) | (q(normal[1]) << 8) | (q(normal[2]) << 16) | ((mat & 255) << 24);
  const packC = (col[0] | (col[1] << 8) | (col[2] << 16) | (em << 24)) >>> 0;
  for (let i = 0; i < n; i++) {
    f[i * 5] = positions[i * 3]; f[i * 5 + 1] = positions[i * 3 + 1]; f[i * 5 + 2] = positions[i * 3 + 2];
    u[i * 5 + 3] = packN; u[i * 5 + 4] = packC;
  }
  return { bytes: new Uint8Array(buf), vcount: n, indices: new Uint32Array(indices) };
}
