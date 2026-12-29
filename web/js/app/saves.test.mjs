// Unit tests for the save store: node web/js/app/saves.test.mjs
import assert from 'node:assert/strict';
import { createSaves } from './saves.js';

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const MAX_BLOB = 2 * 1024 * 1024;

function reply(status, body = '', contentType = 'application/json') {
  return {
    status,
    ok: status >= 200 && status < 300,
    headers: { get: (name) => (String(name).toLowerCase() === 'content-type' ? contentType : null) },
    text: async () => (typeof body === 'string' ? body : ''),
    json: async () => JSON.parse(typeof body === 'string' ? body : ''),
  };
}

function shellStore(initial = {}) {
  const saves = new Map(Object.entries(initial));
  const calls = [];
  const fetch = async (url, init = {}) => {
    const method = init.method || 'GET';
    calls.push({ url, method, body: init.body, headers: init.headers || {} });
    if (url === '/_save') {
      if (method !== 'GET') return reply(405);
      return reply(200, JSON.stringify([...saves.keys()].map((slot) => ({ slot, modified: 1 }))));
    }
    const name = url.replace('/_save/', '');
    if (method === 'GET') return saves.has(name) ? reply(200, saves.get(name)) : reply(404);
    if (method === 'PUT') { saves.set(name, String(init.body)); return reply(204); }
    return reply(405);
  };
  return { fetch, saves, calls };
}

function memoryStorage(initial = {}) {
  const map = new Map(Object.entries(initial));
  return {
    map,
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => { map.set(key, String(value)); },
    removeItem: (key) => { map.delete(key); },
  };
}

function fakeCore(blob) {
  const state = { blob, loaded: [], code: 0 };
  return {
    state,
    core: {
      readSave: () => encoder.encode(state.blob),
      loadSave: (bytes) => { state.loaded.push(decoder.decode(bytes)); return state.code; },
    },
  };
}

function harness({ fetch, storage, blob = '{"v":1,"x":1,"z":2}' }) {
  const sent = [];
  const forwarded = [];
  const fake = fakeCore(blob);
  const saves = createSaves({
    fetch,
    storage,
    core: fake.core,
    send: (msg) => sent.push(msg),
    forward: (cmd) => forwarded.push(cmd),
  });
  return { saves, sent, forwarded, core: fake.state };
}

const lastOf = (messages, type) => messages.filter((m) => m.t === type).at(-1);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const tests = [];
const test = (name, fn) => tests.push([name, fn]);

test('shell: save forwards, PUTs the blob and reports the zone label', async () => {
  const shell = shellStore();
  const memory = memoryStorage();
  const blob = '{"v":1,"zone":"Landing Cove","x":4,"z":9}';
  const h = harness({ fetch: shell.fetch, storage: memory, blob });

  assert.equal(h.saves.handleCommand({ c: 'save', slot: 1 }), true);
  assert.deepEqual(h.forwarded, [{ c: 'save' }]);
  h.saves.noteCoreSaved();
  await h.saves.whenIdle();

  const put = shell.calls.find((call) => call.method === 'PUT');
  assert.equal(put.url, '/_save/slot-1');
  assert.equal(put.body, blob);
  assert.equal(put.headers['X-Nerd'], '1');
  assert.deepEqual(lastOf(h.sent, 'saved').slots, [{ slot: 1, label: 'Landing Cove' }]);
  assert.equal(memory.map.size, 0, 'nothing is written locally when the shell stores it');
});

test('fallback: a 404 on the shell list uses localStorage', async () => {
  const memory = memoryStorage();
  const blob = '{"v":1,"zone":"Landing Cove"}';
  const h = harness({ fetch: async () => reply(404, 'not found', 'text/plain'), storage: memory, blob });

  h.saves.handleCommand({ c: 'save', slot: 2 });
  h.saves.noteCoreSaved();
  await h.saves.whenIdle();

  assert.equal(memory.map.get('nerd.save.slot-2'), blob);
  assert.deepEqual(lastOf(h.sent, 'saved').slots, [{ slot: 2, label: 'Landing Cove' }]);
});

