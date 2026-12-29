#!/usr/bin/env node
/**
 * Content validator for The Nerd Game.
 * Validates content/{math,physics,cs}/{concepts,eureka,encounters}.json
 * and content/dialogue/*.json against docs/CONTENT.md and docs/GOALS.md.
 *
 * Usage:
 *   node tools/check-content.mjs [--allow-empty]
 */

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';

const ROOT = path.resolve(import.meta.dirname, '..');
const CONTENT_DIR = path.join(ROOT, 'content');
const GOALS_PATH = path.join(ROOT, 'docs', 'GOALS.md');

const FIELDS = ['math', 'physics', 'cs'];
const FIELD_SHORT = { math: 'math', physics: 'phys', cs: 'cs' };

const SUBFIELDS = {
  math: new Set([
    'arith', 'alg', 'geo', 'trig', 'calc', 'linalg', 'prob', 'stat',
    'comb', 'graph', 'nt', 'logic', 'proof', 'topo', 'fractal',
  ]),
  physics: new Set([
    'kin', 'dyn', 'energy', 'rot', 'grav', 'osc', 'wave', 'optics',
    'thermo', 'fluid', 'elec', 'mag', 'rel', 'quantum',
  ]),
  cs: new Set([
    'bits', 'logic', 'algo', 'ds', 'recur', 'complexity', 'auto', 'lang',
    'crypto', 'ml', 'info', 'os', 'net', 'graphics',
  ]),
};

const ENCOUNTER_KINDS = new Set([
  'margin', 'npc', 'device', 'creature', 'discovery', 'explore',
]);

const DIALOGUE_META_KEYS = new Set([
  'id', 'tag', 'tags', 'tone', 'topic', 'role', 'act', 'speaker', 'npc', 'key', 'type',
]);

const args = new Set(process.argv.slice(2));
if (args.has('--help') || args.has('-h')) {
  console.log('Usage: node tools/check-content.mjs [--allow-empty]');
  process.exit(0);
}
const allowEmpty = args.has('--allow-empty');

const errors = [];
const warnings = [];

function err(msg) {
  errors.push(msg);
}

function warn(msg) {
  warnings.push(msg);
}

function readJson(filePath) {
  const rel = path.relative(ROOT, filePath);
  let raw;
  try {
    raw = fs.readFileSync(filePath, 'utf8');
  } catch (e) {
    err(`${rel}: cannot read file (${e.message})`);
    return null;
  }
  try {
    return JSON.parse(raw);
  } catch (e) {
    err(`${rel}: invalid JSON (${e.message})`);
    return null;
  }
}

function loadGoalIds() {
  if (!fs.existsSync(GOALS_PATH)) {
    return null;
  }
  const text = fs.readFileSync(GOALS_PATH, 'utf8');
  const ids = new Set();

  for (const line of text.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('|--') || trimmed.startsWith('| --')) continue;

    // Markdown table row: | `goal_id` | ... or | goal_id | ...
    if (trimmed.startsWith('|')) {
      const cols = trimmed.split('|').map((c) => c.trim());
      const first = cols[1] || '';
      const m = first.match(/^`?([a-z][a-z0-9_]+)`?$/);
      if (m && m[1] !== 'id' && m[1] !== 'goal') {
        ids.add(m[1]);
      }
      continue;
    }

    // Bullet item: - `goal_id` ... or * `goal_id` ...
    const bullet = trimmed.match(/^[-*]\s+`([a-z][a-z0-9_]+)`/);
    if (bullet) {
      ids.add(bullet[1]);
      continue;
    }

    // Heading: ### `goal_id` or ### goal_id
    const heading = trimmed.match(/^#{2,4}\s+`?([a-z][a-z0-9_]+)`?/);
    if (heading) {
      ids.add(heading[1]);
    }
  }

  return ids;
}

function isNonEmptyString(v) {
  return typeof v === 'string' && v.trim().length > 0;
}

