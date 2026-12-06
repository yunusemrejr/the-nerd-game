// Post chain: bright-pass prefilter, separable blur, composite (tone map, grade, vignette, grain), FXAA.
import { PRECISION, MATH } from './common.js';

const FS_VERT = `${PRECISION}
out vec2 vUv;
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  vUv = p;
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
`;
export const postVS = FS_VERT;

export const prefilterFS = `${PRECISION}
uniform sampler2D uTex;
uniform vec4 uUv;        // xy: used part of the source (uv max), zw: source texel size
uniform vec2 uThresh;    // threshold, knee
in vec2 vUv;
out vec4 oColor;
float lum(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
void main() {
  vec2 uv = vUv * uUv.xy;
  vec2 t = uUv.zw;
  vec2 lim = uUv.xy - t * 0.5;
  vec3 a = texture(uTex, clamp(uv + t * vec2(-1.0, -1.0), t * 0.5, lim)).rgb;
  vec3 b = texture(uTex, clamp(uv + t * vec2( 1.0, -1.0), t * 0.5, lim)).rgb;
  vec3 c = texture(uTex, clamp(uv + t * vec2(-1.0,  1.0), t * 0.5, lim)).rgb;
  vec3 d = texture(uTex, clamp(uv + t * vec2( 1.0,  1.0), t * 0.5, lim)).rgb;
  // weight by inverse luminance so one very bright pixel cannot flicker the whole bloom
  float wa = 1.0 / (1.0 + lum(a)), wb = 1.0 / (1.0 + lum(b)), wc = 1.0 / (1.0 + lum(c)), wd = 1.0 / (1.0 + lum(d));
  vec3 col = (a * wa + b * wb + c * wc + d * wd) / (wa + wb + wc + wd);
  float br = max(col.r, max(col.g, col.b));
  float soft = clamp(br - uThresh.x + uThresh.y, 0.0, 2.0 * uThresh.y);
  soft = soft * soft / (4.0 * uThresh.y + 1e-4);
  float k = max(soft, br - uThresh.x) / max(br, 1e-4);
  oColor = vec4(col * k, 1.0);
}
`;

export const blurFS = `${PRECISION}
uniform sampler2D uTex;
uniform vec4 uUv;        // xy: uv max of the used part, zw: texel step direction
in vec2 vUv;
out vec4 oColor;
void main() {
  vec2 uv = vUv * uUv.xy;
  vec2 st = uUv.zw;
  vec2 lim = uUv.xy - abs(st) * 0.5;
  vec2 lo = abs(st) * 0.5;
  vec3 c = texture(uTex, uv).rgb * 0.2270270270;
  c += texture(uTex, clamp(uv + st * 1.3846153846, lo, lim)).rgb * 0.3162162162;
  c += texture(uTex, clamp(uv - st * 1.3846153846, lo, lim)).rgb * 0.3162162162;
  c += texture(uTex, clamp(uv + st * 3.2307692308, lo, lim)).rgb * 0.0702702703;
  c += texture(uTex, clamp(uv - st * 3.2307692308, lo, lim)).rgb * 0.0702702703;
  oColor = vec4(c, 1.0);
}
`;

