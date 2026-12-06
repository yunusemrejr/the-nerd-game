export function renderError(ctx) {
  const { root, state, node, btn, cmd } = ctx;
  const wrap = node('section', 'overlay');
  const box = node('div', 'paper dialog notice');
  box.setAttribute('role', 'alertdialog');
  box.setAttribute('aria-labelledby', 'error-title');
  box.setAttribute('aria-describedby', 'error-message');
  const heading = node('h2', null, 'The island did not load');
  heading.id = 'error-title';
  const message = node('p', null, state.error || 'Something went wrong.');
  message.id = 'error-message';
  const actions = node('div', 'notice-actions');
  const reload = btn('Try again', () => location.reload());
  actions.append(reload, btn('Quit', () => cmd('quit')));
  box.append(heading, message, actions);
  wrap.append(box);
  root.append(wrap);
  reload.focus();
}

export function renderHidden(ctx) {
  const { root, node, btn, close } = ctx;
  const wrap = node('section', 'overlay');
  const box = node('div', 'paper dialog notice');
  box.setAttribute('role', 'dialog');
  box.setAttribute('aria-labelledby', 'hidden-title');
  const heading = node('h2', null, 'Paused');
  heading.id = 'hidden-title';
  const resume = btn('Resume', close);
  const actions = node('div', 'notice-actions');
  actions.append(resume);
  const note = node('p', null, 'The game waited while the tab was in the background.');
  box.append(heading, note, actions);
  wrap.append(box);
  root.append(wrap);
  resume.focus();
}
