import { clampBubble, createTypewriter, prefersReducedMotion } from '../hud-logic.js';

const MAX_VISIBLE_LINES = 3;
const MAX_CHOICES = 4;

/**
 * The dialogue strip and the speech bubble, built once. A `dialogue` message
 * with lines opens (or continues) a conversation; empty lines close it.
 * `lines` are the NPC's words, `choices` are what the player can answer.
 */
export function createDialogue(ctx) {
  const { state, cmd, node } = ctx;

  const el = node('div', 'dialogue');

  const strip = node('section', 'paper cut-corner dialogue-strip');
  strip.hidden = true;
  strip.setAttribute('role', 'dialog');
  strip.setAttribute('aria-modal', 'false');
  const speaker = node('p', 'speaker');
  const speakerName = node('span', 'speaker-name');
  const speakerRole = node('span', 'speaker-role');
  speaker.append(speakerName, speakerRole);
  const log = node('div', 'dialogue-log');
  log.setAttribute('aria-hidden', 'true');
  const spoken = node('p', 'sr-only');
  spoken.setAttribute('aria-live', 'polite');
  const choiceList = node('ol', 'choices');
  strip.append(speaker, log, spoken, choiceList);

  const bubble = node('div', 'bubble');
  bubble.hidden = true;
  bubble.setAttribute('aria-hidden', 'true');
  const bubbleBody = node('p', 'paper cut-corner bubble-body');
  // The ghost holds the whole line so the bubble keeps its size while typing.
  const bubbleGhost = node('span', 'bubble-ghost');
  const bubbleTyped = node('span', 'bubble-typed');
  bubbleBody.append(bubbleGhost, bubbleTyped);
  const tail = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  tail.setAttribute('class', 'bubble-tail');
  tail.setAttribute('width', '18');
  tail.setAttribute('height', '12');
  tail.setAttribute('viewBox', '0 0 18 12');
  const tailPath = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  tailPath.setAttribute('d', 'M1 0 L9 10 L17 0');
  tail.append(tailPath);
  bubble.append(bubbleBody, tail);
  el.append(bubble, strip);

  let history = [];
  let rows = [];
  let writer = null;
  let currentLines = [];
  let frame = 0;
  let lastFrameAt = 0;
  let openNpc = null;
  let size = { width: 0, height: 0 };
  let placed = { left: NaN, top: NaN, placement: '' };

  function stopTyping() {
    cancelAnimationFrame(frame);
    frame = 0;
  }

  function paint() {
    const { shown, typingIndex } = writer.view();
    const all = [...history, ...shown];
    const visible = all.slice(-MAX_VISIBLE_LINES);
    // New rows are created only when a line starts; typing changes one text node.
    while (rows.length < visible.length) {
      const row = node('p', 'dialogue-line');
      const text = document.createTextNode('');
      row.append(text);
      row.textNode = text;
      log.append(row);
      rows.push(row);
      requestAnimationFrame(() => row.classList.add('in'));
    }
    while (rows.length > visible.length) {
      rows.pop().remove();
    }
    visible.forEach((line, index) => {
      if (rows[index].textNode.data !== line) {
        rows[index].textNode.data = line;
      }
      const isLast = index === visible.length - 1;
      rows[index].classList.toggle('old', !isLast);
      rows[index].classList.toggle('typing', isLast && typingIndex !== -1);
    });
    const full = currentLines[shown.length - 1] ?? '';
    if (bubbleGhost.textContent !== full) {
      bubbleGhost.textContent = full;
      measureBubble();
    }
    bubbleTyped.textContent = shown[shown.length - 1] ?? '';
  }

  function step(now) {
    frame = 0;
    writer.tick(now - lastFrameAt);
    lastFrameAt = now;
    paint();
    if (!writer.finished) {
      frame = requestAnimationFrame(step);
    }
  }

  function startTyping(lines) {
    stopTyping();
    currentLines = lines;
    writer = createTypewriter(lines);
    if (prefersReducedMotion(state.settings)) {
      writer.skip();
      paint();
      return;
    }
    lastFrameAt = performance.now();
    paint();
    frame = requestAnimationFrame(step);
  }

  function skip() {
    if (!writer || writer.finished) {
      return false;
    }
    stopTyping();
    writer.skip();
    paint();
    return true;
  }

  function renderChoices(choices) {
    choiceList.replaceChildren();
    choices.slice(0, MAX_CHOICES).forEach((choice, index) => {
      const item = node('li');
      const button = node('button', 'choice');
      button.type = 'button';
      button.append(node('kbd', 'keycap', String(index + 1)), node('span', null, choice));
      button.addEventListener('click', () => cmd('choose', { index }));
      item.append(button);
      choiceList.append(item);
    });
  }

  function close() {
    stopTyping();
    writer = null;
    history = [];
    rows = [];
    log.replaceChildren();
    spoken.textContent = '';
    openNpc = null;
    strip.hidden = true;
    bubble.hidden = true;
    placed = { left: NaN, top: NaN, placement: '' };
  }

  function set(message) {
    const lines = Array.isArray(message?.lines) ? message.lines.map(String) : [];
    if (lines.length === 0) {
      close();
      return;
    }
    // Same speaker, next beat: what was said stays above as history.
    if (openNpc === message.npc && writer) {
      history = [...history, ...writer.view().shown].slice(-MAX_VISIBLE_LINES);
    } else {
      history = [];
      log.replaceChildren();
      rows = [];
    }
    openNpc = message.npc;
    speakerName.textContent = message.name || '';
    speakerRole.textContent = message.role || '';
    strip.setAttribute(
      'aria-label',
      message.name ? `Conversation with ${message.name}` : 'Conversation',
    );
    spoken.textContent = lines.join(' ');
    renderChoices(Array.isArray(message.choices) ? message.choices : []);
    strip.hidden = false;
    startTyping(lines);
    placeBubble();
  }

  function measureBubble() {
    if (bubble.hidden) {
      return;
    }
    size = { width: bubble.offsetWidth, height: bubble.offsetHeight };
    placed = { left: NaN, top: NaN, placement: '' };
    placeBubble();
  }

  // Called with every projected label batch (once per frame): reads no layout,
  // writes only when the bubble has moved.
  function placeBubble() {
    if (!writer || openNpc == null) {
      return;
    }
    const labels = state.labels || [];
    const label = labels.find((entry) => entry.id === openNpc && entry.kind === 2)
      || labels.find((entry) => entry.id === openNpc && entry.kind === 1);
    if (!label) {
      bubble.hidden = true;
      return;
    }
    if (bubble.hidden) {
      bubble.hidden = false;
      size = { width: bubble.offsetWidth, height: bubble.offsetHeight };
    }
    const spot = clampBubble({
      anchorX: label.x,
      anchorY: label.y,
      width: size.width,
      height: size.height,
      viewWidth: ctx.root.clientWidth,
      viewHeight: ctx.root.clientHeight,
      topSafe: 72,
      bottomSafe: strip.offsetHeight + 24,
    });
    if (Math.abs(spot.left - placed.left) < 0.5 && Math.abs(spot.top - placed.top) < 0.5
      && spot.placement === placed.placement) {
      return;
    }
    placed = spot;
    bubble.style.transform = `translate(${spot.left}px, ${spot.top}px)`;
    bubble.style.setProperty('--tail-x', `${spot.tailX}px`);
    bubble.dataset.placement = spot.placement;
  }

  // Returns true when the key was used by the dialogue.
  function handleKey(event) {
    if (strip.hidden || event.ctrlKey || event.metaKey || event.altKey) {
      return false;
    }
    if (['Escape', 'F3', 'Shift', 'Control', 'Alt', 'Meta', 'Tab'].includes(event.key)) {
      return false;
    }
    if (skip()) {
      return true;
    }
    if (/^[1-4]$/.test(event.key)) {
      const index = Number(event.key) - 1;
      if (index < choiceList.children.length) {
        cmd('choose', { index });
      }
      return true;
    }
    return false;
  }

  strip.addEventListener('click', (event) => {
    if (!event.target.closest('button')) {
      skip();
    }
  });

  return {
    el,
    set,
    placeBubble,
    handleKey,
    get open() {
      return !strip.hidden;
    },
  };
}
