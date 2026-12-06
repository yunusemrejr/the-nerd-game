import test from 'node:test';
import assert from 'node:assert/strict';
import {
  autoView, canvasToWorld, curveSamples, curveY, fitViewToCanvas, gridSteps, handleStroke,
  pathFraction, validView, worldToCanvas,
} from './margin-map.js';

const near = (a, b, eps = 1e-9) => Math.abs(a - b) < eps;

test('maps simulation metres to canvas pixels with y flipped', () => {
  const v = { x0: -2, y0: -1, x1: 8, y1: 4 };
  // Top-left of the view is the top-left pixel; the lowest y is the bottom row.
  assert.deepEqual(worldToCanvas(v, 100, 50, -2, 4), [0, 0]);
  assert.deepEqual(worldToCanvas(v, 100, 50, 8, -1), [100, 50]);
  assert.deepEqual(canvasToWorld(v, 100, 50, 30, 20), [1, 2]);
  // Moving up in the world moves up (smaller y) on the canvas.
  const low = worldToCanvas(v, 100, 50, 0, 0)[1];
  const high = worldToCanvas(v, 100, 50, 0, 1)[1];
  assert.ok(high < low);
});

test('matches the worked example of ViewRect::sim_to_canvas in nerd-margin', () => {
  const v = { x0: -1, y0: -1, x1: 9, y1: 4 };
  assert.deepEqual(worldToCanvas(v, 500, 250, 0, 0), [50, 200]);
  assert.deepEqual(canvasToWorld(v, 500, 250, 50, 200), [0, 0]);
});

test('canvas -> world -> canvas and world -> canvas -> world round trips', () => {
  const views = [{ x0: -1, y0: -1, x1: 9, y1: 4 }, { x0: -2.4, y0: -2.4, x1: 2.4, y1: 2.4 },
    { x0: 1e3, y0: -1e-3, x1: 1e3 + 7, y1: 1e-3 }];
  for (const v of views) {
    for (const [w, h] of [[640, 360], [300, 300], [1, 1]]) {
      for (let i = 0; i <= 8; i++) {
        for (let j = 0; j <= 8; j++) {
          const [x, y] = canvasToWorld(v, w, h, w * i / 8, h * j / 8);
          const [px, py] = worldToCanvas(v, w, h, x, y);
          assert.ok(near(px, w * i / 8, 1e-6) && near(py, h * j / 8, 1e-6));
          const [bx, by] = worldToCanvas(v, w, h, v.x0 + (v.x1 - v.x0) * i / 8,
            v.y0 + (v.y1 - v.y0) * j / 8);
          const [qx, qy] = canvasToWorld(v, w, h, bx, by);
          assert.ok(near(qx, v.x0 + (v.x1 - v.x0) * i / 8, 1e-6));
          assert.ok(near(qy, v.y0 + (v.y1 - v.y0) * j / 8, 1e-6));
        }
      }
    }
  }
});

test('fitViewToCanvas keeps the producer view visible and makes the scale uniform', () => {
  const v = { x0: -2.4, y0: -2.4, x1: 2.4, y1: 2.4 };
  for (const [w, h] of [[640, 360], [360, 640], [500, 500]]) {
    const fit = fitViewToCanvas(v, w, h);
    assert.ok(fit.x0 <= v.x0 + 1e-9 && fit.x1 >= v.x1 - 1e-9);
    assert.ok(fit.y0 <= v.y0 + 1e-9 && fit.y1 >= v.y1 - 1e-9);
    assert.ok(near((fit.x1 - fit.x0) / w, (fit.y1 - fit.y0) / h, 1e-9));
    assert.ok(near((fit.x0 + fit.x1) / 2, 0) && near((fit.y0 + fit.y1) / 2, 0));
    // A circle of radius 2 m spans the same pixels horizontally and vertically.
    const right = worldToCanvas(fit, w, h, 2, 0)[0] - worldToCanvas(fit, w, h, 0, 0)[0];
    const up = worldToCanvas(fit, w, h, 0, 0)[1] - worldToCanvas(fit, w, h, 0, 2)[1];
    assert.ok(near(right, up, 1e-6));
  }
  assert.deepEqual(fitViewToCanvas(v, 0, 10), v);
});

