// Unit test for the device gauge: node web/js/ui/device.test.mjs
import assert from 'node:assert/strict';
import { gaugeGeometry } from './screens/device.js';

// A two-sided goal sits in the middle; the marker is on the right side of it.
let g = gaugeGeometry({ value: 0, low: 90, high: 110 });
assert.ok(g.marker > 0 && g.marker < g.from && g.from < 0.5 && g.to > 0.5);
// The scale never shrinks, so moving closer moves the marker.
const nearer = gaugeGeometry({ value: 80, low: 90, high: 110 }, g.reach);
assert.equal(nearer.reach, g.reach);
assert.ok(nearer.marker > g.marker && nearer.marker < nearer.from);
assert.equal(nearer.from, g.from);
// An open side reaches the edge.
g = gaugeGeometry({ value: 5, low: 80 });
assert.ok(g.to === 1 && g.marker < g.from);
g = gaugeGeometry({ value: 300, high: 300 });
assert.ok(g.from === 0 && g.marker === g.to);
// An exact goal of zero still has a scale.
g = gaugeGeometry({ value: 0, low: 0, high: 0 });
assert.deepEqual([g.marker, g.from, g.to], [0.5, 0.5, 0.5]);
console.log('device gauge: 5 passed');
