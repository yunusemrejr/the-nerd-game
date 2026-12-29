// Mock bridge for The Nerd Game.
// Speaks the JSON protocol in docs/BRIDGE.md with scripted world, loading,
// dialogue, a drawn Margin with a fake fit, and three Eureka cards from
// docs/CONTENT.md. No dependencies; usable from a static file server.
//
// The UI calls initUI({ send, onMessage, onLabels }) with:
//   send(command)          UI -> "Rust" command, exactly the bridge commands
//   onMessage(callback)    registers the Rust -> UI message callback
//   onLabels(callback)     registers the projected-label callback
//
// This module plays the "Rust" side:
//   const bridge = createMockBridge()
//   initUI({ send: bridge.send, onMessage: bridge.onMessage, onLabels: bridge.onLabels })
// `bridge.demo` is a gallery-only harness; it emits the same bridge messages
// a real session would, and never changes the wire format.

export const LOADING_STEPS = [
  { step: 1, of: 4, label: 'Loading WASM' },
  { step: 2, of: 4, label: 'Generating world seed' },
  { step: 3, of: 4, label: 'Building first chunks' },
  { step: 4, of: 4, label: 'Compiling shaders' },
]

const START_SETTINGS = {
  quality: 'auto',
  render_scale: 1,
  master: 1,
  music: 1,
  effects: 1,
  invert_y: false,
  reduce_motion: false,
  text_size: 1,
}

export const EUREKA_CARDS = [
  {
    id: 'eur.phys.projectile',
    concept: 'phys.kin.projectile',
    field: 'physics',
    tier: 2, tags: ['parabola', 'gravity'],
    title: 'A thrown thing draws an arc',
    scene: 'The player fires the canteen snowball cannon at a fence-line target, tilting the barrel until the arc lands on the mark.',
    intuition:
      'Once a snowball leaves your hand, nothing pushes it forward. It keeps its forward speed and gravity bends its path downward. The two motions together draw one symmetric curve.',
    terms: [
      { word: 'projectile', meaning: 'A launched object moving under gravity alone; no engine, no push after release.' },
      { word: 'parabola', meaning: 'The curve y = ax² + bx + c; a thrown object follows one when air is ignored.' },
      { word: 'range', meaning: 'The horizontal distance a projectile covers before it lands at launch height.' },
    ],
    formal:
      'Horizontal: {{m: x = v cos(theta) t}}. Vertical: {{m: y = v sin(theta) t - 1/2 g t^2}}. Range: {{m: R = v^2 sin(2 theta) / g}}.',
    worked:
      'Throw at 14 m/s, 35° above level. Range {{m: = 14^2 sin(70) / 9.8}} = 18.8 m. Height {{m: = (14 sin 35)^2 / (2*9.8)}} = 3.3 m. Flight time 1.64 s.',
    deeper:
      'Air resistance is a backward force that grows with speed, so real arcs are shorter and steeper on the way down. The next idea is friction as a force. Next: phys.dyn.friction.',
    next: ['phys.dyn.friction'],
    mistake:
      'Feeling that a thrown object "runs out of forward push" and then drops straight down. It never had a forward push after release; the forward speed stays and gravity only changes the vertical speed.',
  },
  {
    id: 'eur.math.quadratics',
    concept: 'math.alg.quadratics',
    field: 'math',
    tier: 2, tags: ['quadratic', 'parabola'],
    title: 'Quadratic functions',
    scene: 'The player changes the settings of a sketch cannon until its parabolic arc clears a bench.',
    intuition:
      'Quadratics are equations with an x² term. That term bends a straight line into a curve. The number in front of x² sets how wide the curve is and which way it opens.',
    terms: [
      { word: 'quadratic', meaning: 'A function of the form ax² + bx + c, with a not zero.' },
      { word: 'vertex', meaning: 'The turning point of a parabola; the highest or lowest point.' },
      { word: 'root', meaning: 'An x where the quadratic equals zero; where a parabola crosses the x-axis.' },
    ],
    formal:
      '{{m: y = a x^2 + b x + c}}. Vertex at {{m: x = -b / (2a)}}. Roots at {{m: x = (-b ± sqrt(b^2 - 4ac)) / (2a)}}. The discriminant {{m: Delta = b^2 - 4ac}} gives two, one or no real roots.',
    worked:
      'For {{m: y = -0.05x^2 + 1.8x + 1.2}}, the vertex is at x = 18 and y = 17.4. The roots are x ≈ 36.7 and x ≈ -0.7, so the arc lands 36.7 m away.',
    deeper:
      'Exponentials change by a constant factor instead of a constant difference. Next: math.alg.exponentials.',
    next: ['math.alg.exponentials'],
    mistake:
      'Assuming every parabola opens upward. A negative a flips it, so the vertex becomes a highest point rather than a lowest one.',
  },
  {
    id: 'eur.cs.binary_counting',
    concept: 'cs.bits.binary_counting',
    field: 'cs',
    tier: 0, tags: ['binary', 'counting'],
    title: 'Binary counting',
    scene: 'The ferry manifest marks each crate with two stamps, full or empty; the player counts the pier cargo by flipping lamp stamps until the tally matches.',
    intuition:
      'A switch has two states, so a row of switches can count with powers of two. Each place is worth twice the one to its right: 1, 2, 4, 8. Write an on switch as 1 and an off switch as 0.',
    terms: [
      { word: 'bit', meaning: 'One binary digit, 0 or 1; the smallest unit of information.' },
      { word: 'place value', meaning: 'The power of two a bit stands for, counted from the right starting at 2⁰ = 1.' },
    ],
    formal:
      '{{m: value = sum_(i=0)^(n-1) b_i 2^i}} with {{m: b_i in {0, 1}}}. For example {{m: 1101_2 = 1*8 + 1*4 + 0*2 + 1*1 = 13}}.',
    worked:
      'Thirteen crates: 13 = 8 + 4 + 1, so lamps 8, 4 and 1 stay on and the rest stay off: 1101₂. Adding 1 more turns on the 2 lamp and gives 1110₂ = 14.',
    deeper:
      'Eight bits are one byte, enough for 0 to 255 or one colour channel. Next: cs.bits.byte_colours.',
    next: ['cs.bits.byte_colours'],
    mistake:
      'Reading 1000₂ as "one thousand". The subscript 2 says the places are 1, 2, 4, 8, so it is eight.',
  },
]

