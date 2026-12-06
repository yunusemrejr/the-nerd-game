// Offscreen scene target (MSAA when supported), half and quarter resolution bloom, composite and FXAA.
// All targets are allocated at the canvas size once; dynamic resolution renders into the lower-left
// sub-rectangle and every pass samples with a uv scale, so changing the scale never reallocates.
import { Program, GLError } from './glutil.js';
import { postVS, prefilterFS, blurFS, compositeFS, fxaaFS } from './shaders/postfx.js';

export class PostChain {
  constructor(gl) {
    this.gl = gl;
    this.w = 0; this.h = 0;
    this.samples = 0;           // MSAA samples in use (0 = none, FXAA runs instead)
    this.maxSamples = gl.getParameter(gl.MAX_SAMPLES) | 0;
    this.hdr = !!(gl.getExtension('EXT_color_buffer_float') || gl.getExtension('EXT_color_buffer_half_float'));
    this.hdrScale = this.hdr ? 1 : 0.5;   // RGBA8 fallback keeps 2x headroom
    this.fxaa = false;
    this.scene = null; this.sceneMs = null; this.depth = null;
    this.ldr = null;
    this.b0 = null; this.b0t = null; this.b1 = null; this.b1t = null;
    this.rw = 1; this.rh = 1;
    this.progs = {
      prefilter: new Program(gl, 'prefilter', postVS, prefilterFS, ['uTex', 'uUv', 'uThresh'], []),
      blur: new Program(gl, 'blur', postVS, blurFS, ['uTex', 'uUv'], []),
      composite: new Program(gl, 'composite', postVS, compositeFS,
        ['uScene', 'uBloom0', 'uBloom1', 'uUvScene', 'uUvBloom', 'uP0', 'uP1', 'uGrade'], []),
      fxaa: new Program(gl, 'fxaa', postVS, fxaaFS, ['uTex', 'uTexel'], []),
    };
    this.vao = gl.createVertexArray();
  }

  get internalFormat() { return this.hdr ? this.gl.RGBA16F : this.gl.RGBA8; }

  _tex(w, h, fmt, linear = true) {
    const gl = this.gl;
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texStorage2D(gl.TEXTURE_2D, 1, fmt, w, h);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, linear ? gl.LINEAR : gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, linear ? gl.LINEAR : gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return t;
  }

