// Unit test for the touch stick: node web/js/app/touch.test.mjs
import assert from 'node:assert/strict';
import { stickAxes } from './touch.js';

const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);
assert.deepEqual(stickAxes(0, 0), { x: 0, y: 0, run: false });
assert.deepEqual(stickAxes(5, -3), { x: 0, y: 0, run: false }, 'a resting thumb does not walk');
let push = stickAxes(56, 0);
near(push.x, 1); near(push.y, 0); assert.equal(push.run, true);
push = stickAxes(0, -400);
near(push.x, 0); near(push.y, -1); assert.equal(push.run, true);
push = stickAxes(-30, 0);
assert.ok(push.x < -0.3 && push.x > -0.6 && !push.run, 'half way walks');
push = stickAxes(100, 100);
near(Math.hypot(push.x, push.y), 1);
assert.deepEqual(stickAxes(Number.NaN, 0), { x: 0, y: 0, run: false });
console.log('touch: 7 passed');
