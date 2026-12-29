// Persists save blobs between the game core and a durable store. The core builds and restores the
// bytes (docs/ABI.md); this module owns the slots. It uses the native shell's loopback /_save API
// when that answers, and localStorage when the page is served statically (the GitHub Pages demo).
// Every value read from a store is size-checked and parsed before it reaches the core.
// The core asks for an autosave when progress happens ({"t":"autosave"}); it goes to its own entry, so it
// never overwrites a slot the player chose. When a new game starts autosaving, the last one is kept aside.

const MAX_BLOB = 2 * 1024 * 1024;
const SLOTS = 3;
const DEFAULT_LABEL = 'Saved game';
const HEADERS = { 'X-Nerd': '1' };
const decoder = new TextDecoder();
const encoder = new TextEncoder();

const AUTO = 'auto';
const AUTO_PREVIOUS = 'auto-previous';
const AUTOSAVES = [AUTO, AUTO_PREVIOUS];

const slotName = (slot) => (AUTOSAVES.includes(slot) ? slot : `slot-${slot}`);
const storageKey = (slot) => `nerd.save.${slotName(slot)}`;

function defaultStorage() {
  try { return globalThis.localStorage ?? null; } catch { return null; }
}

/** A JSON object, or null. Arrays and scalars are not save blobs. */
function parseBlob(text) {
  if (typeof text !== 'string') return null;
  try {
    const value = JSON.parse(text);
    return value !== null && typeof value === 'object' && !Array.isArray(value) ? value : null;
  } catch { return null; }
}

/** Blob bytes or a stored string to text, rejecting empty and oversized values. */
function blobText(value) {
  if (value == null) return null;
  let text;
  if (typeof value === 'string') text = value;
  else if (value instanceof ArrayBuffer) text = decoder.decode(new Uint8Array(value));
  else if (ArrayBuffer.isView(value)) text = decoder.decode(value);
  else return null;
  const bytes = typeof value === 'string' ? encoder.encode(value).length : value.byteLength;
  return bytes > 0 && bytes <= MAX_BLOB ? text : null;
}

/** The zone name the core stored in the blob, when it stored one. */
function labelFor(text) {
  if (typeof text !== 'string' || encoder.encode(text).length > MAX_BLOB) return DEFAULT_LABEL;
  const value = parseBlob(text);
  const zone = value && typeof value.zone === 'string' ? value.zone.trim() : '';
  return zone ? zone.slice(0, 60) : DEFAULT_LABEL;
}

/** One entry of the `saved` message: the label, and what the blob says about itself. */
function describe(slot, text) {
  const entry = { slot, label: labelFor(text) };
  const value = typeof text === 'string' && text.length <= MAX_BLOB ? parseBlob(text) : null;
  if (Array.isArray(value?.cards)) entry.notes = value.cards.length;
  if (Number.isFinite(value?.saved_at) && value.saved_at > 0) entry.savedAt = value.saved_at;
  return entry;
}

/** Notes the wall-clock time and the playthrough in the blob; the core knows neither and ignores both. */
function stamp(text, now, game) {
  const value = parseBlob(text);
  if (!value || !(value.v >= 2)) return text;
  return JSON.stringify({ ...value, saved_at: now, game });
}

/** A name for one playthrough: two of them may well share a world seed. */
const newGameId = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;

/** Two blobs belong to the same playthrough: one world and one name, where both have a name. */
function sameGame(a, b) {
  const [x, y] = [parseBlob(a), parseBlob(b)];
  return !!x && !!y && x.seed_lo === y.seed_lo && x.seed_hi === y.seed_hi
    && (!x.game || !y.game || x.game === y.game);
}

/**
 * @param {object} opts
 * @param {typeof fetch} [opts.fetch]  network access (injected by tests)
 * @param {Storage|null} [opts.storage] localStorage stand-in (injected by tests)
 * @param {{readSave:()=>Uint8Array, loadSave:(bytes:Uint8Array)=>number}} opts.core
 * @param {(msg:object)=>void} opts.send  deliver a bridge message to the UI
 * @param {(cmd:object)=>void} opts.forward  forward a command to the core
 */