function listJsonFiles(dir) {
  if (!fs.existsSync(dir)) return [];
  return fs.readdirSync(dir)
    .filter((f) => f.endsWith('.json'))
    .sort()
    .map((f) => path.join(dir, f));
}

function listPrefixedJsonFiles(dir, prefix) {
  if (!fs.existsSync(dir)) return [];
  return fs.readdirSync(dir)
    .filter((f) => f.startsWith(prefix) && f.endsWith('.json'))
    .sort()
    .map((f) => path.join(dir, f));
}

// Check if content directory has any JSON files at all
const allFoundJson = [
  ...FIELDS.flatMap((f) => listJsonFiles(path.join(CONTENT_DIR, f))),
  ...listJsonFiles(path.join(CONTENT_DIR, 'dialogue')),
];

if (allFoundJson.length === 0) {
  if (allowEmpty) {
    warn('content/ has no JSON files yet (--allow-empty: skipping strict presence checks).');
    printSummary({}, {}, {}, new Array(10).fill(0), 0);
    process.exit(0);
  } else {
    err('content/ has no JSON files. Pass --allow-empty if content is not authored yet.');
  }
}

const goalIds = loadGoalIds();
if (goalIds === null) {
  warn('docs/GOALS.md not found; skipping goal ID membership check.');
} else if (goalIds.size === 0) {
  warn('docs/GOALS.md found but no goal IDs were parsed; skipping goal ID membership check.');
}

const conceptsById = new Map();
const eurekaById = new Map();
const encountersById = new Map();

const conceptCountsByField = { math: 0, physics: 0, cs: 0 };
const eurekaCountsByField = { math: 0, physics: 0, cs: 0 };
const encounterCountsByField = { math: 0, physics: 0, cs: 0 };
const tierCounts = new Array(10).fill(0);

