// The uber shader (material id from Vertex.nrm.w), the inverted-hull ink program and the shadow depth program.
import { PRECISION, FRAME_BLOCK, MATH, SKY_FN, FOG_FN } from './common.js';

const ATTRIBS = `
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec4 aNrm;   // snorm8 xyz, w = material id / 127
layout(location = 2) in vec4 aCol;   // unorm8 rgb, a = emissive
layout(location = 3) in vec3 iC0;    // instance matrix, column-major 3x4
layout(location = 4) in vec3 iC1;
layout(location = 5) in vec3 iC2;
layout(location = 6) in vec3 iC3;
layout(location = 7) in vec4 iTint;  // unorm8: rgb multiplies albedo, a scales emissive
layout(location = 8) in vec3 iParam; // x = dither visibility
`;

// World position (camera relative), normal and optional foliage sway shared by the three vertex shaders.
const VERT_COMMON = `
uniform vec4 uDraw;   // x = ink push (metres), z = pass (0 main, 1 transparent, 2 ink)
uniform int uFlags;   // DrawCmd flags

vec3 swayOffset(vec3 centre, float weight) {
  float t = uTime.x;
  vec2 dir = vec2(cos(uWeather.w), sin(uWeather.w));
  float ph = dot(centre.xz + uExtra.xy, vec2(0.71, 1.31));
  float gust = 0.55 * sin(t * 1.1 + ph) + 0.30 * sin(t * 2.3 + ph * 1.7) + 0.15 * sin(t * 0.37 + ph * 0.3);
  float amp = (0.03 + 0.014 * uWeather.z) * (0.65 + 0.35 * gust) * weight;
  float flutter = sin(t * 5.0 + ph * 3.0) * 0.012 * (0.4 + 0.1 * uWeather.z) * weight;
  return vec3(dir.x * amp + flutter, 0.0, dir.y * amp + flutter * 0.7);
}

vec3 instancePos(out int mat, out vec3 wn) {
  mat3 R = mat3(iC0, iC1, iC2);
  vec3 wp = R * aPos + iC3;
  // inverse transpose up to a scale: columns are the cross products of the other two axes
  mat3 NM = mat3(cross(iC1, iC2), cross(iC2, iC0), cross(iC0, iC1));
  wn = normalize(NM * aNrm.xyz);
  mat = int(aNrm.w * 127.0 + 0.5);
  if (mat == 5) {
    float h = clamp(aPos.y * length(iC1) / 7.0, 0.0, 1.0);
    wp += swayOffset(iC3, h * h);
  }
  return wp;
}
`;

export const sceneVS = `${PRECISION}${FRAME_BLOCK}${MATH}${ATTRIBS}${VERT_COMMON}
out vec3 vWp;
out vec3 vN;
out vec4 vCol;
flat out int vMat;
flat out float vFade;

void main() {
  int mat; vec3 n;
  vec3 wp = instancePos(mat, n);
  vWp = wp;
  vN = n;
  vMat = mat;
  vFade = iParam.x;
  vCol = vec4(srgb2lin(aCol.rgb) * iTint.rgb, aCol.a * iTint.a);
  gl_Position = uViewProj * vec4(wp, 1.0);
}
`;

const SHADOW_SAMPLER = `
uniform highp sampler2DShadow uShadowMap;
const vec2 VOGEL[8] = vec2[8](
  vec2(0.250, 0.000), vec2(-0.319, 0.293), vec2(0.049, -0.557), vec2(0.402, 0.525),
  vec2(-0.738, -0.132), vec2(0.700, -0.445), vec2(-0.234, 0.870), vec2(-0.448, -0.858));

// 1 = fully lit. Normal-offset receiver, 8 rotated hardware-PCF taps, fades out at the map border.
float shadowFactor(vec3 wp, vec3 N, float ndl) {
  if (uShadow.w <= 0.0) return 1.0;
  vec3 p = wp + N * (uShadow.z * (1.0 - clamp(ndl, 0.0, 1.0)) + uShadow.z * 0.4);
  vec4 lp = uLightVP * vec4(p, 1.0);
  vec3 sc = lp.xyz / lp.w * 0.5 + 0.5;
  if (sc.z >= 1.0) return 1.0;
  float edge = max(abs(sc.x * 2.0 - 1.0), abs(sc.y * 2.0 - 1.0));
  float fade = 1.0 - smoothstep(0.80, 1.0, edge);
  if (fade <= 0.0) return 1.0;
  sc.z -= uShadow.y;
  float ang = ign(gl_FragCoord.xy) * 6.2831853;
  vec2 rot = vec2(cos(ang), sin(ang));
  float radius = (1.5 + 2.2 * (1.0 - clamp(uSunDir.y * 1.6, 0.0, 1.0))) / uShadow.x;
  float s = 0.0;
  for (int i = 0; i < 8; i++) {
    vec2 o = VOGEL[i];
    o = vec2(o.x * rot.x - o.y * rot.y, o.x * rot.y + o.y * rot.x);
    s += texture(uShadowMap, vec3(sc.xy + o * radius, sc.z));
  }
  s *= 0.125;
  float lit = mix(1.0 - uShadow.w, 1.0, s);
  return mix(1.0, lit, fade);
}
`;

