// MathML markup renderer for The Nerd Game.
//
// Converts the {{m: ...}} math markup described in docs/CONTENT.md into native
// MathML DOM nodes. Every node is created with document.createElementNS using
// the MathML namespace - no innerHTML, no string concatenation of markup.
//
// Public API:
//   mathml(expr, { dom })        -> one native <math> DOM node for an expression
//   mathmlFragment(source, { dom }) -> array of {text} or {dom} segments for
//                                     mixed text/markup source
//
// `dom` defaults to the global `document`. Pass a minimal { createElementNS,
// createTextNode } object to render outside a browser (e.g. in Node tests).
//
// Invalid input is handled safely: mathmlFragment never throws (falls back to
// literal text). mathml throws a clear error on an invalid expression.

const MATHML_NS = 'http://www.w3.org/1998/Math/MathML'

const GREEK = {
  alpha: 'α', beta: 'β', gamma: 'γ', delta: 'δ', epsilon: 'ε', zeta: 'ζ',
  eta: 'η', theta: 'θ', iota: 'ι', kappa: 'κ', lambda: 'λ', mu: 'μ',
  nu: 'ν', xi: 'ξ', omicron: 'ο', pi: 'π', rho: 'ρ', sigma: 'σ',
  tau: 'τ', upsilon: 'υ', phi: 'φ', chi: 'χ', psi: 'ψ', omega: 'ω',
  Alpha: 'Α', Beta: 'Β', Gamma: 'Γ', Delta: 'Δ', Epsilon: 'Ε', Zeta: 'Ζ',
  Eta: 'Η', Theta: 'Θ', Iota: 'Ι', Kappa: 'Κ', Lambda: 'Λ', Mu: 'Μ',
  Nu: 'Ν', Xi: 'Ξ', Omicron: 'Ο', Pi: 'Π', Rho: 'Ρ', Sigma: 'Σ',
  Tau: 'Τ', Upsilon: 'Υ', Phi: 'Φ', Chi: 'Χ', Psi: 'Ψ', Omega: 'Ω',
}

// Symbols exported by name in the markup.
const SYMBOLS = { sum: '∑', int: '∫', inf: '∞', nabla: '∇' }
const LARGE_OPERATORS = new Set(['sum', 'int', 'lim'])

const defaultDocument = typeof document === 'undefined' ? undefined : document

// ---- plain-object MathML tree (easy to assert on, then materialized to DOM) ----

function node(tag, attrs = {}, children = []) {
  return { tag, attrs, children }
}
function text(value) {
  return { type: 'text', value }
}
function mn(value) {
  return node('mn', {}, [text(value)])
}
function mi(value) {
  return node('mi', {}, [text(value)])
}
// ASCII operator spellings that the markup accepts, drawn as the real symbols.
const OPERATOR_GLYPHS = { '<=': '≤', '>=': '≥', '!=': '≠', '->': '→' }
function mo(value) {
  return node('mo', {}, [text(OPERATOR_GLYPHS[value] ?? value)])
}
function mspace(width) {
  return node('mspace', { width }, [])
}
function mrow(children) {
  return node('mrow', {}, children)
}
function mfrac(numerator, denominator) {
  return node('mfrac', {}, [numerator, denominator])
}
function msup(base, sup) {
  return node('msup', {}, [base, sup])
}
function msub(base, sub) {
  return node('msub', {}, [base, sub])
}
function msubsup(base, sub, sup) {
  return node('msubsup', {}, [base, sub, sup])
}
function msqrt(value) {
  return node('msqrt', {}, [mrow([value])])
}
function mover(base, top) {
  return node('mover', { accent: 'true' }, [base, top])
}
function munderover(base, sub, sup) {
  const children = [base]
  if (sub) children.push(sub)
  if (sup) children.push(sup)
  return node('munderover', {}, children)
}
function mtable(rows) {
  // rows: array of mrow nodes, each holding mtd cells
  return node('mtable', {}, rows)
}
function mtr(cells) {
  return node('mtr', {}, cells.map(c => node('mtd', {}, [c])))
}

// ---- tokenizer ----

