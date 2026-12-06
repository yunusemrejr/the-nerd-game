// The Nerd Game — geometric display face (docs/DESIGN.md, "Type").
//
// A face built from bars and arcs on a 32-unit grid, drawn as SVG paths and
// animated with a pen draw-on. It covers A-Z, 0-9, space and basic punctuation.
// Lowercase input is upper-cased; every other character is rejected loudly,
// because the face is only used for titles, zone names and Eureka card titles.
//
// Coordinates: viewBox 0 0 32 32, cap top at 4, baseline at 28. Stroke widths
// are in viewBox units and scale with the rendered size.
//
// No dependencies. No innerHTML: every node is built with createElementNS.
//
// Public API
//   GLYPH_CHARS                         string[]  supported characters
//   hasGlyph(char)                      boolean
//   glyphStrokes(char)                  string[]  sub-path "d" strings, or null
//   glyphPathData(char)                 string    all sub-paths joined, or ''
//   glyphSVG(char, options)             SVGSVGElement
//   textSVG(text, options)              SVGSVGElement
//
// Options shared by glyphSVG and textSVG:
//   size           rendered px of the SVG (default 48)
//   color          stroke colour (default 'currentColor')
//   strokeWidth    stroke in viewBox units (default 2.6)
//   drawOn         animate the pen draw-on (default true)
//   duration       draw-on length in ms (default 480)
//   reducedMotion  force the reduced-motion path (default: matchMedia)
//   label          accessible name; default decorative for glyphSVG, the text
//                  itself for textSVG
//   decorative     force aria-hidden (textSVG only)
//   tracking       extra units between glyphs (default 0, textSVG only)
//   doc            document used to build nodes (default globalThis.document)

export const GLYPH_CHARS = Object.freeze(
  'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 .,\'"-:;!?()/—'.split('')
)

const SVG_NS = 'http://www.w3.org/2000/svg'
const VIEWBOX = 32
const CAP_TOP = 4
const BASELINE = 28