const GRID_FN = `
// Anti-aliased line coverage for lines every 'scale' metres, 'width' metres wide.
float gridLines(vec2 p, float scale, float width) {
  vec2 q = p / scale;
  vec2 g = abs(fract(q - 0.5) - 0.5);
  vec2 fw = max(fwidth(q), vec2(1e-4));
  float lw = width / scale;
  vec2 cov = clamp((lw - g) / fw + 0.5, 0.0, 1.0) * clamp(lw / fw * 1.4, 0.0, 1.0);
  return max(cov.x, cov.y);
}
float bayer4(vec2 p) {
  const float M[16] = float[16](0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
  ivec2 q = ivec2(mod(p, 4.0));
  return (M[q.x + q.y * 4] + 0.5) / 16.0;
}
`;

export const sceneFS = `${PRECISION}${FRAME_BLOCK}${MATH}${SKY_FN}${FOG_FN}${SHADOW_SAMPLER}${GRID_FN}
uniform vec4 uDraw;
uniform int uFlags;
in vec3 vWp;
in vec3 vN;
in vec4 vCol;
flat in int vMat;
flat in float vFade;
out vec4 oColor;

const vec3 INK = vec3(0.004, 0.009, 0.040);

void main() {
  if ((uFlags & 4) != 0 && bayer4(gl_FragCoord.xy) >= clamp(vFade, 0.0, 1.0)) discard;

  int mat = vMat;
  float dist = length(vWp);
  vec3 V = -vWp / max(dist, 0.001);
  vec3 N = normalize(vN);
  if (!gl_FrontFacing) N = -N;
  vec3 L = uSunDir.xyz;
  float ndlRaw = dot(N, L);
  bool transparentPass = uDraw.z > 0.5 && uDraw.z < 1.5;
  float rain = uWeather.y;
  float night = uExtra.w;
  vec3 sunC = uSunColor.rgb * uSunDir.w;
  vec3 albedo = vCol.rgb;
  float emissive = vCol.a;
  vec3 wpW = vec3(vWp.x + uExtra.x, vWp.y, vWp.z + uExtra.y);

  // surface parameters, defaults for a matte facet
  float specK = 0.0, gloss = 24.0, wrap = 0.0, rim = 0.35, refl = 0.0, trans = 0.0, alpha = 1.0;
  vec3 extra = vec3(0.0);
  float upFace = smoothstep(0.55, 0.95, N.y);

  // wet look: rain darkens and glosses up-facing surfaces, snow turns to slush
  float wet = rain * upFace * (mat == 8 ? 0.0 : 1.0);

  if (mat == 1) {                       // snow
    albedo *= 0.965 + 0.07 * vnoise(wpW.xz * 0.33);
    albedo = mix(albedo, albedo * vec3(0.80, 0.84, 0.92), wet * 0.7);
    specK = 0.05; gloss = 40.0; rim = 0.55;
    if (dist < 70.0 && ndlRaw > 0.02) {
      vec3 cell = floor(wpW * 26.0);
      vec3 rn = normalize(N * 1.25 + (hash33(cell) * 2.0 - 1.0));
      float g = pow(max(dot(rn, normalize(L + V)), 0.0), 260.0);
      extra += sunC * g * 7.0 * step(0.72, hash13(cell + 3.7)) * (1.0 - smoothstep(8.0, 45.0, dist));
    }
  } else if (mat == 2) {                // ice
    specK = 1.2; gloss = 180.0; refl = 0.7; rim = 0.7;
    albedo = mix(albedo, albedo * vec3(0.8, 0.95, 1.1), 0.4);
    trans = 0.25;
  } else if (mat == 3) {                // metal
    specK = 2.2; gloss = 56.0; refl = 0.55; rim = 0.5;
    albedo *= 0.55;
  } else if (mat == 4) {                // emissive glass
    specK = 1.5; gloss = 220.0; refl = 0.6; rim = 0.2;
  } else if (mat == 5) {                // foliage
    float snowSettle = smoothstep(0.35, 0.8, N.y) * (0.25 + 0.55 * uWeather.x);
    albedo = mix(albedo, vec3(0.74, 0.80, 0.92), snowSettle * (1.0 - night * 0.4));
    wrap = 0.35; trans = 0.55; rim = 0.5;
  } else if (mat == 6) {                // cloth
    wrap = 0.5; rim = 0.65; specK = 0.04; gloss = 12.0;
    albedo *= 0.97 + 0.06 * hash12(floor(wpW.xz * 60.0 + wpW.y * 31.0));
  } else if (mat == 7) {                // skin
    wrap = 0.6; rim = 0.45; specK = 0.12; gloss = 30.0; trans = 0.2;
  } else if (mat == 8) {                // water
    vec2 w1 = wpW.xz * 0.9 + vec2(uTime.x * 0.35, -uTime.x * 0.2);
    vec2 w2 = wpW.xz * 2.3 + vec2(-uTime.x * 0.5, uTime.x * 0.4);
    vec3 wn = normalize(vec3((vnoise(w1) - 0.5) * 0.28 + (vnoise(w2) - 0.5) * 0.12, 1.0, (vnoise(w1 + 9.1) - 0.5) * 0.28 + (vnoise(w2 + 4.3) - 0.5) * 0.12));
    N = normalize(mix(N, wn, 0.9));
    ndlRaw = dot(N, L);
    specK = 3.0; gloss = 300.0; refl = 0.85; rim = 0.0;
    alpha = 0.82;
  } else if (mat == 9) {                // flat ink
    oColor = vec4(applyFog(INK, vWp, dist) * uExtra.z, 1.0);
    return;
  } else if (mat == 11) {               // fur
    wrap = 0.45; rim = 0.9; specK = 0.0;
    albedo *= 0.9 + 0.2 * hash12(floor(wpW.xz * 38.0) + floor(wpW.y * 38.0));
  } else if (mat == 12) {               // stone
    float grain = hash12(floor(wpW.xz * 14.0) + floor(wpW.y * 14.0) * 7.0);
    albedo *= 0.88 + 0.22 * grain;
    albedo = mix(albedo, albedo * 0.65, wet * 0.8);
    specK = 0.12; gloss = 20.0;
  } else {
    albedo = mix(albedo, albedo * 0.7, wet * 0.6);
  }

  // the rain makes up-facing surfaces glossy puddles
  refl = max(refl, wet * 0.5);
  specK = max(specK, wet * 1.5);
  gloss = mix(gloss, 140.0, wet);

  // lighting
  float diff = clamp((ndlRaw + wrap) / (1.0 + wrap), 0.0, 1.0);
  float sh = 1.0;
  if (diff > 0.0) sh = shadowFactor(vWp, N, ndlRaw);
  vec3 ambUp = mix(uSkyTop.rgb, uSkyHor.rgb, 0.30) * vec3(0.80, 0.92, 1.28);
  ambUp += vec3(0.10, 0.70, 0.40) * uSkyHor.w * night * 0.07;   // aurora light on the snow
  vec3 ambDown = uSkyHor.rgb * 0.55 + sunC * 0.07 * max(L.y, 0.0);
  vec3 hemi = mix(ambDown, ambUp, N.y * 0.5 + 0.5) * uSunColor.w;
  float nv = clamp(dot(N, V), 0.0, 1.0);
  float fres = 0.04 + 0.96 * pow(1.0 - nv, 5.0);

  vec3 H = normalize(L + V);
  float spec = pow(max(dot(N, H), 0.0), gloss) * (gloss + 8.0) * 0.04 * specK * step(0.0, ndlRaw) * sh;
  vec3 col = albedo * (sunC * diff * sh + hemi);
  col += sunC * spec;
  if (refl > 0.0) {
    vec3 R = reflect(-V, N);
    col = mix(col, skyGradient(vec3(R.x, abs(R.y) * 0.9 + 0.02, R.z)) + sunC * spec * 0.0, clamp(fres * refl * 1.6 + wet * 0.12, 0.0, 0.9));
  }
  if (trans > 0.0) {
    float back = pow(max(dot(-V, L), 0.0), 2.0) * (1.0 - diff * 0.6);
    col += albedo * sunC * back * trans * 0.9 * sh;
  }
  // rim light from the sky, stronger on the shadow side
  col += ambUp * rim * pow(1.0 - nv, 2.6) * (0.35 + 0.65 * (1.0 - diff)) * uSunColor.w * 0.5;
  col += extra * sh;

  float gain = mix(1.1, 4.2, night);
  if (mat == 4) gain = mix(0.5, 4.4, night);
  col += albedo * emissive * gain;

  // graph grid under the snow, glowing where the Margin is active
  float marginR = uMargin.z;
  float inPatch = marginR > 0.0 ? (1.0 - smoothstep(0.82, 1.0, length(vWp.xz - uMargin.xy) / marginR)) * uMargin.w : 0.0;
  if (mat == 1 || mat == 10) {
    float up = mat == 10 ? 1.0 : upFace;
    float fadeD = 1.0 - smoothstep(25.0, 85.0, dist);
    if (up > 0.0 && (fadeD > 0.0 || inPatch > 0.0)) {
      float minor = gridLines(wpW.xz, 1.0, 0.018);
      float major = gridLines(wpW.xz, 5.0, 0.040);
      float lines = max(minor * 0.45, major);
      vec3 pen = vec3(0.30, 0.42, 0.82);
      float strength = mat == 10 ? 0.6 : 0.22;
      col = mix(col, col * pen * 1.6, lines * strength * fadeD * up);
      vec3 glow = vec3(0.30, 0.60, 1.0);
      col += glow * lines * inPatch * up * (1.2 + 1.8 * major);
      col += glow * 0.05 * inPatch * up;
    }
  }

  // footprint dents near the player
  col = applyFog(col, vWp, dist);

  if (transparentPass) {
    if (mat == 8) alpha = mix(0.9, 0.62, fres);
    else if (mat == 2) alpha = mix(0.86, 0.5, fres);
    else if (mat == 4) alpha = 0.9;
  } else {
    alpha = 1.0;
  }
  oColor = vec4(col * uExtra.z, alpha);
}
`;

