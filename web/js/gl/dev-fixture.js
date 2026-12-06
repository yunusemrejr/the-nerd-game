// A JS stand-in for nerd_game.wasm: fabricates an ABI v1 packet in real WebAssembly.Memory so the renderer,
// loader and main loop run the exact same code path as with the Rust core.
//
// Scene: Kelvin Island clearing at dusk-to-night: faceted terrain chunks streamed under the upload budget,
// instanced spruce and rocks, a lit brick station with a dissolvable roof, lamps, a frozen pond, the Margin patch,
// a hopping hare, and Yunoko with an ink contour. The DAY_KEYS table below is the lighting recipe the renderer is tuned to;
// the Rust world lane can port it as is.
import * as M from './mat4.js';
import { MeshKit, hex, rng, packIndexed } from './meshkit.js';
import { MAGIC, VERSION, HDR, FLAG, PASS, DRAW, MATERIAL as MT } from './abi.js';

const sm = (a, b, x) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
const lerp = (a, b, t) => a + (b - a) * t;
const hx = (s) => hex(s).map((v) => v / 255);

// Lighting keyframes by sun elevation (sin of the angle above the horizon). Colours are sRGB as authored.
// sun = light colour, sunI = intensity, amb = ambient intensity, fog = density per metre.
export const DAY_KEYS = [
  { e: -0.35, top: '#070C28', hor: '#1B2A5C', fog: '#16224A', sun: '#9DB4FF', sunI: 0.55, amb: 0.55, fogD: 0.0075 },
  { e: -0.10, top: '#17205C', hor: '#4C4488', fog: '#322F6C', sun: '#9DB4FF', sunI: 0.35, amb: 0.50, fogD: 0.0085 },
  { e: 0.02, top: '#3E4A94', hor: '#E58F7A', fog: '#C98A98', sun: '#FF9A5A', sunI: 1.9, amb: 0.62, fogD: 0.0090 },
  { e: 0.13, top: '#8FA3D9', hor: '#F3C9B8', fog: '#E3C6D0', sun: '#FFC48A', sunI: 2.5, amb: 0.78, fogD: 0.0075 },
  { e: 0.32, top: '#7D9CDA', hor: '#DCE5F3', fog: '#CCD9EC', sun: '#FFE8CE', sunI: 2.8, amb: 0.88, fogD: 0.0062 },
  { e: 0.60, top: '#6C93D6', hor: '#D4E3F5', fog: '#C6D7EE', sun: '#FFF3E0', sunI: 3.0, amb: 0.95, fogD: 0.0058 },
];

