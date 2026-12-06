export function renderSlots(ctx) {
  const { state, cmd, btn, panel } = ctx;
  const save = state.screen === 'slots-save';
  const box = panel(save ? 'Save' : 'Continue');
  for (let i = 1; i <= 3; i++) {
    const found = state.slots.find((slot) => slot.slot === i);
    const button = btn(
      `Slot ${i} · ${found?.label || 'Empty'}`,
      () => cmd(save ? 'save' : 'load', { slot: i }),
    );
    if (i === 1) queueMicrotask(() => { if (button.isConnected) button.focus(); });
    box.append(button);
  }
}