test('fallback: a thrown fetch uses localStorage', async () => {
  const memory = memoryStorage();
  const h = harness({
    fetch: async () => { throw new Error('offline'); },
    storage: memory,
    blob: '{"v":1}',
  });

  h.saves.handleCommand({ c: 'save', slot: 3 });
  h.saves.noteCoreSaved();
  await h.saves.whenIdle();

  assert.equal(memory.map.get('nerd.save.slot-3'), '{"v":1}');
  assert.deepEqual(lastOf(h.sent, 'saved').slots, [{ slot: 3, label: 'Saved game' }]);
});

test('fallback: a 200 HTML page instead of a JSON array uses localStorage', async () => {
  const memory = memoryStorage();
  const h = harness({
    fetch: async () => reply(200, '<!doctype html><title>game</title>', 'text/html'),
    storage: memory,
    blob: '{"v":1}',
  });

  h.saves.handleCommand({ c: 'save', slot: 1 });
  h.saves.noteCoreSaved();
  await h.saves.whenIdle();

  assert.ok(memory.map.has('nerd.save.slot-1'));
});

test('quota: a failing setItem surfaces a toast and stores nothing', async () => {
  const memory = memoryStorage();
  memory.setItem = () => { throw new Error('QuotaExceededError'); };
  const h = harness({ fetch: async () => reply(404), storage: memory, blob: '{"v":1}' });

  h.saves.handleCommand({ c: 'save', slot: 1 });
  h.saves.noteCoreSaved();
  await h.saves.whenIdle();

  const toast = lastOf(h.sent, 'toast');
  assert.match(toast.text, /storage is full or unavailable/);
  assert.equal(memory.map.size, 0);
});

test('load: a corrupt stored blob is rejected before the core sees it', async () => {
  const memory = memoryStorage({ 'nerd.save.slot-1': 'not json' });
  const h = harness({ fetch: async () => reply(404), storage: memory });

  h.saves.handleCommand({ c: 'load', slot: 1 });
  await h.saves.whenIdle();

  assert.equal(h.core.loaded.length, 0);
  assert.match(lastOf(h.sent, 'toast').text, /could not be loaded/);
});

test('load: an oversized blob is rejected before the core sees it', async () => {
  const oversized = `{"v":1,"pad":"${'x'.repeat(MAX_BLOB)}"}`;
  const memory = memoryStorage({ 'nerd.save.slot-1': oversized });
  const h = harness({ fetch: async () => reply(404), storage: memory });

  h.saves.handleCommand({ c: 'load', slot: 1 });
  await h.saves.whenIdle();

  assert.equal(h.core.loaded.length, 0);
  assert.match(lastOf(h.sent, 'toast').text, /could not be loaded/);
});

const V2 = (seed, notes = 0) => JSON.stringify({
  v: 2, seed_lo: seed, seed_hi: 0, zone: 'Landing Cove', cards: Array.from({ length: notes }, (_, i) => `eur.${i}`),
});

test('autosave: writes its own entry with a time and leaves the slots alone', async () => {
  const memory = memoryStorage({ 'nerd.save.slot-1': '{"v":1}' });
  const h = harness({ fetch: async () => reply(404), storage: memory, blob: V2(7, 3) });
  h.saves.autosave();
  await h.saves.whenIdle();
  assert.equal(memory.map.get('nerd.save.slot-1'), '{"v":1}');
  assert.ok(JSON.parse(memory.map.get('nerd.save.auto')).saved_at > 0);
  const [auto, slot] = lastOf(h.sent, 'saved').slots;
  assert.equal(auto.slot, 'auto');
  assert.equal(auto.notes, 3);
  assert.ok(auto.savedAt > 0);
  assert.equal(slot.slot, 1);
  assert.equal(lastOf(h.sent, 'toast'), undefined, 'autosaving is quiet');
});

