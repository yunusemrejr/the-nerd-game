// Margin geometry. The producer (crates/nerd-margin) speaks simulation metres with y up
// ("coords": "sim_meters_y_up") and a `view` rectangle; the canvas speaks CSS pixels with
// y down. Everything that converts between the two lives here so it can be tested.

export const validView = (view) => !!view && ['x0', 'y0', 'x1', 'y1'].every(
  (key) => Number.isFinite(view[key]),
) && view.x1 > view.x0 && view.y1 > view.y0;

const finite = (point) => Array.isArray(point) && Number.isFinite(point[0])
  && Number.isFinite(point[1]);

export function curveY(curve, x) {
  const p = curve.params || [];
  if (curve.kind === 'line') return p[0] * x + p[1];
  if (curve.kind === 'parabola') return p[0] * x * x + p[1] * x + p[2];
  if (curve.kind === 'sine') return p[0] * Math.sin(p[1] * x + p[2]) + p[3];
  if (curve.kind === 'exponential') return p[0] * Math.exp(p[1] * x) + p[2];
  return NaN;
}

// Simulation-space polyline of a curve. A sampled `points` list wins; parameters are only a
// fallback. Entries that are not finite become null, which breaks the pen line there.
export function curveSamples(curve, view) {
  if (!curve) return [];
  if (Array.isArray(curve.points) && curve.points.length > 1) {
    return curve.points.map((p) => (finite(p) ? [p[0], p[1]] : null));
  }
  if (Number.isFinite(curve.vertical_x)) {
    return [[curve.vertical_x, view.y0], [curve.vertical_x, view.y1]];
  }
  if (curve.kind === 'circle' && curve.params?.length >= 3) {
    const [cx, cy, r] = curve.params;
    return Array.from({ length: 161 }, (_, i) => {
      const a = i * Math.PI * 2 / 160;
      return [cx + r * Math.cos(a), cy + r * Math.sin(a)];
    });
  }
  return Array.from({ length: 201 }, (_, i) => {
    const x = view.x0 + (view.x1 - view.x0) * i / 200;
    const y = curveY(curve, x);
    return Number.isFinite(y) && Math.abs(y) < 1e8 ? [x, y] : null;
  });
}

// Fallback rectangle when the message carries no (valid) `view`.
export function autoView(message = {}) {
  if (validView(message.view)) return { ...message.view };
  const points = [];
  const add = (x, y) => {
    if (Number.isFinite(x) && Number.isFinite(y)) points.push([x, y]);
  };
  for (const point of message.points || []) add(point[0], point[1]);
  for (const target of message.targets || []) {
    const [x, y, r = 0] = target;
    add(x - r, y - r);
    add(x + r, y + r);
  }
  for (const rect of message.obstacles || []) {
    add(rect[0], rect[1]);
    add(rect[2], rect[3]);
  }
  for (const curve of message.given_curves || []) {
    if (Array.isArray(curve.points) && curve.points.length) {
      for (const point of curve.points) add(point[0], point[1]);
    } else if (curve.kind === 'circle' && curve.params?.length >= 3) {
      const [x, y, r] = curve.params;
      add(x - r, y - r);
      add(x + r, y + r);
    } else if (Number.isFinite(curve.vertical_x)) {
      add(curve.vertical_x, -5);
      add(curve.vertical_x, 5);
    } else {
      const min = Number.isFinite(curve.min_x) ? curve.min_x : -5;
      const max = Number.isFinite(curve.max_x) ? curve.max_x : 5;
      for (let i = 0; i <= 32; i++) {
        const x = min + (max - min) * i / 32;
        add(x, curveY(curve, x));
      }
    }
  }
  if (!points.length) return { x0: -5, y0: -5, x1: 5, y1: 5 };
  let x0 = Math.min(...points.map((p) => p[0]));
  let x1 = Math.max(...points.map((p) => p[0]));
  let y0 = Math.min(...points.map((p) => p[1]));
  let y1 = Math.max(...points.map((p) => p[1]));
  if (x0 === x1) { x0 -= 1; x1 += 1; }
  if (y0 === y1) { y0 -= 1; y1 += 1; }
  const px = (x1 - x0) * 0.1;
  const py = (y1 - y0) * 0.1;
  return { x0: x0 - px, y0: y0 - py, x1: x1 + px, y1: y1 + py };
}