// 1. Load & validate per-field files
for (const field of FIELDS) {
  const fieldDir = path.join(CONTENT_DIR, field);

  // concepts*.json
  const conceptFiles = listPrefixedJsonFiles(fieldDir, 'concepts');
  if (conceptFiles.length === 0) {
    if (!allowEmpty) err(`content/${field}/concepts*.json: missing required file(s)`);
  }
  for (const conceptsPath of conceptFiles) {
    const relName = path.basename(conceptsPath);
    const data = readJson(conceptsPath);
    if (data !== null) {
      if (!Array.isArray(data)) {
        err(`content/${field}/${relName}: root must be a JSON array`);
      } else {
        data.forEach((c, idx) => {
          const loc = `content/${field}/${relName}[${idx}]`;
          if (!c || typeof c !== 'object' || Array.isArray(c)) {
            err(`${loc}: entry must be an object`);
            return;
          }

          const required = ['id', 'field', 'sub', 'tier', 'title', 'prereq', 'tags', 'teachers', 'eureka'];
          for (const key of required) {
            if (!(key in c)) err(`${loc} (${c.id ?? '?'}): missing required field '${key}'`);
          }

          if (c.field !== field) {
            err(`${loc} (${c.id ?? '?'}): field '${c.field}' must match directory '${field}'`);
          }
          if (!FIELDS.includes(c.field)) {
            err(`${loc}: invalid field '${c.field}'`);
          }
          if (!SUBFIELDS[field].has(c.sub)) {
            err(`${loc} (${c.id ?? '?'}): invalid subfield '${c.sub}' for '${field}'`);
          }
          if (!Number.isInteger(c.tier) || c.tier < 0 || c.tier > 9) {
            err(`${loc} (${c.id ?? '?'}): tier must be integer 0..=9, got ${JSON.stringify(c.tier)}`);
          } else {
            tierCounts[c.tier]++;
          }
          if (!isNonEmptyString(c.title)) {
            err(`${loc} (${c.id ?? '?'}): title must be a non-empty string`);
          }

          const expectedPrefix = `${FIELD_SHORT[field]}.${c.sub}.`;
          if (!isNonEmptyString(c.id)) {
            err(`${loc}: id must be a non-empty string`);
          } else {
            if (!c.id.startsWith(expectedPrefix) || !/^[a-z]+\.[a-z]+\.[a-z0-9_]+$/.test(c.id)) {
              err(`${loc}: id '${c.id}' must match '<field_short>.<sub>.<slug>' (${expectedPrefix}<slug> with [a-z0-9_]+)`);
            }
            if (conceptsById.has(c.id)) {
              err(`${loc}: duplicate concept id '${c.id}'`);
            } else {
              conceptsById.set(c.id, { ...c, _loc: loc });
              conceptCountsByField[field]++;
            }
          }

          if (!Array.isArray(c.prereq)) err(`${loc} (${c.id ?? '?'}): prereq must be an array`);
          if (!Array.isArray(c.tags)) err(`${loc} (${c.id ?? '?'}): tags must be an array`);
          if (!Array.isArray(c.teachers)) err(`${loc} (${c.id ?? '?'}): teachers must be an array`);
          if (!isNonEmptyString(c.eureka)) err(`${loc} (${c.id ?? '?'}): eureka must be a non-empty string`);
        });
      }
    }
  }

  // eureka*.json
  const eurekaFiles = listPrefixedJsonFiles(fieldDir, 'eureka');
  if (eurekaFiles.length === 0) {
    if (!allowEmpty) err(`content/${field}/eureka*.json: missing required file(s)`);
  }
  for (const eurekaPath of eurekaFiles) {
    const relName = path.basename(eurekaPath);
    const data = readJson(eurekaPath);
    if (data !== null) {
      if (!Array.isArray(data)) {
        err(`content/${field}/${relName}: root must be a JSON array`);
      } else {
        data.forEach((e, idx) => {
          const loc = `content/${field}/${relName}[${idx}]`;
          if (!e || typeof e !== 'object' || Array.isArray(e)) {
            err(`${loc}: entry must be an object`);
            return;
          }
          const required = ['id', 'concept', 'title', 'scene', 'intuition', 'terms', 'formal', 'worked', 'deeper', 'next', 'mistake'];
          for (const key of required) {
            if (!(key in e)) err(`${loc} (${e.id ?? '?'}): missing required field '${key}'`);
          }
          if (!isNonEmptyString(e.id)) {
            err(`${loc}: id must be a non-empty string`);
          } else if (eurekaById.has(e.id)) {
            err(`${loc}: duplicate eureka id '${e.id}'`);
          } else {
            eurekaById.set(e.id, { ...e, _loc: loc });
            eurekaCountsByField[field]++;
          }
          if (!Array.isArray(e.terms)) {
            err(`${loc} (${e.id ?? '?'}): terms must be an array`);
          } else {
            e.terms.forEach((t, ti) => {
              if (!t || !isNonEmptyString(t.word) || !isNonEmptyString(t.meaning)) {
                err(`${loc} (${e.id ?? '?'}): terms[${ti}] must have non-empty 'word' and 'meaning'`);
              }
            });
          }
          if (!Array.isArray(e.next)) {
            err(`${loc} (${e.id ?? '?'}): next must be an array`);
          }
        });
      }
    }
  }

  // encounters*.json
  const encounterFiles = listPrefixedJsonFiles(fieldDir, 'encounters');
  if (encounterFiles.length === 0) {
    if (!allowEmpty) err(`content/${field}/encounters*.json: missing required file(s)`);
  }
  for (const encountersPath of encounterFiles) {
    const relName = path.basename(encountersPath);
    const data = readJson(encountersPath);
    if (data !== null) {
      if (!Array.isArray(data)) {
        err(`content/${field}/${relName}: root must be a JSON array`);
      } else {
        data.forEach((enc, idx) => {
          const loc = `content/${field}/${relName}[${idx}]`;
          if (!enc || typeof enc !== 'object' || Array.isArray(enc)) {
            err(`${loc}: entry must be an object`);
            return;
          }
          const required = ['id', 'kind', 'teaches', 'reinforces', 'difficulty', 'zones', 'params', 'setup', 'goal', 'hints', 'script'];
          for (const key of required) {
            if (!(key in enc)) err(`${loc} (${enc.id ?? '?'}): missing required field '${key}'`);
          }
          if (!isNonEmptyString(enc.id)) {
            err(`${loc}: id must be a non-empty string`);
          } else if (encountersById.has(enc.id)) {
            err(`${loc}: duplicate encounter id '${enc.id}'`);
          } else {
            encountersById.set(enc.id, { ...enc, _loc: loc });
            encounterCountsByField[field]++;
          }
          if (!ENCOUNTER_KINDS.has(enc.kind)) {
            err(`${loc} (${enc.id ?? '?'}): invalid kind '${enc.kind}'`);
          }
          if (!Array.isArray(enc.reinforces)) {
            err(`${loc} (${enc.id ?? '?'}): reinforces must be an array`);
          } else if (enc.reinforces.length > 2) {
            err(`${loc} (${enc.id ?? '?'}): reinforces may have at most 2 concepts, got ${enc.reinforces.length}`);
          }
          if (!Array.isArray(enc.zones) || enc.zones.length === 0) {
            err(`${loc} (${enc.id ?? '?'}): zones must be a non-empty array`);
          }
          if (!enc.params || typeof enc.params !== 'object' || Array.isArray(enc.params)) {
            err(`${loc} (${enc.id ?? '?'}): params must be an object`);
          }
          if (!Array.isArray(enc.hints)) {
            err(`${loc} (${enc.id ?? '?'}): hints must be an array`);
          }
          if (!enc.script || typeof enc.script !== 'object' || Array.isArray(enc.script)) {
            err(`${loc} (${enc.id ?? '?'}): script must be an object`);
          }
          if (!isNonEmptyString(enc.goal)) {
            err(`${loc} (${enc.id ?? '?'}): goal must be a non-empty string`);
          } else if (goalIds && goalIds.size > 0 && !goalIds.has(enc.goal)) {
            err(`${loc} (${enc.id ?? '?'}): goal '${enc.goal}' not found in docs/GOALS.md`);
          }
        });
      }
    }
  }
}

