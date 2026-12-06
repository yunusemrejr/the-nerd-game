// Full-screen sky: gradient from uniforms, sun or moon disc, procedural clouds, stars, aurora curtains.
import { PRECISION, FRAME_BLOCK, MATH, SKY_FN } from './common.js';

export const skyVS = `${PRECISION}${FRAME_BLOCK}
out vec3 vDir;
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  vec2 ndc = p * 2.0 - 1.0;
  vec3 v = vec3(ndc.x / uProj[0][0], ndc.y / uProj[1][1], -1.0);
  vDir = transpose(mat3(uView)) * v;     // the view matrix carries rotation only
  gl_Position = vec4(ndc, 1.0, 1.0);
}
`;

export const skyFS = `${PRECISION}${FRAME_BLOCK}${MATH}${SKY_FN}
in vec3 vDir;
out vec4 oColor;

vec3 auroraLight(vec3 d, float t) {
  float strength = uSkyHor.w;
  if (d.y < 0.03 || strength <= 0.001) return vec3(0.0);
  float breath = 0.78 + 0.22 * sin(t * 0.37) + 0.10 * sin(t * 0.93 + 1.3);
  vec3 acc = vec3(0.0);
  vec2 q = d.xz * (4200.0 / max(d.y, 0.24)) * 0.00042;
  float bend = vnoise(q * 0.9 + vec2(t * 0.011, 3.0)) * 2.2 + sin(q.y * 1.3 + t * 0.07) * 0.8;
  for (int i = 0; i < 12; i++) {
    float fi = float(i) / 11.0;
    float f = q.x * 1.1 + bend + fi * 0.5;          // layers share the fold lines, so the curtain reads as one ribbon
    float fold = abs(fract(f) - 0.5) * 2.0;         // 0 at the fold line, 1 between folds
    float band = pow(1.0 - smoothstep(0.0, 0.5, fold), 1.8);
    float rays = 0.45 + 0.55 * vnoise(vec2(f * 16.0, t * 0.35 + fi * 4.0));
    float vert = pow(1.0 - fi, 1.35) * smoothstep(0.0, 0.10, fi);
    vec3 c = mix(vec3(0.20, 1.00, 0.62), vec3(0.50, 0.34, 1.00), smoothstep(0.30, 1.0, fi));
    acc += c * band * rays * vert;
  }
  float horizonFade = smoothstep(0.05, 0.42, d.y);
  return acc * (0.55 * strength * breath * horizonFade);
}

float starField(vec3 d, float t) {
  vec3 g = d * 110.0;
  vec3 id = floor(g);
  vec3 o = hash33(id) - 0.5;
  float r = length(fract(g) - 0.5 - o * 0.7);
  float on = step(0.935, hash13(id + 11.0));
  float tw = 0.7 + 0.3 * sin(t * (1.5 + hash13(id) * 3.0) + hash13(id + 5.0) * 6.28);
  return on * smoothstep(0.12, 0.0, r) * tw * (0.35 + 0.65 * hash13(id + 2.0));
}

void main() {
  vec3 d = normalize(vDir);
  float t = uTime.x;
  float night = uExtra.w;
  vec3 L = uSunDir.xyz;
  vec3 sunC = uSunColor.rgb * uSunDir.w;
  vec3 col = skyGradient(d);

  // sun or moon disc
  float sd = dot(d, L);
  float discSize = mix(0.99955, 0.99985, night);
  col += sunC * smoothstep(discSize, discSize + 0.00025, sd) * mix(14.0, 7.0, night);

  // stars, only on a dark sky
  float stars = 0.0;
  if (night > 0.02 && d.y > 0.0) stars = starField(d, t) * night * smoothstep(0.0, 0.18, d.y);

  // clouds on a flattened dome
  float cloudA = 0.0;
  if (d.y > 0.012) {
    vec2 p = d.xz / (d.y + 0.16) * 1.05;
    p += vec2(cos(uWeather.w), sin(uWeather.w)) * (0.004 + uWeather.z * 0.0012) * t;
    float cover = 0.30 + 0.55 * max(uWeather.x, uWeather.y);
    float n = fbm4(p * 0.85 + 3.1);
    float th = mix(0.60, 0.36, cover);
    float dens = smoothstep(th, th + 0.22, n);
    if (dens > 0.0) {
      float n2 = fbm3((p + L.xz * 0.14) * 0.85 + 3.1);
      float shade = clamp((n - n2) * 3.2 + 0.55, 0.0, 1.0);
      vec3 lit = uSkyHor.rgb * 0.55 + sunC * 0.55 + vec3(0.04);
      vec3 dark = uSkyTop.rgb * 0.55 + uSkyHor.rgb * 0.15;
      vec3 cc = mix(dark, lit, shade);
      cc += sunC * pow(max(sd, 0.0), 14.0) * 0.5 * (1.0 - dens * 0.5);
      cloudA = dens * smoothstep(0.012, 0.22, d.y) * 0.92;
      col = mix(col, cc, cloudA);
    }
  }
  col += vec3(0.85, 0.9, 1.0) * stars * 1.8 * (1.0 - cloudA);
  col += auroraLight(d, t) * (1.0 - cloudA * 0.85);

  // blend into the distance fog at the horizon so terrain and sky meet without a seam
  float sdF = max(dot(d, L), 0.0);
  vec3 fogCol = uFog.rgb + sunC * 0.09 * pow(sdF, 5.0);
  float hz = 1.0 - smoothstep(0.0, 0.20, d.y);
  col = mix(col, fogCol, hz * hz * 0.9);
  oColor = vec4(col * 1.45 * uExtra.z, 1.0);
}
`;
