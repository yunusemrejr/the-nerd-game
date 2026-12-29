const NAMES = { auto: 'Autosave', 'auto-previous': 'Autosave of the game before' };

/** "Landing Cove · 5 notes · 29 Dec, 14:05", from what the save says about itself. */
export function describeSave(entry, format = (time) => new Intl.DateTimeFormat(undefined, {
  day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit',
}).format(time)) {
  const parts = [entry.label];
  if (Number.isInteger(entry.notes)) parts.push(`${entry.notes} ${entry.notes === 1 ? 'note' : 'notes'}`);
  if (entry.savedAt) parts.push(format(entry.savedAt));
  return parts.join(' · ');
}

export function renderSlots(ctx) {
  const { state, cmd, btn, node, panel } = ctx;
  const save = state.screen === 'slots-save';
  const box = panel(save ? 'Save' : 'Continue');
  const list = node('div', 'slot-list');
  const entry = (slot) => state.slots.find((item) => item.slot === slot);
  const newest = state.slots.reduce((best, item) => (
    (item.savedAt || 0) > (best?.savedAt || 0) ? item : best), null) || state.slots[0];
  const autosaves = save ? [] : Object.keys(NAMES).filter(entry);
  let first = null;
  for (const slot of [...autosaves, 1, 2, 3]) {
    const found = entry(slot);
    const button = btn('', () => cmd(save ? 'save' : 'load', { slot }));
    button.className = 'slot';
    button.append(
      node('span', 'slot-name', NAMES[slot] || `Slot ${slot}`),
      node('span', 'slot-detail', found ? describeSave(found) : 'Empty'),
    );
    button.disabled = !save && !found;
    if (!save && found === newest) {
      button.classList.add('is-next');
      first = button;
    }
    first ||= button.disabled ? null : button;
    list.append(button);
  }
  box.append(list);
  if (!save && !state.slots.length) {
    box.append(node('p', null, 'Nothing saved yet. The island saves by itself whenever you learn something.'));
  }
  if (first) queueMicrotask(() => { if (first.isConnected) first.focus(); });
}
