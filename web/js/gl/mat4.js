// Column-major 4x4 helpers on Float32Array (WebGL layout). Used by the fixture and label projection.

export function create() {
  const m = new Float32Array(16);
  m[0] = m[5] = m[10] = m[15] = 1;
  return m;
}

export function multiply(out, a, b) {
  for (let c = 0; c < 4; c++) {
    const b0 = b[c * 4], b1 = b[c * 4 + 1], b2 = b[c * 4 + 2], b3 = b[c * 4 + 3];
    out[c * 4] = a[0] * b0 + a[4] * b1 + a[8] * b2 + a[12] * b3;
    out[c * 4 + 1] = a[1] * b0 + a[5] * b1 + a[9] * b2 + a[13] * b3;
    out[c * 4 + 2] = a[2] * b0 + a[6] * b1 + a[10] * b2 + a[14] * b3;
    out[c * 4 + 3] = a[3] * b0 + a[7] * b1 + a[11] * b2 + a[15] * b3;
  }
  return out;
}

export function perspective(out, fovY, aspect, near, far) {
  const f = 1 / Math.tan(fovY / 2);
  out.fill(0);
  out[0] = f / aspect; out[5] = f;
  out[10] = (far + near) / (near - far); out[11] = -1;
  out[14] = (2 * far * near) / (near - far);
  return out;
}

export function ortho(out, l, r, b, t, n, f) {
  out.fill(0);
  out[0] = 2 / (r - l); out[5] = 2 / (t - b); out[10] = -2 / (f - n);
  out[12] = -(r + l) / (r - l); out[13] = -(t + b) / (t - b); out[14] = -(f + n) / (f - n); out[15] = 1;
  return out;
}

/** Rotation-only look-at from a forward direction (camera at the origin). */
export function lookDir(out, fx, fy, fz, upx = 0, upy = 1, upz = 0) {
  let l = Math.hypot(fx, fy, fz) || 1; fx /= l; fy /= l; fz /= l;
  let sx = fy * upz - fz * upy, sy = fz * upx - fx * upz, sz = fx * upy - fy * upx;
  l = Math.hypot(sx, sy, sz) || 1; sx /= l; sy /= l; sz /= l;
  const ux = sy * fz - sz * fy, uy = sz * fx - sx * fz, uz = sx * fy - sy * fx;
  out[0] = sx; out[1] = ux; out[2] = -fx; out[3] = 0;
  out[4] = sy; out[5] = uy; out[6] = -fy; out[7] = 0;
  out[8] = sz; out[9] = uz; out[10] = -fz; out[11] = 0;
  out[12] = 0; out[13] = 0; out[14] = 0; out[15] = 1;
  return out;
}

/** Write a column-major 3x4 instance matrix: Y rotation, non-uniform scale, translation. */
export function writeInstanceTRS(f32, o, x, y, z, yaw, sx, sy, sz, pitch = 0, roll = 0) {
  const cy = Math.cos(yaw), sY = Math.sin(yaw), cp = Math.cos(pitch), sp = Math.sin(pitch);
  const cr = Math.cos(roll), sr = Math.sin(roll);
  // R = Ry * Rx(pitch) * Rz(roll)
  const r00 = cy * cr + sY * sp * sr, r01 = -cy * sr + sY * sp * cr, r02 = sY * cp;
  const r10 = cp * sr, r11 = cp * cr, r12 = -sp;
  const r20 = -sY * cr + cy * sp * sr, r21 = sY * sr + cy * sp * cr, r22 = cy * cp;
  f32[o] = r00 * sx; f32[o + 1] = r10 * sx; f32[o + 2] = r20 * sx;
  f32[o + 3] = r01 * sy; f32[o + 4] = r11 * sy; f32[o + 5] = r21 * sy;
  f32[o + 6] = r02 * sz; f32[o + 7] = r12 * sz; f32[o + 8] = r22 * sz;
  f32[o + 9] = x; f32[o + 10] = y; f32[o + 11] = z;
}
