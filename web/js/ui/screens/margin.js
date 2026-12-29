import { mathml } from '../mathml.js';
import { iconSVG } from '../icons.js';
import { ink, liftPen } from '../sound.js';
import {
  autoView, canvasToWorld, curveSamples, fitViewToCanvas, gridSteps, handleStroke,
  pathFraction, worldToCanvas,
} from '../margin-map.js';

const FIT_MS = 240;
const RUN_MS = 960;
const MIN_STEP_PX = 1.5;
const MAX_POINTS = 1500;
const round4 = (value) => Math.round(value * 1e4) / 1e4;
const settle = (fraction) => 1 - (1 - fraction) ** 3;

// The Margin: graph paper over the world. The producer speaks simulation metres with y up
// (see docs/BRIDGE.md); strokes go back out in the same metres, so what the player draws is
// what the simulation tests, whatever the canvas size.
export function renderMargin(ctx) {
  const { state, cmd, node, btn, panel } = ctx;
  const message = state.margin || {};
  const puzzleKey = [message.goal_id ?? '', message.seed ?? '', message.title ?? ''].join('|');
  if (state.marginKey !== puzzleKey) {
    Object.assign(state, {
      marginKey: puzzleKey, strokes: [], hint: 0, marginFit: '', marginRun: '', marginFocus: '',
    });
  }
  const baseView = autoView(message);
  const result = message.result && typeof message.result === 'object' ? message.result : null;
  const trajectory = Array.isArray(result?.trajectory) ? result.trajectory : [];
  const reduced = !!state.settings?.reduce_motion
    || matchMedia('(prefers-reduced-motion: reduce)').matches;
  // After an edit the producer's old verdict is stale until its next message arrives.
  let cleared = false;
  const verified = () => !cleared && (message.verified === true || result?.solved === true);

  const box = panel(message.title || 'The Margin');
  box.classList.add('margin-dialog');
  box.setAttribute('role', 'dialog');
  box.setAttribute('aria-modal', 'true');
  box.setAttribute('aria-labelledby', 'margin-title');
  box.querySelector('h2').id = 'margin-title';
  box.querySelector('.dialog-head button').dataset.focusId = 'close';

  if (message.brief) box.append(node('p', 'margin-brief', message.brief));
  const layout = node('div', 'margin-layout');
  const board = node('div', 'margin-board');
  const side = node('div', 'margin-side');
  layout.append(board, side);
  box.append(layout);

  const key = node('div', 'margin-key');
  const pens = [['Given', 'given'], ['Yours', 'yours'], ['Verified', 'verified'], ['Hint', 'hint']];
  if (trajectory.length) pens.push(['Run', 'run']);
  for (const [label, kind] of pens) key.append(node('span', `pen-key pen-${kind}`, label));
  const canvas = node('canvas', 'margin-canvas');
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', `Graph paper in metres with ${message.targets?.length || 0} `
    + `targets and ${message.obstacles?.length || 0} obstacles. Draw with the pointer, `
    + 'or use the handles under the canvas.');
  board.append(key, canvas);
  const context = canvas.getContext('2d');
  const style = getComputedStyle(box);
  const color = (name) => style.getPropertyValue(name).trim();

  let width = 1;
  let height = 1;
  let view = baseView;
  let active = null;
  let lastPixel = null;
  let lastStamp = 0;
  let preview = null;
  let queued = false;
  const anim = { fit: null, run: null };
  const map = (x, y) => worldToCanvas(view, width, height, x, y);
  const pixels = (points) => points.map((p) => (p ? map(p[0], p[1]) : null));

  // A change of the fitted curve or of the verdict plays once, not on every redraw.
  const fitSignature = message.fit ? `${message.fit.equation}|${message.fit.points?.length}` : '';
  if (fitSignature && fitSignature !== state.marginFit && !reduced) anim.fit = performance.now();
  state.marginFit = fitSignature;
  const runSignature = trajectory.length
    ? `${trajectory.length}|${trajectory[0]}|${trajectory.at(-1)}|${result.feedback}` : '';
  if (runSignature && runSignature !== state.marginRun && !reduced) anim.run = performance.now();
  state.marginRun = runSignature;
  const progress = (slot, duration) => {
    if (anim[slot] == null) return 1;
    const fraction = (performance.now() - anim[slot]) / duration;
    if (fraction >= 1) { anim[slot] = null; return 1; }
    return settle(fraction);
  };

  function trace(points) {
    let started = false;
    for (const point of points) {
      if (!point) started = false;
      else if (!started) { context.moveTo(point[0], point[1]); started = true; }
      else context.lineTo(point[0], point[1]);
    }
  }

  function line(points, ink, lineWidth = 2, dash = []) {
    context.strokeStyle = ink;
    context.lineWidth = lineWidth;
    context.setLineDash(dash);
    context.beginPath();
    trace(points);
    context.stroke();
    context.setLineDash([]);
  }

  // Text with a paper-coloured halo so it stays readable over pen lines.
  function tag(text, x, y) {
    const wide = context.measureText(text).width;
    const left = Math.min(width - wide - 4, Math.max(4, x));
    const top = Math.min(height - 6, Math.max(14, y));
    context.lineWidth = 4;
    context.strokeStyle = color('--paper');
    context.strokeText(text, left, top);
    context.fillStyle = color('--ink');
    context.fillText(text, left, top);
  }

  const ticks = [];

  function grid() {
    context.font = '12px system-ui, sans-serif';
    context.textBaseline = 'alphabetic';
    const axes = [[view.x0, view.x1, width, true], [view.y0, view.y1, height, false]];
    for (const [min, max, extent, horizontal] of axes) {
      const { minor } = gridSteps(min, max, extent);
      const first = Math.ceil(min / minor - 1e-9);
      const last = Math.floor(max / minor + 1e-9);
      for (let i = first; i <= last && i < first + 500; i++) {
        const value = i * minor;
        const position = horizontal ? map(value, 0)[0] : map(0, value)[1];
        const axis = i === 0;
        const major = i % 5 === 0;
        context.strokeStyle = axis ? color('--soft') : color('--grid');
        context.globalAlpha = axis ? 0.9 : major ? 0.75 : 0.3;
        context.lineWidth = axis ? 1.6 : 1;
        context.beginPath();
        if (horizontal) { context.moveTo(position, 0); context.lineTo(position, height); }
        else { context.moveTo(0, position); context.lineTo(width, position); }
        context.stroke();
        context.globalAlpha = 1;
        if (major && !axis) {
          const label = Number(value.toPrecision(6)).toString();
          ticks.push(horizontal ? [label, position + 3, height - 5]
            : [label, 4, Math.max(12, position - 3)]);
        }
      }
    }
    ticks.push(['x (m)', width - 40, height - 18], ['y (m)', 36, 14]);
  }

  // Tick labels go over obstacles, so they are drawn after the geometry, with a paper halo.
  function tickLabels() {
    context.fillStyle = color('--soft');
    context.strokeStyle = color('--paper');
    context.lineWidth = 3;
    for (const [label, x, y] of ticks.splice(0)) {
      context.strokeText(label, x, y);
      context.fillText(label, x, y);
    }
  }

  function obstacle(rect) {
    const a = map(rect[0], rect[3]);
    const b = map(rect[2], rect[1]);
    const x = Math.min(a[0], b[0]);
    const y = Math.min(a[1], b[1]);
    const w = Math.abs(b[0] - a[0]);
    const h = Math.abs(b[1] - a[1]);
    context.save();
    context.beginPath();
    context.rect(x, y, w, h);
    context.fillStyle = color('--shade');
    context.fill();
    context.clip();
    for (let d = -h; d < w; d += 8) line([[x + d, y + h], [x + d + h, y]], color('--soft'), 1);
    context.restore();
    context.strokeStyle = color('--ink');
    context.lineWidth = 2;
    context.strokeRect(x, y, w, h);
  }

  function target([x, y, r], index, count) {
    const [px, py] = map(x, y);
    const radius = Math.max(6, Math.abs(map(x + r, y)[0] - px));
    context.strokeStyle = color('--blue');
    context.lineWidth = 2.5;
    context.beginPath();
    context.arc(px, py, radius, 0, Math.PI * 2);
    context.stroke();
    context.lineWidth = 1.5;
    context.beginPath();
    context.moveTo(px - 4, py); context.lineTo(px + 4, py);
    context.moveTo(px, py - 4); context.lineTo(px, py + 4);
    context.stroke();
    tag(count > 1 ? `Target ${index + 1}` : 'Target', px + radius * 0.72 + 6,
      py - radius * 0.72 - 4);
  }

  function dot([x, y], label) {
    const [px, py] = map(x, y);
    context.beginPath();
    context.arc(px, py, 4.5, 0, Math.PI * 2);
    context.fillStyle = label === false ? color('--paper') : color('--blue');
    context.fill();
    context.strokeStyle = label === false ? color('--blue') : color('--paper');
    context.lineWidth = label === false ? 2 : 1.5;
    context.stroke();
  }

  function draw() {
    queued = false;
    if (!canvas.isConnected) return;
    context.clearRect(0, 0, width, height);
    context.lineCap = 'round';
    context.lineJoin = 'round';
    grid();
    for (const rect of message.obstacles || []) obstacle(rect);
    tickLabels();
    for (const curve of message.given_curves || []) {
      line(pixels(curveSamples(curve, view)), color('--blue'), 2.5);
    }
    (message.targets || []).forEach((t, i, all) => target(t, i, all.length));
    const labels = message.point_labels || [];
    const labelled = labels.length === (message.points || []).length;
    (message.points || []).forEach((p, i) => dot(p, labelled ? labels[i] > 0 : true));
    if (message.hint_curve && state.hint > 0) {
      const hint = pixels(curveSamples(message.hint_curve, view));
      line(hint, color('--ink'), 5.5, [9, 7]);
      line(hint, color('--yellow'), 3, [9, 7]);
    }
    context.globalAlpha = 0.5;
    for (const stroke of state.strokes) line(pixels(stroke), color('--red'), 3);
    context.globalAlpha = 1;
    if (active) line(pixels(active), color('--red'), 3);
    if (preview) line(pixels(preview), color('--red'), 2.5, [3, 6]);
    if (message.fit) {
      const fit = pixels(pathFraction(curveSamples(message.fit, view), progress('fit', FIT_MS)));
      if (verified()) {
        line(fit, color('--green'), 6);
        line(fit, color('--paper'), 1.5);
      } else line(fit, color('--red'), 3.5);
    }
    if (trajectory.length && !cleared) {
      const run = pixels(pathFraction(trajectory, progress('run', RUN_MS)));
      line(run, color('--ink'), 3.2, [1, 7]);
      const head = run.at(-1);
      if (head) {
        context.beginPath();
        context.arc(head[0], head[1], 8, 0, Math.PI * 2);
        context.fillStyle = color('--paper');
        context.fill();
        context.beginPath();
        context.arc(head[0], head[1], 5, 0, Math.PI * 2);
        context.fillStyle = color('--ink');
        context.fill();
      }
    }
    if (anim.fit != null || anim.run != null) request();
  }

  function request() {
    if (queued) return;
    queued = true;
    requestAnimationFrame(draw);
  }

  function resize() {
    if (!canvas.isConnected) { observer.disconnect(); return; }
    const rect = canvas.getBoundingClientRect();
    width = Math.max(1, rect.width);
    height = Math.max(1, rect.height);
    view = fitViewToCanvas(baseView, width, height);
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    context.setTransform(dpr, 0, 0, dpr, 0, 0);
    draw();
  }
  const observer = new ResizeObserver(resize);
  observer.observe(canvas);
  resize();

  function commit(stroke) {
    cleared = true;
    state.strokes.push(stroke);
    showResult('', false);
    cmd('margin_stroke', { pts: stroke });
    draw();
  }

  function point(event) {
    const rect = canvas.getBoundingClientRect();
    const px = event.clientX - rect.left;
    const py = event.clientY - rect.top;
    const step = lastPixel ? Math.hypot(px - lastPixel[0], py - lastPixel[1]) : 0;
    if (lastPixel && step < MIN_STEP_PX) return;
    ink(step / Math.max(1, event.timeStamp - lastStamp));
    lastStamp = event.timeStamp;
    lastPixel = [px, py];
    const [x, y] = canvasToWorld(view, width, height, px, py);
    active.push([x, y, Math.round(performance.now() - started)]);
  }
  let started = 0;
  canvas.addEventListener('pointerdown', (event) => {
    if (active || event.button !== 0) return;
    event.preventDefault();
    started = performance.now();
    active = [];
    lastPixel = null;
    point(event);
    canvas.setPointerCapture(event.pointerId);
    request();
  });
  canvas.addEventListener('pointermove', (event) => {
    if (!active || !canvas.hasPointerCapture(event.pointerId)) return;
    for (const sample of event.getCoalescedEvents?.() || [event]) point(sample);
    request();
  });
  canvas.addEventListener('pointerup', (event) => {
    if (!active || !canvas.hasPointerCapture(event.pointerId)) return;
    point(event);
    liftPen();
    const points = active;
    active = null;
    lastPixel = null;
    if (points.length < 3) { request(); return; }
    commit(points.slice(0, MAX_POINTS).map(([x, y, t]) => [round4(x), round4(y), t]));
  });
  const abandon = () => { liftPen(); active = null; lastPixel = null; request(); };
  canvas.addEventListener('pointercancel', abandon);

  // Side column: the fitted curve as an equation, the verdict, the hint, the tools.
  const readout = node('div', 'margin-readout');
  const equation = node('p', 'margin-equation');
  if (message.fit?.equation) {
    equation.classList.add(verified() ? 'is-verified' : 'is-yours');
    try { equation.append(mathml(message.fit.equation)); }
    catch { equation.textContent = message.fit.equation; }
  } else {
    equation.classList.add('is-empty');
    equation.textContent = 'Draw a curve to see its equation.';
  }
  readout.append(equation);

  const verdict = node('p', 'margin-result');
  verdict.setAttribute('role', 'status');
  function showResult(text, solved) {
    verdict.replaceChildren();
    verdict.dataset.state = !text ? 'none' : solved ? 'solved' : 'missed';
    if (text && solved) verdict.append(iconSVG('check', { size: 20 }), ' ');
    verdict.append(text);
  }
  if (result) {
    showResult(result.feedback || (result.solved ? 'Verified.' : 'Not yet.'), result.solved);
  } else showResult('', false);

  const hintNote = node('p', 'margin-hint');
  function showHint() {
    hintNote.replaceChildren();
    hintNote.hidden = state.hint <= 0;
    const text = message.hints?.[state.hint - 1];
    if (state.hint > 0) {
      hintNote.append(node('strong', null, `Hint ${state.hint}/3`), ' ',
        node('span', 'marker', text || 'No hint available.'));
    }
  }
  showHint();

  const actions = node('div', 'toolbar margin-actions');
  const undo = btn('Undo', () => {
    state.strokes.pop(); cleared = true; showResult('', false);
    cmd('margin_undo'); draw();
  });
  const clear = btn('Clear', () => {
    state.strokes = []; cleared = true; showResult('', false);
    cmd('margin_clear'); draw();
  });
  const hint = btn('Hint', () => {
    state.hint = Math.min(3, state.hint + 1);
    hint.disabled = state.hint >= 3;
    showHint();
    cmd('margin_hint', { level: state.hint });
    draw();
  });
  hint.disabled = state.hint >= 3;
  const submit = btn('Submit', () => {
    if (!state.strokes.length && !message.fit) { showResult('Draw a curve first.', false); return; }
    cmd('margin_submit');
  });
  submit.prepend(iconSVG('check', { size: 20 }), ' ');
  if (message.fit && !result) submit.classList.add('is-next');
  for (const [name, button] of [['undo', undo], ['clear', clear], ['hint', hint],
    ['submit', submit]]) {
    button.dataset.focusId = name;
    actions.append(button);
  }

  const handles = node('details', 'margin-handles');
  handles.append(node('summary', null, 'Draw with handles'));
  const span = baseView.y1 - baseView.y0;
  const sliders = [['Start height', 0, 100, 50], ['Bend', -50, 50, 0], ['End height', 0, 100, 50]]
    .map(([label, min, max, value], index) => {
      const row = node('label', 'margin-slider');
      const text = node('span', null, label);
      const output = node('output');
      const input = node('input');
      input.type = 'range';
      input.min = String(min);
      input.max = String(max);
      input.value = String(value);
      input.dataset.focusId = `handle-${index}`;
      const sync = () => {
        const meters = index === 1 ? Number(input.value) / 100 * span
          : baseView.y0 + Number(input.value) / 100 * span;
        output.textContent = `${meters.toFixed(1)} m`;
        input.setAttribute('aria-valuetext', output.textContent);
      };
      input.addEventListener('input', sync);
      sync();
      const head = node('span', 'margin-slider-head');
      head.append(text, output);
      row.append(head, input);
      handles.append(row);
      return input;
    });
  const handleValues = () => handleStroke(baseView, Number(sliders[0].value),
    Number(sliders[1].value), Number(sliders[2].value));
  for (const input of sliders) {
    input.addEventListener('input', () => { preview = handleValues(); request(); });
  }
  handles.addEventListener('toggle', () => {
    preview = handles.open ? handleValues() : null;
    request();
  });
  const useHandles = btn('Use handles', () => {
    preview = null;
    commit(handleValues().map(([x, y, t]) => [round4(x), round4(y), t]));
  });
  useHandles.dataset.focusId = 'use-handles';
  handles.append(useHandles);

  side.append(readout, verdict, hintNote, actions, handles);

  box.addEventListener('focusin', (event) => {
    if (event.target.dataset?.focusId) state.marginFocus = event.target.dataset.focusId;
  });
  box.addEventListener('keydown', (event) => {
    if (event.key !== 'Tab') return;
    const focusable = [...box.querySelectorAll('button, summary, input')].filter(
      (element) => element.getClientRects().length && !element.disabled,
    );
    if (!focusable.length) return;
    if (event.shiftKey && document.activeElement === focusable[0]) {
      event.preventDefault(); focusable.at(-1).focus();
    } else if (!event.shiftKey && document.activeElement === focusable.at(-1)) {
      event.preventDefault(); focusable[0].focus();
    }
  });
  // The whole screen is rebuilt on every message: keep the player's place in it.
  (box.querySelector(`[data-focus-id="${state.marginFocus}"]:not(:disabled)`)
    || box.querySelector('button'))?.focus({ preventScroll: true });
}
