import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cardMetadata, filterCards, ladderProgress } from './notebook-logic.mjs';

test('filters only the selected field by title or tags without case sensitivity', () => {
  const cards = [{ field: 'math', title: 'Arc', tags: ['Gravity'] },
    { field: 'physics', title: 'Gravity' }];
  assert.deepEqual(filterCards(cards, 'math', ' GRAV '), [cards[0]]);
  assert.deepEqual(filterCards(cards, 'math', 'arc'), [cards[0]]);
  assert.deepEqual(filterCards(cards, 'cs', ''), []);
});

test('card metadata handles missing and malformed fields', () => {
  assert.deepEqual(cardMetadata({ tier: 0, tags: ['gravity', '', null] }), ['Tier 0', 'gravity']);
  assert.deepEqual(cardMetadata({ tier: 10, tags: 'no' }), []);
  assert.deepEqual(cardMetadata({ tier: 2, fading: true }), ['Fading', 'Tier 2']);
  assert.deepEqual(cardMetadata(), []);
});

test('clamps malformed ladder values', () => {
  assert.deepEqual(ladderProgress({ tier: 15, progress: -1 }), { tier: 9, progress: 0 });
  assert.deepEqual(ladderProgress({ tier: NaN, progress: Infinity }), { tier: 0, progress: 0 });
});