function tokenize(expr) {
  const tokens = []
  let i = 0
  while (i < expr.length) {
    const ch = expr[i]
    if (/\s/.test(ch)) { i++; continue }
    if (expr.slice(i, i + 3) === '...') { tokens.push({ type: 'name', value: '⋯' }); i += 3; continue }
    if (/\d/.test(ch)) {
      let j = i
      while (j < expr.length && /\d/.test(expr[j])) j++
      if (expr[j] === '.' && /\d/.test(expr[j + 1] || '')) { j++; while (/\d/.test(expr[j] || '')) j++ }
      tokens.push({ type: 'number', value: expr.slice(i, j) })
      i = j
      continue
    }
    if (/[a-zA-Z]/.test(ch)) {
      let j = i
      while (j < expr.length && /[a-zA-Z0-9]/.test(expr[j])) j++
      tokens.push({ type: 'name', value: expr.slice(i, j) })
      i = j
      continue
    }
    if (ch.charCodeAt(0) > 127) {
      // Literal non-ASCII glyph (θ, λ, ∞, ∇, ...) is a single math identifier.
      tokens.push({ type: 'name', value: ch })
      i++
      continue
    }
    const angle = /^<([A-Za-z][A-Za-z0-9]*)>/.exec(expr.slice(i))
    if (angle) { tokens.push({ type: 'angle', value: angle[1] }); i += angle[0].length; continue }
    if (expr.slice(i, i + 3) === '::=') { tokens.push({ type: 'op', value: '::=' }); i += 3; continue }
    const two = expr.slice(i, i + 2)
    if (['->', '<=', '>=', '!=', '==', '||', ':='].includes(two)) {
      tokens.push({ type: 'op', value: two })
      i += 2
      continue
    }
    if ("()+-*/=,.:;[]^_<>!{}|~%'".includes(ch)) {
      tokens.push({ type: 'op', value: ch })
      i++
      continue
    }
    // Any other character is taken literally.
    tokens.push({ type: 'text', value: ch })
    i++
  }
  return tokens
}

// ---- parser ----