export function createSaves({
  fetch: httpFetch, storage, core, send, forward, shell = true, now = Date.now,
} = {}) {
  // Outside the native shell there is no /_save endpoint: skip the probe (a 404 would show up in the console).
  const http = shell === false ? null
    : typeof httpFetch === 'function' ? httpFetch
    : typeof globalThis.fetch === 'function' ? (...args) => globalThis.fetch(...args) : null;
  const store = storage !== undefined ? storage : defaultStorage();
  const emit = typeof send === 'function' ? send : () => {};
  const pass = typeof forward === 'function' ? forward : () => {};

  const pending = [];
  const inflight = new Set();
  let chain = Promise.resolve();
  let mode = null; // 'shell' once GET /_save answers with a JSON array, else 'local'
  let ready = null;
  let started = false;
  let game = newGameId();

  const toast = (text) => emit({ t: 'toast', text });

  function track(promise) {
    inflight.add(promise);
    promise.then(() => inflight.delete(promise), () => inflight.delete(promise));
    return promise;
  }

  /** Store operations run one at a time, so a load never reads a slot mid-save. */
  function enqueue(run) {
    const promise = chain.then(run, run);
    chain = promise.then(() => {}, () => {});
    return track(promise);
  }

  function slotOf(cmd) {
    if (cmd && cmd.c === 'load' && AUTOSAVES.includes(cmd.slot)) return cmd.slot;
    const slot = Number(cmd && cmd.slot);
    return Number.isInteger(slot) && slot >= 1 && slot <= SLOTS ? slot : 0;
  }

  async function detect() {
    if (mode) return mode;
    if (!http) { mode = 'local'; return mode; }
    try {
      const res = await http('/_save', { headers: HEADERS, cache: 'no-store' });
      if (res.ok) {
        const data = await res.json();
        if (Array.isArray(data)) { mode = 'shell'; return mode; }
      }
    } catch { /* a static server has no /_save: use localStorage */ }
    mode = 'local';
    return mode;
  }

  function ensureReady() {
    ready ||= detect();
    return ready;
  }

  function writeLocal(slot, text) {
    if (!store) { toast('Could not save: browser storage is unavailable'); return false; }
    try {
      store.setItem(storageKey(slot), text);
      return true;
    } catch {
      toast('Could not save: browser storage is full or unavailable');
      return false;
    }
  }

  function listLocal() {
    const slots = [];
    for (const slot of [...AUTOSAVES, 1, 2, 3]) {
      let text;
      try { text = store ? store.getItem(storageKey(slot)) : null; }
      catch { toast('Could not read saves: browser storage is unavailable'); return slots; }
      if (typeof text === 'string' && text.length > 0) slots.push(describe(slot, text));
    }
    return slots;
  }

  async function readRemote(slot) {
    const res = await http(`/_save/${slotName(slot)}`, { headers: HEADERS, cache: 'no-store' });
    if (res.status === 404) return null;
    if (!res.ok) return undefined;
    const declared = Number(res.headers && res.headers.get && res.headers.get('content-length'));
    if (Number.isFinite(declared) && declared > MAX_BLOB) return undefined;
    const text = await res.text();
    return typeof text === 'string' ? text : undefined;
  }

  async function putRemote(slot, text) {
    try {
      const res = await http(`/_save/${slotName(slot)}`, {
        method: 'PUT',
        headers: { ...HEADERS, 'Content-Type': 'application/json; charset=utf-8' },
        body: text,
      });
      if (res.ok) return 'ok';
      if (res.status === 404 || res.status === 405) { mode = 'local'; return 'unavailable'; }
      return 'failed';
    } catch { return 'failed'; }
  }

  async function listSlots() {
    if (mode === 'shell') {
      let data;
      try {
        const res = await http('/_save', { headers: HEADERS, cache: 'no-store' });
        if (!res.ok) { toast('Could not read saved games'); return []; }
        data = await res.json();
      } catch { toast('Could not read saved games'); return []; }
      if (!Array.isArray(data)) { toast('Could not read saved games'); return []; }

      const found = new Set();
      for (const entry of data) {
        if (entry && AUTOSAVES.includes(entry.slot)) { found.add(entry.slot); continue; }
        const match = entry && typeof entry.slot === 'string' ? /^slot-([1-9][0-9]*)$/.exec(entry.slot) : null;
        const slot = match ? Number(match[1]) : 0;
        if (slot >= 1 && slot <= SLOTS) found.add(slot);
      }
      const slots = [];
      for (const slot of [...AUTOSAVES, 1, 2, 3].filter((name) => found.has(name))) {
        let text;
        try { text = await readRemote(slot); } catch { text = undefined; }
        slots.push(describe(slot, text));
      }
      return slots;
    }
    return listLocal();
  }

  async function emitSaved() {
    const slots = await listSlots();
    emit({ t: 'saved', slots });
  }

  async function persist(slot, text) {
    try {
      if (!text || !parseBlob(text)) { toast('That save could not be saved'); return; }
      await ensureReady();
      if (mode === 'shell') {
        const result = await putRemote(slot, text);
        if (result === 'ok') { toast('Saved'); await emitSaved(); return; }
        if (result === 'failed') { toast('That save could not be saved'); return; }
      }
      if (!writeLocal(slot, text)) return;
      toast('Saved');
      await emitSaved();
    } catch {
      toast('That save could not be saved');
    }
  }

  async function persistAuto(text) {
    try {
      await ensureReady();
      if (mode === 'shell') {
        let last = null;
        try { last = await readRemote(AUTO); } catch { last = null; }
        if (last && !sameGame(last, text)) await putRemote(AUTO_PREVIOUS, last);
        if (await putRemote(AUTO, text) !== 'ok' && mode === 'shell') return;
      }
      if (mode === 'local') {
        if (!store) return;
        const last = store.getItem(storageKey(AUTO));
        if (last && !sameGame(last, text)) store.setItem(storageKey(AUTO_PREVIOUS), last);
        store.setItem(storageKey(AUTO), text);
      }
      await emitSaved();
    } catch { /* an autosave that fails stays quiet: a save the player asks for reports the reason */ }
  }

  /** Keep the running game without being asked. */
  function autosave() {
    let text = null;
    try { text = blobText(core && core.readSave && core.readSave()); } catch { text = null; }
    if (!text || !parseBlob(text)) return;
    const stamped = stamp(text, now(), game);
    enqueue(() => persistAuto(stamped));
  }

  async function loadSlot(slot) {
    try {
      await ensureReady();
      let text;
      if (mode === 'shell') {
        try { text = await readRemote(slot); } catch { text = undefined; }
        if (text === undefined) { toast('That save could not be loaded'); return; }
      } else {
        try { text = store ? store.getItem(storageKey(slot)) : null; }
        catch { toast('Could not read saves: browser storage is unavailable'); return; }
      }
      if (text == null) { toast('No saved game in that slot'); return; }
      const safe = blobText(text);
      if (!safe || !parseBlob(safe)) { toast('That save could not be loaded'); return; }
      let code = 2;
      try { code = core && core.loadSave ? core.loadSave(encoder.encode(safe)) : 2; } catch { code = 2; }
      if (code !== 0) { toast('That save could not be loaded'); return; }
      const loaded = parseBlob(safe).game;
      game = typeof loaded === 'string' && loaded ? loaded : newGameId();
      toast('Loaded');
    } catch {
      toast('That save could not be loaded');
    }
  }

  /** Intercept a UI command. Returns true when this module owns it. */
  function handleCommand(cmd) {
    if (cmd && cmd.c === 'new_game') game = newGameId();
    if (!cmd || (cmd.c !== 'save' && cmd.c !== 'load')) return false;
    const slot = slotOf(cmd);
    if (!slot) { toast('That save slot does not exist'); return true; }
    if (cmd.c === 'load') { enqueue(() => loadSlot(slot)); return true; }
    pending.push(slot);
    pass({ c: 'save' });
    return true;
  }

  /** The core finished building a blob for a forwarded save; persist it and own the slot list. */
  function noteCoreSaved() {
    const slot = pending.shift();
    if (!slot) return;
    // Copy the snapshot now, at its acknowledgment, so queued saves cannot swap blobs.
    let text = null;
    try { text = blobText(core && core.readSave && core.readSave()); } catch { text = null; }
    enqueue(() => persist(slot, text && stamp(text, now(), game)));
  }

  /** Publish the stored slots once the core and UI are up. */
  function start() {
    if (started) return;
    started = true;
    enqueue(async () => { await ensureReady(); await emitSaved(); });
  }

  /** Resolve after every in-flight read or write settles (used by the tests). */
  async function whenIdle() {
    if (ready) await ready;
    for (;;) {
      const work = [...inflight];
      if (!work.length) return;
      await Promise.allSettled(work);
    }
  }

  return { handleCommand, noteCoreSaved, autosave, start, whenIdle };
}
