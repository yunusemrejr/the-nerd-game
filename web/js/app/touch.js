// Touch controls: a stick appears under the left thumb, a drag anywhere else looks around, and three buttons
// do what Space, N and Escape do. The core hears the same events as from a gamepad and a mouse (docs/ABI.md).
import { INPUT, KEY_IDS } from '../gl/abi.js';
import { iconSVG } from '../ui/icons.js';

const RADIUS = 56;        // px from the middle of the stick to full speed
const DEAD = 0.12;        // share of the radius that does nothing
const RUN_AT = 0.95;      // pushed to the rim: run
const LOOK_GAIN = 1.7;    // a thumb travels less than a mouse
const STICK_SHARE = 0.45; // the left part of the screen belongs to the stick

/** Thumb offset in px to stick axes: x right, y down, length at most 1, with a dead middle. */
export function stickAxes(dx, dy, radius = RADIUS) {
  const length = Math.hypot(dx, dy) / radius;
  if (!(length > DEAD)) return { x: 0, y: 0, run: false };
  const push = Math.min(1, (length - DEAD) / (1 - DEAD));
  const scale = push / (length * radius);
  return { x: dx * scale, y: dy * scale, run: push >= RUN_AT };
}

/** Presses a key for the page and the core alike, where a real one would land: on whatever has the focus. */
export function pressKey(key, code) {
  for (const type of ['keydown', 'keyup']) {
    (document.activeElement ?? document).dispatchEvent(new KeyboardEvent(type, { key, code, bubbles: true, cancelable: true }));
  }
}

/**
 * @param canvas the game canvas
 * @param send (kind, a, b, c) => void   thin wrapper over nerd_input
 * @param hooks {onFirstGesture()}
 */
export function attachTouch(canvas, send, hooks = {}) {
  const root = document.documentElement;
  const layer = document.createElement('div');
  layer.className = 'touch-layer';
  layer.hidden = true;
  const base = document.createElement('div');
  base.className = 'touch-stick';
  const knob = document.createElement('i');
  base.append(knob);
  const pads = document.createElement('div');
  pads.className = 'touch-pads';
  layer.append(base, pads);
  canvas.after(layer); // over the world, under every panel

  let playing = false;
  let stick = null; // { id, x, y }
  let look = null;  // { id, x, y }
  let running = false;

  const setRun = (on) => {
    if (on === running) return;
    running = on;
    send(on ? INPUT.KEY_DOWN : INPUT.KEY_UP, KEY_IDS.ShiftLeft, 0, 0);
  };
  const axes = (x, y) => { send(INPUT.PAD_AXIS, 0, x, 0); send(INPUT.PAD_AXIS, 1, y, 0); };

  function endStick() {
    if (!stick) return;
    stick = null;
    base.classList.remove('in');
    axes(0, 0);
    setRun(false);
  }
  function endLook() {
    if (!look) return;
    look = null;
    send(INPUT.MOUSE_BUTTON, 0, 0, 0);
  }

  function refresh() {
    const show = playing && root.classList.contains('touch');
    if (layer.hidden === !show) return;
    layer.hidden = !show;
    if (!show) { endStick(); endLook(); }
  }

  function button(label, icon, onDown, onUp) {
    const element = document.createElement('button');
    element.type = 'button';
    element.className = 'touch-pad';
    element.setAttribute('aria-label', label);
    element.append(icon ? iconSVG(icon, { size: 24 }) : label);
    element.addEventListener('pointerdown', (event) => {
      event.preventDefault();
      element.setPointerCapture(event.pointerId);
      hooks.onFirstGesture?.();
      onDown();
    });
    for (const type of ['pointerup', 'pointercancel']) element.addEventListener(type, () => onUp?.());
    return element;
  }
  pads.append(
    button('Pause', 'pause', () => {}, () => pressKey('Escape', 'Escape')),
    button('Notebook', 'notebook', () => {}, () => pressKey('n', 'KeyN')),
    button('Jump', null, () => send(INPUT.KEY_DOWN, KEY_IDS.Space, 0, 0), () => send(INPUT.KEY_UP, KEY_IDS.Space, 0, 0)),
  );

  function down(event) {
    if (event.pointerType !== 'touch') return;
    event.preventDefault(); // no mouse events after it: they would ask for the pointer lock
    hooks.onFirstGesture?.();
    if (!root.classList.contains('touch')) { root.classList.add('touch'); refresh(); }
    if (layer.hidden) return;
    const { clientX: x, clientY: y, pointerId: id } = event;
    if (!stick && x < window.innerWidth * STICK_SHARE) {
      stick = { id, x, y };
      base.style.transform = `translate(${x}px, ${y}px)`;
      knob.style.transform = '';
      base.classList.add('in');
    } else if (!look) {
      look = { id, x, y };
      send(INPUT.MOUSE_BUTTON, 0, 1, 0);
    } else return;
    canvas.setPointerCapture(id);
  }
  function move(event) {
    const { clientX: x, clientY: y, pointerId: id } = event;
    if (stick?.id === id) {
      const push = stickAxes(x - stick.x, y - stick.y);
      axes(push.x, push.y);
      setRun(push.run);
      const reach = Math.max(1, Math.hypot(x - stick.x, y - stick.y) / RADIUS);
      knob.style.transform = `translate(${(x - stick.x) / reach}px, ${(y - stick.y) / reach}px)`;
    } else if (look?.id === id) {
      send(INPUT.MOUSE_DELTA, (x - look.x) * LOOK_GAIN, (y - look.y) * LOOK_GAIN, 0);
      look.x = x;
      look.y = y;
    }
  }
  function up(event) {
    if (stick?.id === event.pointerId) endStick();
    else if (look?.id === event.pointerId) endLook();
  }
  canvas.addEventListener('pointerdown', down);
  canvas.addEventListener('pointermove', move);
  canvas.addEventListener('pointerup', up);
  canvas.addEventListener('pointercancel', up);
  canvas.addEventListener('touchstart', (event) => event.preventDefault(), { passive: false });
  // A phone or tablet shows the controls at once; a laptop with a touch screen when it is touched.
  if (matchMedia('(hover: none) and (pointer: coarse)').matches) root.classList.add('touch');

  return {
    /** Every message to the interface passes here: it says when the world is the player's. */
    onMessage(message) {
      if (message.t === 'hud') {
        playing = message.mode === 'playing' && message.load == null;
        refresh();
      } else if (['margin', 'device', 'dialogue'].includes(message.t)) {
        // A panel covers the controls by itself; the thumbs that were down let go.
        endStick();
        endLook();
      }
    },
  };
}
