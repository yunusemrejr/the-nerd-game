// GLSL shared by every program: the Frame uniform block (ABI FrameUniforms, std140) and helper functions.

export const PRECISION = `#version 300 es
precision highp float;
precision highp int;
`;

// std140: a mat4 is four vec4 columns, so the 112 floats of the packet map onto this block byte for byte.
export const FRAME_BLOCK = `
layout(std140) uniform Frame {
  mat4 uViewProj;
  mat4 uView;
  mat4 uProj;
  mat4 uLightVP;
  vec4 uShadow;     // map size, bias, normal bias, strength
  vec4 uSunDir;     // xyz towards the light, w intensity
  vec4 uSunColor;   // rgb (linear), w ambient intensity
  vec4 uSkyTop;     // rgb (linear), w time of day
  vec4 uSkyHor;     // rgb (linear), w aurora strength
  vec4 uFog;        // rgb (linear), w density
  vec4 uWeather;    // snow, rain, wind speed, wind angle
  vec4 uTime;       // seconds, dt, resolution scale, dpr
  vec4 uMargin;     // centre x, z (camera relative), radius, strength
  vec4 uPlayer;     // camera-relative player position, footprint
  vec4 uScreen;     // width, height, near, far
  vec4 uExtra;      // camera world x, z (mod 1000), hdr scale, nightness
};
`;

export const MATH = `
const float PI = 3.14159265;

vec3 srgb2lin(vec3 c) { return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878); }

float hash12(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
float hash13(vec3 p) {
  p = fract(p * 0.1031);
  p += dot(p, p.zyx + 31.32);
  return fract((p.x + p.y) * p.z);
}
vec3 hash33(vec3 p) {
  p = fract(p * vec3(0.1031, 0.1030, 0.0973));
  p += dot(p, p.yxz + 33.33);
  return fract((p.xxy + p.yxx) * p.zyx);
}
float ign(vec2 p) { return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))); }

float vnoise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  float a = hash12(i), b = hash12(i + vec2(1.0, 0.0));
  float c = hash12(i + vec2(0.0, 1.0)), d = hash12(i + vec2(1.0, 1.0));
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}
float fbm3(vec2 p) {
  float s = 0.0, a = 0.5;
  for (int i = 0; i < 3; i++) { s += a * vnoise(p); p = p * 2.03 + 17.1; a *= 0.5; }
  return s;
}
float fbm4(vec2 p) {
  float s = 0.0, a = 0.5;
  for (int i = 0; i < 4; i++) { s += a * vnoise(p); p = p * 2.03 + 17.1; a *= 0.5; }
  return s;
}
float luma(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
`;

// Sky colour for a direction, shared by the sky pass and reflections.
export const SKY_FN = `
vec3 skyGradient(vec3 d) {
  float t = clamp(d.y, 0.0, 1.0);
  vec3 c = mix(uSkyHor.rgb, uSkyTop.rgb, pow(t, 0.5));
  c = mix(c, uFog.rgb * 0.55, smoothstep(0.0, -0.35, d.y));
  float sd = max(dot(d, uSunDir.xyz), 0.0);
  c += uSunColor.rgb * uSunDir.w * (0.05 * pow(sd, 6.0) + 0.35 * pow(sd, 64.0));
  return c;
}
`;

// Exponential height fog with analytic integration along the view ray (camera at the origin).
export const FOG_FN = `
vec3 applyFog(vec3 col, vec3 wp, float dist) {
  float k = 0.045;
  float h0 = max(-uPlayer.y + 1.2, 0.0);
  float a = k * wp.y;
  float integ = abs(a) < 0.001 ? 1.0 : (1.0 - exp(-a)) / a;
  float amount = 1.0 - exp(-uFog.w * dist * exp(-k * h0) * integ);
  vec3 d = wp / max(dist, 0.001);
  float sd = max(dot(d, uSunDir.xyz), 0.0);
  vec3 fogCol = uFog.rgb + uSunColor.rgb * uSunDir.w * 0.09 * pow(sd, 5.0);
  return mix(col, fogCol, clamp(amount, 0.0, 1.0));
}
`;
