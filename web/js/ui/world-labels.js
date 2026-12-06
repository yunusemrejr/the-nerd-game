import { chipOpacity, clampBubble, prefersReducedMotion } from './hud-logic.js';

/**
 * Ambient speech chips: short spoken lines the core anchors above a speaker
 * (docs/ABI.md, label kind 6). Each label becomes a white paper chip; `aux`
 * is its display strength in 0..1. A chip fades in and out over a fraction of a
 * second, and snaps when reduced motion is on.
 *
 * Labels arrive once per rendered frame. This module reads no layout on a
 * frame that changed nothing: text is written only when it differs, size is
 * measured only on creation and text change, and the transform only moves
 * when the anchor did.
 */
export const SPEECH_CHIP_KIND = 6;

const FADE_MS = 600;
const MAX_CHIPS = 12;

export function createSpeechChips(ctx) {
  const { node } = ctx;
  const el = node('div', 'speech-chips');
  el.setAttribute('aria-hidden', 'true');
  const chips = new Map();

  function drop(record) {
    if (record.removeTimer) {
      clearTimeout(record.removeTimer);
      record.removeTimer = 0;
    }
    record.el.remove();
    chips.delete(record.id);
  }

  function hide(record, reduced) {
    record.opacity = 0;
    record.el.style.opacity = '0';
    if (reduced) {
      drop(record);
      return;
    }
    record.leaving = true;
    record.removeTimer = setTimeout(() => drop(record), FADE_MS);
  }

  function show(record, label) {
    const chip = record.el;
    if (record.leaving) {
      record.leaving = false;
      clearTimeout(record.removeTimer);
      record.removeTimer = 0;
    }
    if (record.text !== label.text) {
      record.text = label.text;
      chip.textContent = label.text;
    }
    if (chip.hidden) {
      chip.hidden = false;
    }
    const value = chipOpacity(label.aux);
    if (record.opacity !== value) {
      record.opacity = value;
      chip.style.opacity = String(value);
    }
  }

  function place(record, label) {
    // Read the size of the live chip: a chip that just wrapped at a narrow
    // width must clamp against its real footprint, not an earlier estimate.
    const width = record.el.offsetWidth;
    const height = record.el.offsetHeight;
    const spot = clampBubble({
      anchorX: label.x,
      anchorY: label.y,
      width,
      height,
      viewWidth: ctx.root.clientWidth,
      viewHeight: ctx.root.clientHeight,
      margin: 6,
      gap: 10,
      // Clear of the quest card, compass strip and minimap on top, and the controls pill below.
      topSafe: 118,
      bottomSafe: 64,
    });
    if (Math.abs(spot.left - record.left) < 0.5 && Math.abs(spot.top - record.top) < 0.5) {
      return;
    }
    record.left = spot.left;
    record.top = spot.top;
    record.el.style.transform = `translate(${spot.left}px, ${spot.top}px)`;
  }

  /** Replace the visible chips with the kind-6 labels of a projected batch. */
  function set(labels) {
    const reduced = prefersReducedMotion(ctx.state.settings);
    const speech = [];
    for (const label of labels || []) {
      if (label.kind === SPEECH_CHIP_KIND && label.text && speech.length < MAX_CHIPS) {
        speech.push(label);
      }
    }
    const alive = new Set();
    for (const label of speech) {
      alive.add(label.id);
      let record = chips.get(label.id);
      if (!record) {
        record = {
          id: label.id,
          el: node('p', 'paper cut-corner speech-chip'),
          text: null,
          left: NaN,
          top: NaN,
          opacity: null,
          leaving: false,
          removeTimer: 0,
        };
        record.el.hidden = true;
        el.append(record.el);
        chips.set(label.id, record);
      }
      show(record, label);
      place(record, label);
    }
    for (const record of chips.values()) {
      if (record && !alive.has(record.id) && !record.leaving) {
        hide(record, reduced);
      }
    }
  }

  /** Remove every chip at once (the game left the HUD). */
  function clear() {
    for (const record of chips.values()) {
      if (record) {
        drop(record);
      }
    }
    chips.clear();
  }

  return { el, set, clear };
}