// 2. Cross-reference checks
for (const [id, c] of conceptsById) {
  if (Array.isArray(c.prereq)) {
    for (const p of c.prereq) {
      if (!conceptsById.has(p)) {
        err(`${c._loc} (${id}): missing prereq '${p}'`);
      }
    }
  }
  if (isNonEmptyString(c.eureka) && !eurekaById.has(c.eureka)) {
    err(`${c._loc} (${id}): missing eureka '${c.eureka}'`);
  }
  if (Array.isArray(c.teachers)) {
    for (const t of c.teachers) {
      if (!encountersById.has(t)) {
        err(`${c._loc} (${id}): missing teacher encounter '${t}'`);
      }
    }
  }
}

for (const [id, e] of eurekaById) {
  if (!conceptsById.has(e.concept)) {
    err(`${e._loc} (${id}): references unknown concept '${e.concept}'`);
  }
  if (Array.isArray(e.next)) {
    for (const n of e.next) {
      if (!conceptsById.has(n)) {
        err(`${e._loc} (${id}): next concept '${n}' does not exist`);
      }
    }
  }
}

// devices*.json: one model for every device encounter. The formulas are parsed, and every device is solved on
// many seeds, by `cargo test -p nerd-game --test devices`; this checks the shape without building anything.
{
  const models = new Set();
  for (const field of FIELDS) {
    const fieldDir = path.join(CONTENT_DIR, field);
    for (const file of listPrefixedJsonFiles(fieldDir, 'devices')) {
      const data = readJson(file);
      if (data === null) continue;
      if (!Array.isArray(data)) { err(`content/${field}/${path.basename(file)}: root must be a JSON array`); continue; }
      data.forEach((device, idx) => {
        const id = device?.encounter ?? '?';
        const loc = `content/${field}/${path.basename(file)}[${idx}] (${id})`;
        if (encountersById.get(id)?.kind !== 'device') err(`${loc}: encounter is not a device encounter`);
        if (models.has(id)) err(`${loc}: second model for the same encounter`);
        models.add(id);
        for (const key of ['title', 'brief']) if (!isNonEmptyString(device?.[key])) err(`${loc}: ${key} must be a non-empty string`);
        for (const key of ['controls', 'readings']) if (!Array.isArray(device?.[key]) || device[key].length === 0) err(`${loc}: ${key} must be a non-empty array`);
        if (Array.isArray(device?.readings) && !device.readings.some((r) => 'target' in r || 'at_least' in r || 'at_most' in r)) err(`${loc}: no reading has a goal`);
      });
    }
  }
  for (const [id, enc] of encountersById) {
    if (enc.kind === 'device' && !models.has(id)) err(`${enc._loc} (${id}): device encounter has no model in devices*.json`);
  }
}

