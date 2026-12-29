# Content

Content is JSON under `content/`. The Rust side packs it into the binary at build time (`build.rs`, `pack.rs`) and parses it with `nerd-json`. All text is English. Every claim must be correct; advanced material is explained from intuition first, then the exact statement.

## Teaching principles

1. The world poses a situation; the player acts; the explanation arrives after the action, never before.
2. Never ask for something the player has not met in play. A "how would I know that?" moment is a bug.
3. Intuition in plain words first, then the proper term, then the exact formula, then one step further ("go deeper").
4. Concepts are small. A tier-6 concept is still one idea with its prerequisites named.
5. Every encounter teaches exactly one concept and reinforces up to two earlier ones.
6. Wrong answers are physical consequences (the bridge sags, the door stays shut), not red crosses.

## Fields, subfields, tiers

Fields: `math`, `physics`, `cs`. Tiers 0 to 9 (0 = a curious kid could do it, 9 = graduate level). Target at least 60 concepts per field in the full game; the first release carries what content workers finish, with the graph always valid.

Subfields (ids):
- math: `arith`, `alg`, `geo`, `trig`, `calc`, `linalg`, `prob`, `stat`, `comb`, `graph`, `nt`, `logic`, `proof`, `topo`, `fractal`
- physics: `kin`, `dyn`, `energy`, `rot`, `grav`, `osc`, `wave`, `optics`, `thermo`, `fluid`, `elec`, `mag`, `rel`, `quantum`
- cs: `bits`, `logic`, `algo`, `ds`, `recur`, `complexity`, `auto`, `lang`, `crypto`, `ml`, `info`, `os`, `net`, `graphics`

## Concept (`content/<field>/concepts.json`, array)

```json
{
  "id": "phys.kin.projectile",
  "field": "physics", "sub": "kin", "tier": 2,
  "title": "Projectile motion",
  "prereq": ["math.alg.quadratic", "phys.kin.velocity"],
  "tags": ["parabola", "gravity"],
  "zone": "Basecamp Bernoulli",
  "scene": "A snowball cannon on the canteen roof must clear the fence; the player sketches the arc.",
  "teachers": ["enc.margin.parabola_cannon", "enc.npc.snowball_range"],
  "eureka": "eur.phys.projectile"
}
```

`zone` is one of the ten zone names in docs/WORLD.md. `scene` is one sentence: what the player does in the world when they first meet the idea (never "reads" it). Files are discovered by prefix: any `content/<field>/concepts*.json`, `eureka*.json`, `encounters*.json` or `devices*.json` is loaded and merged, so several writers can own separate files.

Ids: `<field short>.<sub>.<slug>` with field shorts `math`, `phys`, `cs`. Prerequisites must exist and the graph must be acyclic (`tools/check-content.mjs` and a Rust test both enforce it).

## Eureka card (`content/<field>/eureka.json`, array)

```json
{
  "id": "eur.phys.projectile",
  "concept": "phys.kin.projectile",
  "title": "Throw it, and it draws a parabola",
  "scene": "One sentence set in the world that was just experienced.",
  "intuition": "Plain words, 2 to 4 sentences, no jargon.",
  "terms": [{"word": "parabola", "meaning": "..."}],
  "formal": "Exact statement. Maths as {{m: y = x tan θ - g x^2 / (2 v^2 cos^2 θ)}}",
  "worked": "A short worked example with numbers from the scene.",
  "deeper": "One step further, naming the next concept id in `next`.",
  "next": ["phys.dyn.air_drag"],
  "mistake": "The usual misconception and why it feels right."
}
```

Math markup inside `{{m: ...}}`: `a/b` fraction, `x^2` superscript, `x_i` subscript, `sqrt(...)`, `sum_(i=1)^n`, `int_a^b`, `lim_(x->0)`, Greek by name (`theta`, `pi`, `lambda`), `*` as dot, `->`, `<=`, `>=`, `!=`, `inf`, `nabla`, vectors as `vec(v)`, matrices as `[[a,b],[c,d]]`.

## Encounter (`content/<field>/encounters.json`, array)

