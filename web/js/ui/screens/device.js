export function renderDevice(ctx) {
  const { state, node, panel, cmd } = ctx;
  const device = state.device;
  const box = panel(device.title || 'Device');
  box.classList.add('device-panel');
  for (const control of Array.isArray(device.controls) ? device.controls : []) {
    const min = Number(control.min);
    const max = Number(control.max);
    const value = Number(control.value);
    if (!Number.isFinite(min) || !Number.isFinite(max) || max <= min || !Number.isFinite(value)) continue;
    const label = node('label', 'device-control');
    const output = node('output', null, `${value} ${control.unit || ''}`.trim());
    const range = node('input');
    range.type = 'range';
    range.min = min;
    range.max = max;
    range.step = 'any';
    range.value = Math.max(min, Math.min(max, value));
    range.addEventListener('input', () => {
      const next = Number(range.value);
      output.textContent = `${next} ${control.unit || ''}`.trim();
      cmd('device_set', { id: control.id, value: next });
    });
    label.append(node('span', null, control.label), output, range);
    box.append(label);
  }
  for (const reading of Array.isArray(device.readings) ? device.readings : []) {
    const value = Number(reading.value);
    const target = Number(reading.target);
    const tol = Number(reading.tol);
    if (![value, target, tol].every(Number.isFinite) || tol < 0) continue;
    const span = Math.max(Math.abs(value - target), tol * 2, 1);
    const low = target - span;
    const width = span * 2;
    const gauge = node('div', 'device-reading');
    const good = Math.abs(value - target) <= tol;
    gauge.append(node('p', null, `${reading.label}: ${value} · target ${target} ± ${tol} · ${good ? 'In tolerance' : 'Outside tolerance'}`));
    const bar = node('div', 'device-gauge');
    bar.setAttribute('role', 'meter');
    bar.setAttribute('aria-label', reading.label);
    bar.setAttribute('aria-valuemin', String(low));
    bar.setAttribute('aria-valuemax', String(target + span));
    bar.setAttribute('aria-valuenow', String(value));
    const band = node('span', 'device-target');
    band.style.left = `${(target - tol - low) / width * 100}%`;
    band.style.width = `${tol * 2 / width * 100}%`;
    const marker = node('span', good ? 'device-marker in-tolerance' : 'device-marker');
    marker.style.left = `${(value - low) / width * 100}%`;
    bar.append(band, marker);
    gauge.append(bar);
    box.append(gauge);
  }
}