for (const kind of ['local', 'shell']) {
  test(`autosave (${kind}): a new game keeps the last game's autosave aside`, async () => {
    const memory = memoryStorage();
    const shell = shellStore();
    const h = harness({ fetch: kind === 'shell' ? shell.fetch : async () => reply(404), storage: memory, blob: V2(7, 9) });
    const read = (name) => JSON.parse(kind === 'shell' ? shell.saves.get(name) : memory.map.get(`nerd.save.${name}`));
    h.saves.autosave();
    h.core.blob = V2(7, 10);
    h.saves.autosave();
    h.core.blob = V2(8, 1);
    await h.saves.whenIdle();
    h.saves.autosave();
    await h.saves.whenIdle();
    assert.equal(read('auto').cards.length, 1);
    assert.equal(read('auto-previous').cards.length, 10, 'the newest state of the old game');
    h.saves.handleCommand({ c: 'load', slot: 'auto-previous' });
    await h.saves.whenIdle();
    assert.equal(JSON.parse(h.core.loaded[0]).cards.length, 10);
  });
}

test('autosave: a second game in the same world does not replace the first', async () => {
  const storage = memoryStorage();
  const game = (cards) => JSON.stringify({ v: 2, seed_lo: 7, seed_hi: 0, cards });
  const h = harness({ storage, blob: game(['a', 'b']) });
  const read = (slot) => JSON.parse(storage.map.get(`nerd.save.${slot}`));
  h.saves.handleCommand({ c: 'new_game' });
  h.saves.autosave();
  await h.saves.whenIdle();
  h.saves.handleCommand({ c: 'new_game' });
  h.core.blob = game([]);
  h.saves.autosave();
  h.saves.autosave();
  await h.saves.whenIdle();
  assert.deepEqual(read('auto-previous').cards, ['a', 'b'], 'the first game is kept');
  // Going on with the first game: it is the same playthrough as its autosave.
  h.saves.handleCommand({ c: 'load', slot: 'auto-previous' });
  await h.saves.whenIdle();
  h.core.blob = game(['a', 'b', 'c']);
  h.saves.autosave();
  h.saves.autosave();
  await h.saves.whenIdle();
  assert.deepEqual(read('auto').cards, ['a', 'b', 'c']);
  assert.deepEqual(read('auto-previous').cards, [], 'and the second one is now the one before');
});

test('autosave: a player cannot save over it by hand', async () => {
  const h = harness({ fetch: async () => reply(404), storage: memoryStorage(), blob: V2(1) });
  h.saves.handleCommand({ c: 'save', slot: 'auto' });
  await h.saves.whenIdle();
  assert.equal(h.forwarded.length, 0);
});

test('slots: an index outside 1..3 is refused and never forwarded', async () => {
  const h = harness({ fetch: async () => reply(404), storage: memoryStorage() });

  for (const slot of [0, 4, -1, 1.5, 'x', null]) {
    assert.equal(h.saves.handleCommand({ c: 'save', slot }), true);
  }
  await h.saves.whenIdle();

  assert.equal(h.forwarded.length, 0);
  assert.equal(h.sent.filter((m) => m.t === 'saved').length, 0);
  assert.match(lastOf(h.sent, 'toast').text, /slot does not exist/);
});

test('startup: the shell list reports populated slots with labels from the blob', async () => {
  const shell = shellStore({
    'slot-1': '{"v":1,"zone":"Landing Cove"}',
    'slot-3': '{"v":1}',
    'slot-9': '{"v":1}',
    'notes': '{"v":1}',
  });
  const h = harness({ fetch: shell.fetch, storage: memoryStorage() });

  h.saves.start();
  await h.saves.whenIdle();

  assert.deepEqual(lastOf(h.sent, 'saved').slots, [
    { slot: 1, label: 'Landing Cove' },
    { slot: 3, label: 'Saved game' },
  ]);
});

