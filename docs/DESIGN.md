# Design system

Subject: a student's field notebook laid over a frozen island. Everything the player reads is drawn on notebook paper in pen. Everything the player sees in 3D is the world under that paper.

## Palette (sRGB hex, derived in OKLCH from the subject)

| Role | Hex | Use |
| --- | --- | --- |
| Frost paper | `#EEF3FA` | UI panels, notebook pages |
| Paper shade | `#DCE5F2` | panel fills, pressed states |
| Grid line | `#B8C7E0` | graph-paper grid inside panels, 8 px cell |
| Night ink | `#0F1B3D` | text, outlines |
| Soft ink | `#3A4A78` | secondary text |
| Blue pen | `#2457E6` | given by the world (system curves, fixed values) |
| Red pen | `#F0412D` | yours (strokes, answers, the player) |
| Green pen | `#1FA971` | verified, solved |
| Highlighter | `#FFD23F` | attention, hints, the next thing to do (used as a marker band behind text) |
| Lab amber | `#FFB04A` | warm windows, lamps (3D and UI warm light) |

Rules: pen colours are never decoration; each means one thing. Panels are paper with a graph grid, never glass, never glow, never a gradient wash. No thick coloured side border on cards. No monospace except real code in computer-science lessons. No dark grey UI.

Scene palette (3D): snow `#E9EEF5` lit, `#9FAFD8` in shadow, spruce `#1E4A47` to moss `#6F8F3A`, rock `#7C8296`, lab brick `#B5533C`, roofs `#33406B`, sky day `#8FA3D9` to `#F3C9B8` at the horizon, night `#0A1030`, aurora `#3DFFA8` into `#7A5CFF`. Warm light only comes from windows, lamps, fires and the sun at its lowest.

## Type

- Display: a geometric face constructed in code (`web/js/ui/glyphs.js`): a grid of arcs and bars, drawn as SVG paths, animated with stroke draw-on. Used for the title, zone names, and Eureka card titles only.
- Text: the platform UI stack (`system-ui, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif`). Nothing is downloaded or bundled.
- Maths: native MathML (`<math>`), generated from a small markup (`{{m: ...}}`) by `web/js/ui/mathml.js`.
- Scale (px, 1.25 ratio from 16): 13, 16, 20, 25, 31, 39, 49, 61. Weights 400 and 700 only.

## Shape and spacing

- 4 px base unit; paddings 8, 12, 16, 24, 32.
- Panels: paper with one cut corner (top-left, 12 px, `clip-path`), 2 px night-ink border drawn as a full outline. Buttons: full 2 px ink outline, flat paper fill, pressed state shifts 1 px and fills paper shade. No bottom lip, no shadow stack.
- Icons: stroke-only, 2 px, round caps, drawn in code with a seeded 0.4 px wobble so they look pen-drawn.

## Motion

Durations 120, 240, 480 ms; easing `cubic-bezier(.2,.8,.2,1)`; only transform and opacity; ink strokes draw on over 480 ms; `prefers-reduced-motion` removes draw-on and parallax. Title screen camera is slow (cinematic), gameplay UI is instant.

## Screens

1. Title: cinematic flyover of the island at dusk with aurora; the title drawn on in pen; menu: Play, Continue, Settings, Quit; any key starts.
2. Loading: real steps (wasm, world seed, first chunks, shaders) as pen ticks on a ruled line.
3. HUD: compass ribbon (top), notebook-corner tracker (top-left), margin map page (top-right, ring minimap), interaction prompt, controls pill (fades after a minute), small FPS and frame-time overlay on F3.
4. Dialogue: speech bubbles above heads, a notebook-strip choice list at the bottom.
5. The Margin: world dims, grid brightens, toolbar of four pens, equation readout in MathML, undo and submit.
6. Notebook: three tabs (Math, Physics, Computer science), Eureka cards as pasted pages, a Genius Ladder per field showing tiers 0 to 9.
7. Pause and settings: quality (Auto, Low, Medium, High), render scale, volume (master, music, effects), invert Y, reduce motion, controls list.

## Accessibility

Keyboard-complete UI, visible focus (2 px night-ink outline, 2 px offset), contrast at least 4.5:1, text scales with a setting, no information by colour alone (pens also differ by line style: given = solid, yours = solid thick, verified = double, hint = dashed).
