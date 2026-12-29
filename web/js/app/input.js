// Keyboard, mouse, pointer lock, wheel and gamepad forwarded to nerd_input. No allocation per event or frame.
import { INPUT, KEY_IDS } from '../gl/abi.js';
import { pressKey } from './touch.js';

// Standard gamepad buttons that stand for a key: X interacts, Y opens the notebook, Back the quest, Start pauses.
const PAD_KEYS = { 2: ['e', 'KeyE'], 3: ['n', 'KeyN'], 8: ['q', 'KeyQ'], 9: ['Escape', 'Escape'] };

const isTyping = (el) => !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable);
// A focused button or link owns Enter and Space: the browser clicks it, the game does not see the key.
const isActivating = (el, code) => !!el && (code === 'Enter' || code === 'Space') && (el.tagName === 'BUTTON' || el.tagName === 'A');

/**
 * @param canvas the game canvas
 * @param send (kind, a, b, c) => void   thin wrapper over nerd_input
 * @param hooks {onF3(), onFirstGesture(), lockAllowed(), onLockLost()}
 */
export function attachInput(canvas, send, hooks = {}) {
  const down = new Uint8Array(32);
  const padAxes = new Float32Array(8);
  const padButtons = new Uint8Array(24);
  let padConnected = false;
  let locked = false;
  let gestured = false;
  let leaving = false; // the page itself is giving the pointer back
  let muted = false; // a panel has the keyboard: the world hears no new key
  const gesture = () => { if (!gestured) { gestured = true; hooks.onFirstGesture?.(); } };

  const releaseAll = () => {
    for (let i = 0; i < down.length; i++) down[i] = 0;
    send(INPUT.FOCUS_LOST, 0, 0, 0);
  };

  const onKeyDown = (e) => {
    const id = KEY_IDS[e.code];
    if (!id) return;
    if (isTyping(e.target) && id !== 10) return;
    if (isActivating(e.target, e.code)) return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    e.preventDefault();
    gesture();
    if (id === 12 && !e.repeat) hooks.onF3?.();
    if (muted || e.repeat || down[id]) return;
    down[id] = 1;
    send(INPUT.KEY_DOWN, id, 0, 0);
  };
  const onKeyUp = (e) => {
    const id = KEY_IDS[e.code];
    if (!id || !down[id]) return;
    down[id] = 0;
    send(INPUT.KEY_UP, id, 0, 0);
  };
  const onMouseMove = (e) => {
    if (locked) send(INPUT.MOUSE_DELTA, e.movementX, e.movementY, 0);
    else { const r = canvas.getBoundingClientRect(); send(INPUT.POINTER_ABS, e.clientX - r.left, e.clientY - r.top, 0); }
  };
  const onMouseButton = (e) => {
    const isDown = e.type === 'mousedown';
    if (isDown) { gesture(); if (e.target === canvas) document.activeElement?.blur?.(); if (e.target === canvas && !locked && e.button === 0 && hooks.lockAllowed?.() !== false) canvas.requestPointerLock?.(); }
    if (e.target === canvas || locked) send(INPUT.MOUSE_BUTTON, e.button, isDown ? 1 : 0, 0);
  };
  const onWheel = (e) => {
    if (e.target !== canvas) return;
    e.preventDefault();
    send(INPUT.WHEEL, e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY, 0, 0);
  };
  const onLockChange = () => {
    const was = locked;
    locked = document.pointerLockElement === canvas;
    if (was && !locked && !leaving && document.hasFocus()) hooks.onLockLost?.();
    leaving = false;
    send(INPUT.POINTER_LOCK, locked ? 1 : 0, 0, 0);
  };
  const onVisibility = () => { if (document.hidden) releaseAll(); };

  window.addEventListener('keydown', onKeyDown);
  window.addEventListener('keyup', onKeyUp);
  window.addEventListener('blur', releaseAll);
  document.addEventListener('visibilitychange', onVisibility);
  window.addEventListener('mousemove', onMouseMove);
  window.addEventListener('mousedown', onMouseButton);
  window.addEventListener('mouseup', onMouseButton);
  canvas.addEventListener('wheel', onWheel, { passive: false });
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());
  document.addEventListener('pointerlockchange', onLockChange);
  window.addEventListener('gamepadconnected', () => { padConnected = true; });
  window.addEventListener('gamepaddisconnected', () => { padConnected = false; });

  return {
    get locked() { return locked; },
    exitLock() { if (document.pointerLockElement) { leaving = true; document.exitPointerLock(); } },
    /** Ask for the pointer again; the browser may refuse, and the next click on the world asks as before. */
    requestLock() { try { canvas.requestPointerLock?.()?.catch?.(() => {}); } catch { /* refused */ } },
    setMuted(value) { if (value && !muted) releaseAll(); muted = value; },
    /** Poll the first gamepad once per frame; only changes are sent. */
    poll() {
      if (!padConnected) return;
      const pads = navigator.getGamepads();
      const pad = pads[0] || pads[1] || pads[2] || pads[3];
      if (!pad) return;
      const na = Math.min(pad.axes.length, padAxes.length);
      for (let i = 0; i < na; i++) {
        let v = pad.axes[i];
        if (Math.abs(v) < 0.12) v = 0;
        if (v !== padAxes[i]) { padAxes[i] = v; send(INPUT.PAD_AXIS, i, v, 0); }
      }
      const nb = Math.min(pad.buttons.length, padButtons.length);
      for (let i = 0; i < nb; i++) {
        const p = pad.buttons[i].pressed ? 1 : 0;
        if (p !== padButtons[i]) {
          padButtons[i] = p;
          send(INPUT.PAD_BUTTON, i, p, 0);
          gesture();
          if (p && PAD_KEYS[i]) pressKey(...PAD_KEYS[i]);
        }
      }
    },
  };
}