// Each glyph: advance (pen distance) and strokes (SVG path "d" per pen stroke).
// The ink of most letters sits between x=7 and x=25; the advance leaves the
// optical side bearings, so letters stay airy like a geometric display face.
const GLYPHS = {
  A: { advance: 23, strokes: ['M7 28 L16 4 L25 28', 'M10.8 19 H21.2'] },
  B: {
    advance: 23,
    strokes: [
      'M8 4 V28',
      'M8 4 H16.5 A6.5 6.5 0 0 1 16.5 16 H8',
      'M8 16 H17.5 A6 6 0 0 1 17.5 28 H8',
    ],
  },
  C: { advance: 23, strokes: ['M24 8.5 A11 11 0 1 0 24 23.5'] },
  D: { advance: 23, strokes: ['M8 4 V28', 'M14 4 A12 12 0 0 1 14 28 H8'] },
  E: { advance: 23, strokes: ['M24 4 H8 V28 H24', 'M8 16 H21'] },
  F: { advance: 23, strokes: ['M24 4 H8 V28', 'M8 16 H21'] },
  G: { advance: 23, strokes: ['M24 8.5 A11 11 0 1 0 24 23.5 V16 H17'] },
  H: { advance: 23, strokes: ['M8 4 V28', 'M24 4 V28', 'M8 16 H24'] },
  // I is a centred bar; in running text it is shifted onto the same optical
  // left edge as the other letters, so words like KELVIN do not open up.
  I: { advance: 7, shift: -9, strokes: ['M16 4 V28'] },
  J: { advance: 23, strokes: ['M20 4 V21 A6 6 0 0 1 8 21'] },
  K: { advance: 23, strokes: ['M8 4 V28', 'M24 4 L8 16', 'M8 16 L24 28'] },
  L: { advance: 23, strokes: ['M8 4 V28 H24'] },
  M: { advance: 23, strokes: ['M7 28 V4 L16 18 L25 4 V28'] },
  N: { advance: 23, strokes: ['M8 28 V4 L24 28 V4'] },
  O: {
    advance: 23,
    strokes: ['M16 5 A11 11 0 0 0 16 27 A11 11 0 0 0 16 5'],
  },
  P: { advance: 23, strokes: ['M8 4 V28', 'M8 4 H15 A7 7 0 0 1 15 18 H8'] },
  Q: {
    advance: 23,
    strokes: ['M16 5 A11 11 0 0 0 16 27 A11 11 0 0 0 16 5', 'M20.5 22.5 L26.5 28.5'],
  },
  R: {
    advance: 23,
    strokes: ['M8 4 V28', 'M8 4 H15 A7 7 0 0 1 15 18 H8', 'M15 18 L24 28'],
  },
  S: {
    advance: 23,
    strokes: [
      'M23 8.5 C20 4.5 11.5 4 9 8.5 C6.5 13 14 15 17 16 C20 17 25.5 19 23 23.5 C21 27.5 11 27 8.5 23',
    ],
  },
  T: { advance: 23, strokes: ['M7 4 H25', 'M16 4 V28'] },
  U: { advance: 23, strokes: ['M8 4 V20 A8 8 0 0 0 24 20 V4'] },
  V: { advance: 23, strokes: ['M7 4 L16 28 L25 4'] },
  W: { advance: 27, strokes: ['M4 4 L10 28 L16 13 L22 28 L28 4'] },
  X: { advance: 23, strokes: ['M8 4 L24 28', 'M24 4 L8 28'] },
  Y: { advance: 23, strokes: ['M8 4 L16 16 L24 4', 'M16 16 V28'] },
  Z: { advance: 23, strokes: ['M7 4 H25 L7 28 H25'] },

  0: { advance: 23, strokes: ['M16 4 A8.5 12 0 0 0 16 28 A8.5 12 0 0 0 16 4'] },
  1: { advance: 17, shift: -3, strokes: ['M11 8 L16 4 V28', 'M10 28 H22'] },
  2: { advance: 23, strokes: ['M8 12 A8 8 0 0 1 24 12 L8 28 H25'] },
  3: {
    advance: 23,
    strokes: [
      'M9 7 C12 3.5 24 4 24 10.5 C24 15 17 16 16 16 C17 16 25 17 25 21.5 C25 28 11 28.5 8 24',
    ],
  },
  4: { advance: 23, strokes: ['M20 28 V4', 'M20 4 L7 20 H26'] },
  5: { advance: 23, strokes: ['M24 4 H9 V14 H17 A7 7 0 0 1 17 28 H8'] },
  6: {
    advance: 23,
    strokes: [
      'M21 5 C14 6.5 9 11 9 21',
      'M16 14 A7 7 0 0 0 16 28 A7 7 0 0 0 16 14',
    ],
  },
  7: { advance: 23, strokes: ['M7 4 H25 L13 28'] },
  8: {
    advance: 23,
    strokes: [
      'M16 4 A6 6 0 0 0 16 16 A6 6 0 0 0 16 4',
      'M16 16 A6 6 0 0 0 16 28 A6 6 0 0 0 16 16',
    ],
  },
  9: {
    advance: 23,
    strokes: [
      'M16 4 A7 7 0 0 0 16 18 A7 7 0 0 0 16 4',
      'M23 11 C23 19 20 25 12 28',
    ],
  },

  // Punctuation is drawn centred in its own box for standalone use; the shift
  // pulls it against the preceding letter in running text, and the small
  // advance keeps its right sidebearing correct.
  '.': { advance: 4, shift: -10, strokes: ['M15.2 27 H16.8'] },
  ',': { advance: 4, shift: -10, strokes: ['M16.5 25.5 C16.5 27 16 27.8 14.8 29'] },
  "'": { advance: 5, shift: -10, strokes: ['M16 4 L15 9'] },
  '"': { advance: 12, shift: -6, strokes: ['M12 4 L11 9', 'M20 4 L19 9'] },
  '-': { advance: 20, shift: -2, strokes: ['M9 16 H23'] },
  ':': { advance: 4, shift: -10, strokes: ['M15.6 11 H16.4', 'M15.6 21 H16.4'] },
  ';': {
    advance: 4,
    shift: -10,
    strokes: ['M15.6 11 H16.4', 'M16.4 20.5 C16.4 22 15.8 22.8 14.6 24'],
  },
  '!': { advance: 6, shift: -10, strokes: ['M16 4 V20', 'M15.6 26 H16.4'] },
  '?': {
    advance: 23,
    strokes: ['M9 11 A7 7 0 0 1 23 11 C23 15.5 16 16 16 21', 'M15.6 26 H16.4'],
  },
  '(': { advance: 12, shift: -7, strokes: ['M20 4 C12.5 9 12.5 23 20 28'] },
  ')': { advance: 12, shift: -7, strokes: ['M12 4 C19.5 9 19.5 23 12 28'] },
  '/': { advance: 20, shift: -2, strokes: ['M9 28 L23 4'] },
  '—': { advance: 24, strokes: ['M6 16 H26'] },
}

