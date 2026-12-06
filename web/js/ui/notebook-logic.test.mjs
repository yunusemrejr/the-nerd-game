import { test } from 'node:test';
import assert from 'node:assert/strict';
import { filterCards, ladderProgress } from './notebook-logic.mjs';

test('filters only the selected field by title or tags without case sensitivity', () => {
  const cards = [{ field: 'math', title: 'Arc', tags: ['Gravity'] },
    { field: 'physics', title: 'Gravity' }];
  assert.deepEqual(filterCards(cards, 'math', ' GRAV '), [cards[0]]);
  assert.deepEqual(filterCards(cards, 'math', 'arc'), [cards[0]]);
  assert.deepEqual(filterCards(cards, 'cs', ''), []);
});

test('clamps malformed ladder values', () => {
  assert.deepEqual(ladderProgress({ tier: 15, progress: -1 }), { tier: 9, progress: 0 });
  assert.deepEqual(ladderProgress({ tier: NaN, progress: Infinity }), { tier: 0, progress: 0 });
});
