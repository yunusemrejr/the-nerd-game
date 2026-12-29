import { iconSVG } from '../icons.js';

const STATUS = { works: 'It works. Hold it there…', solved: 'It works.', open: 'Not yet.' };

/**
 * Where a reading and its accepted span sit on a gauge, as fractions of its width. `reach` is how far from
 * the middle of the span the gauge must show; it only grows, so the marker moves and the scale does not.
 */
export function gaugeGeometry({ value, low, high }, reach = 0) {
  const open = low === undefined ? 'low' : high === undefined ? 'high' : '';
  const middle = open === 'low' ? high : open === 'high' ? low : (low + high) / 2;
  const half = open ? 0 : (high - low) / 2;
  const next = Math.max(reach, Math.abs(value - middle) * 1.15, half * 3, Math.abs(middle) * 0.05, 1e-9);
  const at = (x) => Math.min(1, Math.max(0, (x - middle + next) / (next * 2)));
  return {
    reach: next,
    marker: at(value),
    from: open === 'low' ? 0 : at(low),
    to: open === 'high' ? 1 : at(high),
  };
}

/** A lab device: controls on the left, what they do on the right. Built once, then updated in place. */
export function renderDevice(ctx) {
  const { state, node, btn, panel, cmd } = ctx;
  const list = (value) => (Array.isArray(value) ? value : []);
  const box = panel(state.device.title || 'Device');
  box.classList.add('device-panel');
  const brief = node('p', 'device-brief');
  const layout = node('div', 'device-layout');
  const knobs = node('div', 'device-controls');
  const meters = node('div', 'device-readings');
  layout.append(knobs, meters);
  const foot = node('div', 'device-foot');
  const status = node('p', 'device-status');
  status.setAttribute('role', 'status');
  const hintNote = node('p', 'device-hint');
  const hint = btn('Hint', () => cmd('device_hint'));
  foot.append(status, hint);
  box.append(brief, layout, hintNote, foot);

  const set = (id, value) => cmd('device_set', { id, value });

  function selector(control) {
    const row = node('fieldset', 'device-control device-switch');
    if (control.words.join('').length > 24) row.classList.add('wide');
    const choices = node('div', 'device-choices');
    row.append(node('legend', null, control.label), choices);
    const inputs = control.words.map((word, index) => {
      const label = node('label', 'device-choice');
      const input = node('input');
      input.type = 'radio';
      input.name = `device-${control.id}`;
      input.addEventListener('change', () => set(control.id, control.min + index * control.step));
      label.append(input, node('span', null, word));
      choices.append(label);
      return input;
    });
    return {
      row,
      inputs,
      show(next) {
        const at = Math.round((next.value - next.min) / next.step);
        inputs.forEach((input, index) => { input.checked = index === at; });
      },
    };
  }

  function slider(control) {
    const row = node('label', 'device-control');
    const output = node('output');
    const input = node('input');
    input.type = 'range';
    input.min = control.min;
    input.max = control.max;
    input.step = control.step;
    input.addEventListener('input', () => set(control.id, Number(input.value)));
    row.append(node('span', null, control.label), output, input);
    return {
      row,
      inputs: [input],
      show(next) {
        if (Number(input.value) !== next.value) input.value = next.value;
        output.textContent = next.text;
        input.setAttribute('aria-valuetext', next.text);
      },
    };
  }

  const usable = (control) => control && typeof control.id === 'string'
    && [control.min, control.max, control.step, control.value].every(Number.isFinite)
    && control.min < control.max && control.step > 0;
  const controls = new Map();
  for (const control of list(state.device.controls).filter(usable)) {
    const entry = list(control.words).length ? selector(control) : slider(control);
    controls.set(control.id, entry);
    knobs.append(entry.row);
  }

  const readings = list(state.device.readings).map((reading) => {
    const row = node('div', 'device-reading');
    const head = node('p', 'device-reading-head');
    const value = node('strong');
    head.append(node('span', null, reading.label), value);
    const goal = node('p', 'device-goal');
    const bar = node('div', 'device-gauge');
    bar.setAttribute('aria-hidden', 'true');
    const band = node('span', 'device-target');
    const marker = node('span', 'device-marker');
    bar.append(band, marker);
    row.append(head, bar, goal);
    meters.append(row);
    let reach = 0;
    return (next) => {
      value.textContent = next.text;
      row.dataset.state = next.met === undefined ? 'info' : next.met ? 'met' : 'off';
      goal.hidden = next.met === undefined || (!next.goal && !next.met);
      goal.replaceChildren();
      if (next.met) goal.append(iconSVG('check', { size: 16 }), ' ');
      goal.append(next.goal ? `Needs ${next.goal}` : 'Right');
      bar.hidden = !Number.isFinite(next.value);
      if (bar.hidden) return;
      const at = gaugeGeometry(next, reach);
      reach = at.reach;
      band.style.left = `${at.from * 100}%`;
      band.style.width = `${(at.to - at.from) * 100}%`;
      marker.style.left = `${at.marker * 100}%`;
    };
  });

  ctx.updateDevice = () => {
    const device = state.device;
    brief.textContent = device.brief || '';
    for (const control of list(device.controls)) {
      const entry = controls.get(control.id);
      if (!entry) continue;
      entry.show(control);
      entry.inputs.forEach((input) => { input.disabled = !!device.solved; });
    }
    list(device.readings).forEach((reading, index) => readings[index]?.(reading));
    const now = device.solved ? 'solved' : device.works ? 'works' : 'open';
    if (status.dataset.state !== now) {
      status.dataset.state = now;
      status.replaceChildren();
      if (now !== 'open') status.append(iconSVG('check', { size: 20 }), ' ');
      status.append(STATUS[now]);
    }
    hintNote.hidden = !device.hint;
    hintNote.replaceChildren();
    if (device.hint) {
      hintNote.append(node('strong', null, `Hint ${device.hint_level}`), ' ', node('span', 'marker', device.hint));
    }
    hint.disabled = !device.hints_left || !!device.solved;
  };
  ctx.updateDevice();
  queueMicrotask(() => knobs.querySelector('input')?.focus({ preventScroll: true }));
}