export const inkVS = `${PRECISION}${FRAME_BLOCK}${MATH}${ATTRIBS}${VERT_COMMON}
out vec3 vWp;
void main() {
  int mat; vec3 n;
  vec3 wp = instancePos(mat, n);
  float d = length(wp);
  wp += n * uDraw.x * (1.0 + d * 0.004);
  vWp = wp;
  gl_Position = uViewProj * vec4(wp, 1.0);
}
`;

export const inkFS = `${PRECISION}${FRAME_BLOCK}${MATH}${FOG_FN}
in vec3 vWp;
out vec4 oColor;
void main() {
  float dist = length(vWp);
  oColor = vec4(applyFog(vec3(0.004, 0.009, 0.040), vWp, dist) * uExtra.z, 1.0);
}
`;

export const shadowVS = `${PRECISION}${FRAME_BLOCK}${MATH}${ATTRIBS}${VERT_COMMON}
flat out float vFade;
void main() {
  int mat; vec3 n;
  vec3 wp = instancePos(mat, n);
  vFade = iParam.x;
  gl_Position = uLightVP * vec4(wp, 1.0);
}
`;

export const shadowFS = `${PRECISION}${GRID_FN}
uniform int uFlags;
flat in float vFade;
out vec4 oColor;
void main() {
  if ((uFlags & 4) != 0 && bayer4(gl_FragCoord.xy) >= clamp(vFade, 0.0, 1.0)) discard;
  oColor = vec4(0.0);
}
`;
