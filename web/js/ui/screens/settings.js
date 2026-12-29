export function renderSettings(ctx) {
  const { root, state, cmd, node, btn, panel } = ctx;
  const box = panel('Settings');
  const grid = node('div', 'settings-grid');
  const updates = [];
  ctx.updateSettings = () => updates.forEach((update) => update());

  // At 100 percent the renderer may lower the resolution by itself to stay smooth.
  const shown = (key, value) => (key === 'render_scale' && value >= 1 ? 'Automatic' : `${Math.round(value * 100)}%`);
  const add = (key, label, type, min, max, step) => {
    const wrap = node('label');
    wrap.append(node('span', null, label));
    let input;
    if (type === 'select') {
      input = node('select');
      for (const value of ['auto', 'low', 'medium', 'high']) {
        const option = node('option', null, value[0].toUpperCase() + value.slice(1));
        option.value = value;
        input.append(option);
      }
      input.value = state.settings[key] || 'auto';
    } else {
      input = node('input');
      input.type = type;
      if (type === 'range') {
        input.min = min;
        input.max = max;
        input.step = step;
        input.value = state.settings[key] ?? 1;
      } else {
        input.checked = !!state.settings[key];
      }
    }
    const output = type === 'range' ? node('output', null, shown(key, Number(input.value))) : null;
    updates.push(() => {
      const value = state.settings[key];
      if (value == null) return;
      if (type === 'checkbox') input.checked = !!value;
      else if (document.activeElement !== input) input.value = value;
      if (output) {
        output.textContent = shown(key, Number(input.value));
        input.setAttribute('aria-valuetext', output.textContent);
      }
    });
    updates[updates.length - 1]();
    // The panel itself grows with the text: apply that when the slider rests, or it runs from the pointer.
    if (key === 'text_size') {
      input.addEventListener('change', () => root.style.setProperty('--text-scale', input.value));
    }
    input.addEventListener(type === 'range' ? 'input' : 'change', () => {
      let value;
      if (type === 'checkbox') {
        value = input.checked;
      } else if (type === 'range') {
        value = Number(input.value);
      } else {
        value = input.value;
      }
      state.settings[key] = value;
      if (output) {
        output.textContent = shown(key, value);
        input.setAttribute('aria-valuetext', output.textContent);
      }
      if (key === 'reduce_motion') {
        root.classList.toggle('reduce-motion', value);
      }
      cmd('setting', { key, value });
    });
    wrap.append(input);
    if (output) wrap.append(output);
    grid.append(wrap);
  };

  add('quality', 'Quality', 'select');
  add('render_scale', 'Render scale', 'range', 0.5, 1, 0.05);
  for (const key of ['master', 'music', 'effects']) {
    add(key, `${key[0].toUpperCase() + key.slice(1)} volume`, 'range', 0, 1, 0.05);
  }
  add('sensitivity', 'Look speed', 'range', 0.2, 3, 0.1);
  add('invert_y', 'Invert Y', 'checkbox');
  add('reduce_motion', 'Reduce motion', 'checkbox');
  add('text_size', 'Text size', 'range', 1, 1.5, 0.1);

  box.append(
    grid,
    node('h3', null, 'Controls'),
    node('p', null, 'W A S D: move · Shift: run · Space: jump · Mouse or arrow keys: look · '
      + 'E: interact · N: notebook · Q: quest card · Escape: pause · F3: frame statistics'),
  );
}