export const compositeFS = `${PRECISION}${MATH}
uniform sampler2D uScene;
uniform sampler2D uBloom0;
uniform sampler2D uBloom1;
uniform vec4 uUvScene;   // xy: scene uv max, zw: scene texel size
uniform vec4 uUvBloom;   // xy: bloom0 uv max, zw: bloom1 uv max
uniform vec4 uP0;        // exposure, bloom0 weight, bloom1 weight, frame (grain seed)
uniform vec4 uP1;        // vignette, grain, tilt-shift, 1 / hdr scale
uniform vec4 uGrade;     // warmth (golden hour), saturation, contrast, night
in vec2 vUv;
out vec4 oColor;

vec3 hable(vec3 x) {
  const float A = 0.20, B = 0.50, C = 0.10, D = 0.22, E = 0.02, F = 0.30;
  return ((x * (A * x + C * B) + D * E) / (x * (A * x + B) + D * F)) - E / F;
}
vec3 filmic(vec3 c) {
  const float W = 9.0;
  vec3 t = hable(c * 2.0) / hable(vec3(W));
  // bright, saturated values slide toward white instead of clipping to a hue
  float l = dot(t, vec3(0.2126, 0.7152, 0.0722));
  return mix(t, vec3(l), smoothstep(0.80, 1.4, l) * 0.35);
}
vec3 encodeSrgb(vec3 c) {
  return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
}

vec3 sampleScene(vec2 uv) {
  vec2 lim = uUvScene.xy - uUvScene.zw * 0.5;
  return texture(uScene, clamp(uv * uUvScene.xy, uUvScene.zw * 0.5, lim)).rgb;
}

void main() {
  vec3 col = sampleScene(vUv);

  // tilt-shift softening at the top and bottom edges: a diorama on a table
  float edge = smoothstep(0.72, 1.0, abs(vUv.y - 0.5) * 2.0) * uP1.z;
  if (edge > 0.003) {
    vec2 px = edge * 3.2 * uUvScene.zw / uUvScene.xy;   // up to ~4.5 scene pixels
    vec3 s = col;
    s += sampleScene(vUv + vec2( 0.9,  0.4) * px);
    s += sampleScene(vUv + vec2(-0.7,  0.8) * px);
    s += sampleScene(vUv + vec2(-0.9, -0.5) * px);
    s += sampleScene(vUv + vec2( 0.6, -0.9) * px);
    s += sampleScene(vUv + vec2( 0.0,  1.4) * px);
    s += sampleScene(vUv + vec2( 0.0, -1.4) * px);
    col = mix(col, s / 7.0, min(edge * 1.2, 1.0));
  }

  vec3 bloom = texture(uBloom0, vUv * uUvBloom.xy).rgb * uP0.y + texture(uBloom1, vUv * uUvBloom.zw).rgb * uP0.z;
  col = (col + bloom) * uP0.x * uP1.w;

  col = filmic(col);

  // grade: cool shadows, warm highlights, more warmth at golden hour, a little blue added at night
  float l = dot(col, vec3(0.2126, 0.7152, 0.0722));
  vec3 shadowTint = mix(vec3(0.93, 0.98, 1.07), vec3(0.88, 0.96, 1.10), uGrade.w);
  vec3 highTint = mix(vec3(1.03, 1.00, 0.97), vec3(1.13, 1.01, 0.84), uGrade.x);
  col *= mix(shadowTint, highTint, smoothstep(0.10, 0.70, l));
  col = mix(vec3(l), col, uGrade.y);

  vec2 q = vUv - 0.5;
  float vig = 1.0 - uP1.x * smoothstep(0.25, 0.95, length(q * vec2(1.25, 1.0)) * 1.35);
  col *= vig;

  col = encodeSrgb(clamp(col, 0.0, 1.0));
  col = (col - 0.5) * uGrade.z + 0.5;

  float g = ign(gl_FragCoord.xy + 5.588238 * uP0.w);
  col += (g - 0.5) * (uP1.y + 1.0 / 255.0);
  oColor = vec4(col, 1.0);
}
`;

export const fxaaFS = `${PRECISION}
uniform sampler2D uTex;
uniform vec2 uTexel;
in vec2 vUv;
out vec4 oColor;
float lum(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }
void main() {
  vec3 rgbM = texture(uTex, vUv).rgb;
  vec3 rgbNW = texture(uTex, vUv + vec2(-1.0, 1.0) * uTexel).rgb;
  vec3 rgbNE = texture(uTex, vUv + vec2(1.0, 1.0) * uTexel).rgb;
  vec3 rgbSW = texture(uTex, vUv + vec2(-1.0, -1.0) * uTexel).rgb;
  vec3 rgbSE = texture(uTex, vUv + vec2(1.0, -1.0) * uTexel).rgb;
  float lM = lum(rgbM), lNW = lum(rgbNW), lNE = lum(rgbNE), lSW = lum(rgbSW), lSE = lum(rgbSE);
  float lMin = min(lM, min(min(lNW, lNE), min(lSW, lSE)));
  float lMax = max(lM, max(max(lNW, lNE), max(lSW, lSE)));
  if (lMax - lMin < max(0.03, lMax * 0.125)) { oColor = vec4(rgbM, 1.0); return; }
  vec2 dir = vec2(-((lNW + lNE) - (lSW + lSE)), (lNW + lSW) - (lNE + lSE));
  float reduce = max((lNW + lNE + lSW + lSE) * 0.03125, 1.0 / 128.0);
  float inv = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
  dir = clamp(dir * inv, vec2(-8.0), vec2(8.0)) * uTexel;
  vec3 a = 0.5 * (texture(uTex, vUv + dir * (1.0 / 3.0 - 0.5)).rgb + texture(uTex, vUv + dir * (2.0 / 3.0 - 0.5)).rgb);
  vec3 b = a * 0.5 + 0.25 * (texture(uTex, vUv + dir * -0.5).rgb + texture(uTex, vUv + dir * 0.5).rgb);
  float lB = lum(b);
  oColor = vec4((lB < lMin || lB > lMax) ? a : b, 1.0);
}
`;
