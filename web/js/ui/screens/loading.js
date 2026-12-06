// One ruled line. The pen has drawn as far as the steps that are done.
export function renderLoading(ctx) {
  const { root, state, node } = ctx;
  const step = Math.max(0, Number(state.loading?.step) || 0);
  const of = Math.max(1, Math.min(100, Number(state.loading?.of) || 1));
  const share = Math.min(1, step / of);

  const view = node('section', 'screen loading');
  view.setAttribute('role', 'status');
  const line = node('div', 'loading-line');
  line.setAttribute('role', 'progressbar');
  line.setAttribute('aria-valuemin', '0');
  line.setAttribute('aria-valuemax', String(of));
  line.setAttribute('aria-valuenow', String(step));
  line.setAttribute('aria-label', state.loading?.label || 'Loading');

  const caption = node('p', 'loading-caption');
  caption.append(
    node('span', 'loading-label', state.loading?.label || ''),
    node('span', 'loading-count', `${step} / ${of}`),
  );
  const rule = node('div', 'loading-rule');
  const pen = node('span', 'loading-pen');
  pen.style.transform = `scaleX(${share})`;
  rule.append(pen);
  for (let i = 0; i <= of; i++) {
    const tick = node('span', i <= step ? 'loading-tick done' : 'loading-tick');
    tick.style.left = `${(i / of) * 100}%`;
    rule.append(tick);
  }
  line.append(caption, rule);
  view.append(line);
  root.append(view);
}