// Margin demos in the shape crates/nerd-margin emits: simulation metres with y up, a `view`
// rectangle, and sampled `points` on every curve. `solution`, `win` and `miss` stay in the mock.
const signed = (value) => `${value < 0 ? '-' : '+'} ${Math.abs(value).toFixed(2)}`
const MARGIN_EQUATIONS = {
  line: (p) => `y = ${p[0].toFixed(2)}x ${signed(p[1])}`,
  parabola: (p) => `y = ${p[0].toFixed(2)}x^2 ${signed(p[1])}x ${signed(p[2])}`,
  circle: (p) => `(x ${signed(-p[0])})^2 + (y ${signed(-p[1])})^2 = ${(p[2] ** 2).toFixed(2)}`,
  sine: (p) => `y = ${p[0].toFixed(2)} sin(${p[1].toFixed(2)}x ${signed(p[2])}) ${signed(p[3])}`,
}
function marginSamples(kind, p, from, to, count = 129) {
  return Array.from({ length: count }, (_, i) => {
    const t = i / (count - 1)
    if (kind === 'circle') {
      return [p[0] + p[2] * Math.cos(t * Math.PI * 2), p[1] + p[2] * Math.sin(t * Math.PI * 2)]
    }
    const x = from + (to - from) * t
    const y = kind === 'line' ? p[0] * x + p[1]
      : kind === 'parabola' ? p[0] * x * x + p[1] * x + p[2]
        : p[0] * Math.sin(p[1] * x + p[2]) + p[3]
    return [x, y]
  })
}
function marginCurve(kind, params, from, to) {
  return {
    kind,
    params,
    vertical_x: null,
    equation: MARGIN_EQUATIONS[kind](params),
    points: marginSamples(kind, params, from, to),
  }
}
const MARGIN_DEMOS = {
  line: {
    goal_id: 'bridge_cross',
    title: 'A path across',
    hints: ['The gap is level. Look at the slope.',
      'Try a straight line from the left edge to the dock.',
      'Draw from left to right and finish at the far post.'],
    solution: { kind: 'line', params: [0.25, 1] },
    view: { x0: -1, y0: -1.2, x1: 9.4, y1: 4.4 },
    given: [{ kind: 'line', params: [0.1, -0.5], from: -1, to: 9.4 }],
    points: [[0, 1]],
    targets: [[8, 3, 0.35]],
    obstacles: [[3.2, -1.2, 4.8, 1.1]],
    win: 'The cart rolls across and stops at the far post.',
    miss: 'The cart leaves the path before the far post.',
  },
  arc: {
    goal_id: 'obstacle_arc',
    title: 'The cart clears the bench',
    hints: ['The bench is in the way.', 'Rise over it, then come down.',
      'A parabola that opens downward, landing at the far post.'],
    solution: { kind: 'parabola', params: [-0.15, 1.2, 0] },
    view: { x0: -1, y0: -1.2, x1: 9, y1: 4 },
    given: [],
    points: [[0, 0]],
    targets: [[8, 0, 0.35]],
    obstacles: [[3.5, -0.5, 4.5, 1.2]],
    win: 'The cart clears the bench and lands on the target.',
    miss: 'The cart clips the bench or lands short.',
  },
  circle: {
    goal_id: 'orbit_stable',
    title: 'Hold an orbit',
    hints: ['Keep the probe circling the mass.', 'Put the centre of the circle on the mass.',
      'Draw a circle through the launch point.'],
    solution: { kind: 'circle', params: [0, 0, 2] },
    view: { x0: -2.4, y0: -2.4, x1: 2.4, y1: 2.4 },
    given: [],
    points: [[0, 0], [2, 0]],
    targets: [[0, 0, 2]],
    obstacles: [],
    win: 'The probe holds a steady orbit.',
    miss: 'The probe drifts off its orbit.',
  },
  sine: {
    goal_id: 'wave_cancel',
    title: 'Cancel the wave',
    hints: ['Two waves cancel when one is upside down.', 'Same height, shifted half a turn.',
      'Start at the top where the blue wave starts at the bottom.'],
    solution: { kind: 'sine', params: [2, 1, Math.PI, 0] },
    view: { x0: -0.5, y0: -2.6, x1: 7, y1: 2.6 },
    given: [{ kind: 'sine', params: [2, 1, 0, 0], from: 0, to: 6.5 }],
    points: [],
    targets: [],
    obstacles: [],
    win: 'The waves cancel and the water goes flat.',
    miss: 'The waves still ride over each other.',
  },
}
let marginSeed = 0

