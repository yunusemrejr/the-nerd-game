// Unit test for the slot list text: node web/js/ui/slots.test.mjs
import assert from 'node:assert/strict';
import { describeSave } from './screens/slots.js';

const at = (time) => `t${time}`;
assert.equal(describeSave({ label: 'Saved game' }, at), 'Saved game');
assert.equal(describeSave({ label: 'Landing Cove', notes: 1, savedAt: 5 }, at), 'Landing Cove · 1 note · t5');
assert.equal(describeSave({ label: 'Landing Cove', notes: 0 }, at), 'Landing Cove · 0 notes');
console.log('slots: 3 passed');