const SPACE_ADVANCE = 10

const reducedMotionQuery = () => {
  if (typeof globalThis.matchMedia !== 'function') return false
  try {
    return globalThis.matchMedia('(prefers-reduced-motion: reduce)').matches
  } catch {
    return false
  }
}

const normalise = (char) => (typeof char === 'string' ? char.toUpperCase() : char)

/** True when the face has a glyph for this single character. */
export function hasGlyph(char) {
  if (typeof char !== 'string' || char.length !== 1) return false
  const upper = normalise(char)
  return upper === ' ' || Object.prototype.hasOwnProperty.call(GLYPHS, upper)
}

/**
 * The pen strokes for one character, as SVG path data.
 * Returns null for a character the face does not have.
 */
export function glyphStrokes(char) {
  if (typeof char !== 'string' || char.length !== 1) return null
  const upper = normalise(char)
  if (upper === ' ') return []
  const glyph = GLYPHS[upper]
  return glyph ? glyph.strokes.slice() : null
}

/** All strokes of one character joined into one path, or '' if unsupported. */
export function glyphPathData(char) {
  const strokes = glyphStrokes(char)
  return strokes ? strokes.join(' ') : ''
}

function requireDocument(options) {
  const doc = options.doc || globalThis.document
  if (!doc || typeof doc.createElementNS !== 'function') {
    throw new Error('glyphs: no document available; pass options.doc')
  }
  return doc
}

function makeSvg(doc, width, height, viewWidth, label, decorative) {
  const svg = doc.createElementNS(SVG_NS, 'svg')
  svg.setAttribute('xmlns', SVG_NS)
  svg.setAttribute('viewBox', `0 0 ${viewWidth} ${VIEWBOX}`)
  svg.setAttribute('width', String(width))
  svg.setAttribute('height', String(height))
  svg.setAttribute('class', 'ng-glyph')
  if (label) {
    svg.setAttribute('role', 'img')
    const title = doc.createElementNS(SVG_NS, 'title')
    title.textContent = label
    svg.appendChild(title)
  } else if (decorative !== false) {
    svg.setAttribute('aria-hidden', 'true')
  }
  return svg
}

function makeStroke(doc, d, options) {
  const path = doc.createElementNS(SVG_NS, 'path')
  path.setAttribute('d', d)
  path.setAttribute('fill', 'none')
  path.setAttribute('stroke', options.color)
  path.setAttribute('stroke-width', String(options.strokeWidth))
  path.setAttribute('stroke-linecap', 'round')
  path.setAttribute('stroke-linejoin', 'round')
  path.setAttribute('class', 'ng-glyph-stroke')
  return path
}

// Pen draw-on: each stroke is revealed in order, the whole run lasting
// `duration` (DESIGN.md motion: 480 ms). Reduced motion shows the ink at once.
function drawOn(strokes, duration) {
  strokes.forEach((path, index) => {
    path.setAttribute('pathLength', '1')
    path.setAttribute('stroke-dasharray', '1')
    if (typeof path.animate !== 'function') {
      path.setAttribute('stroke-dashoffset', '0')
      return
    }
    path.setAttribute('stroke-dashoffset', '1')
    const delay = strokes.length > 1 ? (index / (strokes.length - 1)) * duration * 0.3 : 0
    path.animate(
      [{ strokeDashoffset: 1 }, { strokeDashoffset: 0 }],
      {
        duration: duration * 0.7,
        delay,
        easing: 'cubic-bezier(.2,.8,.2,1)',
        fill: 'forwards',
      }
    )
  })
}