```json
{
  "id": "enc.margin.parabola_cannon",
  "kind": "margin",
  "teaches": "phys.kin.projectile",
  "reinforces": ["math.alg.quadratic"],
  "difficulty": 2,
  "zones": ["Landing Cove", "Basecamp Bernoulli"],
  "params": {"gravity": [4.9, 9.8], "target_dist": [8, 24], "obstacle": [0, 1]},
  "setup": "Short scene text the UI shows as the situation.",
  "goal": "target_hit",
  "hints": ["Hint one (nudge)", "Hint two (stronger)", "Hint three (nearly the answer)"],
  "script": {"intro": "dlg.cannon.intro", "success": "dlg.cannon.win", "fail": "dlg.cannon.miss"}
}
```

Kinds: `margin` (sketch puzzle), `npc` (conversation puzzle), `device` (lab device or door), `creature` (match a law), `discovery` (random find), `explore` (navigation or measurement). Goals are implemented in Rust (`nerd-margin` or `nerd-game`); content may only reference goal ids that exist in `docs/GOALS.md`.

## Device (`content/<field>/devices.json`, array)

Every `device` encounter has one model here: the controls the player turns, and the law that answers. The panel shows `brief` with this visit's numbers in it, the controls, and one meter for each reading. The device works while every reading with a goal meets it.

```json
{
  "encounter": "enc.device.cart_spring_bench",
  "title": "Spring cart",
  "brief": "Cart one has {m} kg. The card asks it to gain {gain} m/s every second.",
  "vars": {"m": [1, 6, 1], "gain": [0.5, 3, 0.5]},
  "controls": [{"id": "a", "label": "Pull on cart one", "unit": "N", "max": 20, "step": 0.5}],
  "readings": [{"label": "Cart one gains", "unit": "m/s²", "is": "a / m", "target": "gain"}]
}
```

- `vars`: numbers drawn from the encounter's seed, `[low, high, step]`. `lets`: numbers derived from them by a formula, in order.
- Controls: `min` (0), `max`, `step` (1), `start` (`min`; a number or a formula), `unit`. A control with `words` is a switch or a selector with one word for each position, counted from 0.
- Readings: `is` is a formula over every name; the goal is `target` with an optional `tol`, `at_least` or `at_most`, each a number or a formula. A reading without a goal is shown for information. `words` names the whole values from 0. `caesar` shows a text with its letters shifted by the reading.
- Formulas: `+ - * / ^`, comparisons (1 or 0), parentheses, `pi`, and `abs min max floor ceil round sqrt exp ln log2 sin cos tan atan erf mod powmod band and or not xor if pick`. Angles are degrees. `pick(n, a, b, c)` is the n-th of the rest, from 0. `seen` counts the different settings tried so far.
- A reading shows a consequence (rope left over, a lamp, a landing height), never "wrong". The numbers in `brief` and the setup must be enough to work the answer out.

`cargo test -p nerd-game --test devices` solves every device on 24 seeds. It refuses one that cannot be solved, starts solved, is solved by leaving every slider in the middle, or is too easy to hit by luck.

## Dialogue grammar (`content/dialogue/*.json`)

Symbols expand to lists of templates; each template has `tags` (tone, topic, role) and `weight`. NPC speech nets pick an act (`greet`, `explain`, `ask`, `joke`, `hint`, `gossip`, `worry`, `farewell`), a topic and a tone; the grammar yields candidate sentences; the net ranks them. Keep each line under 140 characters and in the speaker's voice. No quizzes: characters wonder aloud, challenge, or ask for help.

## Conversations (`content/dialogue/talks.json`)

Every `npc` encounter has one talk, keyed by its encounter id:

```json
"enc.npc.mika_key": {
  "speaker": "mika",
  "beats": [{
    "says": "Twelve drawers, one key. What is the plan?",
    "answers": [
      {"say": "Start at one end and open each drawer once.", "reply": "No skipping, no repeats. Boring. I love it."},
      {"say": "Keep picking drawers at random.", "reply": "That is how I met drawer three so often."}
    ]
  }]
}
```

- `speaker` is a cast id, or a resident's name starting with "The".
- The first answer moves the talk on; the page shows them in random order, with a line to leave added at the end. Two or three answers for each beat.
- The first beat finds the idea, the second puts it to work.
- A wrong answer is something a sensible person might say. Its reply is what would happen, in the speaker's voice, never "wrong". It then leaves the list, so every talk can be finished.
- Lines stay under 140 characters. The right answer must not be the longest one as a rule; the check counts.

## Genius Ladder

For each field the Notebook shows tiers 0 to 9 as steps. A tier unlocks when enough concepts at that tier are mastered (BKT mastery above 0.8). The ladder is progress feedback only; it never blocks play.
