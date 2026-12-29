// Unit tests for the settings store: node web/js/app/settings.test.mjs
import assert from 'node:assert/strict';
import { clean, createSettings, defaults } from './settings.js';

const memory = (initial = {}) => {
  const map = new Map(Object.entries(initial));
  return { map, getItem: (k) => map.get(k) ?? null, setItem: (k, v) => map.set(k, v) };
};

{ // stored values are applied on load, everything else keeps its default
  const applied = {};
  const s = createSettings({ storage: memory({ 'nerd.settings': '{"master":0.2,"text_size":1.4}' }), apply: (k, v) => { applied[k] = v; } });
  await s.load();
  assert.deepEqual(applied, { ...defaults(), master: 0.2, text_size: 1.4 });
  assert.deepEqual(s.message(), { t: 'settings', ...applied });
}
{ // a change is applied at once and written once
  const store = memory();
  const s = createSettings({ storage: store });
  await s.load();
  for (const v of [0.9, 0.5, 0.3]) assert.equal(s.set('music', v), true);
  await s.flush();
  assert.equal(JSON.parse(store.map.get('nerd.settings')).music, 0.3);
  assert.equal(s.set('music', 'loud'), false);
  assert.equal(s.set('unknown', 1), false);
  assert.equal(s.values.music, 0.3);
}
{ // hostile or broken documents fall back to defaults
  assert.deepEqual(clean({ master: 7, quality: 'ultra', invert_y: 1, __proto__: { music: 0 } }).master, 1);
  assert.equal(clean({ quality: 'ultra' }).quality, undefined);
  for (const text of ['nope', '[]', 'null', '{"master":"0.5"}', 'x'.repeat(5000)]) {
    const s = createSettings({ storage: memory({ 'nerd.settings': text }) });
    await s.load();
    assert.deepEqual(s.values, defaults());
  }
}
{ // the native shell stores them through its loopback API
  const calls = [];
  const fetch = async (url, init = {}) => {
    calls.push([init.method || 'GET', url]);
    return { ok: true, text: async () => '{"invert_y":true}' };
  };
  const s = createSettings({ shell: true, storage: null, fetch });
  await s.load();
  assert.equal(s.values.invert_y, true);
  s.set('invert_y', false);
  await s.flush();
  assert.deepEqual(calls, [['GET', '/_save/settings'], ['PUT', '/_save/settings']]);
}
{ // no storage at all: settings still work for this visit
  const s = createSettings({ storage: null });
  await s.load();
  s.set('master', 0.1);
  await s.flush();
  assert.equal(s.values.master, 0.1);
}
console.log('settings: 5 passed');
