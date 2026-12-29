// Tests for web/js/ui/mathml.js
// Node test using node:assert with a minimal in-memory DOM (no browser).

import assert from 'node:assert'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { mathml, mathmlFragment, mathMarkup } from './mathml.js'

// Escape like an XML serializer: text and attributes may hold <, &, >.
const escapeText = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')
const escapeAttr = (value) => escapeText(value).replaceAll('"', '&quot;')

// Minimal DOM standing in for document.createElementNS / createTextNode.
function makeDom() {
  const nodes = []
  return {
    createElementNS(ns, tag) {
      const el = {
        tag, ns, attrs: {}, children: [],
        setAttribute(key, value) { this.attrs[key] = String(value) },
        appendChild(child) { this.children.push(child) },
        toString() {
          const a = Object.entries(this.attrs)
            .map(([k, v]) => ` ${k}="${escapeAttr(v)}"`)
            .join('')
          return `<${tag}${a}>${this.children.map(c => c.toString ? c.toString() : c).join('')}</${tag}>`
        },
      }
      nodes.push(el)
      return el
    },
    createTextNode(value) {
      return { type: 'text', value, toString() { return escapeText(value) } }
    },
    nodes,
  }
}

// Collect every element tag created by rendering, recursively.
function collectTags(el, out = []) {
  if (!el || el.type === 'text') return out
  out.push(el.tag)
  for (const c of el.children || []) collectTags(c, out)
  return out
}

// Collect text values of every element with the given tag, recursively.
function collectByTag(el, tag, out = []) {
  if (!el || el.type === 'text') return out
  if (el.tag === tag) out.push(el.children[0].value)
  for (const c of el.children || []) collectByTag(c, tag, out)
  return out
}

const dom = makeDom()
let passed = 0
let failed = 0
function check(name, fn) {
  try { fn(); passed++ }
  catch (e) { failed++; console.error(`FAIL ${name}: ${e.message}`) }
}

// ---- strict XML well-formedness check for a serialized render ----

// Checks serialized output as XML: one root, balanced tags, quoted attributes,
// valid entities, no stray text. Returns null when `xml` is well-formed.
function xmlProblem(xml) {
  const NAME = /^[A-Za-z_:][A-Za-z0-9_.:-]*$/
  const ENTITY = /^&(amp|lt|gt|quot|apos|#\d+|#x[0-9a-fA-F]+);/
  const stack = []
  let roots = 0
  const entitiesOk = (value) => {
    for (let at = value.indexOf('&'); at !== -1; at = value.indexOf('&', at + 1)) {
      if (!ENTITY.test(value.slice(at))) return false
    }
    return true
  }
  let i = 0
  while (i < xml.length) {
    if (xml[i] === '<') {
      if (xml.startsWith('</', i)) {
        const close = xml.indexOf('>', i + 2)
        if (close === -1) return `unterminated closing tag at ${i}`
        const name = xml.slice(i + 2, close).trim()
        if (!NAME.test(name)) return `invalid closing tag </${name}>`
        if (!stack.length) return `unexpected closing tag </${name}>`
        if (stack.pop() !== name) return `mismatched closing tag </${name}>`
        i = close + 1
        continue
      }
      const close = xml.indexOf('>', i + 1)
      if (close === -1) return `unterminated tag at ${i}`
      let body = xml.slice(i + 1, close)
      const selfClosing = body.endsWith('/')
      if (selfClosing) body = body.slice(0, -1)
      const tag = /^([A-Za-z_:][A-Za-z0-9_.:-]*)((?:\s+[A-Za-z_:][A-Za-z0-9_.:-]*\s*=\s*"[^"<]*")*)\s*$/.exec(body)
      if (!tag) return `malformed tag <${body}>`
      const attrs = [...tag[2].matchAll(/([A-Za-z_:][A-Za-z0-9_.:-]*)\s*=\s*"([^"]*)"/g)]
      const seen = new Set()
      for (const [, name, value] of attrs) {
        if (seen.has(name)) return `duplicate attribute ${name} on <${tag[1]}>`
        seen.add(name)
        if (!entitiesOk(value)) return `raw & in attribute ${name} of <${tag[1]}>`
      }
      if (!stack.length && ++roots > 1) return 'more than one root element'
      if (!selfClosing) stack.push(tag[1])
      i = close + 1
      continue
    }
    const next = xml.indexOf('<', i)
    const chunk = next === -1 ? xml.slice(i) : xml.slice(i, next)
    if (chunk) {
      if (!stack.length) return `text outside the root element: ${JSON.stringify(chunk.slice(0, 20))}`
      if (chunk.includes(']]>')) return 'raw ]]> in text'
      if (!entitiesOk(chunk)) return `raw & in text at ${i}`
    }
    i = next === -1 ? xml.length : next
  }
  if (stack.length) return `unclosed element <${stack[stack.length - 1]}>`
  if (roots !== 1) return 'missing root element'
  return null
}

// Render strictly (mathml throws on bad input) and require well-formed output.
function renderChecked(expr) {
  const el = mathml(expr, { dom })
  const xml = el.toString()
  const problem = xmlProblem(xml)
  assert.equal(problem, null, `${expr}: ${problem}\n${xml}`)
  return el
}

check('strict XML checker accepts well-formed MathML', () => {
  assert.equal(xmlProblem('<math xmlns="http://www.w3.org/1998/Math/MathML"><mrow><mi>x</mi></mrow></math>'), null)
  assert.equal(xmlProblem('<mi a="1">x &amp; y</mi>'), null)
})

check('strict XML checker rejects malformed markup', () => {
  assert.notEqual(xmlProblem('<math><mi>x</math>'), null)
  assert.notEqual(xmlProblem('<math><mi>x</mi>'), null)
  assert.notEqual(xmlProblem('<math>x & y</math>'), null)
  assert.notEqual(xmlProblem('<math></math><mrow></mrow>'), null)
  assert.notEqual(xmlProblem(''), null)
})

// ---- every {{m: ...}} in content/**/eureka*.json must render ----

const CONTENT_DIR = fileURLToPath(new URL('../../../content', import.meta.url))

function eurekaFiles(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) eurekaFiles(full, out)
    else if (/^eureka.*\.json$/.test(entry.name)) out.push(full)
  }
  return out
}

