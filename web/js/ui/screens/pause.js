export function renderPause(ctx) {
  const { state, cmd, render, btn, panel, close } = ctx;
  const box = panel('Paused');
  const resume = btn('Resume', close);
  queueMicrotask(() => { if (resume.isConnected) resume.focus(); });
  box.append(
    resume,
    btn('Notebook', () => {
      state.screen = 'notebook';
      render();
    }),
    btn('Settings', () => {
      state.screen = 'settings';
      render();
    }),
    btn('Save', () => {
      state.screen = 'slots-save';
      render();
    }),
    btn('Quit', () => cmd('quit')),
  );
}
