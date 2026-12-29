import assert from 'node:assert/strict';
import test from 'node:test';
import {
  bearing,
  chipOpacity,
  clampBubble,
  compassOffset,
  compassPin,
  createTypewriter,
  distanceText,
  headingDegrees,
  isHeadingJump,
  projectPoi,
  windName,
} from './hud-logic.js';

test('headingDegrees wraps radians into 0..359', () => {
  assert.equal(headingDegrees(0), 0);
  assert.equal(headingDegrees(Math.PI / 2), 90);
  assert.equal(headingDegrees(-Math.PI / 2), 270);
  assert.equal(headingDegrees(Math.PI * 2), 0);
  assert.equal(headingDegrees(Number.NaN), 0);
});

test('compassOffset centres on the middle cycle', () => {
  assert.equal(compassOffset(0, 3), 1080);
  assert.equal(compassOffset(Math.PI, 3), (360 + 180) * 3);
  assert.equal(compassOffset(-Math.PI / 2, 2), (360 + 270) * 2);
});

test('isHeadingJump flags moves that would sweep the whole compass track', () => {
  assert.equal(isHeadingJump(0.05, Math.PI * 2 - 0.05), true);
  assert.equal(isHeadingJump(0.1, 0.5), false);
  assert.equal(isHeadingJump(Math.PI * 0.9, Math.PI * 1.1), false);
});

test('typewriter reveals characters by elapsed time', () => {
  const writer = createTypewriter(['abcd'], { msPerChar: 10, pauseMs: 100 });
  assert.deepEqual(writer.view(), { shown: [''], typingIndex: 0 });
  writer.tick(25);
  assert.deepEqual(writer.view(), { shown: ['ab'], typingIndex: 0 });
  assert.equal(writer.finished, false);
  writer.tick(1000);
  assert.deepEqual(writer.view(), { shown: ['abcd'], typingIndex: -1 });
  assert.equal(writer.finished, true);
});

test('typewriter pauses between lines and starts the next one after', () => {
  const writer = createTypewriter(['ab', 'cd'], { msPerChar: 10, pauseMs: 100 });
  writer.tick(20);
  assert.deepEqual(writer.view(), { shown: ['ab'], typingIndex: -1 });
  writer.tick(99);
  assert.deepEqual(writer.view().shown, ['ab']);
  writer.tick(1);
  assert.deepEqual(writer.view(), { shown: ['ab', ''], typingIndex: 1 });
  writer.tick(10);
  assert.deepEqual(writer.view(), { shown: ['ab', 'c'], typingIndex: 1 });
});

test('typewriter skip shows everything and never exceeds the text', () => {
  const writer = createTypewriter(['héllo', 'wörld'], { msPerChar: 30 });
  writer.skip();
  assert.deepEqual(writer.view(), { shown: ['héllo', 'wörld'], typingIndex: -1 });
  writer.tick(-50);
  assert.equal(writer.finished, true);
  assert.deepEqual(createTypewriter([]).view(), { shown: [], typingIndex: -1 });
});

const view = { viewWidth: 1000, viewHeight: 600, width: 200, height: 60 };

test('clampBubble centres above the anchor when there is room', () => {
  const bubble = clampBubble({ ...view, anchorX: 500, anchorY: 300 });
  assert.equal(bubble.placement, 'above');
  assert.equal(bubble.left, 400);
  assert.equal(bubble.top, 300 - 14 - 60);
  assert.equal(bubble.tailX, 100);
});

test('clampBubble keeps the bubble inside the viewport sideways', () => {
  const left = clampBubble({ ...view, anchorX: 5, anchorY: 300 });
  assert.equal(left.left, 8);
  assert.equal(left.tailX, 16);
  const right = clampBubble({ ...view, anchorX: 995, anchorY: 300 });
  assert.equal(right.left, 1000 - 200 - 8);
  assert.equal(right.tailX, 184);
});

test('clampBubble flips below near the top and stays above the dialogue strip', () => {
  const flipped = clampBubble({ ...view, anchorX: 500, anchorY: 40 });
  assert.equal(flipped.placement, 'below');
  assert.equal(flipped.top, 54);
  const low = clampBubble({ ...view, anchorX: 500, anchorY: 30, bottomSafe: 560 });
  assert.equal(low.top <= 600 - 560 - 60 - 8 || low.top === 8, true);
});

test('chipOpacity maps aux to a 0..1 display strength, defaulting to shown', () => {
  assert.equal(chipOpacity(0), 0);
  assert.equal(chipOpacity(1), 1);
  assert.equal(chipOpacity(0.4), 0.4);
  assert.equal(chipOpacity(-2), 0);
  assert.equal(chipOpacity(3), 1);
  assert.equal(chipOpacity(Number.NaN), 1);
  assert.equal(chipOpacity(undefined), 1);
});

test('projectPoi scales metres to dial pixels and pins far points to the rim', () => {
  const near = projectPoi({ x: 10, z: -20 }, [0, 0], 100, 50);
  assert.deepEqual(near, { x: 5, y: -10, rim: false });
  const far = projectPoi({ x: 300, z: 400 }, [0, 0], 100, 50);
  assert.equal(far.rim, true);
  assert.ok(Math.abs(Math.hypot(far.x, far.y) - 50) < 1e-9);
  assert.ok(Math.abs(far.x - 30) < 1e-9 && Math.abs(far.y - 40) < 1e-9);
  const relative = projectPoi({ x: 12, z: 6 }, [2, 6], 100, 100);
  assert.deepEqual(relative, { x: 10, y: 0, rim: false });
});

test('bearing and windName read the map with north at negative z', () => {
  const names = [[0, -10], [10, -10], [10, 0], [10, 10], [0, 10], [-10, 10], [-10, 0], [-10, -10]]
    .map(([x, z]) => windName(bearing([5, 5], [5 + x, 5 + z])));
  assert.deepEqual(names, ['north', 'north-east', 'east', 'south-east', 'south', 'south-west', 'west', 'north-west']);
});

test('distanceText rounds the way people say it', () => {
  assert.deepEqual([0, 4.4, 99.4, 123, 994, 1250, -1, NaN].map(distanceText),
    ['0 m', '4 m', '99 m', '120 m', '990 m', '1.3 km', '', '']);
});

test('compassPin follows the shorter way round and waits at the edge', () => {
  const degree = Math.PI / 180;
  assert.deepEqual(compassPin(0, 0, 3, 200), { x: 0, side: '' });
  assert.ok(Math.abs(compassPin(350 * degree, 10 * degree, 3, 200).x - 60) < 1e-9);
  assert.ok(Math.abs(compassPin(10 * degree, 350 * degree, 3, 200).x + 60) < 1e-9);
  assert.deepEqual(compassPin(0, 100 * degree, 3, 200), { x: 200, side: 'right' });
  assert.deepEqual(compassPin(0, -100 * degree, 3, 200), { x: -200, side: 'left' });
});