test('load: a shell blob reaches the core byte for byte', async () => {
  const blob = '{"v":1,"zone":"Landing Cove","x":12.5}';
  const shell = shellStore({ 'slot-1': blob });
  const h = harness({ fetch: shell.fetch, storage: memoryStorage() });

  h.saves.handleCommand({ c: 'load', slot: 1 });
  await h.saves.whenIdle();

  assert.deepEqual(h.core.loaded, [blob]);
  assert.equal(lastOf(h.sent, 'toast').text, 'Loaded');
});

test('save: a throwing core reader surfaces a toast', async () => {
  const sent = [];
  const saves = createSaves({
    fetch: async () => reply(404),
    storage: memoryStorage(),
    core: { readSave: () => { throw new Error('boom'); }, loadSave: () => 0 },
    send: (msg) => sent.push(msg),
    forward: () => {},
  });

  saves.handleCommand({ c: 'save', slot: 1 });
  saves.noteCoreSaved();
  await saves.whenIdle();

  assert.match(lastOf(sent, 'toast').text, /could not be saved/);
});

test('ordering: a load waits for an in-flight save to be written', async () => {
  let releasePut;
  const calls = [];
  const fetch = async (url, init = {}) => {
    const method = init.method || 'GET';
    calls.push(`${method} ${url}`);
    if (url === '/_save') return reply(200, '[]');
    if (method === 'PUT') {
      await new Promise((resolve) => { releasePut = resolve; });
      return reply(204);
    }
    return reply(404);
  };
  const h = harness({ fetch, storage: memoryStorage(), blob: '{"v":1}' });

  h.saves.handleCommand({ c: 'save', slot: 1 });
  h.saves.noteCoreSaved();
  await sleep(20);
  h.saves.handleCommand({ c: 'load', slot: 1 });
  await sleep(20);

  assert.ok(!calls.includes('GET /_save/slot-1'), 'the load must wait for the save to finish');
  assert.equal(typeof releasePut, 'function');
  releasePut();
  await h.saves.whenIdle();

  assert.ok(calls.indexOf('PUT /_save/slot-1') < calls.indexOf('GET /_save/slot-1'));
});

test('load: a core rejection keeps the player playing and says so', async () => {
  const memory = memoryStorage({ 'nerd.save.slot-1': '{"v":1,"x":0,"z":0}' });
  const h = harness({ fetch: async () => reply(404), storage: memory });
  h.core.code = 2;

  h.saves.handleCommand({ c: 'load', slot: 1 });
  await h.saves.whenIdle();

  const toast = lastOf(h.sent, 'toast');
  assert.match(toast.text, /could not be loaded/);
  assert.notEqual(toast.text, 'Loaded');
});

test('outside the shell: no /_save request is made, saves go to localStorage', async () => {
  const shell = shellStore();
  const memory = memoryStorage();
  const blob = '{"v":1,"x":3,"z":4}';
  const sent = [];
  const fake = fakeCore(blob);
  const saves = createSaves({
    fetch: shell.fetch, storage: memory, core: fake.core, shell: false,
    send: (msg) => sent.push(msg), forward: () => {},
  });
  saves.handleCommand({ c: 'save', slot: 3 });
  saves.noteCoreSaved();
  await saves.whenIdle();
  assert.equal(shell.calls.length, 0, 'a static host has no /_save: probing it only logs a 404');
  assert.equal(memory.map.get('nerd.save.slot-3'), blob);
});

let failed = 0;
for (const [name, fn] of tests) {
  try {
    await fn();
    console.log(`ok - ${name}`);
  } catch (err) {
    failed++;
    console.error(`not ok - ${name}`);
    console.error(err);
  }
}
console.log(`${tests.length - failed} passed, ${failed} failed`);
if (failed) process.exitCode = 1;
