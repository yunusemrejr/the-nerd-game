// The Nerd Game — pen-drawn UI icons (docs/DESIGN.md, "Shape and spacing").
//
// Icons are stroke-only, 2 px, round caps, built in code with a seeded 0.4 px
// wobble so they read as marks made with the player's pen rather than a stock
// icon set. Each icon is a list of pen strokes on a 24-unit grid; the wobble is
// deterministic (seeded by the icon name), so a given icon is identical every
// time it is drawn and across reloads.
//
// No dependencies. No innerHTML: nodes are built with createElementNS.
//
// Public API
//   ICON_NAMES                          string[]  all icon names
//   ICON_LABELS                         record    human-readable name per icon
//   iconStrokes(name, options)          string[]  sub-path "d" strings, or null
//   iconPathData(name, options)         string    all sub-paths joined, or ''
//   iconSVG(name, options)              SVGSVGElement
//
// Options for iconStrokes / iconPathData:
//   wobble   apply the seeded pen wobble (default true)
//   seed     string or number overriding the default seed (icon name)
//   amplitude  wobble in viewBox units (default 0.4)
//
// Options for iconSVG add:
//   size          rendered px of the SVG (default 24)
//   color         stroke colour (default 'currentColor')
//   strokeWidth   stroke in px, kept at 2 px at any size (default 2)
//   label         accessible name; default decorative (aria-hidden)
//   doc           document used to build nodes (default globalThis.document)

export const ICON_NAMES = Object.freeze([
  'compass',
  'notebook',
  'pen',
  'eraser',
  'hint',
  'undo',
  'check',
  'math',
  'physics',
  'cs',
  'settings',
  'pause',
  'interact',
  'sound',
])

export const ICON_LABELS = Object.freeze({
  compass: 'Compass',
  notebook: 'Notebook',
  pen: 'Pen',
  eraser: 'Eraser',
  hint: 'Hint',
  undo: 'Undo',
  check: 'Check',
  math: 'Mathematics',
  physics: 'Physics',
  cs: 'Computer science',
  settings: 'Settings',
  pause: 'Pause',
  interact: 'Interact',
  sound: 'Sound',
})

const SVG_NS = 'http://www.w3.org/2000/svg'
const VIEWBOX = 24
const WOBBLE_AMPLITUDE = 0.4
const MAX_STEP = 4 // resample spacing, viewBox units

// --- pure geometry helpers -------------------------------------------------

function circle(cx, cy, r, steps = 40) {
  const points = []
  for (let i = 0; i < steps; i++) {
    const a = (i / steps) * Math.PI * 2
    points.push([cx + Math.cos(a) * r, cy + Math.sin(a) * r])
  }
  return points
}

function ellipse(cx, cy, rx, ry, rotationDeg, steps = 40) {
  const rot = (rotationDeg * Math.PI) / 180
  const cos = Math.cos(rot)
  const sin = Math.sin(rot)
  const points = []
  for (let i = 0; i < steps; i++) {
    const a = (i / steps) * Math.PI * 2
    const x = Math.cos(a) * rx
    const y = Math.sin(a) * ry
    points.push([cx + x * cos - y * sin, cy + x * sin + y * cos])
  }
  return points
}

// A seed that is stable across machines and reloads.
function hashSeed(value) {
  const text = String(value)
  let h = 2166136261 >>> 0
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i)
    h = Math.imul(h, 16777619)
  }
  return h >>> 0
}

