// The player's settings: the page owns them, keeps them between visits and hands each one to the part that
// uses it. The core resends its own defaults whenever a game starts; those never win over what the player chose.
// Stored through the native shell's loopback /_save API when there is one (its origin changes on every launch,
// so web storage would not last), otherwise in localStorage.

const KEY = 'nerd.settings';
const URL_PATH = '/_save/settings';
const HEADERS = { 'X-Nerd': '1' };
const MAX_CHARS = 4096;

const number = (min, max) => (value) => (
  typeof value === 'number' && Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : undefined);
const flag = (value) => (typeof value === 'boolean' ? value : undefined);
const oneOf = (...names) => (value) => (names.includes(value) ? value : undefined);

/** Every setting: its default and the check a stored or incoming value must pass. */
const FIELDS = {
  quality: ['auto', oneOf('auto', 'low', 'medium', 'high')],
  render_scale: [1, number(0.5, 1)],
  sensitivity: [1, number(0.2, 3)],
  invert_y: [false, flag],
  master: [1, number(0, 1)],
  music: [1, number(0, 1)],
  effects: [1, number(0, 1)],
  text_size: [1, number(1, 1.5)],
  reduce_motion: [false, flag],
};
/** The settings the simulation itself uses. */
export const CORE_KEYS = ['quality', 'render_scale', 'sensitivity', 'invert_y'];

export const defaults = () => Object.fromEntries(Object.entries(FIELDS).map(([key, [value]]) => [key, value]));

/** The known, in-range settings of a parsed document; anything else in it is dropped. */
export function clean(source) {
  const out = {};
  if (!source || typeof source !== 'object') return out;
  for (const [key, [, check]] of Object.entries(FIELDS)) {
    const value = check(source[key]);
    if (value !== undefined) out[key] = value;
  }
  return out;
}

function parse(text) {
  if (typeof text !== 'string' || text.length > MAX_CHARS) return {};
  try { return clean(JSON.parse(text)); } catch { return {}; }
}

/**
 * @param {object} opts
 * @param {boolean} [opts.shell]  true inside the native window
 * @param {Storage|null} [opts.storage]
 * @param {typeof fetch} [opts.fetch]
 * @param {(key:string, value:any)=>void} [opts.apply]  called for every setting on start and on each change
 */
export function createSettings({ shell = false, storage, fetch: httpFetch, apply = () => {} } = {}) {
  const http = httpFetch ?? ((...args) => globalThis.fetch(...args));
  let store = storage;
  if (store === undefined) { try { store = globalThis.localStorage ?? null; } catch { store = null; } }
  const values = defaults();
  let timer = 0;

  async function write() {
    const text = JSON.stringify(values);
    try {
      if (shell) await http(URL_PATH, { method: 'PUT', headers: { ...HEADERS, 'Content-Type': 'application/json; charset=utf-8' }, body: text });
      else store?.setItem(KEY, text);
    } catch { /* settings still hold for this visit */ }
  }

  return {
    values,
    /** Read what was stored and apply every setting. */
    async load() {
      let text = null;
      try {
        if (shell) {
          const res = await http(URL_PATH, { headers: HEADERS, cache: 'no-store' });
          text = res.ok ? await res.text() : null;
        } else text = store?.getItem(KEY) ?? null;
      } catch { text = null; }
      Object.assign(values, parse(text));
      for (const key of Object.keys(FIELDS)) apply(key, values[key]);
    },
    /** The player changed one setting. A dragged slider writes once, when it rests. */
    set(key, value) {
      const [accepted] = Object.values(clean({ [key]: value }));
      if (accepted === undefined) return false;
      values[key] = accepted;
      apply(key, accepted);
      clearTimeout(timer);
      timer = setTimeout(write, 250);
      return true;
    },
    /** Write a pending change now (the page is going away). */
    flush() { if (timer) { clearTimeout(timer); timer = 0; return write(); } return Promise.resolve(); },
    message: () => ({ t: 'settings', ...values }),
  };
}