const MIKA_INTRO = {
  npc: 1,
  name: 'Mika Aoyama',
  role: 'Student',
  lines: [
    'You made it! The pier planks are rotten, and the crate cart keeps sliding off the edge.',
    'Draw me a path across the gap and the Lattice will make it hold. Want to try?',
  ],
  choices: ['Show me the gap.', 'What does the Lattice do?', 'Not now.'],
}
const MIKA_LATTICE = {
  npc: 1,
  name: 'Mika Aoyama',
  role: 'Student',
  lines: [
    'It is the grid under the snow. Whatever you sketch in the notebook becomes real physics for a while.',
    'Nobody knows why. Amara says it is an old geomagnetic anomaly, and Kenji says it is "a bug we kept".',
  ],
  choices: ['Let me try the sketch.', 'I will come back.'],
}

export function createMockBridge({ now = () => performance.now() } = {}) {
  let onMsg = null
  let onLabels = null
  let timers = new Set()
  let hudTimer = null
  let mapTimer = null
  let loadToken = 0
  let paused = false
  let tick = 0
  let settings = { ...START_SETTINGS }
  let margin = null
  let marginStrokes = []
  let saves = []
  let calibration = 40
  let relay = 0
  let deviceHints = 0
  let dialogue = null
  let world = {
    x: 14,
    z: -8,
    heading: 0.6,
    hour: 16.4,
    weather: 'Snow',
    zone: 'Landing Cove',
    started: false,
  }

  const emit = (msg) => {
    if (onMsg) onMsg(msg)
  }

  const every = (fn, ms) => {
    const id = setInterval(fn, ms)
    return id
  }

  const later = (fn, ms) => {
    const id = setTimeout(() => {
      timers.delete(id)
      fn()
    }, ms)
    timers.add(id)
    return id
  }

  const stopTimers = () => {
    for (const id of timers) clearTimeout(id)
    timers.clear()
    if (hudTimer) clearInterval(hudTimer)
    if (mapTimer) clearInterval(mapTimer)
    hudTimer = null
    mapTimer = null
  }

  function worldTick() {
    if (!world.started || paused) return
    tick += 1
    const t = tick / 10 // seconds of demo time
    world.x = 18 * Math.cos(0.09 * t)
    world.z = 6 + 10 * Math.sin(0.09 * t)
    const dx = -18 * 0.09 * Math.sin(0.09 * t)
    const dz = 10 * 0.09 * Math.cos(0.09 * t)
    // Heading: radians clockwise from north; north is negative z.
    const raw = Math.atan2(dx, -dz)
    world.heading = (raw + Math.PI * 2) % (Math.PI * 2)
    world.hour = 16.4 + (tick % 600) * 0.00012
  }

  function hudMessage() {
    const fps = 58 + (Math.floor(tick / 17) % 4)
    return {
      t: 'hud',
      heading: Number(world.heading.toFixed(3)),
      zone: world.zone,
      hour: Number(world.hour.toFixed(2)),
      weather: world.weather,
      fps,
      frame_ms: Number((1000 / fps).toFixed(1)),
    }
  }

  function mapMessage() {
    return {
      t: 'map',
      player: [Number(world.x.toFixed(1)), Number(world.z.toFixed(1))],
      radius: 100,
      pois: [
        { x: 2, z: -20, kind: 'quest', label: 'Pier' },
        { x: 18, z: 6, kind: 'npc', label: 'Mika' },
        { x: -24, z: 30, kind: 'poi', label: 'Canteen' },
        { x: 34, z: -38, kind: 'creature', label: 'Sine-hare' },
      ],
    }
  }

  function startWorldUpdates() {
    if (hudTimer) clearInterval(hudTimer)
    if (mapTimer) clearInterval(mapTimer)
    hudTimer = every(() => {
      if (paused) return
      worldTick()
      emit(hudMessage())
    }, 100)
    mapTimer = every(() => {
      if (paused) return
      emit(mapMessage())
    }, 100)
  }

  function stopWorldUpdates() {
    if (hudTimer) clearInterval(hudTimer)
    if (mapTimer) clearInterval(mapTimer)
    hudTimer = null
    mapTimer = null
  }

  function startLoading({ after = 'world', notice = '' } = {}) {
    stopTimers()
    stopWorldUpdates()
    world.started = false
    paused = false
    const token = ++loadToken
    const stepMs = 650
    LOADING_STEPS.forEach((step, i) => {
      later(() => {
        if (token !== loadToken) return
        emit({ t: 'loading', ...step })
        if (i === LOADING_STEPS.length - 1) {
          later(() => {
            if (token !== loadToken) return
            if (notice) emit({ t: 'toast', text: notice })
            beginWorld(after)
          }, 550)
        }
      }, i * stepMs)
    })
  }

  function beginWorld(after) {
    world.started = true
    world.zone = 'Landing Cove'
    emit(hudMessage())
    emit(mapMessage())
    emit({
      t: 'quest',
      title: 'First sketch',
      steps: ['Find Mika at the pier', 'Sketch a path across the gap', 'Show Mika the path'],
      current: 0,
    })
    emit({ t: 'prompt', id: 1, verb: 'Talk', label: 'Mika' })
    if (after === 'notebook') {
      emit({ t: 'notebook', cards: EUREKA_CARDS, ladder: demoLadder() })
    }
    startWorldUpdates()
  }

  function demoLadder() {
    return {
      math: { tier: 4, progress: 0.62 },
      physics: { tier: 2, progress: 0.38 },
      cs: { tier: 0, progress: 0.45 },
    }
  }

  function emitDevice() {
    const signal = calibration * 2 * (relay ? 1 : 0)
    const works = Math.abs(signal - 100) <= 10
    emit({ t: 'device', open: true, title: 'Calibration bench',
      brief: 'The amplifier doubles what the dial gives it, and only while the relay is shut.',
      controls: [
        { id: 'calibration', label: 'Dial', min: 0, max: 100, step: 1, value: calibration, text: `${calibration} mV` },
        { id: 'relay', label: 'Relay', min: 0, max: 1, step: 1, value: relay, text: relay ? 'shut' : 'open', words: ['open', 'shut'] },
      ],
      readings: [
        { label: 'Signal', text: `${signal} mV`, value: signal, low: 90, high: 110, met: works, goal: '100 mV ± 10' },
        { label: 'Relay lamp', text: relay ? 'lit' : 'dark' },
      ],
      hint_level: deviceHints, hints_left: 1 - deviceHints, works, solved: false,
      ...(deviceHints ? { hint: 'Shut the relay first.' } : {}) })
  }

  // Projected NPC labels are screen pixels (docs/ABI.md): the head of the
  // speaker sits about 40% across and 58% down the stage.
  function emitNpcLabels() {
    if (!onLabels) return
    const stage = typeof document !== 'undefined' && document.getElementById('ui-root')
    const width = (stage && stage.clientWidth) || 1280
    const height = (stage && stage.clientHeight) || 720
    onLabels([
      { id: 1, kind: 1, x: width * 0.4, y: height * 0.58, depth: 0.4, text: 'Mika', aux: 0 },
      { id: 1, kind: 2, x: width * 0.4, y: height * 0.56, depth: 0.4, text: '', aux: 0 },
      { id: 2, kind: 6, x: width * 0.68, y: height * 0.47, depth: 0.4, text: 'Snow is coming in early tonight.', aux: 1 },
    ])
  }

  function openDialogue(payload) {
    dialogue = payload
    emit({ t: 'dialogue', ...payload })
    emit({ t: 'prompt', id: null })
    emitNpcLabels()
  }

  function openMargin(kind = 'line') {
    const demo = MARGIN_DEMOS[kind === 'parabola' ? 'arc' : kind] || MARGIN_DEMOS.line
    marginSeed += 1
    margin = { demo, seed: marginSeed, fit: null, hint: 0, result: null }
    marginStrokes = []
    emitMargin()
  }

  // The message nerd-margin's MarginState::to_json sends, plus the optional hint_level and
  // hint_curve the UI also understands.
  function emitMargin() {
    if (!margin) return
    const { demo } = margin
    emit({
      t: 'margin',
      open: true,
      title: demo.title,
      goal_id: demo.goal_id,
      seed: margin.seed,
      difficulty: 1,
      hints: demo.hints,
      coords: 'sim_meters_y_up',
      view: demo.view,
      verified: !!margin.result?.solved,
      result: margin.result,
      fit: margin.fit,
      given_curves: demo.given.map((c) => marginCurve(c.kind, c.params, c.from, c.to)),
      obstacles: demo.obstacles,
      targets: demo.targets,
      points: demo.points,
      species: null,
      point_labels: [],
      hint_level: margin.hint,
      hint_curve: margin.hint >= 3
        ? marginCurve(demo.solution.kind, demo.solution.params, demo.view.x0, demo.view.x1)
        : null,
    })
  }

  // Least squares through the strokes' last path: solve the normal equations by Gauss-Jordan.
  function leastSquares(points, basis) {
    const n = basis.length
    const m = Array.from({ length: n }, (_, r) => Array.from({ length: n + 1 }, (_, c) =>
      points.reduce((sum, [x, y]) => sum + basis[r](x) * (c === n ? y : basis[c](x)), 0)))
    for (let col = 0; col < n; col++) {
      let pivot = col
      for (let row = col + 1; row < n; row++) {
        if (Math.abs(m[row][col]) > Math.abs(m[pivot][col])) pivot = row
      }
      ;[m[col], m[pivot]] = [m[pivot], m[col]]
      if (Math.abs(m[col][col]) < 1e-10) return null
      const divisor = m[col][col]
      for (let j = col; j <= n; j++) m[col][j] /= divisor
      for (let row = 0; row < n; row++) {
        if (row === col) continue
        const factor = m[row][col]
        for (let j = col; j <= n; j++) m[row][j] -= factor * m[col][j]
      }
    }
    return m.map((row) => row[n])
  }

  function fitMargin() {
    const points = marginStrokes.at(-1) || []
    if (points.length < 3) return null
    const xs = points.map((p) => p[0])
    const ys = points.map((p) => p[1])
    const from = Math.min(...xs)
    const to = Math.max(...xs)
    const { kind } = margin.demo.solution
    if (kind === 'circle') {
      const x = (Math.max(...xs) + from) / 2
      const y = (Math.max(...ys) + Math.min(...ys)) / 2
      const r = points.reduce((sum, p) => sum + Math.hypot(p[0] - x, p[1] - y), 0) / points.length
      return marginCurve('circle', [x, y, r])
    }
    if (kind === 'sine') {
      const c = leastSquares(points, [Math.sin, Math.cos, () => 1])
      if (!c) return null
      return marginCurve('sine', [Math.hypot(c[0], c[1]), 1, Math.atan2(c[1], c[0]), c[2]], from, to)
    }
    const degree = kind === 'parabola' ? 2 : 1
    const c = leastSquares(points, Array.from({ length: degree + 1 }, (_, i) => (x) => x ** (degree - i)))
    return c ? marginCurve(kind, c, from, to) : null
  }

  // Mean distance of the player's strokes from the demo's solution curve, in metres.
  function checkStroke() {
    if (!margin) return { ok: false, error: 'The Margin is closed.' }
    if (!marginStrokes.length) return { ok: false, error: 'Draw a curve first.' }
    const { kind, params: p } = margin.demo.solution
    let sum = 0
    let count = 0
    for (const stroke of marginStrokes) {
      for (const [x, y] of stroke) {
        sum += kind === 'circle'
          ? Math.abs(Math.hypot(x - p[0], y - p[1]) - p[2])
          : Math.abs(y - marginSamples(kind, p, x, x, 2)[0][1])
        count += 1
      }
    }
    const mean = sum / count
    return { ok: mean <= 0.4, mean: Number(mean.toFixed(2)) }
  }

  function handleCommand(cmd) {
    if (!cmd || typeof cmd !== 'object' || typeof cmd.c !== 'string') return
    switch (cmd.c) {
      case 'new_game':
        saves = []
        emit({ t: 'settings', ...settings })
        emit({ t: 'quest', title: '', steps: [], current: -1 })
        startLoading({ notice: '' })
        break
      case 'interact':
        if (Number(cmd.id) === 1) openDialogue(MIKA_INTRO)
        else emit({ t: 'toast', text: 'Nothing here to talk to.' })
        break
      case 'choose': {
        const index = Number(cmd.index)
        if (!dialogue) break
        if (dialogue === MIKA_INTRO && index === 0) {
          dialogue = null
          emit({ t: 'dialogue', npc: 1, name: '', role: '', lines: [], choices: [] })
          openMargin('line')
          emit({ t: 'toast', text: 'The Margin opens. Sketch the path.' })
        } else if (dialogue === MIKA_INTRO && index === 1) {
          openDialogue(MIKA_LATTICE)
        } else if (dialogue === MIKA_LATTICE && index === 0) {
          dialogue = null
          emit({ t: 'dialogue', npc: 1, name: '', role: '', lines: [], choices: [] })
          openMargin('line')
        } else {
          dialogue = null
          emit({ t: 'dialogue', npc: 1, name: '', role: '', lines: [], choices: [] })
          emit({ t: 'prompt', id: 1, verb: 'Talk', label: 'Mika' })
        }
        break
      }
      case 'margin_stroke': {
        const pts = Array.isArray(cmd.pts)
          ? cmd.pts
              .filter((p) => Array.isArray(p) && Number.isFinite(p[0]) && Number.isFinite(p[1]))
              .map((p) => [p[0], p[1], Number.isFinite(p[2]) ? p[2] : 0])
          : []
        if (margin && pts.length) {
          marginStrokes.push(pts)
          margin.fit = fitMargin()
          margin.result = null
          emitMargin()
        }
        break
      }
      case 'margin_undo':
        marginStrokes.pop()
        if (margin) { margin.fit = fitMargin(); margin.result = null; emitMargin() }
        break
      case 'margin_clear':
        marginStrokes = []
        if (margin) { margin.fit = null; margin.result = null; emitMargin() }
        break
      case 'margin_submit': {
        if (!margin) break
        const check = checkStroke()
        const { demo, fit } = margin
        margin.result = {
          solved: !!check.ok,
          score: check.mean === undefined ? 0 : Number(Math.max(0, 1 - check.mean / 0.8).toFixed(2)),
          feedback: check.error || (check.ok ? demo.win : demo.miss),
          physical_event: check.error ? 'invalid_stroke' : check.ok ? 'target_hit' : 'miss',
          trajectory: fit && !check.error ? fit.points : [],
        }
        emitMargin()
        break
      }
      case 'margin_hint': {
        if (margin) {
          margin.hint = Math.min(3, Math.max(1, Number(cmd.level) || 1))
          emitMargin()
        }
        break
      }
      case 'setting': {
        if (typeof cmd.key === 'string' && cmd.key in settings) {
          settings = { ...settings, [cmd.key]: cmd.value }
          emit({ t: 'settings', ...settings })
        }
        break
      }
      case 'device_set':
        if (cmd.id === 'calibration' && Number.isFinite(cmd.value)) {
          calibration = Math.max(0, Math.min(100, cmd.value))
          emitDevice()
        } else if (cmd.id === 'relay') {
          relay = cmd.value ? 1 : 0
          emitDevice()
        }
        break
      case 'device_hint':
        deviceHints = 1
        emitDevice()
        break
      case 'pause':
        paused = true
        emit({ t: 'settings', ...settings })
        break
      case 'resume':
        paused = false
        break
      case 'save': {
        const slot = Math.max(1, Math.floor(Number(cmd.slot) || 1))
        const label = world.started ? world.zone : 'Landing Cove'
        saves = saves.filter((s) => s.slot !== slot).concat({ slot, label })
        saves.sort((a, b) => a.slot - b.slot)
        emit({ t: 'saved', slots: saves })
        emit({ t: 'toast', text: `Saved to slot ${slot}.` })
        break
      }
      case 'load':
        startLoading({ notice: 'Landing Cove loaded.' })
        break
      case 'quit':
        stopTimers()
        stopWorldUpdates()
        world.started = false
        emit({ t: 'prompt', id: null })
        break
      default:
        break
    }
  }

  // Gallery harness: every method emits protocol messages only.
  const demo = {
    boot() {
      saves = []
      world.started = false
      tick = 0
      stopTimers()
      stopWorldUpdates()
      emit({ t: 'settings', ...settings })
      startLoading()
    },
    world() {
      stopTimers()
      stopWorldUpdates()
      tick = 0
      beginWorld('world')
    },
    loading(step = 1) {
      stopTimers()
      stopWorldUpdates()
      world.started = false
      const chosen = LOADING_STEPS[Math.min(LOADING_STEPS.length, Math.max(1, step)) - 1]
      emit({ t: 'loading', ...chosen })
    },
    hud() {
      world.started = true
      world.heading = Math.PI / 4
      world.hour = 17.1
      emit(hudMessage())
      if (!mapTimer) startWorldUpdates()
    },
    map() {
      emit(mapMessage())
    },
    prompt() {
      emit({ t: 'prompt', id: 1, verb: 'Talk', label: 'Mika' })
    },
    promptOff() {
      emit({ t: 'prompt', id: null })
    },
    quest() {
      emit({
        t: 'quest',
        title: 'First sketch',
        steps: ['Find Mika at the pier', 'Sketch a path across the gap', 'Show Mika the path'],
        current: 1,
      })
    },
    dialogue() {
      openDialogue(MIKA_INTRO)
    },
    dialogueChoices() {
      openDialogue(MIKA_LATTICE)
    },
    dialogueOff() {
      dialogue = null
      emit({ t: 'dialogue', npc: 1, name: '', role: '', lines: [], choices: [] })
      emit({ t: 'prompt', id: 1, verb: 'Talk', label: 'Mika' })
    },
    notebook() {
      emit({ t: 'notebook', cards: EUREKA_CARDS, ladder: demoLadder() })
    },
    device() {
      emitDevice()
    },
    notebookEmpty() {
      emit({
        t: 'notebook',
        cards: [],
        ladder: {
          math: { tier: 0, progress: 0 },
          physics: { tier: 0, progress: 0 },
          cs: { tier: 0, progress: 0 },
        },
      })
    },
    margin(kind = 'line') {
      openMargin(kind)
    },
    marginOff() {
      margin = null
      marginStrokes = []
      emit({ t: 'margin', open: false })
    },
    marginHint(level = 1) {
      handleCommand({ c: 'margin_hint', level })
    },
    marginStroke(points) {
      handleCommand({ c: 'margin_stroke', pts: points })
    },
    marginSubmit() {
      handleCommand({ c: 'margin_submit' })
    },
    settings() {
      emit({ t: 'settings', ...settings })
    },
    saved(slot = 1, empty = true) {
      saves = [{ slot, label: 'Landing Cove' }]
      if (empty && slot < 3) saves.push({ slot: slot + 1, label: '' })
      emit({ t: 'saved', slots: saves })
    },
    toast(text = 'Notebook saved.') {
      emit({ t: 'toast', text })
    },
    error(message = 'Could not load the world. Shader compile failed.') {
      emit({ t: 'error', message })
    },
    labels() {
      openDialogue(MIKA_INTRO)
    },
    reset() {
      stopTimers()
      stopWorldUpdates()
      world.started = false
      paused = false
      tick = 0
      settings = { ...START_SETTINGS }
      margin = null
      marginStrokes = []
      saves = []
      dialogue = null
      emit({ t: 'prompt', id: null })
      emit({ t: 'dialogue', npc: 1, name: '', role: '', lines: [], choices: [] })
      emit({ t: 'margin', open: false })
      emit({ t: 'notebook', cards: [], ladder: {} })
    },
  }

  return {
    send: handleCommand,
    onMessage(cb) {
      onMsg = typeof cb === 'function' ? cb : null
    },
    onLabels(cb) {
      onLabels = typeof cb === 'function' ? cb : null
    },
    demo,
    dispose() {
      stopTimers()
      stopWorldUpdates()
      onMsg = null
      onLabels = null
    },
  }
}

// Keep the demo controllable from a console or an automated check.
if (typeof window !== 'undefined') {
  window.createMockBridge = createMockBridge
}

export default createMockBridge
