// WebGL2 executor of the ABI v1 packet: mesh uploads, shadow map, main pass, ink hulls, sky, weather, post.
import {
  MAGIC, VERSION, HDR, FLAG, PASS, DRAW, MESH_OP_WORDS, DRAW_WORDS, LABEL_WORDS,
  INSTANCE_BYTES, VERTEX_BYTES, UNIFORM_FLOATS, U,
} from './abi.js';
import { GLError, Program } from './glutil.js';
import { sceneVS, sceneFS, inkVS, inkFS, shadowVS, shadowFS } from './shaders/scene.js';
import { skyVS, skyFS } from './shaders/sky.js';
import { weatherVS, weatherFS } from './shaders/weather.js';
import { PostChain } from './post.js';
import { DynamicResolution, GpuTimer } from './dynres.js';

const MESH_BUDGET_BYTES = 1.5 * 1024 * 1024;
const NEAR_BOX = 40, FAR_BOX = 100;            // both divide 1000 so the wrap is exact for camera world mod 1000
const SNOW_NEAR = 14000, SNOW_FAR = 5000, RAIN_NEAR = 16000;

const QUALITY = {
  1: { msaa: 0, shadow: 1024, weather: 0.4, bloom: 0.8, tilt: 0.0 },
  2: { msaa: 2, shadow: 2048, weather: 0.7, bloom: 1.0, tilt: 0.6 },
  3: { msaa: 4, shadow: 2048, weather: 1.0, bloom: 1.0, tilt: 1.0 },
};

const srgbToLinear = (c) => Math.pow(c, 2.2);
const smoothstep = (a, b, x) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
const mod1000 = (v) => ((v % 1000) + 1000) % 1000;

