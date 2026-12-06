// GPU weather: snow flakes and rain streaks as camera-facing quads placed entirely in the vertex shader.
// No vertex attributes: gl_InstanceID seeds a hash, time and wind move the particle, a camera-anchored box wraps it.
import { PRECISION, FRAME_BLOCK, MATH } from './common.js';

export const weatherVS = `${PRECISION}${FRAME_BLOCK}${MATH}
uniform vec4 uP;      // x kind (0 snow, 1 rain), y amount 0..1, z box size (m, divides 1000), w size scale
out vec2 vUv;
out vec3 vColor;
out float vAlpha;

void main() {
  float fid = float(gl_InstanceID);
  vec2 corner = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1)) * 2.0 - 1.0;
  vec3 h = hash33(vec3(fid, fid * 0.37 + 1.3, 7.7));
  vUv = corner;
  vColor = vec3(1.0);
  vAlpha = 0.0;
  if (hash12(vec2(fid, 3.1)) >= uP.y) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }

  float box = uP.z;
  float hb = box * 0.6;
  bool rain = uP.x > 0.5;
  float t = mod(uTime.x, 7200.0);
  vec2 wdir = vec2(cos(uWeather.w), sin(uWeather.w));
  float ws = uWeather.z;
  float fall = rain ? 11.0 + 4.0 * h.x : 0.7 + 0.9 * h.z;
  vec3 vel = vec3(wdir.x, 0.0, wdir.y) * ws * (rain ? 0.9 : 0.55) + vec3(0.0, -fall, 0.0);
  vec3 p = vec3(h.x * box, h.y * hb, h.z * box) + vel * t;
  if (!rain) {
    p.x += sin(t * 0.9 + fid * 1.7) * 0.35 + sin(t * 0.31 + fid) * 0.45;
    p.z += cos(t * 0.8 + fid * 2.3) * 0.35 + cos(t * 0.27 + fid * 0.7) * 0.45;
  }
  vec3 rel;
  rel.xz = mod(p.xz - uExtra.xy, box) - box * 0.5;
  rel.y = mod(p.y, hb) - hb * 0.35;

  vec3 vp = (uView * vec4(rel, 1.0)).xyz;
  float dist = length(vp);
  if (rain) {
    vec3 vv = mat3(uView) * vel;
    vec2 a = normalize(vv.xy + vec2(1e-4, -1e-4));
    vec2 perp = vec2(-a.y, a.x);
    float len = 0.24 + 0.012 * length(vv);
    float wid = 0.0065 * uP.w;
    vp.xy += perp * corner.x * wid + a * corner.y * len * 0.5;
  } else {
    vp.xy += corner * (0.032 + 0.045 * h.y) * uP.w;
  }
  gl_Position = uProj * vec4(vp, 1.0);

  vec3 light = uSkyHor.rgb * 0.9 + uSunColor.rgb * uSunDir.w * 0.30 + vec3(0.025, 0.035, 0.07);
  vColor = rain ? light * vec3(0.9, 1.0, 1.15) : light * vec3(1.0, 1.03, 1.10) * 1.1;
  float near = smoothstep(0.7, 2.2, dist);
  float far = 1.0 - smoothstep(box * 0.30, box * 0.55, dist);
  vAlpha = near * far * (rain ? 0.34 : 0.92);
}
`;

export const weatherFS = `${PRECISION}${FRAME_BLOCK}
uniform vec4 uP;
in vec2 vUv;
in vec3 vColor;
in float vAlpha;
out vec4 oColor;
void main() {
  float a;
  if (uP.x > 0.5) {
    float across = 1.0 - abs(vUv.x);
    float along = 1.0 - pow(abs(vUv.y), 1.6);
    a = across * along;
  } else {
    a = smoothstep(1.0, 0.2, length(vUv));
  }
  a *= vAlpha;
  if (a < 0.01) discard;
  oColor = vec4(vColor * uExtra.z, a);
}
`;
