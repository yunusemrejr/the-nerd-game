// Unit test for the interface sounds: node web/js/ui/sound.test.mjs
import assert from 'node:assert/strict';
import { soundFor } from './sound.js';

const memory = {};
const quest = (title, steps = ['Go']) => soundFor({ t: 'quest', title, steps }, memory);
assert.equal(quest('A crate is stranded'), 5, 'a new quest chimes');
assert.equal(quest('A crate is stranded'), -1, 'once');
assert.equal(quest('', []), -1, 'closing it is silent');
assert.equal(quest('A crate is stranded'), 5, 'and it may come again');

const margin = (result, open = true) => soundFor({ t: 'margin', open, result }, memory);
assert.equal(margin(null), -1);
assert.equal(margin({ solved: false }), 2);
assert.equal(margin({ solved: false }), -1, 'a redraw is not a verdict');
assert.equal(margin(null), -1);
assert.equal(margin({ solved: true }), 1);
assert.equal(margin(null, false), -1);
assert.equal(soundFor({ t: 'hud' }, memory), -1);
console.log('sound: 11 passed');