// Widen the view on one axis, around its centre, until its aspect equals the canvas aspect.
// One metre is then the same number of pixels in x and y, so a circle is drawn as a circle.
// The producer's rectangle always stays fully visible.
export function fitViewToCanvas(view, width, height) {
  if (!validView(view) || !(width > 0) || !(height > 0)) return { ...view };
  const scale = Math.min(width / (view.x1 - view.x0), height / (view.y1 - view.y0));
  const halfX = width / scale / 2;
  const halfY = height / scale / 2;
  const cx = (view.x0 + view.x1) / 2;
  const cy = (view.y0 + view.y1) / 2;
  return { x0: cx - halfX, y0: cy - halfY, x1: cx + halfX, y1: cy + halfY };
}

// Same formulas as ViewRect::sim_to_canvas / canvas_to_sim in crates/nerd-margin.
export function worldToCanvas(view, width, height, x, y) {
  return [(x - view.x0) / (view.x1 - view.x0) * width,
    (view.y1 - y) / (view.y1 - view.y0) * height];
}

export function canvasToWorld(view, width, height, x, y) {
  return [view.x0 + x / width * (view.x1 - view.x0),
    view.y1 - y / height * (view.y1 - view.y0)];
}

const gap = (a, b) => (a && b ? Math.hypot(b[0] - a[0], b[1] - a[1]) : 0);

// The first `fraction` of a polyline's length, with the cut point interpolated. Null entries
// (pen lifts) are kept so the prefix still breaks where the whole line does.
export function pathFraction(points, fraction) {
  const f = Math.min(1, Math.max(0, Number.isFinite(fraction) ? fraction : 0));
  if (f >= 1) return points.slice();
  let total = 0;
  for (let i = 1; i < points.length; i++) total += gap(points[i - 1], points[i]);
  let remaining = total * f;
  const out = [];
  for (let i = 0; i < points.length; i++) {
    const p = points[i];
    if (i > 0) {
      const length = gap(points[i - 1], p);
      if (length > remaining) {
        const k = remaining / length;
        if (points[i - 1] && p && k > 0) {
          out.push([points[i - 1][0] + (p[0] - points[i - 1][0]) * k,
            points[i - 1][1] + (p[1] - points[i - 1][1]) * k]);
        }
        return out;
      }
      remaining -= length;
    }
    out.push(p);
  }
  return out;
}

// Keyboard drawing: three handles become a smooth stroke across the whole view. `left` and
// `right` are heights in percent of the view (0 bottom, 100 top); `bend` (-50..50) pushes the
// middle off the straight line by that percent, so 0 is a straight line and any other value
// a parabola. Times run at 8 ms per point so the stroke looks like a drawn one.
export function handleStroke(view, left, bend, right, count = 24) {
  const height = view.y1 - view.y0;
  const yl = view.y0 + left / 100 * height;
  const yr = view.y0 + right / 100 * height;
  const push = bend / 100 * height;
  return Array.from({ length: count }, (_, i) => {
    const t = i / (count - 1);
    return [view.x0 + (view.x1 - view.x0) * t,
      yl + (yr - yl) * t + 4 * push * t * (1 - t), i * 8];
  });
}

// Grid spacing: a major step from the 1-2-5 series at least ~70 px wide, five minors each.
export function gridSteps(min, max, pixels) {
  const rough = (max - min) / Math.max(2, Math.floor(pixels / 70));
  if (!(rough > 0) || !Number.isFinite(rough)) return { major: 1, minor: 0.2 };
  const unit = 10 ** Math.floor(Math.log10(rough));
  const major = [1, 2, 5, 10].map((n) => n * unit).find((n) => n >= rough * (1 - 1e-9));
  return { major, minor: major / 5 };
}