function parseMath(expr) {
  const tokens = tokenize(expr)
  let pos = 0
  const activeBars = new Set()
  const peek = () => tokens[pos]
  const next = () => tokens[pos++]
  const expect = (type, value) => {
    const t = peek()
    if (!t || t.type !== type || t.value !== value) {
      throw new Error(`expected ${value}, got ${t ? JSON.stringify(t.value) : 'end of input'}`)
    }
    next()
  }
  const isPrimaryStart = (t) => !!t && (
    t.type === 'number' || t.type === 'name' || t.type === 'angle' ||
    (t.type === 'op' && (t.value === '(' || t.value === '[' || t.value === '{')) || t.value === '#'
  )

  const isWord = (t) => !!t && t.type === 'name' && t.value.length > 1 &&
    /^[A-Za-z]+$/.test(t.value) && !(t.value in SYMBOLS) && !(t.value in GREEK)

  const named = (name) => {
    if (name in SYMBOLS) return mi(SYMBOLS[name])
    if (name in GREEK) return mi(GREEK[name])
    if (['log','ln','sin','cos','tan','exp','max','min','lim','mod'].includes(name)) return node('mi', { mathvariant: 'normal' }, [text(name)])
    return mi(name)
  }

  const parseExpr = () => parseRel()
  const parseRel = () => {
    let node = parseAddSub()
    while (true) {
      const t = peek()
      if (t && t.type === 'op' && (['->', '<=', '>=', '!=', '=', '==', '<', '>', '~', ':', ':=', '::=', '.'].includes(t.value) || (t.value === '|' && !activeBars.has('|')))) {
        next()
        node = mrow([node, mo(t.value === '==' ? '≡' : t.value === '~' ? '≈' : t.value), parseAddSub()])
      } else {
        break
      }
    }
    return node
  }
  const parseAddSub = () => {
    let node = parseMul()
    while (true) {
      const t = peek()
      if (t && t.type === 'op' && (t.value === '+' || t.value === '-')) {
        next()
        node = mrow([node, mo(t.value), parseMul()])
      } else {
        break
      }
    }
    return node
  }
  const parseMul = () => {
    let node = parsePower()
    while (true) {
      const t = peek()
      if (t && t.type === 'op' && t.value === '*') {
        next()
        node = mrow([node, mo('\u22c5'), parsePower()])
        continue
      }
      if (t && t.type === 'op' && t.value === '/') {
        next()
        node = mfrac(node, parsePower()) // a/b is a fraction
        continue
      }
      const hasClosingBar = t?.value === '|' && !activeBars.has('|') &&
        tokens.slice(pos + 1).find(token => ['|', ')', ']', '}', ','].includes(token.value))?.value === '|'
      if (isPrimaryStart(t) || hasClosingBar || (t && t.value === '||' && !activeBars.has(t.value))) {
        // Implicit multiplication (juxtaposition). A word such as `stones`, `and` or `sin`
        // next to another atom gets a thin gap so that "# stones in A" does not read "#stonesinA".
        const gap = isWord(tokens[pos - 1]) || isWord(t)
        node = mrow([node, ...(gap ? [mspace('0.25em')] : []), parsePower()])
        continue
      }
      break
    }
    return node
  }
  const parsePower = () => parsePostfix()
  const parsePostfix = () => {
    const p = parsePrimary()
    let value = supsub(p.call || p.base, p.baseName)
    while (peek() && ["'", '!', '%'].includes(peek().value)) value = mrow([value, mo(next().value)])
    return value
  }
  // A single atom: number, name, parenthesised group, bracket, or unary sign.
  const parsePrimary = () => {
    const t = peek()
    if (!t) throw new Error('unexpected end of input')
    if (t.type === 'number') { next(); return { base: mn(t.value), baseName: null } }
    if (t.type === 'angle') { next(); return { base: mrow([mo('<'), named(t.value), mo('>')]), baseName: null } }
    if (t.value === '#' || t.value === '*') { next(); return { base: mo(t.value), baseName: null } }
    if (t.type === 'name') {
      const name = t.value
      next()
      if ((name === 'bar' || name === 'hat') && peek() && peek().value !== '(') return { base: mover(parsePostfix(), mo(name === 'bar' ? '¯' : '^')), baseName: null }
      if (peek() && peek().type === 'op' && peek().value === '(') {
        next() // consume '('
        const call = functionCall(name)
        if (['sin', 'cos', 'tan'].includes(name) && ['^', '_'].includes(peek()?.value)) {
          return { call: mrow([named(name), supsub(call.children[1], null)]) }
        }
        return { call }
      }
      if (name === 'inf' && peek()?.value === '{') return { base: node('mi', { mathvariant: 'normal' }, [text(name)]), baseName: name }
      return { base: named(name), baseName: name }
    }
    if (t.type === 'op') {
      if (t.value === '(') {
        next()
        const parts = [parseExpr()]
        while (peek()?.value === ',') { next(); parts.push(mo(','), parseExpr()) }
        expect('op', ')')
        return { base: mrow([mo('('), ...parts, mo(')')]), baseName: null }
      }
      if (t.value === '[') return { base: bracketed(), baseName: null }
      if (t.value === '{' || t.value === '|' || t.value === '||') {
        const open = next().value, close = open === '{' ? '}' : open
        if (open !== '{') activeBars.add(open)
        const parts = [parseExpr()]
        while (peek()?.value === ',') { next(); parts.push(mo(','), parseExpr()) }
        expect('op', close)
        if (open !== '{') activeBars.delete(open)
        return { base: mrow([mo(open), ...parts, mo(close)]), baseName: null }
      }
      if (t.value === '-' || t.value === '+') {
        next()
        return { base: mrow([mo(t.value), parsePostfix()]), baseName: null }
      }
      throw new Error(`unexpected operator ${JSON.stringify(t.value)}`)
    }
    throw new Error(`unexpected token ${JSON.stringify(t.value)}`)
  }
  const supsub = (base, baseName) => {
    let sup = null
    let sub = null
    const script = () => {
      const t = peek()
      if (t?.type === 'name') return named(next().value)
      if (t?.type === 'op' && t.value === '(') {
        // `^(...)` and `_(...)` delimit the script, so their parentheses are not drawn.
        next()
        const parts = [parseExpr()]
        while (peek()?.value === ',') { next(); parts.push(mo(','), parseExpr()) }
        expect('op', ')')
        return parts.length === 1 ? parts[0] : mrow(parts)
      }
      return parsePrimary().base
    }
    while (true) {
      const t = peek()
      if (t && t.type === 'op' && t.value === '^') { next(); sup = script(); continue }
      if (t && t.type === 'op' && t.value === '_') { next(); if (peek()?.value === 'bar') { next(); base = mover(base, mo('¯')) } else sub = script(); continue }
      break
    }
    if (baseName && LARGE_OPERATORS.has(baseName)) {
      if (sub && sup) return munderover(base, sub, sup)
      if (sub) return node('munder', {}, [base, sub])
      if (sup) return node('mover', { accent: 'false' }, [base, sup])
    }
    if (sup && sub) return msubsup(base, sub, sup)
    if (sup) return msup(base, sup)
    if (sub) return msub(base, sub)
    return base
  }
  const functionCall = (name) => {
    const args = []
    if (!(peek() && peek().type === 'op' && peek().value === ')')) {
      args.push(parseExpr())
      while (peek() && peek().type === 'op' && peek().value === ',') {
        next()
        args.push(parseExpr())
      }
    }
    expect('op', ')')
    // The parentheses of sqrt(), vec(), bar() and hat() delimit the argument and are not drawn.
    if (name === 'sqrt') return msqrt(mrow(args))
    if (name === 'vec') return mover(args[0] || mi(''), mo('→'))
    if (name === 'bar' || name === 'hat') return mover(args[0] || mi(''), mo(name === 'bar' ? '¯' : '^'))
    const group = mrow([mo('('), ...args.flatMap(a => [a, mo(',')]).slice(0, -1), mo(')')])
    return mrow([named(name), group])
  }
  const bracketed = () => {
    expect('op', '[')
    if (peek() && peek().type === 'op' && peek().value === '[') {
      // [[a,b],[c,d]] -> matrix; each row is its own bracketed list.
      const rows = []
      while (peek() && peek().type === 'op' && peek().value === '[') {
        next() // row open '['
        const cells = []
        while (true) {
          cells.push(parseExpr())
          if (peek() && peek().type === 'op' && peek().value === ',') { next(); continue }
          break
        }
        expect('op', ']') // row close
        rows.push(mtr(cells))
        if (peek() && peek().type === 'op' && peek().value === ',') { next(); continue }
        break
      }
      expect('op', ']') // outer close
      return mrow([mo('['), mtable(rows), mo(']')])
    }
    const cells = [parseExpr()]
    while (peek() && peek().type === 'op' && peek().value === ',') {
      next()
      cells.push(parseExpr())
    }
    expect('op', ']')
    return mrow([mo('['), ...cells, mo(']')])
  }

  if (/^\s*[+*\/-]\s*(?:,\s*[+*\/-]\s*)+$/.test(expr)) {
    return node('math', { xmlns: MATHML_NS }, [mrow(tokens.map(t => mo(t.value)))])
  }
  let body = tokens.length ? parseExpr() : mrow([])
  while (peek()?.value === ',') {
    next()
    body = mrow([body, mo(','), parseExpr()])
  }
  if (pos !== tokens.length) {
    throw new Error(`unexpected trailing token ${JSON.stringify(peek().value)}`)
  }
  return node('math', { xmlns: MATHML_NS }, [mrow([body])])
}

