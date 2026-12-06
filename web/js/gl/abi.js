// Constants of ABI v1 (docs/ABI.md) and a memory view that survives wasm memory growth.

export const MAGIC = 0x4452454e;
export const VERSION = 1;

export const HDR = {
  magic: 0, version: 1, frame: 2, flags: 3,
  uniformsPtr: 4, uniformsLen: 5, meshOpsPtr: 6, meshOpsCount: 7,
  drawsPtr: 8, drawsCount: 9, instPtr: 10, instCount: 11,
  labelsPtr: 12, labelsCount: 13, statsPtr: 14, statsLen: 15,
  audioPtr: 16, audioCount: 17,
};
export const HEADER_WORDS = 18;

export const FLAG = { RENDER: 1, LOADING: 2, PAUSED: 4, INTERIOR: 8 };
export const PASS = { SHADOW: 1, MAIN: 2, OUTLINE: 4, TRANSPARENT: 8 };
export const DRAW = { OUTLINE: 1, DOUBLE_SIDED: 2, DITHER: 4, NO_SHADOW: 8 };

export const MESH_OP_WORDS = 12;
export const DRAW_WORDS = 8;
export const LABEL_WORDS = 8;
export const AUDIO_WORDS = 4;
export const INSTANCE_BYTES = 64;
export const VERTEX_BYTES = 20;
export const UNIFORM_FLOATS = 112;
export const STATS_FLOATS = 16;

/** Float offsets inside FrameUniforms. Each group is one std140 vec4 unless noted. */
export const U = {
  viewProj: 0, view: 16, proj: 32, lightViewProj: 48,
  shadow: 64, sunDir: 68, sunColor: 72, skyTop: 76, skyHorizon: 80, fog: 84,
  weather: 88, time: 92, margin: 96, player: 100, screen: 104, extra: 108,
};

export const MATERIAL = {
  MATTE: 0, SNOW: 1, ICE: 2, METAL: 3, GLASS: 4, FOLIAGE: 5, CLOTH: 6,
  SKIN: 7, WATER: 8, INK: 9, GRID: 10, FUR: 11, STONE: 12,
};

export const INPUT = {
  KEY_DOWN: 1, KEY_UP: 2, MOUSE_DELTA: 3, MOUSE_BUTTON: 4, WHEEL: 5,
  POINTER_ABS: 6, PAD_AXIS: 7, PAD_BUTTON: 8, FOCUS_LOST: 9, POINTER_LOCK: 10,
  GL_RESTORED: 11, // proposed, see .coord/CHAT.md: Rust re-lists every mesh
};

/** KeyboardEvent.code -> ABI key id. */
export const KEY_IDS = {
  KeyW: 1, KeyA: 2, KeyS: 3, KeyD: 4, ShiftLeft: 5, ShiftRight: 5, Space: 6,
  KeyE: 7, KeyQ: 8, KeyM: 9, Escape: 10, Tab: 11, F3: 12,
  ArrowUp: 13, ArrowDown: 14, ArrowLeft: 15, ArrowRight: 16,
  Enter: 17, NumpadEnter: 17, ControlLeft: 18, ControlRight: 18,
  KeyR: 19, KeyF: 20, KeyZ: 21, Digit1: 22, Digit2: 23, Digit3: 24, Digit4: 25,
  KeyC: 26, KeyN: 27, KeyI: 28,
};

/** Typed views over wasm linear memory, rebuilt when memory.buffer changes identity. */
export class Mem {
  constructor(memory) {
    this.memory = memory;
    this.buffer = null;
    this.generation = 0;
    this.refresh();
  }

  /** Returns true when the views were rebuilt. Call once per frame, before reading. */
  refresh() {
    const b = this.memory.buffer;
    if (b === this.buffer) return false;
    this.buffer = b;
    this.u8 = new Uint8Array(b);
    this.u32 = new Uint32Array(b);
    this.i32 = new Int32Array(b);
    this.f32 = new Float32Array(b);
    this.generation++;
    return true;
  }
}