export class Renderer {
  /**
   * @param canvas HTMLCanvasElement
   * @param opts {quality: 0..3, onContextRestored: fn}
   */
  constructor(canvas, opts = {}) {
    this.canvas = canvas;
    this.onContextRestored = opts.onContextRestored || null;
    this.requestedQuality = opts.quality | 0;
    this.lost = false;
    this.frameU = new Float32Array(UNIFORM_FLOATS);
    this._postParams = { exposure: 1, bloom0: 0, bloom1: 0, threshold: 1.7, vignette: 0, grain: 0, tilt: 0, warmth: 0, saturation: 1, contrast: 1, night: 0, frame: 0 };
    this.meshes = new Map();
    this.ackKeys = new Uint32Array(256);
    this.ackCount = 0;
    this.dynres = new DynamicResolution(1);
    this.stats = {
      drawCalls: 0, triangles: 0, instances: 0, meshes: 0, pending: 0, uploadedBytes: 0, missing: 0,
      rw: 0, rh: 0, scale: 1, gpuMs: 0, shadowDraws: 0, quality: 0, msaa: 0, hdr: true, gpu: '', cpuMs: 0,
    };
    this.frameNo = 0;
    this.missingFrames = 0;
    this.canvasW = 1; this.canvasH = 1;
    this.shadowSize = 2048;
    this.state = { cull: -1, program: null, vao: null, instBuf: null };
    this.lastFlags = 0;

    const attrs = { antialias: false, alpha: false, depth: false, stencil: false, powerPreference: 'high-performance', preserveDrawingBuffer: false, desynchronized: false };
    const gl = canvas.getContext('webgl2', attrs);
    if (!gl) throw new GLError('WebGL2 is not available', 'This browser or GPU does not offer WebGL2. Try updating the graphics driver or the browser.');
    this.gl = gl;

    canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); this.lost = true; this.meshes.clear(); });
    canvas.addEventListener('webglcontextrestored', () => {
      this._initGL();
      this.lost = false;
      this.missingFrames = 0;
      if (this.onContextRestored) this.onContextRestored();
    });
    this._initGL();
  }

  _initGL() {
    const gl = this.gl;
    const dbg = gl.getExtension('WEBGL_debug_renderer_info');
    this.stats.gpu = dbg ? String(gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL)) : String(gl.getParameter(gl.RENDERER));
    this.software = /swiftshader|llvmpipe|software|softpipe/i.test(this.stats.gpu);

    const sceneU = ['uDraw', 'uFlags', 'uShadowMap'];
    this.prog = {
      scene: new Program(gl, 'scene', sceneVS, sceneFS, sceneU),
      ink: new Program(gl, 'ink', inkVS, inkFS, ['uDraw', 'uFlags']),
      shadow: new Program(gl, 'shadow', shadowVS, shadowFS, ['uDraw', 'uFlags']),
      sky: new Program(gl, 'sky', skyVS, skyFS, []),
      weather: new Program(gl, 'weather', weatherVS, weatherFS, ['uP']),
    };
    gl.useProgram(this.prog.scene.handle);
    gl.uniform1i(this.prog.scene.u.uShadowMap, 4);

    this.ubo = gl.createBuffer();
    gl.bindBuffer(gl.UNIFORM_BUFFER, this.ubo);
    gl.bufferData(gl.UNIFORM_BUFFER, UNIFORM_FLOATS * 4, gl.DYNAMIC_DRAW);
    gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, this.ubo);

    this.instBufs = [gl.createBuffer(), gl.createBuffer()];
    this.instCap = [0, 0];
    this.instCur = 0;
    this.emptyVao = gl.createVertexArray();

    this.post = new PostChain(gl);
    this.timer = new GpuTimer(gl);
    this.shadowTex = null; this.shadowFbo = null;
    this.stats.hdr = this.post.hdr;
    this.state.cull = -1; this.state.program = null; this.state.vao = null;
    this._applyQuality(this.requestedQuality);
    if (this.canvasW > 1) this._allocTargets();
  }

  // ---- quality ----------------------------------------------------------------------------

  _applyQuality(q) {
    this.requestedQuality = q;
    let eff = q;
    // Automatic: a phone or tablet starts one step down, where its small screen hides the difference.
    const mobile = matchMedia('(hover: none) and (pointer: coarse)').matches;
    if (q === 0) eff = this.software ? 1 : mobile ? 2 : 3;
    this.q = QUALITY[eff] || QUALITY[3];
    this.stats.quality = eff;
    if (q === 0 && this.software) this.dynres.force(0.5);
  }

  /** 0 auto, 1 low, 2 medium, 3 high. */
  setQuality(q) {
    this._applyQuality(q | 0);
    if (this.canvasW > 1) this._allocTargets();
  }

  setRenderScale(s) {
    if (s == null || s === 'auto') { this.dynres.auto = true; return; }
    this.dynres.auto = false;
    this.dynres.force(Number(s));
  }

  resize(w, h) {
    this.canvasW = Math.max(1, w | 0); this.canvasH = Math.max(1, h | 0);
    this.canvas.width = this.canvasW; this.canvas.height = this.canvasH;
    this._allocTargets();
  }

  _allocTargets() {
    const gl = this.gl;
    this.post.configure(this.canvasW, this.canvasH, this.q.msaa);
    this.stats.msaa = this.post.samples;
    this.stats.hdr = this.post.hdr;
    if (this.shadowSize !== this.q.shadow || !this.shadowTex) {
      this.shadowSize = this.q.shadow;
      if (this.shadowTex) { gl.deleteTexture(this.shadowTex); gl.deleteFramebuffer(this.shadowFbo); }
      this.shadowTex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, this.shadowTex);
      gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, this.shadowSize, this.shadowSize);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL);
      this.shadowFbo = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.shadowFbo);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, this.shadowTex, 0);
      gl.drawBuffers([gl.NONE]);
      gl.readBuffer(gl.NONE);
      if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
        throw new GLError('Shadow map unavailable', 'A depth texture render target could not be created.');
      }
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    }
  }

  // ---- meshes -----------------------------------------------------------------------------

  _createMesh(mem, key, indexed, vptr, vbytes, iptr, icount, vcount) {
    const gl = this.gl;
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const vbo = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, mem.u8, gl.STATIC_DRAW, vptr, vbytes);
    gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, VERTEX_BYTES, 0);
    gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 4, gl.BYTE, true, VERTEX_BYTES, 12);
    gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, VERTEX_BYTES, 16);
    for (let a = 3; a <= 8; a++) { gl.enableVertexAttribArray(a); gl.vertexAttribDivisor(a, 1); }
    let ibo = null;
    if (indexed) {
      ibo = gl.createBuffer();
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, mem.u8, gl.STATIC_DRAW, iptr, icount * 4);
    }
    gl.bindVertexArray(null);
    this.state.vao = null;
    const old = this.meshes.get(key);
    if (old) this._freeMesh(old);
    this.meshes.set(key, { vao, vbo, ibo, indexed, count: indexed ? icount : vcount, tris: Math.floor((indexed ? icount : vcount) / 3), lastBase: -1, lastBuf: null });
  }

  _freeMesh(m) {
    const gl = this.gl;
    gl.deleteVertexArray(m.vao);
    gl.deleteBuffer(m.vbo);
    if (m.ibo) gl.deleteBuffer(m.ibo);
  }

  _processMeshOps(mem, h) {
    const u32 = mem.u32;
    const count = u32[h + HDR.meshOpsCount];
    let base = u32[h + HDR.meshOpsPtr] >> 2;
    let used = 0, pending = 0;
    this.ackCount = 0;
    for (let i = 0; i < count; i++, base += MESH_OP_WORDS) {
      const op = u32[base], key = u32[base + 1];
      if (op === 2) {                          // destroy: listed once, always honoured
        const m = this.meshes.get(key);
        if (m) { this._freeMesh(m); this.meshes.delete(key); }
        continue;
      }
      if (op !== 1) continue;
      const vbytes = u32[base + 4], icount = u32[base + 6];
      const size = vbytes + icount * 4;
      if (used > 0 && used + size > MESH_BUDGET_BYTES) { pending++; continue; }
      if (this.ackCount >= this.ackKeys.length) { pending++; continue; }
      this._createMesh(mem, key, u32[base + 2] !== 0, u32[base + 3], vbytes, u32[base + 5], icount, u32[base + 7]);
      this.ackKeys[this.ackCount++] = key;
      used += size;
    }
    this.stats.pending = pending;
    this.stats.uploadedBytes = used;
  }

  // ---- state helpers ----------------------------------------------------------------------

  _cull(mode) {            // 0 none, 1 back, 2 front
    if (this.state.cull === mode) return;
    const gl = this.gl;
    if (mode === 0) gl.disable(gl.CULL_FACE);
    else { if (this.state.cull <= 0) gl.enable(gl.CULL_FACE); gl.cullFace(mode === 1 ? gl.BACK : gl.FRONT); }
    this.state.cull = mode;
  }

  _use(prog) {
    if (this.state.program === prog) return;
    prog.use();
    this.state.program = prog;
  }

  _drawMesh(m, first, count) {
    const gl = this.gl;
    if (this.state.vao !== m.vao) { gl.bindVertexArray(m.vao); this.state.vao = m.vao; }
    const buf = this.instBufs[this.instCur];
    if (m.lastBase !== first || m.lastBuf !== buf) {
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      const o = first * INSTANCE_BYTES;
      gl.vertexAttribPointer(3, 3, gl.FLOAT, false, INSTANCE_BYTES, o);
      gl.vertexAttribPointer(4, 3, gl.FLOAT, false, INSTANCE_BYTES, o + 12);
      gl.vertexAttribPointer(5, 3, gl.FLOAT, false, INSTANCE_BYTES, o + 24);
      gl.vertexAttribPointer(6, 3, gl.FLOAT, false, INSTANCE_BYTES, o + 36);
      gl.vertexAttribPointer(7, 4, gl.UNSIGNED_BYTE, true, INSTANCE_BYTES, o + 48);
      gl.vertexAttribPointer(8, 3, gl.FLOAT, false, INSTANCE_BYTES, o + 52);
      m.lastBase = first; m.lastBuf = buf;
    }
    if (m.indexed) gl.drawElementsInstanced(gl.TRIANGLES, m.count, gl.UNSIGNED_INT, 0, count);
    else gl.drawArraysInstanced(gl.TRIANGLES, 0, m.count, count);
    this.stats.drawCalls++;
    this.stats.triangles += m.tris * count;
  }

  // ---- frame ------------------------------------------------------------------------------

  _uploadUniforms(mem, h) {
    const u32 = mem.u32, f32 = mem.f32, fu = this.frameU;
    const up = u32[h + HDR.uniformsPtr] >> 2;
    for (let i = 0; i < UNIFORM_FLOATS; i++) fu[i] = f32[up + i];
    // colours arrive as authored sRGB values; lighting runs in linear space
    for (const o of [U.sunColor, U.skyTop, U.skyHorizon, U.fog]) {
      fu[o] = srgbToLinear(fu[o]); fu[o + 1] = srgbToLinear(fu[o + 1]); fu[o + 2] = srgbToLinear(fu[o + 2]);
    }
    // camera world position (x, z) from the player's world position minus its camera-relative position
    const sp = u32[h + HDR.statsPtr] >> 2;
    const camX = f32[sp + 13] - fu[U.player];
    const camZ = f32[sp + 14] - fu[U.player + 2];
    fu[U.extra] = mod1000(camX);
    fu[U.extra + 1] = mod1000(camZ);
    fu[U.extra + 2] = this.post.hdrScale;
    const lumaHor = 0.2126 * fu[U.skyHorizon] + 0.7152 * fu[U.skyHorizon + 1] + 0.0722 * fu[U.skyHorizon + 2];
    fu[U.extra + 3] = 1 - smoothstep(0.02, 0.22, lumaHor);
    fu[U.time + 2] = this.dynres.scale;
    const gl = this.gl;
    gl.bindBuffer(gl.UNIFORM_BUFFER, this.ubo);
    gl.bufferSubData(gl.UNIFORM_BUFFER, 0, fu);
  }

  _uploadInstances(mem, h) {
    const gl = this.gl;
    const count = mem.u32[h + HDR.instCount];
    const ptr = mem.u32[h + HDR.instPtr];
    this.instCur ^= 1;
    const buf = this.instBufs[this.instCur];
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    const bytes = count * INSTANCE_BYTES;
    if (bytes > this.instCap[this.instCur]) {
      const cap = Math.max(bytes, this.instCap[this.instCur] * 2, 64 * 1024);
      gl.bufferData(gl.ARRAY_BUFFER, cap, gl.STREAM_DRAW);
      this.instCap[this.instCur] = cap;
    }
    if (bytes > 0) gl.bufferSubData(gl.ARRAY_BUFFER, 0, mem.u8, ptr, bytes);
    this.stats.instances = count;
  }

  /**
   * Render one packet. `mem` is a Mem over the wasm memory (already refreshed), `ptr` the header address.
   * Returns false when the packet was skipped. Keys uploaded this frame are in this.ackKeys[0..ackCount).
   */
  draw(mem, ptr, frameMs = 16.7) {
    if (this.lost) return false;
    const gl = this.gl;
    const u32 = mem.u32, f32 = mem.f32;
    const h = ptr >> 2;
    if (u32[h + HDR.magic] !== MAGIC || u32[h + HDR.version] !== VERSION) {
      throw new GLError('Packet mismatch', `Header magic 0x${u32[h].toString(16)} version ${u32[h + 1]}; this renderer speaks ABI v${VERSION}.`);
    }
    const st = this.stats;
    st.drawCalls = 0; st.triangles = 0; st.missing = 0;
    this.frameNo++;
    const flags = u32[h + HDR.flags];
    this.lastFlags = flags;

    // dynamic resolution (uses last frames' GPU time)
    const gpuMs = this.timer.poll();
    st.gpuMs = gpuMs;
    this.dynres.update(Math.min(frameMs, 100) / 1000, frameMs, gpuMs);
    const rw = Math.max(64, Math.round(this.canvasW * this.dynres.scale));
    const rh = Math.max(64, Math.round(this.canvasH * this.dynres.scale));
    st.rw = rw; st.rh = rh; st.scale = this.dynres.scale;

    this.timer.begin();
    this._processMeshOps(mem, h);
    this._uploadUniforms(mem, h);
    this._uploadInstances(mem, h);

    const fu = this.frameU;
    const drawsPtr = u32[h + HDR.drawsPtr] >> 2;
    const drawCount = u32[h + HDR.drawsCount];
    const meshes = this.meshes;

    gl.disable(gl.BLEND);
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.depthMask(true);

    // 1) shadow map
    if (fu[U.shadow + 3] > 0) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.shadowFbo);
      gl.viewport(0, 0, this.shadowSize, this.shadowSize);
      gl.colorMask(false, false, false, false);
      gl.clearDepth(1);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      this._use(this.prog.shadow);
      this._cull(0);
      gl.enable(gl.POLYGON_OFFSET_FILL);
      gl.polygonOffset(1.6, 3.0);
      let n = 0;
      for (let i = 0, p = drawsPtr; i < drawCount; i++, p += DRAW_WORDS) {
        const mask = u32[p + 1], flg = u32[p + 4];
        if ((mask & PASS.SHADOW) === 0 || (flg & DRAW.NO_SHADOW) !== 0) continue;
        const m = meshes.get(u32[p]);
        if (!m) continue;
        gl.uniform1i(this.prog.shadow.u.uFlags, flg);
        this._drawMesh(m, u32[p + 2], u32[p + 3]);
        n++;
      }
      st.shadowDraws = n;
      gl.disable(gl.POLYGON_OFFSET_FILL);
      gl.colorMask(true, true, true, true);
    }

    // 2) main pass into the (MSAA) scene target
    this.post.begin(rw, rh);
    gl.clearColor(fu[U.fog] * this.post.hdrScale, fu[U.fog + 1] * this.post.hdrScale, fu[U.fog + 2] * this.post.hdrScale, 1);
    gl.clearDepth(1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.activeTexture(gl.TEXTURE4);
    gl.bindTexture(gl.TEXTURE_2D, this.shadowTex);

    const scene = this.prog.scene;
    this._use(scene);
    gl.uniform4f(scene.u.uDraw, 0, 0, 0, 0);
    for (let i = 0, p = drawsPtr; i < drawCount; i++, p += DRAW_WORDS) {
      if ((u32[p + 1] & PASS.MAIN) === 0) continue;
      const m = meshes.get(u32[p]);
      if (!m) { st.missing++; continue; }
      const flg = u32[p + 4];
      this._cull((flg & DRAW.DOUBLE_SIDED) ? 0 : 1);
      gl.uniform1i(scene.u.uFlags, flg);
      this._drawMesh(m, u32[p + 2], u32[p + 3]);
    }

    // 3) ink contours: inverted hulls pushed along the normal, front faces culled
    const ink = this.prog.ink;
    let inkOn = false;
    for (let i = 0, p = drawsPtr; i < drawCount; i++, p += DRAW_WORDS) {
      if ((u32[p + 1] & PASS.OUTLINE) === 0) continue;
      const m = meshes.get(u32[p]);
      if (!m) continue;
      if (!inkOn) { this._use(ink); this._cull(2); inkOn = true; }
      gl.uniform4f(ink.u.uDraw, f32[p + 5], 0, 2, 0);
      gl.uniform1i(ink.u.uFlags, u32[p + 4]);
      this._drawMesh(m, u32[p + 2], u32[p + 3]);
    }

    // 4) sky behind everything (depth test against the far plane saves overdraw)
    this._use(this.prog.sky);
    this._cull(0);
    gl.depthMask(false);
    if (this.state.vao !== this.emptyVao) { gl.bindVertexArray(this.emptyVao); this.state.vao = this.emptyVao; }
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    st.drawCalls++;

    // 5) transparent surfaces (water, ice, glass), then GPU weather
    gl.enable(gl.BLEND);
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    let transOn = false;
    for (let i = 0, p = drawsPtr; i < drawCount; i++, p += DRAW_WORDS) {
      if ((u32[p + 1] & PASS.TRANSPARENT) === 0) continue;
      const m = meshes.get(u32[p]);
      if (!m) continue;
      if (!transOn) { this._use(scene); gl.uniform4f(scene.u.uDraw, 0, 0, 1, 0); transOn = true; }
      const flg = u32[p + 4];
      this._cull((flg & DRAW.DOUBLE_SIDED) ? 0 : 1);
      gl.uniform1i(scene.u.uFlags, flg);
      this._drawMesh(m, u32[p + 2], u32[p + 3]);
    }
    this._drawWeather(fu);
    gl.disable(gl.BLEND);
    gl.depthMask(true);

    // 6) resolve and post
    this.post.resolve();
    const sunY = fu[U.sunDir + 1];
    const night = fu[U.extra + 3];
    const warmth = (1 - smoothstep(0.08, 0.5, sunY)) * smoothstep(-0.12, 0.06, sunY) * (1 - night);
    this._postParams.exposure = 0.62;
    this._postParams.bloom0 = 0.42 * this.q.bloom;
    this._postParams.bloom1 = 0.55 * this.q.bloom;
    this._postParams.threshold = 1.7;
    this._postParams.vignette = 0.38;
    this._postParams.grain = 0.012;
    this._postParams.tilt = this.q.tilt * 0.9;
    this._postParams.warmth = warmth;
    this._postParams.saturation = 1.08;
    this._postParams.contrast = 1.05;
    this._postParams.night = night;
    this._postParams.frame = this.frameNo % 997;
    this.post.run(this._postParams, this.canvasW, this.canvasH);
    this.timer.end();

    st.meshes = meshes.size;
    // after a context restore Rust may not re-list meshes: reload instead of showing an empty world
    if (st.missing > 0) this.missingFrames++; else this.missingFrames = 0;
    return true;
  }

  _drawWeather(fu) {
    const gl = this.gl;
    const snow = fu[U.weather], rain = fu[U.weather + 1];
    if (snow <= 0.01 && rain <= 0.01) return;
    const w = this.prog.weather;
    this._use(w);
    this._cull(0);
    if (this.state.vao !== this.emptyVao) { gl.bindVertexArray(this.emptyVao); this.state.vao = this.emptyVao; }
    const dens = this.q.weather;
    if (snow > 0.01) {
      gl.uniform4f(w.u.uP, 0, Math.min(1, snow * dens), NEAR_BOX, 1);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, SNOW_NEAR);
      gl.uniform4f(w.u.uP, 0, Math.min(1, snow * dens), FAR_BOX, 2.8);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, SNOW_FAR);
      this.stats.drawCalls += 2;
    }
    if (rain > 0.01) {
      gl.uniform4f(w.u.uP, 1, Math.min(1, rain * dens), NEAR_BOX, 1);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, RAIN_NEAR);
      this.stats.drawCalls++;
    }
  }

  /** Visible labels projected to CSS pixels. Writes into `out` (preallocated objects); returns the count. */
  projectLabels(mem, ptr, out, cssW, cssH, decode) {
    const u32 = mem.u32, f32 = mem.f32;
    const h = ptr >> 2;
    const count = u32[h + HDR.labelsCount];
    let p = u32[h + HDR.labelsPtr] >> 2;
    const m = this.frameU;     // viewProj sits at the start of the uniforms
    let n = 0;
    for (let i = 0; i < count && n < out.length; i++, p += LABEL_WORDS) {
      const x = f32[p + 2], y = f32[p + 3], z = f32[p + 4];
      const cw = m[3] * x + m[7] * y + m[11] * z + m[15];
      if (cw <= 0.01) continue;
      const cx = (m[0] * x + m[4] * y + m[8] * z + m[12]) / cw;
      const cy = (m[1] * x + m[5] * y + m[9] * z + m[13]) / cw;
      if (cx < -1.05 || cx > 1.05 || cy < -1.05 || cy > 1.05) continue;
      const o = out[n++];
      o.id = u32[p]; o.kind = u32[p + 1];
      o.x = (cx * 0.5 + 0.5) * cssW; o.y = (1 - (cy * 0.5 + 0.5)) * cssH;
      o.depth = cw; o.aux = f32[p + 7];
      o.text = decode(o.id, u32[p + 5], u32[p + 6]);
    }
    return n;
  }

  dispose() {
    this.post.dispose();
    for (const k in this.prog) this.prog[k].dispose();
    for (const m of this.meshes.values()) this._freeMesh(m);
    this.meshes.clear();
  }
}