function baseOptions(options) {
  return {
    size: options.size ?? 48,
    color: options.color ?? 'currentColor',
    strokeWidth: options.strokeWidth ?? 2.6,
    drawOn: options.drawOn ?? true,
    duration: options.duration ?? 480,
    doc: options.doc || globalThis.document,
  }
}

/**
 * One character as an SVG element on its own 32-unit square.
 * Unknown characters throw; a space returns an empty (invisible) glyph.
 * The element is decorative unless `label` is given.
 */
export function glyphSVG(char, options = {}) {
  const strokes = glyphStrokes(char)
  if (!strokes) {
    throw new RangeError(`glyphSVG: unsupported character ${JSON.stringify(char)}`)
  }
  const opts = baseOptions(options)
  const doc = requireDocument(opts)
  const label = options.label ?? ''
  const svg = makeSvg(doc, opts.size, opts.size, VIEWBOX, label, !label)

  const paths = strokes.map((d) => makeStroke(doc, d, opts))
  for (const path of paths) svg.appendChild(path)

  const reduce = options.reducedMotion ?? reducedMotionQuery()
  if (opts.drawOn && paths.length > 0 && !reduce) drawOn(paths, opts.duration)
  else for (const path of paths) path.setAttribute('stroke-dashoffset', '0')

  return svg
}

/**
 * A single line of display text, laid out with the face's own advances.
 * Lowercase is upper-cased. Unknown characters throw (the face is titles-only).
 * `tracking` adds viewBox units between glyphs.
 */
export function textSVG(text, options = {}) {
  if (typeof text !== 'string') {
    throw new TypeError('textSVG: expected a string')
  }
  const opts = baseOptions(options)
  const doc = requireDocument(opts)
  const tracking = options.tracking ?? 0
  const chars = Array.from(text.toUpperCase())

  const glyphs = []
  let pen = 0
  for (const char of chars) {
    if (char === ' ') {
      pen += SPACE_ADVANCE + tracking
      continue
    }
    const glyph = GLYPHS[char]
    if (!glyph) {
      throw new RangeError(`textSVG: unsupported character ${JSON.stringify(char)}`)
    }
    glyphs.push({ char, x: pen + (glyph.shift || 0), strokes: glyph.strokes })
    pen += glyph.advance + tracking
  }

  // The last glyph's ink may sit right of its advance, so keep 6 units of
  // right padding; the face already has 7 units of left bearing built in.
  // Empty (or all-space) text renders a zero-width, empty element.
  const total = glyphs.length === 0 ? 1 : Math.max(1, pen + 6)
  const label = options.label ?? text
  const decorative = options.decorative === true
  const svg = makeSvg(
    doc,
    glyphs.length === 0 ? 0 : Math.round((opts.size * total) / VIEWBOX),
    opts.size,
    total,
    decorative ? '' : label,
    decorative
  )

  const paths = []
  for (const item of glyphs) {
    const group = doc.createElementNS(SVG_NS, 'g')
    group.setAttribute('transform', `translate(${item.x} 0)`)
    for (const d of item.strokes) {
      const path = makeStroke(doc, d, opts)
      group.appendChild(path)
      paths.push(path)
    }
    svg.appendChild(group)
  }

  const reduce = options.reducedMotion ?? reducedMotionQuery()
  if (opts.drawOn && paths.length > 0 && !reduce) drawOn(paths, opts.duration)
  else for (const path of paths) path.setAttribute('stroke-dashoffset', '0')

  return svg
}

// Exposed for tests and for callers that need the metrics.
export const GLYPH_METRICS = Object.freeze({
  viewBox: VIEWBOX,
  capTop: CAP_TOP,
  baseline: BASELINE,
  spaceAdvance: SPACE_ADVANCE,
})
