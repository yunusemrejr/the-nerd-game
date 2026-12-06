// Small WebGL2 helpers: shader compile with readable errors, program wrapper with uniform lookup.

export class GLError extends Error {
  constructor(title, detail) {
    super(`${title}: ${detail}`);
    this.title = title;
    this.detail = detail;
  }
}

function numberedSource(src) {
  return src.split('\n').map((l, i) => `${String(i + 1).padStart(4)}  ${l}`).join('\n');
}

function compile(gl, type, src, label) {
  const sh = gl.createShader(type);
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(sh) || '(no log)';
    gl.deleteShader(sh);
    const kind = type === gl.VERTEX_SHADER ? 'vertex' : 'fragment';
    // Show the source around the first failing line named in the log.
    const m = /ERROR:\s*\d+:(\d+)/.exec(log);
    const at = m ? Number(m[1]) : 1;
    const lines = numberedSource(src).split('\n').slice(Math.max(0, at - 5), at + 4).join('\n');
    throw new GLError(`Shader compile error (${label}, ${kind})`, `${log}\n${lines}`);
  }
  return sh;
}

/** A linked program with cached uniform locations (looked up by name once, at link time). */
export class Program {
  constructor(gl, label, vs, fs, uniformNames = [], blocks = ['Frame']) {
    this.gl = gl;
    this.label = label;
    const v = compile(gl, gl.VERTEX_SHADER, vs, label);
    const f = compile(gl, gl.FRAGMENT_SHADER, fs, label);
    const p = gl.createProgram();
    gl.attachShader(p, v);
    gl.attachShader(p, f);
    gl.linkProgram(p);
    gl.deleteShader(v);
    gl.deleteShader(f);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
      const log = gl.getProgramInfoLog(p) || '(no log)';
      gl.deleteProgram(p);
      throw new GLError(`Program link error (${label})`, log);
    }
    this.handle = p;
    this.u = Object.create(null);
    for (const n of uniformNames) this.u[n] = gl.getUniformLocation(p, n);
    for (const b of blocks) {
      const idx = gl.getUniformBlockIndex(p, b);
      if (idx !== gl.INVALID_INDEX) gl.uniformBlockBinding(p, idx, 0);
    }
  }

  use() { this.gl.useProgram(this.handle); }
  dispose() { this.gl.deleteProgram(this.handle); }
}

/** GLSL ES 3.00 source from parts: version line, shared header, body. */
export function glsl(...parts) {
  return `#version 300 es\n${parts.join('\n')}`;
}
