import { hasGlyph, textSVG } from '../glyphs.js';
import { createWorldTags } from '../world-tags.js';
import {
  bearing,
  compassOffset,
  compassPin,
  distanceText,
  headingDegrees,
  isHeadingJump,
  prefersReducedMotion,
  projectPoi,
  windName,
} from '../hud-logic.js';

const SVG_NS = 'http://www.w3.org/2000/svg';
const PX_PER_DEGREE = 3;
const TRACK_HEIGHT = 30;
const ZONE_VISIBLE_MS = 3000;
const CONTROLS_VISIBLE_MS = 60000;
const TOAST_VISIBLE_MS = 4000;
const EUREKA_VISIBLE_MS = 12000;
const PIN_INSET = 14;
const MAX_TOASTS = 4;
const DIAL_PX = 136;
const KEY_HINTS = [
  ['W A S D', 'Move'],
  ['E', 'Interact'],
  ['N', 'Notebook'],
  ['Q', 'Quest'],
  ['Esc', 'Pause'],
];

function svgNode(tag, attributes = {}) {
  const element = document.createElementNS(SVG_NS, tag);
  for (const [name, value] of Object.entries(attributes)) {
    element.setAttribute(name, String(value));
  }
  return element;
}

function keycap(node, label) {
  return node('kbd', 'keycap', label);
}

// The compass is one wide SVG strip of three 360 degree cycles. Only its
// transform changes while the player turns.
function buildCompassTrack() {
  const width = 360 * 3 * PX_PER_DEGREE;
  const svg = svgNode('svg', {
    class: 'compass-track',
    width,
    height: TRACK_HEIGHT,
    viewBox: `0 0 ${width} ${TRACK_HEIGHT}`,
    'aria-hidden': 'true',
  });
  let ticks = '';
  for (let degree = 0; degree < 1080; degree += 5) {
    const x = degree * PX_PER_DEGREE;
    const length = degree % 30 === 0 ? 10 : degree % 10 === 0 ? 7 : 4;
    ticks += `M${x} ${TRACK_HEIGHT - 1}v${-length}`;
  }
  svg.append(svgNode('path', { class: 'compass-ticks', d: ticks }));
  const names = { 0: 'N', 90: 'E', 180: 'S', 270: 'W' };
  for (let degree = 0; degree < 1080; degree += 30) {
    const base = degree % 360;
    const text = svgNode('text', {
      class: names[base] ? 'compass-cardinal' : 'compass-degree',
      x: degree * PX_PER_DEGREE,
      y: 14,
      'text-anchor': 'middle',
    });
    text.textContent = names[base] || String(base);
    if (base === 0) {
      text.classList.add('compass-north');
    }
    svg.append(text);
  }
  return svg;
}

// Ring map: one canvas, redrawn only when a map message arrives.
function drawMap(canvas, map, headingRadians) {
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  const size = canvas.clientWidth || DIAL_PX;
  const pixels = Math.round(size * dpr);
  if (canvas.width !== pixels) {
    canvas.width = pixels;
    canvas.height = pixels;
  }
  const context = canvas.getContext('2d');
  context.setTransform(dpr, 0, 0, dpr, 0, 0);
  context.clearRect(0, 0, size, size);
  const center = size / 2;
  const rim = center - 3;
  const css = getComputedStyle(canvas);
  const ink = css.getPropertyValue('--ink').trim() || '#0F1B3D';
  const grid = css.getPropertyValue('--grid').trim() || '#B8C7E0';
  const blue = css.getPropertyValue('--blue').trim() || '#2457E6';
  const red = css.getPropertyValue('--red').trim() || '#F0412D';
  const yellow = css.getPropertyValue('--yellow').trim() || '#FFD23F';

  context.save();
  context.beginPath();
  context.arc(center, center, rim, 0, Math.PI * 2);
  context.clip();
  context.strokeStyle = grid;
  context.lineWidth = 1;
  context.beginPath();
  for (let offset = center % 8; offset < size; offset += 8) {
    context.moveTo(offset + 0.5, 0);
    context.lineTo(offset + 0.5, size);
    context.moveTo(0, offset + 0.5);
    context.lineTo(size, offset + 0.5);
  }
  context.stroke();
  context.restore();

  context.strokeStyle = ink;
  context.lineWidth = 1;
  context.setLineDash([2, 4]);
  context.beginPath();
  context.arc(center, center, rim / 2, 0, Math.PI * 2);
  context.stroke();
  context.setLineDash([]);

  for (const poi of map?.pois || []) {
    const spot = projectPoi(poi, map.player, map.radius, rim - 6);
    drawPoi(context, poi.kind, center + spot.x, center + spot.y, spot.rim, { ink, blue, yellow });
  }

  // North mark on the rim, then the player arrow turned to the heading.
  context.fillStyle = ink;
  context.beginPath();
  context.moveTo(center, 1);
  context.lineTo(center - 4, 9);
  context.lineTo(center + 4, 9);
  context.closePath();
  context.fill();

  context.save();
  context.translate(center, center);
  context.rotate(Number(headingRadians) || 0);
  context.fillStyle = red;
  context.strokeStyle = ink;
  context.lineWidth = 1.5;
  context.beginPath();
  context.moveTo(0, -9);
  context.lineTo(6, 7);
  context.lineTo(0, 3);
  context.lineTo(-6, 7);
  context.closePath();
  context.fill();
  context.stroke();
  context.restore();
}

