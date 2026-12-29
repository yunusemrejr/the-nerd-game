// Sounds of the interface. The synthesiser has had them all along (docs/ABI.md, audio kinds 5 and 8);
// this decides when each one is due. Screens call `ink`; everything else is heard from outside, so no
// screen has to think about sound.

const UI = 5;
const INK = 8;
const TAP = 0;
const CONFIRM = 1;
const BACK = 2;
const PAGE_OPEN = 3;
const PAGE_CLOSE = 4;
const CHIME = 5;
const FULL_SPEED = 1.6; // px per ms at which the pen sounds fastest

let play = () => {};

/** Pen on paper: `speed` in px per ms, and nothing at all when the pen lifts. */
export function ink(speed) {
  play(INK, 0.7, Math.min(1, Math.max(0, speed) / FULL_SPEED));
}
export function liftPen() { play(INK, 0, 0); }

/** Which sound a change in the messages deserves, or -1. Pure, for tests. */
export function soundFor(message, memory) {
  if (message.t === 'quest') {
    const title = message.steps?.length ? String(message.title ?? '') : '';
    const fresh = title && title !== memory.quest;
    memory.quest = title;
    return fresh ? CHIME : -1;
  }
  if (message.t === 'margin') {
    const verdict = message.open && message.result ? (message.result.solved ? 'solved' : 'missed') : '';
    const fresh = verdict && verdict !== memory.verdict;
    memory.verdict = verdict;
    return fresh ? (verdict === 'solved' ? CONFIRM : BACK) : -1;
  }
  return -1;
}

/**
 * @param {(kind:number, a:number, b?:number, c?:number)=>void} send  the audio module's `event`
 * @returns {(message:object)=>void} hand it every message to the interface
 */
export function attachSounds(send, root = document.getElementById('ui-root')) {
  play = send;
  const memory = {};
  let page = false;
  new MutationObserver(() => {
    // A screen is rebuilt on many messages: only the first and the last overlay make a sound.
    const now = !!root.querySelector(':scope > .overlay');
    if (now !== page) play(UI, now ? PAGE_OPEN : PAGE_CLOSE);
    page = now;
  }).observe(root, { childList: true });
  root.addEventListener('click', (event) => {
    if (event.target.closest?.('button')) play(UI, TAP);
  });
  return (message) => {
    const sound = soundFor(message, memory);
    if (sound >= 0) play(UI, sound);
  };
}