// ---- materialize plain tree to native MathML DOM ----

function materialize(tree, dom) {
  if (tree.type === 'text') return dom.createTextNode(tree.value)
  const el = dom.createElementNS(MATHML_NS, tree.tag)
  for (const [key, value] of Object.entries(tree.attrs || {})) {
    el.setAttribute(key, String(value))
  }
  for (const child of tree.children || []) {
    el.appendChild(materialize(child, dom))
  }
  return el
}

// ---- public API ----

export function mathml(expr, { dom = defaultDocument } = {}) {
  if (!dom) throw new Error('mathml: a DOM (document) is required')
  return materialize(parseMath(expr), dom)
}

export function* mathMarkup(source) {
  const start = /\{\{\s*m:\s*/g
  let match
  while ((match = start.exec(source))) {
    const from = start.lastIndex
    let depth = 0
    let end = -1
    for (let i = from; i < source.length; i++) {
      if (/^\{\{\s*m:/.test(source.slice(i))) break
      if (source[i] === '{') depth++
      else if (source[i] === '}') {
        if (depth) depth--
        else if (source[i + 1] === '}') { end = i; break }
      }
    }
    if (end < 0) {
      start.lastIndex = from
      continue
    }
    const after = end + 2
    yield { index: match.index, end: after, expr: source.slice(from, end).trim(), raw: source.slice(match.index, after) }
    start.lastIndex = after
  }
}

export function mathmlFragment(source, { dom = defaultDocument } = {}) {
  const segments = []
  let lastIndex = 0
  for (const match of mathMarkup(source)) {
    if (match.index > lastIndex) {
      segments.push({ type: 'text', value: source.slice(lastIndex, match.index) })
    }
    const expr = match.expr
    if (!expr || !expr.trim()) {
      // Empty expression: leave the literal markup untouched.
      segments.push({ type: 'text', value: match.raw })
    } else {
      try {
        segments.push({ type: 'math', dom: materialize(parseMath(expr), dom) })
      } catch (_) {
        // Invalid math: fall back to literal text, never throw.
        segments.push({ type: 'text', value: match.raw })
      }
    }
    lastIndex = match.end
  }
  if (lastIndex < source.length) {
    segments.push({ type: 'text', value: source.slice(lastIndex) })
  }
  return segments
}