// Shapes differ as well as colours: quest diamond, person square, place ring,
// creature triangle.
function drawPoi(context, kind, x, y, onRim, colors) {
  context.lineWidth = 1.5;
  context.strokeStyle = colors.ink;
  context.fillStyle = kind === 'quest' ? colors.yellow : colors.blue;
  const radius = onRim ? 3 : 4.5;
  context.beginPath();
  if (kind === 'quest') {
    context.moveTo(x, y - radius - 1);
    context.lineTo(x + radius + 1, y);
    context.lineTo(x, y + radius + 1);
    context.lineTo(x - radius - 1, y);
    context.closePath();
  } else if (kind === 'creature') {
    context.moveTo(x, y - radius);
    context.lineTo(x + radius, y + radius * 0.8);
    context.lineTo(x - radius, y + radius * 0.8);
    context.closePath();
  } else if (kind === 'poi') {
    context.arc(x, y, radius, 0, Math.PI * 2);
  } else {
    context.rect(x - radius * 0.8, y - radius * 0.8, radius * 1.6, radius * 1.6);
  }
  context.fill();
  context.stroke();
}

/**
 * Builds the HUD once. Messages only change text nodes, attributes, one
 * transform and the map canvas. `el` is re-attached by the router; `toastEl`
 * sits above every screen.
 */
