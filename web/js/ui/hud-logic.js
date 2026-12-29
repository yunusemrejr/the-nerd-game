// Pure helpers for the HUD and dialogue screens. No DOM access, so they can be
// tested with `node --test web/js/ui/hud-logic.test.mjs`.

const TWO_PI = Math.PI * 2;

/** Heading in radians (clockwise from north) to whole degrees in 0..359. */
export function headingDegrees(radians) {
  const value = Number(radians);
  if (!Number.isFinite(value)) {
    return 0;
  }
  const turns = ((value % TWO_PI) + TWO_PI) % TWO_PI;
  return Math.round(turns * 180 / Math.PI) % 360;
}

/**
 * Compass track position. The track holds three 360 degree cycles; the
 * middle one is shown. Returns the distance in px from the track's left edge
 * to the current heading.
 */
export function compassOffset(radians, pxPerDegree) {
  const degrees = ((Number(radians) || 0) * 180 / Math.PI % 360 + 360) % 360;
  return (360 + degrees) * pxPerDegree;
}

/** True when two headings are so far apart that an eased move would spin backwards. */
export function isHeadingJump(previousRadians, nextRadians) {
  const a = headingDegrees(previousRadians);
  const b = headingDegrees(nextRadians);
  return Math.abs(a - b) > 180;
}

/**
 * Typewriter over a list of lines. Lines appear one after another with a short
 * pause between them. `view()` returns the lines started so far; the last one
 * is the line being typed while `typingIndex` is not -1.
 */
export function createTypewriter(lines, { msPerChar = 24, pauseMs = 260 } = {}) {
  const list = (Array.isArray(lines) ? lines : []).map((line) => Array.from(String(line)));
  const starts = [];
  let total = 0;
  list.forEach((chars, index) => {
    starts.push(total);
    total += chars.length * msPerChar + (index < list.length - 1 ? pauseMs : 0);
  });
  let elapsed = 0;
  return {
    tick(deltaMs) {
      elapsed = Math.min(total, elapsed + Math.max(0, Number(deltaMs) || 0));
    },
    skip() {
      elapsed = total;
    },
    get finished() {
      return elapsed >= total;
    },
    view() {
      const shown = [];
      let typingIndex = -1;
      list.forEach((chars, index) => {
        if (elapsed < starts[index]) {
          return;
        }
        const typed = Math.min(chars.length, Math.floor((elapsed - starts[index]) / msPerChar));
        shown.push(chars.slice(0, typed).join(''));
        if (typed < chars.length) {
          typingIndex = index;
        }
      });
      return { shown, typingIndex };
    },
  };
}

const WINDS = ['north', 'north-east', 'east', 'south-east', 'south', 'south-west', 'west', 'north-west'];

/** Compass direction in radians (clockwise from north, which is negative z) from one map point to another. */
export function bearing(from, to) {
  return Math.atan2(to[0] - from[0], -(to[1] - from[1]));
}

/** The nearest of the eight winds. */
export function windName(radians) {
  return WINDS[Math.round(headingDegrees(radians) / 45) % 8];
}

/** Metres for the eye: whole below 100, then tens, then kilometres. */
export function distanceText(metres) {
  const value = Number(metres);
  if (!Number.isFinite(value) || value < 0) return '';
  if (value < 100) return `${Math.round(value)} m`;
  if (value < 995) return `${Math.round(value / 10) * 10} m`;
  return `${(value / 1000).toFixed(1)} km`;
}

/**
 * Where the quest pin sits on the compass, in px from its middle. A quest
 * outside the strip is held at the edge it lies beyond, and says so.
 */
export function compassPin(view, target, pxPerDegree, halfWidth) {
  const turn = ((target - view) * 180 / Math.PI % 360 + 540) % 360 - 180;
  const x = turn * pxPerDegree;
  const edge = Math.max(0, halfWidth);
  if (Math.abs(x) <= edge) return { x, side: '' };
  return { x: Math.sign(x) * edge, side: x < 0 ? 'left' : 'right' };
}

function clamp(value, low, high) {
  return Math.max(low, Math.min(high, value));
}

/**
 * Places a speech bubble above a head anchor and keeps it inside the viewport.
 * It flips below the anchor when there is no room above, and stays clear of
 * the dialogue strip (`bottomSafe` px at the bottom). `tailX` is where the
 * pointer sits inside the bubble, measured from its left edge.
 */
export function clampBubble({
  anchorX,
  anchorY,
  width,
  height,
  viewWidth,
  viewHeight,
  margin = 8,
  gap = 14,
  topSafe = 0,
  bottomSafe = 0,
}) {
  const left = clamp(anchorX - width / 2, margin, Math.max(margin, viewWidth - width - margin));
  const aboveTop = anchorY - gap - height;
  const above = aboveTop >= topSafe + margin;
  const lowest = Math.max(margin, viewHeight - bottomSafe - height - margin);
  const top = above ? aboveTop : clamp(anchorY + gap, topSafe + margin, lowest);
  const tailX = clamp(anchorX - left, 16, Math.max(16, width - 16));
  return { left, top, placement: above ? 'above' : 'below', tailX };
}

/**
 * Position of a map point on a ring dial of `dialRadius` px. The map is north
 * up (north is negative z). Points beyond `radius` metres are pinned to the
 * rim and flagged `rim`, so a distant quest marker still points the way.
 */
export function projectPoi(poi, player, radius, dialRadius) {
  const scale = dialRadius / Math.max(1, Number(radius) || 1);
  const dx = (Number(poi.x) - Number(player?.[0] || 0)) * scale;
  const dy = (Number(poi.z) - Number(player?.[1] || 0)) * scale;
  const distance = Math.hypot(dx, dy);
  if (distance <= dialRadius) {
    return { x: dx, y: dy, rim: false };
  }
  return { x: dx * dialRadius / distance, y: dy * dialRadius / distance, rim: true };
}

/**
 * Display strength of an ambient speech chip (ABI label kind 6) from `aux`:
 * 0 hides it, 1 shows it fully; a missing or non-finite value counts as shown,
 * because a label that the core listed is meant to be visible.
 */
export function chipOpacity(aux) {
  const value = Number(aux);
  if (!Number.isFinite(value)) {
    return 1;
  }
  return clamp(value, 0, 1);
}

/** In-game reduce-motion setting or the system preference. Safe outside a browser. */
export function prefersReducedMotion(settings) {
  if (settings?.reduce_motion) {
    return true;
  }
  return typeof matchMedia === 'function'
    && matchMedia('(prefers-reduced-motion: reduce)').matches;
}