function mulberry32(seed) {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

// Resample a polyline so the wobble has points to move.
function densify(points) {
  const out = [points[0]]
  for (let i = 1; i < points.length; i++) {
    const [ax, ay] = points[i - 1]
    const [bx, by] = points[i]
    const steps = Math.max(1, Math.ceil(Math.hypot(bx - ax, by - ay) / MAX_STEP))
    for (let s = 1; s <= steps; s++) {
      out.push([ax + ((bx - ax) * s) / steps, ay + ((by - ay) * s) / steps])
    }
  }
  return out
}

// Endpoints stay put so separate strokes still meet at corners; the interior
// moves by up to `amplitude` units in a fixed, seeded direction per point.
function wobbled(points, closed, rng, amplitude) {
  const dense = densify(points)
  return dense.map((point, index) => {
    if (!closed && (index === 0 || index === dense.length - 1)) return point
    const angle = rng() * Math.PI * 2
    const radius = rng() * amplitude
    return [point[0] + Math.cos(angle) * radius, point[1] + Math.sin(angle) * radius]
  })
}

const fmt = (n) => String(Math.round(n * 100) / 100)

// Catmull-Rom through the points, emitted as cubic Beziers.
function smoothPath(points, closed) {
  const n = points.length
  if (n === 0) return ''
  if (n === 1) return `M${fmt(points[0][0])} ${fmt(points[0][1])}`
  let d = `M${fmt(points[0][0])} ${fmt(points[0][1])}`
  const segments = closed ? n : n - 1
  for (let i = 0; i < segments; i++) {
    const p0 = closed ? points[(i - 1 + n) % n] : points[Math.max(0, i - 1)]
    const p1 = points[i]
    const p2 = points[(i + 1) % n]
    const p3 = closed ? points[(i + 2) % n] : points[Math.min(n - 1, i + 2)]
    const c1x = p1[0] + (p2[0] - p0[0]) / 6
    const c1y = p1[1] + (p2[1] - p0[1]) / 6
    const c2x = p2[0] - (p3[0] - p1[0]) / 6
    const c2y = p2[1] - (p3[1] - p1[1]) / 6
    d += ` C${fmt(c1x)} ${fmt(c1y)} ${fmt(c2x)} ${fmt(c2y)} ${fmt(p2[0])} ${fmt(p2[1])}`
  }
  if (closed) d += ' Z'
  return d
}

// --- icon definitions ------------------------------------------------------
// Each entry is a list of strokes; a stroke is { points, closed? }.
// Shapes stay inside a 24-unit square with 2 units of padding.

const ICONS = {
  compass: [
    { points: circle(12, 12, 8, 48), closed: true },
    { points: [[12, 5.5], [14.6, 12], [12, 18.5], [9.4, 12]], closed: true },
    { points: [[12, 2], [12, 4.4]] },
    { points: [[12, 19.6], [12, 22]] },
    { points: [[2, 12], [4.4, 12]] },
    { points: [[19.6, 12], [22, 12]] },
    { points: [[11.6, 12], [12.4, 12]] },
  ],
  notebook: [
    { points: [[7, 3], [19, 3], [19, 21], [7, 21]], closed: true },
    { points: [[4.5, 6.5], [7, 6.5]] },
    { points: [[4.5, 12], [7, 12]] },
    { points: [[4.5, 17.5], [7, 17.5]] },
    { points: [[10, 8], [16, 8]] },
    { points: [[10, 11.5], [16, 11.5]] },
    { points: [[10, 15], [14, 15]] },
  ],
  pen: [
    { points: [[5, 19], [6, 15.5], [16.5, 5], [19, 7.5], [8.5, 18]], closed: true },
    { points: [[5, 19], [7.2, 16.8]] },
  ],
  eraser: [
    { points: [[4, 16], [8, 20], [20, 8], [16, 4]], closed: true },
    { points: [[12.4, 7.6], [16.4, 11.6]] },
  ],
  hint: [
    { points: [[9, 4], [15, 4], [15, 13], [12, 17], [9, 13]], closed: true },
    { points: [[9, 7], [15, 7]] },
    { points: [[5, 20.5], [9, 19.2], [15, 19.2], [19, 20.5]] },
  ],
  undo: [
    { points: [[9, 6], [4, 10.5], [9, 15]] },
    { points: [[4, 10.5], [8, 6.5], [13, 4.8], [17.5, 6.5], [20, 10.5], [19.5, 15], [16, 18.5], [11.5, 19.5]] },
  ],
  check: [
    { points: circle(12, 12, 9, 48), closed: true },
    { points: [[7.5, 12.5], [10.8, 15.8], [16.8, 8.6]] },
  ],
  math: [{ points: [[3, 12], [6.5, 12], [10, 19], [15, 4], [21, 4]] }],
  physics: [
    { points: circle(12, 12, 1.2, 16), closed: true },
    { points: ellipse(12, 12, 9, 3.4, 0), closed: true },
    { points: ellipse(12, 12, 9, 3.4, 60), closed: true },
    { points: ellipse(12, 12, 9, 3.4, 120), closed: true },
  ],
  cs: [
    { points: [[9, 7.5], [4, 12], [9, 16.5]] },
    { points: [[15, 7.5], [20, 12], [15, 16.5]] },
    { points: [[13.2, 5.5], [10.8, 18.5]] },
  ],
  settings: [
    { points: [[4, 7], [6.8, 7]] },
    { points: [[11.2, 7], [20, 7]] },
    { points: [[4, 12], [12.8, 12]] },
    { points: [[17.2, 12], [20, 12]] },
    { points: [[4, 17], [10.8, 17]] },
    { points: [[15.2, 17], [20, 17]] },
    { points: circle(9, 7, 2.2, 20), closed: true },
    { points: circle(15, 12, 2.2, 20), closed: true },
    { points: circle(13, 17, 2.2, 20), closed: true },
  ],
  pause: [
    { points: [[7, 5], [11, 5], [11, 19], [7, 19]], closed: true },
    { points: [[13, 5], [17, 5], [17, 19], [13, 19]], closed: true },
  ],
  interact: [
    {
      points: [
        [6, 4],
        [18, 12],
        [12.2, 13],
        [15.2, 20],
        [12.4, 21.2],
        [9.4, 14.2],
        [6, 17.5],
      ],
      closed: true,
    },
  ],
  sound: [
    {
      points: [[4, 9.5], [7.5, 9.5], [12, 5.5], [12, 18.5], [7.5, 14.5], [4, 14.5]],
      closed: true,
    },
    { points: [[15.2, 7.8], [16.8, 9.7], [17.6, 12], [16.8, 14.3], [15.2, 16.2]] },
    { points: [[17.6, 5.2], [19.8, 8.2], [20.7, 12], [19.8, 15.8], [17.6, 18.8]] },
  ],
}

const pathCache = new Map()

/**
 * The pen strokes of an icon, as SVG path data. Returns null for unknown names.
 * Deterministic: the same name, seed and wobble always give the same paths.
 */
export function iconStrokes(name, options = {}) {
  const key = String(name).toLowerCase()
  const shape = ICONS[key]
  if (!shape) return null
  const wobble = options.wobble ?? true
  const amplitude = options.amplitude ?? WOBBLE_AMPLITUDE
  if (!wobble) {
    return shape.map((stroke) => smoothPath(stroke.points, Boolean(stroke.closed)))
  }
  const seed = options.seed ?? key
  const cacheKey = `${key}|${seed}|${amplitude}`
  const cached = pathCache.get(cacheKey)
  if (cached) return cached.slice()
  const rng = mulberry32(hashSeed(`${key}:${seed}`))
  const paths = shape.map((stroke) => {
    const points = wobbled(stroke.points, Boolean(stroke.closed), rng, amplitude)
    return smoothPath(points, Boolean(stroke.closed))
  })
  pathCache.set(cacheKey, paths)
  return paths.slice()
}

/** All strokes of an icon joined into one path, or '' for an unknown name. */
export function iconPathData(name, options = {}) {
  const strokes = iconStrokes(name, options)
  return strokes ? strokes.join(' ') : ''
}

/**
 * An icon as an SVG element. Unknown names throw (a missing icon is a bug,
 * not a blank space). Decorative unless `label` is given.
 */
export function iconSVG(name, options = {}) {
  const strokes = iconStrokes(name, options)
  if (!strokes) {
    throw new RangeError(`iconSVG: unknown icon ${JSON.stringify(name)}`)
  }
  const doc = options.doc || globalThis.document
  if (!doc || typeof doc.createElementNS !== 'function') {
    throw new Error('icons: no document available; pass options.doc')
  }
  const size = options.size ?? 24
  const color = options.color ?? 'currentColor'
  const strokeWidth = options.strokeWidth ?? 2
  const label = options.label ?? ''

  const svg = doc.createElementNS(SVG_NS, 'svg')
  svg.setAttribute('xmlns', SVG_NS)
  svg.setAttribute('viewBox', `0 0 ${VIEWBOX} ${VIEWBOX}`)
  svg.setAttribute('width', String(size))
  svg.setAttribute('height', String(size))
  svg.setAttribute('class', 'ng-icon')
  if (label) {
    svg.setAttribute('role', 'img')
    const title = doc.createElementNS(SVG_NS, 'title')
    title.textContent = label
    svg.appendChild(title)
  } else {
    svg.setAttribute('aria-hidden', 'true')
  }

  for (const d of strokes) {
    const path = doc.createElementNS(SVG_NS, 'path')
    path.setAttribute('d', d)
    path.setAttribute('fill', 'none')
    path.setAttribute('stroke', color)
    path.setAttribute('stroke-width', String(strokeWidth))
    path.setAttribute('stroke-linecap', 'round')
    path.setAttribute('stroke-linejoin', 'round')
    // Keep the pen weight at 2 CSS px when the icon is scaled up.
    path.setAttribute('vector-effect', 'non-scaling-stroke')
    path.setAttribute('class', 'ng-icon-stroke')
    svg.appendChild(path)
  }

  return svg
}

// Exposed for tests and for callers that need the grid.
export const ICON_METRICS = Object.freeze({
  viewBox: VIEWBOX,
  wobble: WOBBLE_AMPLITUDE,
})