for (const [id, enc] of encountersById) {
  if (!conceptsById.has(enc.teaches)) {
    err(`${enc._loc} (${id}): teaches unknown concept '${enc.teaches}'`);
  }
  if (Array.isArray(enc.reinforces)) {
    for (const r of enc.reinforces) {
      if (!conceptsById.has(r)) {
        err(`${enc._loc} (${id}): reinforces unknown concept '${r}'`);
      }
    }
  }
}

// 3. Acyclic prerequisite DAG check (Kahn's algorithm + cycle reporting)
{
  const inDegree = new Map();
  const dependents = new Map();
  for (const id of conceptsById.keys()) {
    inDegree.set(id, 0);
    dependents.set(id, []);
  }
  for (const [id, c] of conceptsById) {
    if (!Array.isArray(c.prereq)) continue;
    const seenPrereqs = new Set();
    for (const p of c.prereq) {
      if (!conceptsById.has(p) || seenPrereqs.has(p)) continue;
      seenPrereqs.add(p);
      dependents.get(p).push(id);
      inDegree.set(id, inDegree.get(id) + 1);
    }
  }

  const queue = [];
  for (const [id, deg] of inDegree) {
    if (deg === 0) queue.push(id);
  }

  let visited = 0;
  for (let head = 0; head < queue.length; head++) {
    const u = queue[head];
    visited++;
    for (const v of dependents.get(u)) {
      const nextDeg = inDegree.get(v) - 1;
      inDegree.set(v, nextDeg);
      if (nextDeg === 0) queue.push(v);
    }
  }

  if (visited < conceptsById.size) {
    const stuck = new Set([...inDegree.entries()].filter(([, d]) => d > 0).map(([id]) => id));
    const state = new Map(); // 0=unvisited, 1=visiting, 2=done
    const stack = [];
    const cycles = [];

    function findCycle(u) {
      state.set(u, 1);
      stack.push(u);
      const prereqs = conceptsById.get(u)?.prereq ?? [];
      for (const p of prereqs) {
        if (!stuck.has(p)) continue;
        const st = state.get(p) ?? 0;
        if (st === 1) {
          const idx = stack.indexOf(p);
          cycles.push([...stack.slice(idx), p].join(' -> '));
        } else if (st === 0) {
          findCycle(p);
        }
      }
      stack.pop();
      state.set(u, 2);
    }

    for (const id of stuck) {
      if ((state.get(id) ?? 0) === 0) findCycle(id);
    }

    err(`Prerequisite DAG contains cycle(s): ${cycles.length ? cycles.join('; ') : [...stuck].join(', ')}`);
  }
}

