export function renderPause(ctx) {
  const { state, cmd, render, node, btn, panel, close } = ctx;
  const box = panel('Paused');
  box.classList.add('pause-panel');
  const menu = node('div', 'pause-menu');
  const resume = btn('Resume', close);
  const page = (label, screen) => btn(label, () => {
    state.back = 'pause';
    state.screen = screen;
    render();
  });
  const quit = btn(window.ipc ? 'Quit' : 'Quit to title', () => {
    // One press asks, the next one leaves.
    if (quit.dataset.sure) { cmd('quit'); return; }
    quit.dataset.sure = '1';
    quit.textContent = 'Press again to quit';
  });
  quit.addEventListener('blur', () => {
    delete quit.dataset.sure;
    quit.textContent = window.ipc ? 'Quit' : 'Quit to title';
  });
  menu.append(resume, page('Notebook', 'notebook'), page('Settings', 'settings'), page('Save', 'slots-save'), quit);
  box.append(menu);
  queueMicrotask(() => { if (resume.isConnected) resume.focus(); });
}