  _fbo(tex, depthRb = null) {
    const gl = this.gl;
    const f = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, f);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    if (depthRb) gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depthRb);
    return f;
  }

  _free() {
    const gl = this.gl;
    for (const k of ['scene', 'sceneMs', 'ldr', 'b0', 'b0t', 'b1', 'b1t']) {
      const o = this[k];
      if (!o) continue;
      if (o.fbo) gl.deleteFramebuffer(o.fbo);
      if (o.tex) gl.deleteTexture(o.tex);
      if (o.rb) gl.deleteRenderbuffer(o.rb);
      if (o.depth) gl.deleteRenderbuffer(o.depth);
      this[k] = null;
    }
  }

  /** (Re)allocate every target for a canvas of w x h device pixels and a requested MSAA sample count. */
  configure(w, h, samples) {
    const gl = this.gl;
    this._free();
    this.w = w; this.h = h;
    const want = Math.min(samples, this.maxSamples);
    const tryBuild = (fmtHdr, n) => {
      this.hdr = fmtHdr;
      this.hdrScale = fmtHdr ? 1 : 0.5;
      const fmt = fmtHdr ? gl.RGBA16F : gl.RGBA8;
      const tex = this._tex(w, h, fmt);
      const depth = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, depth);
      if (n > 1) gl.renderbufferStorageMultisample(gl.RENDERBUFFER, n, gl.DEPTH_COMPONENT24, w, h);
      else gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h);
      if (n > 1) {
        const rb = gl.createRenderbuffer();
        gl.bindRenderbuffer(gl.RENDERBUFFER, rb);
        gl.renderbufferStorageMultisample(gl.RENDERBUFFER, n, fmt, w, h);
        const msFbo = gl.createFramebuffer();
        gl.bindFramebuffer(gl.FRAMEBUFFER, msFbo);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, rb);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth);
        const ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
        this.sceneMs = { fbo: msFbo, rb, depth };
        const resolve = this._fbo(tex);
        this.scene = { fbo: resolve, tex };
        return ok && gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
      }
      const f = this._fbo(tex, depth);
      this.scene = { fbo: f, tex, depth };
      return gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
    };
    let n = want >= 2 ? want : 0;
    let ok = tryBuild(this.hdr, n);
    if (!ok && n) { this._free(); n = 0; ok = tryBuild(this.hdr, 0); }
    if (!ok && this.hdr) { this._free(); ok = tryBuild(false, n); if (!ok && n) { this._free(); n = 0; ok = tryBuild(false, 0); } }
    if (!ok) throw new GLError('Framebuffer incomplete', 'The scene render target could not be created on this GPU.');
    this.samples = n;
    this.fxaa = n === 0;

    const fmt = this.hdr ? gl.RGBA16F : gl.RGBA8;
    const mk = (bw, bh) => { const tex = this._tex(bw, bh, fmt); return { tex, fbo: this._fbo(tex), w: bw, h: bh }; };
    this.b0 = mk(Math.max(1, w >> 1), Math.max(1, h >> 1));
    this.b0t = mk(this.b0.w, this.b0.h);
    this.b1 = mk(Math.max(1, w >> 2), Math.max(1, h >> 2));
    this.b1t = mk(this.b1.w, this.b1.h);
    if (this.fxaa) { const tex = this._tex(w, h, gl.RGBA8); this.ldr = { tex, fbo: this._fbo(tex) }; }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  /** Bind the scene target and set the viewport to the scaled rectangle. */
  begin(rw, rh) {
    const gl = this.gl;
    this.rw = rw; this.rh = rh;
    gl.bindFramebuffer(gl.FRAMEBUFFER, (this.sceneMs || this.scene).fbo);
    gl.viewport(0, 0, rw, rh);
  }

  /** Resolve MSAA into the scene texture. */
  resolve() {
    if (!this.sceneMs) return;
    const gl = this.gl;
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.sceneMs.fbo);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.scene.fbo);
    gl.blitFramebuffer(0, 0, this.rw, this.rh, 0, 0, this.rw, this.rh, gl.COLOR_BUFFER_BIT, gl.NEAREST);
  }

  _pass(prog, target, vw, vh) {
    const gl = this.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, target);
    gl.viewport(0, 0, vw, vh);
    prog.use();
  }

  _bindTex(unit, tex) {
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
  }

  /**
   * Bloom, composite and (when no MSAA) FXAA onto the default framebuffer.
   * @param p {exposure, bloom0, bloom1, threshold, vignette, grain, tilt, warmth, saturation, contrast, night, frame}
   */
  run(p, canvasW, canvasH) {
    const gl = this.gl;
    const { rw, rh, w, h } = this;
    gl.disable(gl.DEPTH_TEST); gl.disable(gl.BLEND); gl.disable(gl.CULL_FACE); gl.depthMask(false);
    gl.bindVertexArray(this.vao);
    const b0w = Math.max(1, rw >> 1), b0h = Math.max(1, rh >> 1);
    const b1w = Math.max(1, rw >> 2), b1h = Math.max(1, rh >> 2);
    const B0 = this.b0, B1 = this.b1;

    // 1) bright pass into half resolution
    let pr = this.progs.prefilter;
    this._pass(pr, B0.fbo, b0w, b0h);
    this._bindTex(0, this.scene.tex);
    gl.uniform1i(pr.u.uTex, 0);
    gl.uniform4f(pr.u.uUv, rw / w, rh / h, 1 / w, 1 / h);
    gl.uniform2f(pr.u.uThresh, p.threshold * this.hdrScale, 0.6 * this.hdrScale);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    // 2) blur half resolution (H then V)
    const bl = this.progs.blur;
    this._pass(bl, this.b0t.fbo, b0w, b0h);
    this._bindTex(0, B0.tex); gl.uniform1i(bl.u.uTex, 0);
    gl.uniform4f(bl.u.uUv, b0w / B0.w, b0h / B0.h, 1 / B0.w, 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    this._pass(bl, B0.fbo, b0w, b0h);
    this._bindTex(0, this.b0t.tex);
    gl.uniform4f(bl.u.uUv, b0w / B0.w, b0h / B0.h, 0, 1 / B0.h);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    // 3) quarter resolution: bilinear downsample (blur with a zero step is a copy), then blur
    this._pass(bl, B1.fbo, b1w, b1h);
    this._bindTex(0, B0.tex);
    gl.uniform4f(bl.u.uUv, b0w / B0.w, b0h / B0.h, 0, 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    this._pass(bl, this.b1t.fbo, b1w, b1h);
    this._bindTex(0, B1.tex);
    gl.uniform4f(bl.u.uUv, b1w / B1.w, b1h / B1.h, 1 / B1.w, 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    this._pass(bl, B1.fbo, b1w, b1h);
    this._bindTex(0, this.b1t.tex);
    gl.uniform4f(bl.u.uUv, b1w / B1.w, b1h / B1.h, 0, 1 / B1.h);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    // 4) composite
    const cp = this.progs.composite;
    this._pass(cp, this.fxaa ? this.ldr.fbo : null, canvasW, canvasH);
    this._bindTex(0, this.scene.tex); gl.uniform1i(cp.u.uScene, 0);
    this._bindTex(1, B0.tex); gl.uniform1i(cp.u.uBloom0, 1);
    this._bindTex(2, B1.tex); gl.uniform1i(cp.u.uBloom1, 2);
    gl.uniform4f(cp.u.uUvScene, rw / w, rh / h, 1 / w, 1 / h);
    gl.uniform4f(cp.u.uUvBloom, b0w / B0.w, b0h / B0.h, b1w / B1.w, b1h / B1.h);
    gl.uniform4f(cp.u.uP0, p.exposure, p.bloom0, p.bloom1, p.frame);
    gl.uniform4f(cp.u.uP1, p.vignette, p.grain, p.tilt, 1 / this.hdrScale);
    gl.uniform4f(cp.u.uGrade, p.warmth, p.saturation, p.contrast, p.night);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    // 5) FXAA when there is no MSAA
    if (this.fxaa) {
      const fx = this.progs.fxaa;
      this._pass(fx, null, canvasW, canvasH);
      this._bindTex(0, this.ldr.tex); gl.uniform1i(fx.u.uTex, 0);
      gl.uniform2f(fx.u.uTexel, 1 / w, 1 / h);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }
    gl.bindVertexArray(null);
  }

  dispose() {
    this._free();
    for (const k in this.progs) this.progs[k].dispose();
    this.gl.deleteVertexArray(this.vao);
  }
}
