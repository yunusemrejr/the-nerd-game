import { distanceText } from './hud-logic.js';

// Label kinds of docs/ABI.md shown as small tags in the world.
const PERSON = 1;
const QUEST = 4;
const CREATURE = 5;
const CLASS = { [PERSON]: 'tag-person', [QUEST]: 'tag-quest', [CREATURE]: 'tag-creature' };
const MARGIN = 10;
const TOP_SAFE = 96;

/**
 * Names over heads and the marker over the quest. One element for each label
 * id; a frame writes text only when it changed and moves a tag only when its
 * anchor did, and reads the size only after a text change.
 */
export function createWorldTags(ctx) {
  const { node } = ctx;
  const el = node('div', 'world-tags');
  el.setAttribute('aria-hidden', 'true'); // the quest card and the prompt say the same in words
  const tags = new Map();
  let frame = 0;

  function create(label) {
    const tag = {
      el: node('p', `world-tag ${CLASS[label.kind]}`), text: node('span'), away: node('b'),
      name: null, distance: null, width: 0, height: 0, x: NaN, y: NaN, seen: 0,
    };
    if (label.kind === QUEST) tag.el.append(node('i', 'tag-diamond'), tag.text, tag.away);
    else tag.el.append(tag.text);
    el.append(tag.el);
    tags.set(label.id, tag);
    return tag;
  }

  function set(labels) {
    frame += 1;
    const view = { width: ctx.root.clientWidth, height: ctx.root.clientHeight };
    // Whoever is talking has a bubble with their words; the name is on the dialogue strip.
    const talking = ctx.dialogue?.open;
    for (const label of labels) {
      if (!CLASS[label.kind] || !label.text || (talking && label.kind !== QUEST)) continue;
      const tag = tags.get(label.id) || create(label);
      tag.seen = frame;
      const distance = label.kind === QUEST ? distanceText(label.aux) : '';
      if (tag.name !== label.text || tag.distance !== distance) {
        tag.name = label.text;
        tag.distance = distance;
        tag.text.textContent = label.text;
        tag.away.textContent = distance;
        tag.width = tag.el.offsetWidth;
        tag.height = tag.el.offsetHeight;
        tag.x = NaN;
      }
      const x = Math.min(view.width - tag.width - MARGIN, Math.max(MARGIN, label.x - tag.width / 2));
      const y = Math.min(view.height - tag.height - MARGIN, Math.max(TOP_SAFE, label.y - tag.height));
      if (Math.abs(x - tag.x) < 0.5 && Math.abs(y - tag.y) < 0.5) continue;
      tag.x = x;
      tag.y = y;
      tag.el.style.transform = `translate(${x}px, ${y}px)`;
    }
    for (const [id, tag] of tags) {
      if (tag.seen === frame) continue;
      tag.el.remove();
      tags.delete(id);
    }
  }

  return { el, set };
}
