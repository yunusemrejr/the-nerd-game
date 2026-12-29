import { textSVG } from '../glyphs.js';
import { prefersReducedMotion } from '../hud-logic.js';

const TITLE_LINES = ['The Nerd', 'Game'];

// A parabola drawn in red pen: the first thing the Margin teaches.
const PEN_CURVE = 'M4 60 Q 78 -26 152 60';

function titleHeading(ctx, size, reducedMotion) {
  const { node } = ctx;
  const heading = node('h1', 'title-name');
  heading.setAttribute('aria-label', TITLE_LINES.join(' '));
  TITLE_LINES.forEach((line, index) => {
    const row = node('span', 'title-row');
    row.setAttribute('aria-hidden', 'true');
    row.append(textSVG(line, {
      size,
      drawOn: !reducedMotion,
      duration: index === 0 ? 1100 : 900,
      reducedMotion,
      decorative: true,
    }));
    if (index === 1) {
      row.append(penCurve(reducedMotion));
    }
    heading.append(row);
  });
  return heading;
}

function penCurve(reducedMotion) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('class', 'title-curve');
  svg.setAttribute('viewBox', '0 0 156 64');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', PEN_CURVE);
  path.setAttribute('pathLength', '1');
  if (!reducedMotion) {
    path.setAttribute('class', 'draw');
  }
  const vertex = document.createElementNS(ns, 'circle');
  vertex.setAttribute('class', reducedMotion ? 'vertex shown' : 'vertex');
  vertex.setAttribute('cx', '78');
  vertex.setAttribute('cy', '17');
  vertex.setAttribute('r', '4.5');
  svg.append(path, vertex);
  return svg;
}

export function renderTitle(ctx) {
  const { root, state, render, node, cmd } = ctx;
  const reducedMotion = prefersReducedMotion(state.settings);
  const compact = matchMedia('(max-width: 600px)').matches;
  const short = matchMedia('(max-height: 640px)').matches;

  const view = node('section', 'screen title-screen');
  const card = node('div', 'paper cut-corner title-card');
  card.append(titleHeading(ctx, compact ? 56 : short ? 72 : 112, reducedMotion));

  const nav = node('nav', 'title-menu');
  nav.setAttribute('aria-label', 'Main menu');
  const menuButton = (label, onClick) => {
    const button = node('button', null, label);
    button.type = 'button';
    button.addEventListener('click', onClick);
    return button;
  };
  const play = menuButton('Play', () => ctx.startGame());
  const items = [
    play,
    menuButton('Continue', () => {
      state.screen = 'slots-load';
      render();
    }),
    menuButton('Settings', () => {
      state.screen = 'settings';
      render();
    }),
  ];
  // A browser tab cannot close itself; only the native window can quit.
  if (window.ipc) items.push(menuButton('Quit', () => cmd('quit')));
  nav.append(...items);
  const side = node('div', 'title-side');
  side.append(nav);
  const version = window.__NERD_VERSION__ || '';
  if (version) {
    side.append(node('p', 'title-version', String(version)));
  }
  card.append(side);
  view.append(card);
  root.append(view);
  play.focus({ preventScroll: true });

  // Arrow keys walk the menu; Enter and Space on a button use the button.
  ctx.titleKeys?.abort();
  ctx.titleKeys = new AbortController();
  document.addEventListener('keydown', (event) => {
    if (!view.isConnected) {
      return;
    }
    const forward = ['ArrowDown', 'ArrowRight'].includes(event.key);
    const backward = ['ArrowUp', 'ArrowLeft'].includes(event.key);
    if (!forward && !backward) {
      return;
    }
    event.preventDefault();
    const at = items.indexOf(document.activeElement);
    const next = at === -1 ? 0 : (at + (forward ? 1 : items.length - 1)) % items.length;
    items[next].focus();
  }, { signal: ctx.titleKeys.signal });
}