function mathExpressions(value, out = []) {
  if (typeof value === 'string') {
    for (const match of mathMarkup(value)) {
      if (match.expr) out.push(match.expr)
    }
  } else if (Array.isArray(value)) {
    for (const item of value) mathExpressions(item, out)
  } else if (value && typeof value === 'object') {
    for (const item of Object.values(value)) mathExpressions(item, out)
  }
  return out
}

check('every eureka math expression renders to well-formed MathML', () => {
  if (!fs.existsSync(CONTENT_DIR)) {
    console.log(`SKIP eureka math sweep: ${CONTENT_DIR} does not exist`)
    return
  }
  const files = eurekaFiles(CONTENT_DIR)
  if (!files.length) {
    console.log('SKIP eureka math sweep: no content/**/eureka*.json files')
    return
  }
  const sources = new Map() // expression -> set of files it came from
  let total = 0
  const unreadable = []
  for (const file of files) {
    let cards
    try {
      cards = JSON.parse(fs.readFileSync(file, 'utf8'))
    } catch (error) {
      unreadable.push(`${path.relative(CONTENT_DIR, file)}: ${error.message}`)
      continue
    }
    for (const expr of mathExpressions(cards)) {
      total++
      if (!sources.has(expr)) sources.set(expr, new Set())
      sources.get(expr).add(path.relative(CONTENT_DIR, file))
    }
  }
  const failures = []
  for (const [expr, filesWithIt] of sources) {
    try {
      const el = mathml(expr, { dom })
      const xml = el.toString()
      const problem = xmlProblem(xml)
      if (problem) failures.push(`${expr}  --  ${problem}  [${[...filesWithIt].join(', ')}]`)
      const arity = { msup: 2, msub: 2, msubsup: 3, munderover: 3, mfrac: 2 }
      const walk = node => {
        if (node.type === 'text') return
        if (arity[node.tag] && node.children.length !== arity[node.tag]) throw new Error(`${node.tag} has ${node.children.length} children`)
        for (const child of node.children) walk(child)
      }
      walk(el)
      // Every parenthesis is drawn except the pair that delimits a script (^( _() or the
      // argument of sqrt, vec, bar and hat.
      const drawn = collectByTag(el, 'mo').filter(x => x === '(' || x === ')')
      const consumed = (expr.match(/[\^_]\s*\(|\b(?:sqrt|vec|bar|hat)\s*\(/g) || []).length
      const open = [...expr].filter(x => x === '(').length - consumed
      const close = [...expr].filter(x => x === ')').length - consumed
      const drawnOpen = drawn.filter(x => x === '(').length
      if (drawnOpen !== open || drawn.length - drawnOpen !== close) {
        throw new Error(`parentheses differ: expected ${open} open and ${close} close, drawn ${drawnOpen} and ${drawn.length - drawnOpen}`)
      }
    } catch (error) {
      failures.push(`${expr}  --  ${error.message}  [${[...filesWithIt].join(', ')}]`)
    }
  }
  console.log(`Eureka math sweep: ${files.length} files, ${total} expressions, `
    + `${sources.size} distinct, ${failures.length} failed`)
  for (const line of unreadable) console.error(`FAIL unreadable eureka file: ${line}`)
  for (const line of failures) console.error(`FAIL math expression: ${line}`)
  assert.equal(unreadable.length + failures.length, 0,
    `${unreadable.length + failures.length} of ${sources.size} distinct expressions failed (listed above)`)
})

// ---- mathml returns a native <math> element ----

check('mathml returns native MathML element', () => {
  const el = mathml('x', { dom })
  assert.equal(el.tag, 'math')
  assert.equal(el.attrs.xmlns, 'http://www.w3.org/1998/Math/MathML')
  const mrow = el.children[0]
  assert.equal(mrow.tag, 'mrow')
  const mi = mrow.children[0]
  assert.equal(mi.tag, 'mi')
  assert.equal(mi.children[0].value, 'x')
})

check('no text leaks through as raw innerHTML', () => {
  const el = mathml('x + y', { dom })
  const html = el.toString()
  assert.ok(html.includes('<math'), 'should be real MathML elements')
  assert.ok(html.includes('<mi>x</mi>'), 'identifiers are elements, not markup strings')
})

// ---- stated syntax: fraction ----

check('fraction a/b', () => {
  const el = mathml('a/b', { dom })
  const frac = el.children[0].children[0]
  assert.equal(frac.tag, 'mfrac')
  assert.equal(frac.children[0].tag, 'mi')   // numerator
  assert.equal(frac.children[1].tag, 'mi')   // denominator
})

// ---- superscript ----

check('superscript x^2', () => {
  const el = mathml('x^2', { dom })
  assert.equal(el.children[0].children[0].tag, 'msup')
  const msup = el.children[0].children[0]
  assert.equal(msup.children[0].children[0].value, 'x')
  assert.equal(msup.children[1].children[0].value, '2')
})

// ---- subscript ----

check('subscript x_i', () => {
  const el = mathml('x_i', { dom })
  assert.equal(el.children[0].children[0].tag, 'msub')
  const msub = el.children[0].children[0]
  assert.equal(msub.children[0].children[0].value, 'x')
  assert.equal(msub.children[1].children[0].value, 'i')
})

// ---- sqrt ----

check('sqrt(...)', () => {
  const el = mathml('sqrt(x)', { dom })
  assert.equal(el.children[0].children[0].tag, 'msqrt')
})

// ---- sum with limits ----

check('sum_(i=1)^n', () => {
  const el = mathml('sum_(i=1)^n', { dom })
  const big = el.children[0].children[0]
  assert.equal(big.tag, 'munderover')
  assert.equal(big.children[0].children[0].value, '∑')
  assert.equal(big.children[1].tag, 'mrow') // lower limit i=1
  assert.deepEqual(collectByTag(big.children[1], 'mo'), ['='])
  assert.deepEqual(collectByTag(big, 'mo').filter(x => x === '(' || x === ')'), [])
  assert.equal(big.children[2].children[0].value, 'n') // upper limit n
})

// ---- int ----

check('int_a^b', () => {
  const el = mathml('int_a^b', { dom })
  const big = el.children[0].children[0]
  assert.equal(big.tag, 'munderover')
  assert.equal(big.children[0].children[0].value, '∫')
  assert.equal(big.children[1].children[0].value, 'a')
  assert.equal(big.children[2].children[0].value, 'b')
})

// ---- lim ----

check('lim_(x->0)', () => {
  const el = mathml('lim_(x->0)', { dom })
  const big = el.children[0].children[0]
  assert.equal(big.tag, 'munder')
  assert.equal(big.children[0].children[0].value, 'lim')
  const sub = big.children[1]
  assert.equal(sub.tag, 'mrow')
  assert.deepEqual(collectByTag(sub, 'mi'), ['x'])
  assert.ok(sub.children.some(c => c.tag === 'mo' && ['->', '→'].includes(c.children[0].value)))
  assert.deepEqual(collectByTag(sub, 'mo').filter(x => x === '(' || x === ')'), [])
})

// ---- Greek ----

check('Greek theta pi lambda', () => {
  const el = mathml('theta pi lambda', { dom })
  assert.deepEqual(collectByTag(el, 'mi'), ['θ', 'π', 'λ'])
})

// ---- symbols ----

check('symbols inf nabla', () => {
  const el = mathml('inf nabla', { dom })
  assert.deepEqual(collectByTag(el, 'mi'), ['∞', '∇'])
})

// ---- * as dot ----

check('* as multiplication dot', () => {
  const el = mathml('a*b', { dom })
  const row = el.children[0].children[0]
  assert.ok(row.children.find(c => c.tag === 'mo' && c.children[0].value === '\u22c5'))
})

// ---- operators -> <= >= != ----

check('operators -> <= >= !=', () => {
  const el = mathml('a -> b <= c >= d != e', { dom })
  assert.deepEqual(collectByTag(el, 'mo'), ['→', '≤', '≥', '≠'])
})

// ---- vec ----

check('vec(v)', () => {
  const el = mathml('vec(v)', { dom })
  const v = el.children[0].children[0]
  assert.equal(v.tag, 'mover')
  assert.equal(v.children[0].tag, 'mi')
  assert.deepEqual(collectByTag(v.children[0], 'mi'), ['v'])
  assert.equal(v.children[1].children[0].value, '→')
})

// ---- matrices [[a,b],[c,d]] ----

check('matrix [[a,b],[c,d]]', () => {
  const el = mathml('[[a,b],[c,d]]', { dom })
  const table = el.children[0].children[0].children.find(c => c.tag === 'mtable')
  assert.ok(table, 'matrix renders an mtable')
  assert.equal(table.children.length, 2) // two rows
  const tr = table.children[0]
  assert.equal(tr.tag, 'mtr')
  assert.equal(tr.children.length, 2) // two cells
  assert.equal(tr.children[0].tag, 'mtd')
  assert.equal(tr.children[0].children[0].children[0].value, 'a')
  assert.equal(tr.children[1].children[0].children[0].value, 'b')
})

// ---- mixed expressions ----

check('full expression y = x tan theta - g x^2 / (2 v^2 cos^2 theta)', () => {
  const el = mathml('y = x tan θ - g x^2 / (2 v^2 cos^2 θ)', { dom })
  const root = el.children[0].children[0]
  // top-level is a row spanning the whole expression
  assert.equal(root.tag, 'mrow')
  // there should be an mfrac somewhere
  assert.ok(collectTags(el).includes('mfrac'))
})

// ---- mathmlFragment mixed text markup ----

check('mathmlFragment plain text only', () => {
  const segs = mathmlFragment('hello world', { dom })
  assert.equal(segs.length, 1)
  assert.equal(segs[0].type, 'text')
  assert.equal(segs[0].value, 'hello world')
})

check('mathmlFragment mixed text and markup', () => {
  const segs = mathmlFragment('The value is {{m: x^2}} and {{m: a/b}}.', { dom })
  assert.equal(segs.length, 5)
  assert.equal(segs[0].value, 'The value is ')
  assert.equal(segs[1].type, 'math')
  assert.equal(segs[1].dom.tag, 'math')
  assert.equal(segs[2].value, ' and ')
  assert.equal(segs[3].type, 'math')
  assert.equal(segs[3].dom.tag, 'math')
  assert.equal(segs[4].value, '.')
})

check('mathmlFragment no markup returns whole text', () => {
  const segs = mathmlFragment('nothing here', { dom })
  assert.equal(segs.length, 1)
  assert.equal(segs[0].value, 'nothing here')
})

// ---- invalid input safely ----

check('mathmlFragment invalid math falls back to literal text (never throws)', () => {
  const segs = mathmlFragment('bad {{m: x^}} end', { dom })
  assert.equal(segs.length, 3)
  assert.equal(segs[0].value, 'bad ')
  assert.equal(segs[1].type, 'text')
  assert.equal(segs[1].value, '{{m: x^}}')
  assert.equal(segs[2].value, ' end')
})

check('mathmlFragment empty markup stays literal', () => {
  const segs = mathmlFragment('{{m:  }} x', { dom })
  assert.equal(segs[0].value, '{{m:  }}')
  assert.equal(segs[1].value, ' x')
})

check('mathml throws on invalid expression', () => {
  assert.throws(() => mathml('x^', { dom }))
  assert.throws(() => mathml('(', { dom }))
})

check('mathml requires a DOM', () => {
  assert.throws(() => mathml('x', { dom: undefined }))
})

// ---- requested markup: absolute value and norm ----

check('markup: absolute value bars', () => {
  const el = renderChecked('|a - b|')
  assert.deepEqual(collectByTag(el, 'mo'), ['|', '-', '|'])
})

check('markup: norm double bars', () => {
  const el = renderChecked('||v||')
  const bars = collectByTag(el, 'mo').join('')
  assert.ok(bars === '||||' || bars === '‖‖', `expected four bar glyphs, got ${JSON.stringify(bars)}`)
  assert.deepEqual(collectByTag(el, 'mi'), ['v'])
})

// ---- requested markup: ellipsis, approximation, congruence ----

check('markup: ellipsis', () => {
  const el = renderChecked('a_1, a_2, ..., a_n')
  const glyphs = collectByTag(el, 'mi').concat(collectByTag(el, 'mo'))
  assert.ok(glyphs.includes('⋯') || glyphs.includes('…') || glyphs.includes('...'),
    `expected one ellipsis glyph, got ${JSON.stringify(glyphs)}`)
})

check('markup: approximate ~', () => {
  const el = renderChecked('35/12 ~ 2.917')
  const ops = collectByTag(el, 'mo')
  assert.ok(ops.includes('≈') || ops.includes('~'), `expected ≈ or ~, got ${JSON.stringify(ops)}`)
})

check('markup: congruence ==', () => {
  const el = renderChecked('a == b (mod n)')
  const ops = collectByTag(el, 'mo')
  assert.ok(ops.includes('≡') || ops.includes('=='), `expected ≡ or ==, got ${JSON.stringify(ops)}`)
})

// ---- requested markup: tuples and calls ----

check('markup: tuple (x, y)', () => {
  const el = renderChecked('(x, y)')
  assert.deepEqual(collectByTag(el, 'mo'), ['(', ',', ')'])
  assert.deepEqual(collectByTag(el, 'mi'), ['x', 'y'])
})

check('markup: call f(x, y)', () => {
  const el = renderChecked('f(x, y)')
  assert.deepEqual(collectByTag(el, 'mi'), ['f', 'x', 'y'])
  assert.deepEqual(collectByTag(el, 'mo'), ['(', ',', ')'])
})

// ---- requested markup: primes, factorial, sets ----

check('markup: prime accent', () => {
  const el = renderChecked("f'(x)")
  const ops = collectByTag(el, 'mo')
  assert.ok(ops.includes("'") || ops.includes('′'), `expected a prime, got ${JSON.stringify(ops)}`)
  assert.ok(collectByTag(el, 'mi').includes('f'))
})

check('markup: factorial', () => {
  const el = renderChecked('n! = n * (n-1) * ... * 2 * 1')
  assert.ok(collectByTag(el, 'mo').includes('!'))
})

check('markup: set braces', () => {
  const el = renderChecked('{0, 1, ..., m-1}')
  const ops = collectByTag(el, 'mo')
  assert.ok(ops.includes('{') && ops.includes('}') && ops.includes(','), JSON.stringify(ops))
})

// ---- requested markup: comparisons ----

check('markup: chained comparison with single <', () => {
  const el = renderChecked('0 <= x < w')
  const ops = collectByTag(el, 'mo')
  assert.ok(ops.includes('≤') && ops.includes('<'), JSON.stringify(ops))
})

check('markup: greater-than comparison', () => {
  const el = renderChecked('2^10 = 1024 > 1000')
  assert.ok(collectByTag(el, 'mo').includes('>'))
})

// ---- requested markup: bar and hat accents ----

check('markup: bar accent x_bar', () => {
  const el = renderChecked('x_bar')
  const accent = el.children[0].children[0]
  assert.equal(accent.tag, 'mover')
  assert.equal(accent.children[0].children[0].value, 'x')
  assert.equal(accent.children[1].children[0].value, '¯')
})

check('markup: hat accent hat(x)', () => {
  const el = renderChecked('hat(x)')
  const accent = el.children[0].children[0]
  assert.equal(accent.tag, 'mover')
  assert.deepEqual(collectByTag(accent.children[0], 'mi'), ['x'])
  assert.ok(['^', 'ˆ'].includes(accent.children[1].children[0].value))
})

// ---- requested markup: uppercase Greek ----

check('markup: uppercase Greek by name', () => {
  const el = renderChecked('Sigma Gamma Omega Delta Pi')
  assert.deepEqual(collectByTag(el, 'mi'), ['Σ', 'Γ', 'Ω', 'Δ', 'Π'])
})

// ---- requested markup: function names stay upright ----

check('markup: function names are upright', () => {
  const el = renderChecked('sin x + cos theta + log n')
  const variants = []
  for (const name of ['sin', 'cos', 'log']) {
    const found = []
    const walk = (element) => {
      if (!element || element.type === 'text') return
      if (element.tag === 'mi' && element.children[0]?.value === name) found.push(element.attrs.mathvariant)
      for (const child of element.children || []) walk(child)
    }
    walk(el)
    variants.push([name, found])
  }
  assert.deepEqual(variants, [['sin', ['normal']], ['cos', ['normal']], ['log', ['normal']]])
})

// ---- requested markup: percent ----

check('markup: percent', () => {
  const el = renderChecked('127/1000 = 12.7%')
  assert.ok(collectByTag(el, 'mo').includes('%'))
})

// ---- requested markup: parenthesized exponent and fraction ----

check('markup: parenthesized exponent', () => {
  const el = renderChecked('x^(n+1)')
  const msup = el.children[0].children[0]
  assert.equal(msup.tag, 'msup')
  assert.equal(msup.children[1].tag, 'mrow')
  assert.deepEqual(collectByTag(msup.children[1], 'mo'), ['+'])
})

check('markup: fraction as exponent base', () => {
  const el = renderChecked('(4/3)^n')
  const msup = el.children[0].children[0]
  assert.equal(msup.tag, 'msup')
  assert.equal(msup.children[0].tag, 'mrow')
  assert.ok(collectTags(msup.children[0]).includes('mfrac'))
})

check('markup: parenthesized fraction', () => {
  const el = renderChecked('(a+b)/(c-d)')
  const frac = el.children[0].children[0]
  assert.equal(frac.tag, 'mfrac')
  assert.equal(frac.children[0].tag, 'mrow')
  assert.equal(frac.children[1].tag, 'mrow')
})

// ---- requested markup: matrices ----

check('markup: numeric matrix', () => {
  const el = renderChecked('[[1,1],[0,1]]')
  const table = el.children[0].children[0].children.find(child => child.tag === 'mtable')
  assert.ok(table, 'matrix renders an mtable')
  assert.equal(table.children.length, 2)
  assert.deepEqual(collectByTag(table, 'mn'), ['1', '1', '0', '1'])
})

check('brace fences survive markup delimiters and infimum is not infinity', () => {
  const segs = mathmlFragment('{{m: inf{x : x > 0}}}', { dom })
  assert.equal(segs.length, 1)
  assert.equal(segs[0].type, 'math')
  assert.deepEqual(collectByTag(segs[0].dom, 'mi'), ['inf', 'x', 'x'])
  assert.deepEqual(collectByTag(segs[0].dom, 'mo'), ['{', ':', '>', '}'])
})

check('conditional and alternative bars differ from absolute bars', () => {
  assert.deepEqual(collectByTag(renderChecked('P(B|A)'), 'mo'), ['(', '|', ')'])
  assert.deepEqual(collectByTag(renderChecked('E -> n | (E op E)'), 'mo'), ['→', '|', '(', ')'])
  assert.deepEqual(collectByTag(renderChecked('2|E|'), 'mo'), ['|', '|'])
})

check('CS notation retains symbols and operands', () => {
  assert.deepEqual(collectByTag(renderChecked('M ::= x | lambda x. M'), 'mo'), ['::=', '|', '.'])
  assert.deepEqual(collectByTag(renderChecked('M[x := N]'), 'mo'), ['[', ':=', ']'])
  assert.deepEqual(collectByTag(renderChecked('H(<M>, w)'), 'mo'), ['(', '<', '>', ',', ')'])
  assert.deepEqual(collectByTag(renderChecked('V^*'), 'mo'), ['*'])
  assert.deepEqual(collectByTag(renderChecked('# stones'), 'mo'), ['#'])
  assert.deepEqual(collectByTag(renderChecked('+, -, *, /'), 'mo'), ['+', ',', '-', ',', '*', ',', '/'])
})

check('script followed by parentheses retains exponent and argument', () => {
  const el = renderChecked('H^d(E)')
  assert.deepEqual(collectByTag(el, 'mi'), ['H', 'd', 'E'])
  assert.ok(collectTags(el).includes('msup'))
})

check('script atom exact MathML', () => {
  const wrap = body => `<math xmlns="http://www.w3.org/1998/Math/MathML"><mrow>${body}</mrow></math>`
  const group = inner => `<mrow><mo>(</mo>${inner}<mo>)</mo></mrow>`
  const sup = (base, exponent) => `<msup>${base}<mn>${exponent}</mn></msup>`
  const row = (a, op, b) => `<mrow>${a}<mo>${op}</mo>${b}</mrow>`
  const mi = name => `<mi>${name}</mi>`
  const circle = row(sup(group(row(mi('x'), '-', mi('a'))), '2'), '+', sup(group(row(mi('y'), '-', mi('b'))), '2'))
  assert.equal(renderChecked('(x - a)^2 + (y - b)^2 = r^2').toString(), wrap(row(circle, '=', sup(mi('r'), '2'))))
  assert.equal(renderChecked('(a+b)^n').toString(), wrap(`<msup>${group(row(mi('a'), '+', mi('b')))}${mi('n')}</msup>`))
  assert.equal(renderChecked('f(x)^2').toString(), wrap(sup(`<mrow>${mi('f')}${group(mi('x'))}</mrow>`, '2')))
  assert.equal(renderChecked('sin(x)^2').toString(), wrap(`<mrow><mi mathvariant="normal">sin</mi>${sup(group(mi('x')), '2')}</mrow>`))
  assert.equal(renderChecked('H^d(E)').toString(), wrap(`<mrow><msup>${mi('H')}${mi('d')}</msup>${group(mi('E'))}</mrow>`))
})

check('delimiter parentheses are consumed by macros and scripts', () => {
  assert.equal(collectByTag(renderChecked('sqrt(x+1)'), 'mo').join(''), '+')
  assert.deepEqual(collectByTag(renderChecked('hat(x)'), 'mo'), ['^'])
  assert.deepEqual(collectByTag(renderChecked('x^(n+1)'), 'mo'), ['+'])
  assert.deepEqual(collectByTag(renderChecked('a_(i,j)'), 'mo'), [','])
  assert.deepEqual(collectByTag(renderChecked('f^((n))(x)'), 'mo'), ['(', ')', '(', ')'])
})

check('balanced markup and malformed braces', () => {
  const nested = mathmlFragment('a {{m: {x : {y : y > 0}}}} b', { dom })
  assert.equal(nested[1].type, 'math')
  assert.deepEqual(collectByTag(nested[1].dom, 'mo'), ['{', ':', '{', ':', '>', '}', '}'])
  const bad = 'a {{m: {x}} b'
  assert.equal(mathmlFragment(bad, { dom }).map(s => s.value).join(''), bad)
})

// ---- exported API ----

console.log('Exported API:')
console.log('  mathml(expr, { dom }) -> native <math> DOM node')
console.log('  mathmlFragment(source, { dom }) -> array of {type,text} | {type,math:dom}')

console.log('\nRepresentative outputs:')
console.log('  mathml("x^2"):', mathml('x^2', { dom }).toString())
console.log('  mathml("a/b"):', mathml('a/b', { dom }).toString())
console.log('  mathml("sum_(i=1)^n"):', mathml('sum_(i=1)^n', { dom }).toString())
console.log('  mathml("vec(v)"):', mathml('vec(v)', { dom }).toString())
console.log('  mathml("[[a,b],[c,d]]"):', mathml('[[a,b],[c,d]]', { dom }).toString())
console.log('  mathmlFragment("x = {{m: a/b}} is {{m: inf}}."):',
  JSON.stringify(mathmlFragment('x = {{m: a/b}} is {{m: inf}}.', { dom})
    .map(s => s.type === 'text' ? { text: s.value } : { math: s.dom.toString() })))

console.log(`\n${passed} passed, ${failed} failed`)
process.exit(failed ? 1 : 0)