// 4. Dialogue grammar validation (content/dialogue/*.json)
const dialogueFiles = listJsonFiles(path.join(CONTENT_DIR, 'dialogue'));
for (const filePath of dialogueFiles) {
  const rel = path.relative(ROOT, filePath);
  const data = readJson(filePath);
  if (data === null) continue;
  if (path.basename(filePath) === 'talks.json') { checkTalks(rel, data); continue; }

  function checkDialogueNode(node, nodePath, parentKey = '') {
    if (typeof node === 'string') {
      if (!DIALOGUE_META_KEYS.has(parentKey) && node.length > 140) {
        err(`${rel} (${nodePath}): dialogue line exceeds 140 chars (${node.length}): "${node.slice(0, 60)}..."`);
      }
      return;
    }
    if (Array.isArray(node)) {
      if (DIALOGUE_META_KEYS.has(parentKey)) return;
      node.forEach((item, i) => checkDialogueNode(item, `${nodePath}[${i}]`, parentKey));
      return;
    }
    if (node && typeof node === 'object') {
      if ('weight' in node && (typeof node.weight !== 'number' || node.weight <= 0)) {
        err(`${rel} (${nodePath}): weight must be a positive number`);
      }
      if ('tags' in node && !Array.isArray(node.tags)) {
        err(`${rel} (${nodePath}): tags must be an array`);
      }
      for (const [k, v] of Object.entries(node)) {
        if (DIALOGUE_META_KEYS.has(k)) continue;
        checkDialogueNode(v, nodePath ? `${nodePath}.${k}` : k, k);
      }
    }
  }

  checkDialogueNode(data, '$');
}

// Conversations: one for every npc encounter, short lines, and a right answer that its length does not betray.
function checkTalks(rel, talks) {
  let beats = 0;
  let longest = 0;
  for (const [id, talk] of Object.entries(talks)) {
    const loc = `${rel} (${id})`;
    if (encountersById.get(id)?.kind !== 'npc') err(`${loc}: is not an npc encounter`);
    if (!isNonEmptyString(talk?.speaker)) err(`${loc}: speaker must be a non-empty string`);
    if (!Array.isArray(talk?.beats) || talk.beats.length === 0) { err(`${loc}: beats must be a non-empty array`); continue; }
    for (const beat of talk.beats) {
      const answers = Array.isArray(beat?.answers) ? beat.answers : [];
      if (answers.length < 2 || answers.length > 3) { err(`${loc}: a beat needs two or three answers`); continue; }
      const lines = [beat.says, ...answers.flatMap((a) => [a?.say, a?.reply])];
      for (const line of lines) {
        if (!isNonEmptyString(line)) err(`${loc}: empty line`);
        else if (line.length > 140) err(`${loc}: line exceeds 140 chars (${line.length}): "${line.slice(0, 60)}..."`);
      }
      beats += 1;
      if (answers.slice(1).every((a) => String(a?.say).length < String(answers[0]?.say).length)) longest += 1;
    }
  }
  for (const [id, enc] of encountersById) if (enc.kind === 'npc' && !(id in talks)) err(`${enc._loc} (${id}): npc encounter has no talk in ${rel}`);
  if (longest * 3 > beats) err(`${rel}: the right answer is the longest one in ${longest} of ${beats} beats; even the lengths out`);
}

function printSummary(cCounts, eCounts, encCounts, tCounts, dlgCount) {
  console.log('=== Content Check Summary ===');
  for (const f of FIELDS) {
    console.log(
      `  ${f.padEnd(8)} concepts=${cCounts[f] ?? 0}  eureka=${eCounts[f] ?? 0}  encounters=${encCounts[f] ?? 0}`
    );
  }
  console.log(`  dialogue files=${dlgCount}`);
  const tierStr = tCounts.map((n, i) => `T${i}:${n}`).join(' ');
  console.log(`  tiers    ${tierStr}`);

  if (warnings.length > 0) {
    console.log(`\nWarnings (${warnings.length}):`);
    for (const w of warnings) console.log(`  WARN: ${w}`);
  }
  if (errors.length > 0) {
    console.error(`\nErrors (${errors.length}):`);
    for (const e of errors) console.error(`  ERR: ${e}`);
  } else {
    console.log('\nResult: PASS');
  }
}

printSummary(
  conceptCountsByField,
  eurekaCountsByField,
  encounterCountsByField,
  tierCounts,
  dialogueFiles.length
);

process.exit(errors.length > 0 ? 1 : 0);