test('validView and autoView: explicit view wins, geometry fallback pads ten percent', () => {
  assert.equal(validView({ x0: 0, y0: 0, x1: 0, y1: 1 }), false);
  assert.equal(validView(null), false);
  const view = autoView({ points: [[0, 0]], targets: [[10, 2, 1]] });
  assert.ok(near(view.x0, -1.1) && near(view.x1, 12.1));
  assert.ok(near(view.y0, -0.3) && near(view.y1, 3.3));
  assert.deepEqual(autoView({ view: { x0: 0, y0: 1, x1: 2, y1: 3 } }),
    { x0: 0, y0: 1, x1: 2, y1: 3 });
  assert.deepEqual(autoView({}), { x0: -5, y0: -5, x1: 5, y1: 5 });
  const sampled = autoView({ given_curves: [{ points: [[0, 0], [10, 10]] }] });
  assert.ok(sampled.x0 < 0 && sampled.x1 > 10 && sampled.y0 < 0 && sampled.y1 > 10);
  const single = autoView({ points: [[2, 3]] });
  assert.ok(single.x0 < 2 && single.x1 > 2 && single.y0 < 3 && single.y1 > 3);
});

test('curveSamples prefers the sampled points and breaks the pen at non-finite entries', () => {
  const view = { x0: 0, y0: 0, x1: 10, y1: 5 };
  const sampled = curveSamples({ kind: 'line', params: [9, 9], points: [[0, 1], [1, 2], [null, 3]] },
    view);
  assert.deepEqual(sampled, [[0, 1], [1, 2], null]);
  assert.deepEqual(curveSamples({ kind: 'line', params: [], vertical_x: 2 }, view),
    [[2, 0], [2, 5]]);
  const circle = curveSamples({ kind: 'circle', params: [1, 1, 2] }, view);
  assert.ok(circle.every((p) => near(Math.hypot(p[0] - 1, p[1] - 1), 2)));
  const para = curveSamples({ kind: 'parabola', params: [1, 0, 0] }, view);
  assert.equal(para.length, 201);
  assert.deepEqual(para[200], [10, 100]);
  assert.deepEqual(curveSamples({ kind: 'mystery' }, view).filter(Boolean), []);
  assert.deepEqual(curveSamples(null, view), []);
  assert.equal(curveY({ kind: 'parabola', params: [1, 2, 3] }, 2), 11);
  assert.ok(near(curveY({ kind: 'sine', params: [2, 1, 0, 1] }, Math.PI / 2), 3));
});

test('pathFraction returns the leading part of a polyline', () => {
  const line = [[0, 0], [10, 0], [10, 10]];
  assert.deepEqual(pathFraction(line, 0.5), [[0, 0], [10, 0]]);
  assert.deepEqual(pathFraction(line, 0.25), [[0, 0], [5, 0]]);
  assert.deepEqual(pathFraction(line, 0.75), [[0, 0], [10, 0], [10, 5]]);
  assert.deepEqual(pathFraction(line, 1), line);
  assert.deepEqual(pathFraction(line, 0)[0], [0, 0]);
  assert.deepEqual(pathFraction([[0, 0], null, [4, 0], [8, 0]], 1).length, 4);
  assert.deepEqual(pathFraction([], 0.5), []);
});

test('handleStroke: ends sit at the handle heights and bend 0 is straight', () => {
  const view = { x0: 0, y0: -2, x1: 8, y1: 6 };
  const straight = handleStroke(view, 25, 0, 75);
  assert.deepEqual(straight[0].slice(0, 2), [0, 0]);
  assert.ok(near(straight.at(-1)[0], 8) && near(straight.at(-1)[1], 4));
  assert.ok(straight.every((p, i) => near(p[1], 8 * (0.25 + 0.5 * i / 23) - 2)));
  assert.ok(straight.every((p, i, all) => i === 0 || (p[0] > all[i - 1][0] && p[2] > all[i - 1][2])));
  const bent = handleStroke(view, 50, 25, 50, 25);
  assert.ok(near(bent[12][1], 2 + 2));
  assert.ok(near(bent[0][1], 2) && near(bent[24][1], 2));
});

test('gridSteps picks a 1-2-5 major step and five minors', () => {
  assert.deepEqual(gridSteps(0, 10, 700), { major: 1, minor: 0.2 });
  const wide = gridSteps(-2, 8, 300);
  assert.ok([1, 2, 5, 10].includes(wide.major / 10 ** Math.floor(Math.log10(wide.major))));
  assert.ok(near(wide.minor * 5, wide.major));
  assert.deepEqual(gridSteps(3, 3, 300), { major: 1, minor: 0.2 });
  const tiny = gridSteps(0, 0.01, 700);
  assert.ok(tiny.major > 0 && tiny.major < 0.01);
});