export function createHud(ctx) {
  const { state, node, cmd } = ctx;
  const timers = {};
  let heading = 0;
  let view = 0;
  let compassWidth = 0;
  let compassOn = false;
  let questOpen = !matchMedia('(max-width: 600px)').matches;
  let controlsShownAt = 0;
  let suppressed = false;
  let zoneName = null;
  let questKey = '';
  let lastMap = null;

  const el = node('div', 'hud');
  el.setAttribute('aria-label', 'Heads-up display');

  const compass = node('div', 'paper cut-corner compass');
  compass.setAttribute('role', 'img');
  const strip = node('div', 'compass-strip');
  const track = buildCompassTrack();
  strip.append(track);
  const caret = node('span', 'compass-caret');
  caret.setAttribute('aria-hidden', 'true');
  const degreeText = node('span', 'compass-degrees', '0°');
  const pin = node('span', 'compass-pin');
  pin.hidden = true;
  compass.append(strip, caret, degreeText, pin);

  const zone = node('div', 'paper cut-corner zone');
  zone.setAttribute('role', 'status');
  zone.hidden = true;

  const quest = node('section', 'paper cut-corner quest');
  quest.hidden = true;
  const questHead = node('button', 'quest-head');
  questHead.type = 'button';
  const questTitle = node('span', 'quest-title');
  const questStepNow = node('span', 'quest-now');
  const questKeyCap = keycap(node, 'Q');
  questHead.append(node('span', 'eyebrow', 'Field notes'), questTitle, questStepNow, questKeyCap);
  const questSteps = node('ol', 'quest-steps');
  const questAway = node('p', 'quest-away');
  questAway.hidden = true;
  quest.append(questHead, questSteps, questAway);
  questHead.addEventListener('click', () => toggleQuest());

  const mapWrap = node('div', 'map');
  mapWrap.hidden = true;
  const canvas = node('canvas', 'map-canvas');
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Map of your surroundings, north up');
  mapWrap.append(canvas);

  const stats = node('div', 'paper cut-corner stats');
  stats.hidden = true;

  const prompt = node('button', 'paper cut-corner prompt');
  prompt.type = 'button';
  prompt.hidden = true;
  const promptVerb = node('span', 'prompt-verb');
  const promptLabel = node('span', 'prompt-label');
  prompt.append(keycap(node, 'E'), promptVerb, promptLabel);
  prompt.addEventListener('click', () => {
    if (state.prompt?.id != null) {
      cmd('interact', { id: state.prompt.id });
    }
  });

  const controls = node('div', 'paper cut-corner controls');
  controls.hidden = true;
  for (const [keys, verb] of KEY_HINTS) {
    const item = node('span', 'controls-item');
    item.append(keycap(node, keys), node('span', null, verb));
    controls.append(item);
  }

  const toastEl = node('div', 'toasts');
  toastEl.setAttribute('role', 'status');
  toastEl.setAttribute('aria-live', 'polite');

  const tags = createWorldTags(ctx);
  const eureka = node('aside', 'paper cut-corner eureka');
  eureka.hidden = true;
  eureka.setAttribute('role', 'status');

  el.append(tags.el, compass, zone, quest, mapWrap, stats, prompt, controls, eureka);

  function setQuestOpen(open) {
    questOpen = open;
    quest.classList.toggle('collapsed', !open);
    questHead.setAttribute('aria-expanded', String(open));
  }

  function toggleQuest() {
    setQuestOpen(!questOpen);
  }

  function showZone(name) {
    zone.replaceChildren();
    const text = String(name);
    const printable = Array.from(text.toUpperCase()).every((c) => c === ' ' || hasGlyph(c));
    if (printable) {
      const size = matchMedia('(max-width: 600px)').matches ? 28 : 36;
      zone.append(textSVG(text, {
        size,
        drawOn: true,
        duration: 700,
        reducedMotion: prefersReducedMotion(state.settings),
      }));
    } else {
      zone.append(node('span', 'zone-plain', text));
    }
    zone.hidden = false;
    zone.classList.remove('leaving');
    // Two frames so the entrance transition runs from its start state.
    zone.classList.remove('in');
    void zone.offsetWidth;
    zone.classList.add('in');
    clearTimeout(timers.zone);
    timers.zone = setTimeout(() => {
      zone.classList.remove('in');
      zone.classList.add('leaving');
    }, ZONE_VISIBLE_MS);
  }

  function setHud(message) {
    const previous = view;
    heading = Number(message.heading) || 0;
    // The compass shows where you look, the arrow on the map which way you face.
    view = Number.isFinite(message.view) ? message.view : heading;
    const turn = headingDegrees(view);
    const unchanged = compassOn && degreeText.dataset.deg === String(turn);
    if (!unchanged) {
      compass.classList.toggle('jump', isHeadingJump(previous, view));
      track.style.transform = `translateX(${-compassOffset(view, PX_PER_DEGREE)}px)`;
      degreeText.textContent = `${turn}°`;
      degreeText.dataset.deg = String(turn);
      compass.setAttribute('aria-label', `Looking ${windName(view)}, ${turn} degrees`);
      compassOn = true;
    }
    // The width is only known once the HUD is on the page.
    if (!unchanged || !compassWidth) placePin();
    if (message.zone && message.zone !== zoneName) {
      zoneName = message.zone;
      showZone(zoneName);
    }
    if (!stats.hidden) {
      const fps = Number(message.fps || 0).toFixed(0);
      const frameMs = Number(message.frame_ms || 0).toFixed(1);
      stats.textContent = `${fps} FPS · ${frameMs} ms`;
    }
    if (!controlsShownAt) {
      controlsShownAt = Date.now();
    }
    sync();
  }

  function setQuest(message) {
    const steps = Array.isArray(message?.steps) ? message.steps : [];
    if (!message?.title || steps.length === 0) {
      quest.hidden = true;
      return;
    }
    const key = JSON.stringify([message.title, steps, message.current]);
    if (key === questKey) {
      return;
    }
    questKey = key;
    quest.hidden = false;
    questTitle.textContent = message.title;
    questStepNow.textContent = steps[message.current] ?? '';
    questSteps.replaceChildren();
    steps.forEach((step, index) => {
      const item = node('li', null, step);
      if (index < message.current) {
        item.className = 'done';
      } else if (index === message.current) {
        item.className = 'now';
        item.setAttribute('aria-current', 'step');
      }
      questSteps.append(item);
    });
    setQuestOpen(questOpen);
  }

  // The quest as the map last placed it: direction and distance from the player.
  function questFix() {
    const target = lastMap?.pois?.find((poi) => poi.kind === 'quest');
    if (!target || !Array.isArray(lastMap.player)) return null;
    const to = [Number(target.x), Number(target.z)];
    const from = lastMap.player.map(Number);
    return { angle: bearing(from, to), away: Math.hypot(to[0] - from[0], to[1] - from[1]) };
  }

  function placePin() {
    const fix = questFix();
    pin.hidden = !fix;
    if (!fix) return;
    compassWidth ||= compass.clientWidth;
    const spot = compassPin(view, fix.angle, PX_PER_DEGREE, compassWidth / 2 - PIN_INSET);
    pin.dataset.side = spot.side;
    pin.style.transform = `translateX(${spot.x}px)`;
  }

  function setMap(message) {
    lastMap = message;
    mapWrap.hidden = false;
    drawMap(canvas, message, heading);
    placePin();
    const fix = questFix();
    questAway.hidden = !fix;
    if (fix) {
      const text = fix.away < 3 ? 'Right here' : `${distanceText(fix.away)} ${windName(fix.angle)}`;
      if (questAway.textContent !== text) questAway.textContent = text;
    }
  }

  /** A note was just unlocked: show the idea itself for a while, with the way to the whole card. */
  function showEureka(card) {
    clearTimeout(timers.eureka);
    const open = node('button', 'eureka-open');
    open.type = 'button';
    open.append(keycap(node, 'N'), node('span', null, 'Read the note'));
    open.addEventListener('click', () => ctx.openNotebook());
    const idea = String(card.intuition || '').replace(/\{\{\s*m:\s*([\s\S]*?)\s*\}\}/g, '$1');
    eureka.replaceChildren(
      node('p', 'eyebrow', 'Eureka'),
      node('h2', 'eureka-title', card.title || ''),
      node('p', 'eureka-idea', idea),
      open,
    );
    eureka.hidden = false;
    eureka.classList.remove('in');
    void eureka.offsetWidth;
    eureka.classList.add('in');
    timers.eureka = setTimeout(hideEureka, EUREKA_VISIBLE_MS);
  }

  function hideEureka() {
    clearTimeout(timers.eureka);
    eureka.classList.remove('in');
    timers.eureka = setTimeout(() => { eureka.hidden = true; }, 260);
  }

  function setPrompt(message) {
    if (message?.id == null) {
      prompt.hidden = true;
      return;
    }
    promptVerb.textContent = message.verb || 'Interact';
    promptLabel.textContent = message.label || '';
    const spoken = `${message.verb || 'Interact'} ${message.label || ''}`.trim();
    prompt.setAttribute('aria-label', spoken);
    prompt.hidden = false;
  }

  function setStats(on) {
    stats.hidden = !on;
    if (on && state.hud) {
      const fps = Number(state.hud.fps || 0).toFixed(0);
      const frameMs = Number(state.hud.frame_ms || 0).toFixed(1);
      stats.textContent = `${fps} FPS · ${frameMs} ms`;
    }
  }

  // Shows the key hint for the first minute of play, and not over a dialogue,
  // the Margin or a menu.
  function sync() {
    const live = controlsShownAt && Date.now() - controlsShownAt < CONTROLS_VISIBLE_MS;
    controls.hidden = !live || suppressed;
    clearTimeout(timers.controls);
    if (live) {
      timers.controls = setTimeout(sync, CONTROLS_VISIBLE_MS - (Date.now() - controlsShownAt) + 50);
    }
  }

  function setSuppressed(value) {
    suppressed = value;
    sync();
  }

  function toast(text) {
    const item = node('div', 'paper cut-corner toast', text);
    toastEl.append(item);
    while (toastEl.children.length > MAX_TOASTS) {
      toastEl.firstChild.remove();
    }
    requestAnimationFrame(() => item.classList.add('in'));
    setTimeout(() => {
      item.classList.remove('in');
      setTimeout(() => item.remove(), 260);
    }, TOAST_VISIBLE_MS);
  }

  function redrawMap() {
    compassWidth = 0;
    placePin();
    if (lastMap) {
      drawMap(canvas, lastMap, heading);
    }
  }
  addEventListener('resize', redrawMap);

  setQuestOpen(questOpen);
  return {
    el,
    toastEl,
    setHud,
    setQuest,
    setMap,
    setPrompt,
    setStats,
    setSuppressed,
    toggleQuest,
    toast,
    showEureka,
    hideEureka,
    setLabels: tags.set,
    redrawMap,
  };
}