function hashN(x, z) {
  let h = (x * 374761393 + z * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}
function vnoise(x, z) {
  const ix = Math.floor(x), iz = Math.floor(z), fx = x - ix, fz = z - iz;
  const ux = fx * fx * (3 - 2 * fx), uz = fz * fz * (3 - 2 * fz);
  return lerp(lerp(hashN(ix, iz), hashN(ix + 1, iz), ux), lerp(hashN(ix, iz + 1), hashN(ix + 1, iz + 1), ux), uz);
}
function fbm(x, z, o = 4) {
  let s = 0, a = 0.5;
  for (let i = 0; i < o; i++) { s += a * vnoise(x, z); x = x * 2.03 + 11.7; z = z * 2.03 + 5.3; a *= 0.5; }
  return s;
}

const POND = { x: -15, z: 10, r: 7.6 };
const FLAT_SPOTS = [[6, -8, 8], [6, -2.4, 12], [-4, 3.0, 12], [-0.4, 12, 12], [8, -4, 9], [8, -10, 7], [-1, 6, 7]];
const CLEARING = { x: 2, z: -4 };

export function terrainHeight(x, z) {
  const dc = Math.hypot(x - CLEARING.x, z - CLEARING.z);
  const flat = 1 - sm(13, 34, dc);                                     // 1 inside the clearing
  let h = (fbm(x * 0.017, z * 0.017) - 0.4) * 30 + (fbm(x * 0.06 + 40, z * 0.06) - 0.4) * 3.2;
  const ridge = Math.abs(vnoise(x * 0.03 + 9, z * 0.03) - 0.5) * 2;     // folded outcrops
  h += (1 - ridge) * (1 - ridge) * 7 * sm(0.2, 0.7, vnoise(x * 0.01, z * 0.01 + 3));
  const hz = h * (1 - flat);
  const dp = Math.hypot(x - POND.x, z - POND.z);
  // low rolling bumps in the clearing, flattened under the props so their ground discs sit true
  let spot = 0;
  for (const [sx, sz, sr] of FLAT_SPOTS) spot = Math.max(spot, 1 - sm(sr * 0.55, sr, Math.hypot(x - sx, z - sz)));
  const bump = (fbm(x * 0.11 + 3, z * 0.11) - 0.4) * 1.5 * flat * (1 - spot);
  return hz - 1.3 * (1 - sm(0, POND.r + 2.5, dp)) * (1 - sm(34, 70, dc)) + bump;
}

class Fixture {
  constructor(params) {
    this.p = params;
    this.pages = 384;
    this.memory = new WebAssembly.Memory({ initial: this.pages, maximum: 1024 });
    this.mem = this.memory.buffer;
    this.u8 = new Uint8Array(this.mem); this.u32 = new Uint32Array(this.mem); this.f32 = new Float32Array(this.mem);
    this.OFF = { header: 0, uniforms: 0x100, stats: 0x400, ops: 0x500, draws: 0x4000, labels: 0x8000, audio: 0x8400, text: 0x8800, ui: 0x9800, inst: 0x10000, stage: 0x80000 };
    this.stageTop = this.OFF.stage;
    this.meshes = [];
    this.uiQueue = [];
    this.frame = 0; this.time = 0;
    this.keys = new Set();
    this.yaw = parseFloat(params.yaw ?? '0.62'); this.pitch = parseFloat(params.pitch ?? '0.30'); this.dist = parseFloat(params.dist ?? '6.4');
    this.player = { x: 0.5, z: 5.5, yaw: 0.6, walk: 0, speed: 0 };
    this.tod = parseFloat(params.tod ?? '0.76');
    this.snow = parseFloat(params.snow ?? '0'); this.rain = parseFloat(params.rain ?? '0');
    this.auroraSet = params.aurora != null ? parseFloat(params.aurora) : null;
    this.anim = params.anim === '1';
    this.interior = params.interior === '1';
    this.margin = params.margin === '1';
    this.wind = parseFloat(params.wind ?? '3');
    this.cam = { x: 0, y: 0, z: 0 };
    this.vp = M.create(); this.view = M.create(); this.proj = M.create(); this.lvp = M.create(); this.lview = M.create(); this.lproj = M.create();
    this.width = 1280; this.height = 720;
    this.footTimer = 0; this.uiTimer = 0;
    this.encoder = new TextEncoder();
    this.build();
    this.postUi({ t: 'loading', step: 4, of: 4, label: 'Ready' });
  }

  // ---- memory ------------------------------------------------------------------------------------

  stage(bytes) {
    const p = (this.stageTop + 15) & ~15;
    this.u8.set(bytes, p);
    this.stageTop = p + bytes.length;
    return p;
  }

  addMesh(key, built, indexed = false) {
    const vptr = this.stage(built.bytes);
    let iptr = 0, icount = 0;
    if (indexed) { iptr = this.stage(new Uint8Array(built.indices.buffer)); icount = built.indices.length; }
    this.meshes.push({ key, vptr, vbytes: built.bytes.length, indexed, iptr, icount, vcount: built.vcount, acked: false, tris: (indexed ? icount : built.vcount) / 3 });
    return key;
  }

  postUi(o) { this.uiQueue.push(JSON.stringify(o)); }

  // ---- scene -------------------------------------------------------------------------------------

  build() {
    const rnd = rng(parseInt(this.p.seed ?? '7', 10) || 7);
    this.rnd = rnd;
    const snowC = hex('#E6ECF6'), stoneC = hex('#7C8296');

    // terrain chunks: 9 x 9 of 32 m with 2 m cells, flat shaded, slope decides snow or stone, AO from concavity
    this.chunks = [];
    const N = 17, CELL = 2, CH = 32;
    for (let cz = -4; cz <= 4; cz++) for (let cx = -4; cx <= 4; cx++) {
      const kit = new MeshKit(1000 + cx * 37 + cz * 101); kit.jitter = 0.025;
      const ox = cx * CH, oz = cz * CH;
      const H = new Float32Array(N * N);
      for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) H[j * N + i] = terrainHeight(ox + i * CELL, oz + j * CELL);
      const gh = (x, z) => terrainHeight(ox + x * CELL, oz + z * CELL);
      for (let j = 0; j < N - 1; j++) for (let i = 0; i < N - 1; i++) {
        const P = (a, b) => [a * CELL, H[b * N + a], b * CELL];
        const quadTris = ((i + j) & 1) ? [[P(i, j), P(i, j + 1), P(i + 1, j + 1)], [P(i, j), P(i + 1, j + 1), P(i + 1, j)]]
          : [[P(i, j), P(i, j + 1), P(i + 1, j)], [P(i + 1, j), P(i, j + 1), P(i + 1, j + 1)]];
        for (const [a, b, c] of quadTris) {
          const ux = b[0] - a[0], uy = b[1] - a[1], uz = b[2] - a[2], vx = c[0] - a[0], vy = c[1] - a[1], vz = c[2] - a[2];
          const ny = (uz * vx - ux * vz) / Math.hypot(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
          const wx = ox + (a[0] + b[0] + c[0]) / 3, wz = oz + (a[2] + b[2] + c[2]) / 3;
          const rocky = ny < 0.80 - 0.05 * (vnoise(wx * 0.2, wz * 0.2) - 0.5);
          const drift = 0.95 + 0.10 * fbm(wx * 0.05, wz * 0.05, 3);
          const avg = (H[j * N + i] + H[(j + 1) * N + i] + H[j * N + i + 1] + H[(j + 1) * N + i + 1]) / 4;
          const ci = i + 0.5, cj = j + 0.5;
          const around = (gh(ci - 1.5, cj) + gh(ci + 1.5, cj) + gh(ci, cj - 1.5) + gh(ci, cj + 1.5)) / 4;
          const conc = Math.max(0, Math.min(0.2, (around - avg) * 0.08));
          const k = 1 - conc;
          const col = rocky ? stoneC.map((v) => v * (0.9 + 0.2 * vnoise(wx, wz))) : [snowC[0] * drift, snowC[1] * drift, snowC[2] * (drift + 0.02)];
          kit.tri(a, b, c, col, rocky ? MT.STONE : MT.SNOW, 0, [k, k, k]);
        }
      }
      const key = this.addMesh(100 + (cz + 4) * 9 + (cx + 4), kit.build());
      this.chunks.push({ key, wx: ox + 16, wz: oz + 16, ox, oz });
    }

    // snow skirt beyond the chunks and a distant ridge so the horizon has depth
    this.addMesh(300, this.ringMesh(140, 340, 48, 10, 8, (x, z) => terrainHeight(x, z) * 0.4 - 0.6, hex('#DDE5F2'), MT.SNOW));
    this.addMesh(301, this.ringMesh(320, 640, 72, 5, 14, (x, z) => {
      const d = Math.hypot(x, z); const t = sm(320, 440, d);
      return -1 + t * (50 + 140 * fbm(x * 0.006, z * 0.006, 4)) + 30 * t * Math.abs(vnoise(x * 0.02, z * 0.02) - 0.5);
    }, hex('#9AA6C4'), MT.STONE, true));

    // spruce variants
    const spruce = (seed, tiers, rBase, hStep) => {
      const k = new MeshKit(seed); k.jitter = 0.07; k.ao = 0.25;
      k.cyl(0, 0, 0, 0.16, 0.11, 1.5, 6, hex('#4A3426'), MT.MATTE, 0, 0.1, false, true);
      for (let t = 0; t < tiers; t++) {
        const y = 0.9 + t * hStep, r = rBase * (1 - t * 0.16);
        const c = hex(t % 2 ? '#1E4A47' : '#235248').map((v, i) => v * (0.82 + 0.05 * t));
        k.cyl(0, y, 0, r, 0.0, hStep * 1.9, 7, c, MT.FOLIAGE, 0, 0.28, false, true);
      }
      return k.build();
    };
    this.addMesh(400, spruce(41, 5, 1.55, 1.05));
    this.addMesh(401, spruce(42, 4, 1.35, 0.95));
    this.addMesh(402, spruce(43, 6, 1.7, 1.15));
    const rock = (seed, r) => { const k = new MeshKit(seed); k.ao = 0.35; k.jitter = 0.07; k.sphere(0, r * 0.18, 0, r, r * 0.62, r * 0.85, 1, hex('#7C8296'), MT.STONE, 0, hex('#9AA2B8'), 0.55); k.sphere(0, r * 0.62, 0, r * 0.62, r * 0.2, r * 0.52, 1, hex('#E6ECF6'), MT.SNOW, 0, null, 0.3); return k.build(); };
    this.addMesh(410, rock(51, 1.0));
    this.addMesh(411, rock(52, 0.7));

    // tree and rock placement
    this.trees = [[], [], []]; this.rocks = [[], []];
    for (let i = 0; i < 2600 && this.trees[0].length + this.trees[1].length + this.trees[2].length < 520; i++) {
      const a = rnd() * Math.PI * 2, d = 12 + Math.sqrt(rnd()) * 118;
      const x = CLEARING.x + Math.cos(a) * d, z = CLEARING.z + Math.sin(a) * d;
      if (Math.hypot(x - POND.x, z - POND.z) < POND.r + 1.5) continue;
      if (rnd() > sm(0.28, 0.62, fbm(x * 0.045 + 7, z * 0.045)) * (0.25 + 0.75 * sm(15, 40, d)) + 0.04) continue;
      const hgt = terrainHeight(x, z);
      if (hgt > 22) continue;
      this.trees[(rnd() * 3) | 0].push({ x, y: hgt, z, yaw: rnd() * 6.28, s: 0.7 + rnd() * 0.95 });
    }
    for (let i = 0; i < 90; i++) {
      const a = rnd() * Math.PI * 2, d = 9 + rnd() * 100;
      const x = CLEARING.x + Math.cos(a) * d, z = CLEARING.z + Math.sin(a) * d;
      if (Math.hypot(x - POND.x, z - POND.z) < POND.r + 0.5 || Math.hypot(x, z - 2) < 8) continue;
      this.rocks[rnd() < 0.5 ? 0 : 1].push({ x, y: terrainHeight(x, z) - 0.1, z, yaw: rnd() * 6.28, s: 0.6 + rnd() * 1.6 });
    }

    this.buildStation(); this.buildProps(); this.buildPlayer(); this.buildHare(); this.buildWaterAndIce();
  }

  ringMesh(r0, r1, seg, rings, cell, hf, col, mat, ridged = false) {
    const kit = new MeshKit(900 + r0); kit.jitter = 0.04;
    const P = (ri, si) => { const r = r0 + (r1 - r0) * (ri / rings), a = (si / seg) * Math.PI * 2; const x = Math.cos(a) * r, z = Math.sin(a) * r; return [x, hf(x, z), z]; };
    for (let ri = 0; ri < rings; ri++) for (let si = 0; si < seg; si++) {
      const a = P(ri, si), b = P(ri + 1, si), c = P(ri + 1, si + 1), d = P(ri, si + 1);
      for (const [p, q, r] of [[a, b, c], [a, c, d]]) {
        const hMean = (p[1] + q[1] + r[1]) / 3;
        const snowy = ridged ? hMean > 18 + 14 * vnoise(p[0] * 0.03, p[2] * 0.03) : true;
        const c2 = snowy ? hex('#E3EAF5') : hex('#8791AE');
        kit.tri(p, q, r, ridged ? c2 : col, snowy ? MT.SNOW : mat, 0);
      }
    }
    return kit.build();
  }

  buildStation() {
    const brick = hex('#B5533C'), trim = hex('#E6DCCB'), roofC = hex('#33406B'), frame = hex('#2B3558');
    const amber = hex('#FFB04A');
    const low = new MeshKit(60); low.ao = 0.3; low.jitter = 0.05;
    const up = new MeshKit(61); up.ao = 0.0; up.jitter = 0.05;
    const roof = new MeshKit(62); roof.jitter = 0.04;
    const inside = new MeshKit(63); inside.jitter = 0.05;
    const W = 7, D = 5, T = 0.3, HL = 1.1, HU = 1.5;
    // lower walls (always) and floor slab
    const wall = (kit, y, h) => {
      kit.box(0, y + h / 2, D / 2 - T / 2, W, h, T, brick);
      kit.box(0, y + h / 2, -D / 2 + T / 2, W, h, T, brick);
      kit.box(W / 2 - T / 2, y + h / 2, 0, T, h, D - 2 * T, brick);
      kit.box(-W / 2 + T / 2, y + h / 2, 0, T, h, D - 2 * T, brick);
    };
    low.box(0, 0.04, 0, W + 0.5, 0.08, D + 0.5, hex('#7C8296'), MT.STONE);
    wall(low, 0.08, HL);
    low.box(-1.2, 0.5, D / 2 + 0.05, 1.1, 1.0, 0.1, hex('#4B2E2A'));           // door
    low.box(-1.2, 0.5, D / 2 + 0.02, 1.35, 1.1, 0.06, trim);
    low.box(-1.2, 0.03, D / 2 + 0.6, 1.6, 0.06, 1.0, hex('#9AA3B8'), MT.STONE);   // step
    wall(up, 0.08 + HL, HU);
    // windows: emissive amber glass proud of the upper walls
    const win = (kit, cx, cy, cz, sx, sy, sz) => { kit.box(cx, cy, cz, sx + 0.14, sy + 0.14, sz + 0.02, frame); kit.box(cx, cy, cz + (sz > 0.04 ? 0 : 0.0), sx, sy, sz + 0.04, amber, MT.GLASS, 255); };
    win(up, 1.6, 0.08 + HL + 0.75, D / 2 + 0.03, 1.1, 0.8, 0.04);
    win(up, -2.0, 0.08 + HL + 0.75, D / 2 + 0.03, 1.1, 0.8, 0.04);
    win(up, 0.0, 0.08 + HL + 0.75, -D / 2 - 0.03, 1.4, 0.8, 0.04);
    up.box(W / 2 + 0.03, 0.08 + HL + 0.75, 0.2, 0.04, 0.8, 1.2, amber, MT.GLASS, 255);
    // gable ends and roof slopes (ridge along x), overhang 0.45
    const yE = 0.08 + HL + HU, rise = 1.7, ov = 0.45;
    const gable = (z) => up.tri([-W / 2, yE, z], [W / 2, yE, z], [0, yE + rise, z], brick, MT.MATTE, 0, [0.9, 0.9, 1]);
    gable(D / 2 - T / 2); up.tri([W / 2, yE, -D / 2 + T / 2], [-W / 2, yE, -D / 2 + T / 2], [0, yE + rise, -D / 2 + T / 2], brick);
    const ez = D / 2 + ov, ex = W / 2 + ov;
    roof.quad([-ex, yE - 0.15, ez], [ex, yE - 0.15, ez], [ex, yE + rise + 0.12, 0], [-ex, yE + rise + 0.12, 0], roofC);
    roof.quad([ex, yE - 0.15, -ez], [-ex, yE - 0.15, -ez], [-ex, yE + rise + 0.12, 0], [ex, yE + rise + 0.12, 0], roofC);
    const snowRoof = hex('#EDF2FA'), sd = 0.14;
    roof.quad([-ex - 0.05, yE - 0.15 + sd, ez + 0.05], [ex + 0.05, yE - 0.15 + sd, ez + 0.05], [ex + 0.05, yE + rise + 0.12 + sd, 0], [-ex - 0.05, yE + rise + 0.12 + sd, 0], snowRoof, MT.SNOW);
    roof.quad([ex + 0.05, yE - 0.15 + sd, -ez - 0.05], [-ex - 0.05, yE - 0.15 + sd, -ez - 0.05], [-ex - 0.05, yE + rise + 0.12 + sd, 0], [ex + 0.05, yE + rise + 0.12 + sd, 0], snowRoof, MT.SNOW);
    roof.box(2.2, yE + 1.7, -0.9, 0.7, 1.8, 0.7, hex('#8B93A8'), MT.STONE);
    roof.box(2.2, yE + 2.65, -0.9, 0.9, 0.18, 0.9, snowRoof, MT.SNOW);
    // interior: floor, table, lamp, shelf, bed, rug
    inside.box(0, 0.1, 0, W - 2 * T, 0.04, D - 2 * T, hex('#8A6A52'));
    inside.box(0.5, 0.8, 0.3, 1.6, 0.08, 0.9, hex('#6B4A3A'));
    for (const [dx, dz] of [[-0.7, -0.35], [0.7, -0.35], [-0.7, 0.35], [0.7, 0.35]]) inside.box(0.5 + dx, 0.45, 0.3 + dz, 0.08, 0.7, 0.08, hex('#6B4A3A'));
    inside.box(0.5, 1.0, 0.3, 0.22, 0.28, 0.22, amber, MT.GLASS, 255);
    inside.box(-2.6, 0.9, -1.4, 0.5, 1.6, 1.4, hex('#5B4636'));
    for (let i = 0; i < 5; i++) inside.box(-2.33, 0.35 + i * 0.3, -1.4, 0.04, 0.22, 1.2, [hex('#2457E6'), hex('#F0412D'), hex('#1FA971'), hex('#FFD23F'), hex('#EEF3FA')][i], MT.CLOTH);
    inside.box(2.4, 0.35, 1.3, 1.6, 0.4, 1.0, hex('#EEF3FA'), MT.CLOTH);
    inside.box(2.4, 0.5, 1.3, 1.5, 0.12, 0.95, hex('#F0412D'), MT.CLOTH);
    inside.box(-0.8, 0.13, 0.6, 2.0, 0.02, 1.4, hex('#2457E6'), MT.CLOTH);
    this.addMesh(500, low.build()); this.addMesh(501, up.build()); this.addMesh(502, roof.build()); this.addMesh(503, inside.build());
    this.station = { x: 6, z: -8, yaw: -0.25 };
    this.station.y = terrainHeight(this.station.x, this.station.z);
  }

  buildProps() {
    // lamp post: metal pole, arm and an emissive amber head; a light pool on the snow is an emissive gradient disc
    const lamp = new MeshKit(70); lamp.jitter = 0.03;
    lamp.cyl(0, 0, 0, 0.09, 0.07, 3.3, 6, hex('#2E3550'), MT.METAL);
    lamp.box(0.25, 3.3, 0, 0.6, 0.06, 0.06, hex('#2E3550'), MT.METAL);
    lamp.box(0.5, 3.18, 0, 0.26, 0.26, 0.26, hex('#FFC27A'), MT.GLASS, 255);
    lamp.box(0.5, 3.36, 0, 0.34, 0.06, 0.34, hex('#2E3550'), MT.METAL);
    this.addMesh(420, lamp.build());
    const pool = new MeshKit(71); pool.jitter = 0;
    const seg = 20, R = 5.4, RINGS = 6;
    const amber = hex('#FFC27A'), snowC = hex('#E6ECF6');
    const ringAt = (i) => (i / RINGS) ** 1.25 * R;
    const V = (i, a) => {
      const f = i / RINGS, r = ringAt(i), g = (1 - f) ** 2;
      return { p: [Math.cos(a) * r + 0.5, 0.04, Math.sin(a) * r], c: [lerp(snowC[0], amber[0], g), lerp(snowC[1], amber[1], g), lerp(snowC[2], amber[2], g)], e: 150 * g * g };
    };
    const emit = (v0, v1, v2) => {
      const base = pool.v.length;
      pool.tri(v0.p, v1.p, v2.p, [255, 255, 255], MT.SNOW, 0);
      [v0, v1, v2].forEach((v, k) => { const o = base + k * 11; pool.v[o + 7] = v.c[0]; pool.v[o + 8] = v.c[1]; pool.v[o + 9] = v.c[2]; pool.v[o + 10] = v.e; });
    };
    for (let i = 0; i < seg; i++) {
      const a0 = (i / seg) * Math.PI * 2, a1 = ((i + 1) / seg) * Math.PI * 2;
      emit(V(0, a0), V(1, a1), V(1, a0));
      for (let k = 1; k < RINGS; k++) { emit(V(k, a0), V(k + 1, a1), V(k + 1, a0)); emit(V(k, a0), V(k, a1), V(k + 1, a1)); }
    }
    this.addMesh(421, pool.build());
    // fence of posts and rails around the hare paddock
    const fence = new MeshKit(72); fence.jitter = 0.05;
    const pts = []; for (let i = 0; i < 14; i++) { const a = (i / 14) * Math.PI * 2; pts.push([Math.cos(a) * 6.5, Math.sin(a) * 5.0]); }
    for (let i = 0; i < pts.length; i++) {
      const [x, z] = pts[i], [x2, z2] = pts[(i + 1) % pts.length];
      fence.box(x, 0.6, z, 0.16, 1.2, 0.16, hex('#6B4A3A'));
      for (const y of [0.45, 0.9]) {
        const mx = (x + x2) / 2, mz = (z + z2) / 2, len = Math.hypot(x2 - x, z2 - z), ang = Math.atan2(z2 - z, x2 - x);
        fence.at(mx, y, mz, -ang).box(0, 0, 0, len, 0.07, 0.07, hex('#8A6A52'));
        fence.at(0, 0, 0, 0);
      }
    }
    this.addMesh(422, fence.build());
    // trampled path ribbon from the door to the lamps
    const path = new MeshKit(73); path.jitter = 0.02;
    const way = [[4.8, -5.2], [3.5, -2.0], [1.5, 1.5], [0, 5.5], [-1.5, 10]];
    for (let i = 0; i < way.length - 1; i++) {
      const [x0, z0] = way[i], [x1, z1] = way[i + 1];
      const nx = -(z1 - z0), nz = x1 - x0, l = Math.hypot(nx, nz), w = 0.75;
      const ox = (nx / l) * w, oz = (nz / l) * w;
      path.quad([x0 - ox, 0.025, z0 - oz], [x0 + ox, 0.025, z0 + oz], [x1 + ox, 0.025, z1 + oz], [x1 - ox, 0.025, z1 - oz], hex('#C4D0E6'), MT.SNOW);
    }
    this.addMesh(423, path.build());
    this.lamps = [[5.5, -2.4], [-4.5, 3.0], [-0.4, 12]].map(([x, z]) => ({ x, z, y: terrainHeight(x, z) }));
    // Margin patch: grid-lit square
    const mp = new MeshKit(74); mp.jitter = 0; const S = 4.6;
    mp.quad([-S, 0.04, S], [S, 0.04, S], [S, 0.04, -S], [-S, 0.04, -S], hex('#F2F6FC'), MT.GRID);
    this.addMesh(424, mp.build());
    this.patch = { x: 8, z: -10 }; this.patch.y = terrainHeight(8, -10);
  }

  buildPlayer() {
    const grey = hex('#6B7080'), red = hex('#F0412D'), skin = hex('#E7B99A'), hair = hex('#14161F'), boot = hex('#2A2F45');
    const k = new MeshKit(80); k.jitter = 0.03; k.ao = 0.2;
    k.cyl(0, 0.52, 0, 0.42, 0.26, 0.74, 8, grey, MT.CLOTH, 0, 0.0, true, false);      // long coat, flared
    k.cyl(0, 1.2, 0, 0.27, 0.22, 0.16, 8, red, MT.CLOTH, 0, 0.1);                       // scarf
    k.sphere(0, 1.52, 0, 0.30, 0.31, 0.29, 2, skin, MT.SKIN);                            // big head
    k.sphere(0, 1.58, -0.04, 0.325, 0.28, 0.33, 1, hair, MT.CLOTH);                      // hair
    k.cyl(0, 1.74, 0.0, 0.33, 0.28, 0.16, 8, red, MT.CLOTH, 0, 0.0, true, true);        // cap
    k.box(0, 1.73, 0.30, 0.34, 0.04, 0.26, red, MT.CLOTH);                               // brim
    k.box(0.0, 1.58, 0.285, 0.08, 0.025, 0.03, hex('#14161F'), MT.METAL);                 // glasses bridge
    k.box(-0.115, 1.53, 0.29, 0.15, 0.13, 0.03, hex('#EEF3FA'), MT.GLASS, 70);       // lenses
    k.box(0.115, 1.53, 0.29, 0.15, 0.13, 0.03, hex('#EEF3FA'), MT.GLASS, 70);
    k.box(0.0, 1.47, 0.30, 0.05, 0.07, 0.05, hex('#D9A58A'), MT.SKIN);                    // nose
    k.box(-0.27, 0.92, 0.0, 0.12, 0.5, 0.2, grey, MT.CLOTH);                              // arms
    k.box(0.27, 0.92, 0.0, 0.12, 0.5, 0.2, grey, MT.CLOTH);
    k.box(-0.27, 0.62, 0.0, 0.1, 0.1, 0.12, skin, MT.SKIN); k.box(0.27, 0.62, 0.0, 0.1, 0.1, 0.12, skin, MT.SKIN);
    k.box(0.0, 0.78, -0.27, 0.46, 0.3, 0.14, hex('#7A4B2E'), MT.CLOTH);                   // satchel
    k.box(0.12, 0.88, -0.34, 0.16, 0.12, 0.02, hex('#EEF3FA'), MT.CLOTH);                  // notebook corner
    this.addMesh(430, k.build());
    const leg = new MeshKit(81); leg.jitter = 0.02;
    leg.box(0, -0.26, 0, 0.16, 0.5, 0.18, hex('#2A3050'), MT.CLOTH);
    leg.box(0, -0.52, 0.06, 0.18, 0.1, 0.3, boot, MT.CLOTH);
    this.addMesh(431, leg.build());
  }

  buildHare() {
    const fur = hex('#D9D3E4'), dark = hex('#8E88A6');
    const k = new MeshKit(90); k.jitter = 0.05; k.ao = 0.25;
    k.sphere(0, 0.42, 0, 0.42, 0.34, 0.30, 1, fur, MT.FUR, 0, dark);
    k.sphere(0.46, 0.60, 0, 0.22, 0.2, 0.19, 1, fur, MT.FUR);
    k.cyl(0.5, 0.74, 0.07, 0.05, 0.0, 0.45, 5, dark, MT.FUR, 0, 0, 0, true, false);
    k.cyl(0.5, 0.74, -0.07, 0.05, 0.0, 0.45, 5, dark, MT.FUR, 0, 0, 0, true, false);
    k.sphere(-0.44, 0.45, 0, 0.12, 0.12, 0.12, 1, hex('#EEF3FA'), MT.FUR);
    k.box(0.62, 0.62, 0.1, 0.03, 0.03, 0.03, hex('#14161F'), MT.METAL);
    k.box(0.62, 0.62, -0.1, 0.03, 0.03, 0.03, hex('#14161F'), MT.METAL);
    this.addMesh(440, k.build());
  }

  buildWaterAndIce() {
    // indexed polar grids: shared vertices, one normal
    const polar = (r0, r1, rings, seg, y) => {
      const pos = [], idx = [];
      for (let r = 0; r <= rings; r++) for (let s = 0; s < seg; s++) {
        const rr = lerp(r0, r1, r / rings), a = (s / seg) * Math.PI * 2;
        pos.push(Math.cos(a) * rr, y, Math.sin(a) * rr);
      }
      for (let r = 0; r < rings; r++) for (let s = 0; s < seg; s++) {
        const a = r * seg + s, b = r * seg + ((s + 1) % seg), c = (r + 1) * seg + s, d = (r + 1) * seg + ((s + 1) % seg);
        idx.push(a, d, b, a, c, d);   // counter-clockwise seen from above (+y)
      }
      return { pos, idx };
    };
    const ice = polar(0.2, POND.r - 1.8, 4, 28, 0);
    this.addMesh(450, packIndexed(ice.pos, [0, 1, 0], MT.ICE, hex('#BFD9EE'), 0, ice.idx), true);
    const water = polar(POND.r - 2.0, POND.r + 0.4, 2, 28, 0);
    this.addMesh(451, packIndexed(water.pos, [0, 1, 0], MT.WATER, hex('#1F3A66'), 0, water.idx), true);
    this.pondY = terrainHeight(POND.x, POND.z) + 0.55;
  }

  // ---- lighting and weather --------------------------------------------------------------------

  lighting(out) {
    const ang = (this.tod - 0.25) * Math.PI * 2;
    const sunY = Math.sin(ang) * 0.62 - 0.08;
    const sunX = Math.cos(ang) * 0.9, sunZ = -0.38;
    const sun = [sunX, sunY, sunZ]; let l = Math.hypot(...sun); sun[0] /= l; sun[1] /= l; sun[2] /= l;
    const moonY = Math.min(0.62, Math.max(0.18, -sunY * 1.1 + 0.15));
    const moon = [-sunX * 0.7 + 0.2, moonY, 0.45]; l = Math.hypot(...moon); moon[0] /= l; moon[1] /= l; moon[2] /= l;
    const w = sm(-0.12, 0.06, sunY);
    const dir = [lerp(moon[0], sun[0], w), lerp(moon[1], sun[1], w), lerp(moon[2], sun[2], w)];
    l = Math.hypot(...dir); dir[0] /= l; dir[1] /= l; dir[2] /= l;
    let i0 = 0; while (i0 < DAY_KEYS.length - 2 && sunY > DAY_KEYS[i0 + 1].e) i0++;
    const A = DAY_KEYS[i0], B = DAY_KEYS[i0 + 1];
    const t = Math.min(1, Math.max(0, (sunY - A.e) / (B.e - A.e)));
    const mix3 = (a, b) => { const x = hx(a), y = hx(b); return [lerp(x[0], y[0], t), lerp(x[1], y[1], t), lerp(x[2], y[2], t)]; };
    const over = Math.max(this.snow, this.rain) * 0.65;
    const gray = [0.56, 0.61, 0.70];
    const ovc = (c) => [lerp(c[0], gray[0] * (0.35 + 0.65 * Math.min(1, c[0] + 0.3)), over), lerp(c[1], gray[1] * (0.35 + 0.65 * Math.min(1, c[1] + 0.3)), over), lerp(c[2], gray[2] * (0.35 + 0.65 * Math.min(1, c[2] + 0.3)), over)];
    out.dir = dir; out.top = ovc(mix3(A.top, B.top)); out.hor = ovc(mix3(A.hor, B.hor)); out.fog = ovc(mix3(A.fog, B.fog));
    out.sun = mix3(A.sun, B.sun);
    out.sunI = lerp(A.sunI, B.sunI, t) * (1 - 0.55 * over);
    out.amb = lerp(A.amb, B.amb, t) * (1 + 0.1 * over);
    out.fogD = lerp(A.fogD, B.fogD, t) * (1 + 1.6 * over * 1.3);
    const night = 1 - sm(-0.12, 0.05, sunY);
    out.aurora = this.auroraSet != null ? this.auroraSet : (1 - sm(-0.22, -0.05, sunY)) * 0.9 * (1 - over);
    out.sunY = sunY;
  }

  // ---- frame ---------------------------------------------------------------------------------

  frameStep(nowMs, dtMs) {
    const dt = Math.min(dtMs, 50) / 1000;
    this.time += dt; this.frame++;
    if (this.anim) this.tod = (this.tod + dt / 1200) % 1;
    const P = this.player, f32 = this.f32, u32 = this.u32, O = this.OFF;

    // player movement relative to camera yaw
    let mx = 0, mz = 0;
    if (this.keys.has(1)) mz -= 1; if (this.keys.has(3)) mz += 1; if (this.keys.has(2)) mx -= 1; if (this.keys.has(4)) mx += 1;
    const run = this.keys.has(5) ? 2 : 1;
    const moving = (mx || mz) && !this.interior;
    if (moving) {
      const l = Math.hypot(mx, mz); mx /= l; mz /= l;
      const sy = Math.sin(this.yaw), cy = Math.cos(this.yaw);
      const wx = -(mx * cy + mz * sy) * -1, wz = (mz * cy - mx * sy);
      const dx = (mx * cy + mz * sy) * -1, dz = (-mz * cy + mx * sy) * -1;
      void wx; void wz;
      const vx = -(mz * sy) + mx * cy, vz = -(mz * cy) - mx * sy;
      P.x += vx * 3 * run * dt; P.z += vz * 3 * run * dt;
      P.yaw = Math.atan2(vx, vz);
      P.walk += dt * 6 * run; P.speed = 3 * run;
      void dx; void dz;
    } else P.speed = 0;
    if (this.interior) { P.x = this.station.x + 0.4; P.z = this.station.z + 0.2; }
    P.y = this.interior ? 0.12 + this.station.y : terrainHeight(P.x, P.z);

    // camera
    const tgt = [P.x, P.y + 1.35, P.z];
    const dist = this.interior ? Math.min(this.dist, 5) : this.dist;
    const pitch = this.interior ? Math.max(this.pitch, 0.62) : this.pitch;
    const cp = Math.cos(pitch);
    let cx = tgt[0] + dist * cp * Math.sin(this.yaw), cy = tgt[1] + dist * Math.sin(pitch), cz = tgt[2] + dist * cp * Math.cos(this.yaw);
    cy = Math.max(cy, terrainHeight(cx, cz) + 0.9);
    this.cam.x = cx; this.cam.y = cy; this.cam.z = cz;
    const fx = tgt[0] - cx, fy = tgt[1] - cy, fz = tgt[2] - cz;
    M.lookDir(this.view, fx, fy, fz);
    M.perspective(this.proj, 0.88, this.width / this.height, 0.1, 1400);
    M.multiply(this.vp, this.proj, this.view);

    const L = {}; this.lighting(L);
    // shadow matrix: ortho box around the player, snapped to the texel grid in world space
    const H = 42, texel = (2 * H) / 2048;
    const ld = [-L.dir[0], -L.dir[1], -L.dir[2]];
    M.lookDir(this.lview, ld[0], ld[1], ld[2]);
    const R = this.lview;
    const rel = [P.x - cx, P.y - cy, P.z - cz];
    const eye = [rel[0] + L.dir[0] * 100, rel[1] + L.dir[1] * 100, rel[2] + L.dir[2] * 100];
    const rx = (v) => R[0] * v[0] + R[4] * v[1] + R[8] * v[2], ry = (v) => R[1] * v[0] + R[5] * v[1] + R[9] * v[2], rz = (v) => R[2] * v[0] + R[6] * v[1] + R[10] * v[2];
    const world = [P.x, P.y, P.z];
    const snapX = Math.round(rx(world) / texel) * texel - rx(world), snapY = Math.round(ry(world) / texel) * texel - ry(world);
    R[12] = -rx(eye) + snapX; R[13] = -ry(eye) + snapY; R[14] = -rz(eye);
    M.ortho(this.lproj, -H, H, -H, H, 10, 190);
    M.multiply(this.lvp, this.lproj, R);

    // ---- uniforms
    const uo = O.uniforms >> 2;
    f32.set(this.vp, uo); f32.set(this.view, uo + 16); f32.set(this.proj, uo + 32); f32.set(this.lvp, uo + 48);
    const setv = (o, a, b, c, d) => { f32[uo + o] = a; f32[uo + o + 1] = b; f32[uo + o + 2] = c; f32[uo + o + 3] = d; };
    setv(64, 2048, 0.0004, 0.06, this.interior ? 0.5 : 0.62);
    setv(68, L.dir[0], L.dir[1], L.dir[2], L.sunI);
    setv(72, L.sun[0], L.sun[1], L.sun[2], L.amb);
    setv(76, L.top[0], L.top[1], L.top[2], this.tod);
    setv(80, L.hor[0], L.hor[1], L.hor[2], L.aurora);
    setv(84, L.fog[0], L.fog[1], L.fog[2], L.fogD);
    setv(88, this.snow, this.rain, this.wind, 0.9);
    setv(92, this.time, dt, 1, 1);
    const pc = this.margin ? [this.patch.x - cx, this.patch.z - cz] : [0, 0];
    setv(96, pc[0], pc[1], this.margin ? 4.6 : 0, this.margin ? 0.9 + 0.1 * Math.sin(this.time * 2) : 0);
    setv(100, rel[0], rel[1], rel[2], 0);
    setv(104, this.width, this.height, 0.1, 1400);
    setv(108, 0, 0, 0, 0);

    // ---- draws and instances
    const draws = []; const inst = f32; let ni = 0; const io = O.inst >> 2;
    const iw = (x, y, z, yaw, sx, sy, sz, pitch = 0, vis = 1) => {
      const o = io + ni * 16;
      M.writeInstanceTRS(inst, o, x - cx, y - cy, z - cz, yaw, sx, sy, sz, pitch);
      u32[o + 12] = 0xffffffff; inst[o + 13] = vis; inst[o + 14] = 0; inst[o + 15] = 0;
      return ni++;
    };
    const draw = (key, mask, first, count, flags = 0, param = 0) => draws.push([key, mask, first, count, flags, param]);
    const fwd = [fx, fy, fz]; const fl = Math.hypot(...fwd);
    const near = (x, z, r) => { const dx = x - cx, dz = z - cz, d = Math.hypot(dx, dz); return d < r; };
    const inView = (x, z, r) => { const dx = x - cx, dz = z - cz; const d = Math.hypot(dx, dz) || 1; return d < 280 && (d < r + 10 || (dx * fwd[0] + dz * fwd[2]) / (d * Math.hypot(fwd[0], fwd[2]) || 1) > -0.15 - r / d); };
    let tris = 0, nChunks = 0;
    for (const c of this.chunks) {
      if (!inView(c.wx, c.wz, 26)) continue;
      const m = this.meshes.find((q) => q.key === c.key);
      const s = near(c.wx, c.wz, 66) ? PASS.SHADOW | PASS.MAIN : PASS.MAIN;
      draw(c.key, s, iw(c.ox, 0, c.oz, 0, 1, 1, 1), 1); tris += m.tris; nChunks++;
    }
    draw(300, PASS.MAIN, iw(0, 0, 0, 0, 1, 1, 1), 1, DRAW.NO_SHADOW);
    draw(301, PASS.MAIN, iw(0, 0, 0, 0, 1, 1, 1), 1, DRAW.NO_SHADOW);
    // trees and rocks
    const groups = [[400, this.trees[0]], [401, this.trees[1]], [402, this.trees[2]], [410, this.rocks[0]], [411, this.rocks[1]]];
    for (const [key, list] of groups) {
      const first = ni; let cnt = 0, cs = 0;
      for (const t of list) {
        if (!inView(t.x, t.z, 4) || Math.hypot(t.x - cx, t.z - cz) > 150) continue;
        iw(t.x, t.y, t.z, t.yaw, t.s, t.s * (0.92 + 0.2 * hashN(t.x, t.z)), t.s); cnt++;
      }
      if (cnt) {
        const m = this.meshes.find((q) => q.key === key); tris += m.tris * cnt;
        draw(key, PASS.SHADOW | PASS.MAIN, first, cnt); cs++;
      }
    }
    // station
    const S = this.station, vis = this.interior ? 0.12 : 1;
    const roofFirst = iw(S.x, S.y, S.z, S.yaw, 1, 1, 1, 0, vis);
    draw(500, PASS.SHADOW | PASS.MAIN, iw(S.x, S.y, S.z, S.yaw, 1, 1, 1), 1);
    draw(501, PASS.SHADOW | PASS.MAIN, roofFirst, 1, DRAW.DITHER | DRAW.DOUBLE_SIDED);
    draw(502, PASS.SHADOW | PASS.MAIN, roofFirst, 1, DRAW.DITHER | DRAW.DOUBLE_SIDED);
    if (this.interior) draw(503, PASS.MAIN, iw(S.x, S.y, S.z, S.yaw, 1, 1, 1), 1);
    // lamps, light pools, fence, path, patch
    const lf = ni; for (const l of this.lamps) iw(l.x, l.y, l.z, 0.4, 1, 1, 1);
    draw(420, PASS.SHADOW | PASS.MAIN, lf, this.lamps.length);
    const pf = ni; for (const l of this.lamps) iw(l.x, l.y, l.z, 0, 1, 1, 1);
    const night = Math.min(1, Math.max(0, 1 - sm(-0.1, 0.1, L.sunY)));
    if (night > 0.02) draw(421, PASS.MAIN, pf, this.lamps.length, DRAW.NO_SHADOW);
    draw(422, PASS.SHADOW | PASS.MAIN, iw(8, terrainHeight(8, -4), -4, 0, 1, 1, 1), 1);
    draw(423, PASS.MAIN, iw(0, 0, 0, 0, 1, 1, 1), 1, DRAW.NO_SHADOW);
    if (this.margin) draw(424, PASS.MAIN, iw(this.patch.x, this.patch.y, this.patch.z, 0.2, 1, 1, 1), 1, DRAW.NO_SHADOW);
    // player and legs (ink contour)
    const bob = Math.abs(Math.sin(P.walk)) * 0.04 * (P.speed ? 1 : 0);
    const pb = iw(P.x, P.y + bob, P.z, P.yaw, 1, 1, 1);
    draw(430, PASS.SHADOW | PASS.MAIN | PASS.OUTLINE, pb, 1, DRAW.OUTLINE, 0.022);
    const sw = Math.sin(P.walk) * 0.7 * (P.speed ? 1 : 0);
    const lg = iw(P.x + Math.cos(P.yaw) * 0.12, P.y + 0.56, P.z - Math.sin(P.yaw) * 0.12, P.yaw, 1, 1, 1, sw);
    iw(P.x - Math.cos(P.yaw) * 0.12, P.y + 0.56, P.z + Math.sin(P.yaw) * 0.12, P.yaw, 1, 1, 1, -sw);
    draw(431, PASS.SHADOW | PASS.MAIN | PASS.OUTLINE, lg, 2, DRAW.OUTLINE, 0.02);
    // hare hopping on a circle
    const ha = this.time * 0.5, hx0 = 10 + Math.cos(ha) * 3.2, hz0 = -4 + Math.sin(ha) * 2.6;
    const hop = Math.abs(Math.sin(this.time * 3.6)) * 0.5;
    const hy = terrainHeight(hx0, hz0);
    const hf = iw(hx0, hy + hop, hz0, -ha - Math.PI / 2 + Math.PI, 1.1, 1.1, 1.1, 0.2 * Math.cos(this.time * 3.6));
    draw(440, PASS.SHADOW | PASS.MAIN | PASS.OUTLINE, hf, 1, DRAW.OUTLINE, 0.02);
    // pond: opaque ice, translucent water ring in the transparent pass
    const pi_ = iw(POND.x, this.pondY, POND.z, 0, 1, 1, 1);
    draw(450, PASS.MAIN | PASS.TRANSPARENT, pi_, 1, DRAW.NO_SHADOW);
    draw(451, PASS.TRANSPARENT, pi_, 1, DRAW.NO_SHADOW | DRAW.DOUBLE_SIDED);

    // sort: shadow-capable first, then main, outline, transparent (the ABI ordering contract)
    const rank = (d) => ((d[1] & PASS.SHADOW) ? 0 : (d[1] & PASS.MAIN) ? 1 : (d[1] & PASS.OUTLINE) ? 2 : 3);
    draws.sort((a, b) => rank(a) - rank(b));
    const dp = O.draws >> 2;
    for (let i = 0; i < draws.length; i++) {
      const d = draws[i], o = dp + i * 8;
      u32[o] = d[0]; u32[o + 1] = d[1]; u32[o + 2] = d[2]; u32[o + 3] = d[3]; u32[o + 4] = d[4]; f32[o + 5] = d[5]; u32[o + 6] = 0; u32[o + 7] = 0;
    }

    // mesh ops: every un-acked mesh is listed again until acknowledged
    let nOps = 0; const oo = O.ops >> 2;
    for (const m of this.meshes) {
      if (m.acked || nOps >= 250) continue;
      const o = oo + nOps * 12;
      u32[o] = 1; u32[o + 1] = m.key; u32[o + 2] = m.indexed ? 1 : 0; u32[o + 3] = m.vptr; u32[o + 4] = m.vbytes;
      u32[o + 5] = m.iptr; u32[o + 6] = m.icount; u32[o + 7] = m.vcount; u32[o + 8] = u32[o + 9] = u32[o + 10] = u32[o + 11] = 0;
      nOps++;
    }

    // labels
    const textO = O.text; let tp = textO; let nl = 0; const lo = O.labels >> 2;
    const label = (id, kind, x, y, z, text, aux = 0) => {
      const o = lo + nl * 8; const r = this.encoder.encodeInto(text, this.u8.subarray(tp, tp + 64));
      u32[o] = id; u32[o + 1] = kind; f32[o + 2] = x - cx; f32[o + 3] = y - cy; f32[o + 4] = z - cz; u32[o + 5] = tp; u32[o + 6] = r.written; f32[o + 7] = aux;
      tp += (r.written + 3) & ~3; nl++;
    };
    label(1, 5, hx0, hy + hop + 1.3, hz0, 'Sine-hare');
    label(2, 3, S.x - 0.9, S.y + 1.3, S.z + 2.7, 'Open door');
    label(3, 1, P.x, P.y + 2.15, P.z, 'Yunoko');

    // audio events
    let na = 0; const ao = O.audio >> 2;
    this.footTimer -= dt;
    if (P.speed && this.footTimer <= 0) { this.footTimer = 0.5 / run; const o = ao + na * 4; u32[o] = 1; f32[o + 1] = 1; f32[o + 2] = P.speed; f32[o + 3] = 0; na++; }
    if (this.frame % 60 === 0) { const o = ao + na * 4; u32[o] = 2; f32[o + 1] = this.wind / 10; f32[o + 2] = this.snow; f32[o + 3] = this.rain; na++; }

    // stats
    const so = O.stats >> 2;
    f32[so] = 0.2; f32[so + 3] = nChunks; f32[so + 4] = tris; f32[so + 5] = draws.length; f32[so + 6] = ni; f32[so + 12] = this.memory.buffer.byteLength / 1048576;
    f32[so + 13] = P.x; f32[so + 14] = P.z;

    // header
    const h = O.header >> 2;
    u32[h] = MAGIC; u32[h + 1] = VERSION; u32[h + 2] = this.frame;
    u32[h + 3] = FLAG.RENDER | (this.interior ? FLAG.INTERIOR : 0);
    u32[h + 4] = O.uniforms; u32[h + 5] = 112; u32[h + 6] = O.ops; u32[h + 7] = nOps; u32[h + 8] = O.draws; u32[h + 9] = draws.length;
    u32[h + 10] = O.inst; u32[h + 11] = ni; u32[h + 12] = O.labels; u32[h + 13] = nl; u32[h + 14] = O.stats; u32[h + 15] = 16; u32[h + 16] = O.audio; u32[h + 17] = na;

    this.uiTimer -= dt;
    if (this.uiTimer <= 0) {
      this.uiTimer = 0.5;
      this.postUi({ t: 'hud', pos: [P.x, P.z], heading: this.yaw, zone: 'Landing Cove', hour: this.tod * 24, weather: this.snow > 0.5 ? 'heavy snow' : this.rain > 0.3 ? 'rain' : this.snow > 0.05 ? 'light snow' : 'clear', fps: 60, frame_ms: dtMs });
    }
  }

  // ---- input and exports ---------------------------------------------------------------------

  input(kind, a, b) {
    if (kind === 1) {
      this.keys.add(a);
      if (a === 22) { this.tod = 0.5; this.snow = 0; this.rain = 0; this.auroraSet = null; }
      if (a === 23) { this.tod = 0.76; this.snow = 0; this.rain = 0; this.auroraSet = null; }
      if (a === 24) { this.tod = 0.03; this.snow = 0; this.rain = 0; this.auroraSet = 1; }
      if (a === 25) { const s = [[0, 0], [0.35, 0], [1, 0], [0, 0.9]]; this.wx = ((this.wx ?? 0) + 1) % s.length; [this.snow, this.rain] = s[this.wx]; }
      if (a === 26) this.interior = !this.interior;
      if (a === 19) this.anim = !this.anim;
      if (a === 9) this.margin = !this.margin;
    } else if (kind === 2) this.keys.delete(a);
    else if (kind === 3) { this.yaw -= a * 0.0028; this.pitch = Math.min(1.3, Math.max(-0.1, this.pitch + b * 0.0028)); }
    else if (kind === 5) this.dist = Math.min(18, Math.max(2.5, this.dist * (1 + Math.sign(a) * 0.08)));
    else if (kind === 9) this.keys.clear();
    else if (kind === 11) for (const m of this.meshes) m.acked = false;
  }

  exports() {
    const self = this;
    let scratch = 0x70000;
    return {
      memory: this.memory,
      nerd_init: () => 0,
      nerd_resize: (w, h) => { self.width = w; self.height = h; },
      nerd_input: (k, a, b) => self.input(k, a, b),
      nerd_frame: (now, dt) => self.frameStep(now, dt),
      nerd_packet_ptr: () => self.OFF.header,
      nerd_mesh_ack: (key) => { const m = self.meshes.find((q) => q.key === key); if (m) m.acked = true; },
      nerd_alloc: (len) => { const p = scratch; scratch += (len + 15) & ~15; if (scratch > 0x7ff00) scratch = 0x70000; return p; },
      nerd_dealloc: () => {},
      nerd_ui_poll: () => {
        if (!self.uiQueue.length) return 0;
        const r = self.encoder.encodeInto(self.uiQueue.shift(), self.u8.subarray(self.OFF.ui, self.OFF.ui + 4096));
        return r.written;
      },
      nerd_ui_msg_ptr: () => self.OFF.ui,
      nerd_ui_send: () => {},
      nerd_save_ptr: () => 0, nerd_save_len: () => 0, nerd_save_load: () => 0,
    };
  }
}

export function createFixtureCore(params) {
  const f = new Fixture(params);
  return { exports: f.exports(), memory: f.memory, fixture: true, instance: f };
}
