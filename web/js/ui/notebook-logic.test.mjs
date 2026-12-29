import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cardMetadata, filterCards, justLearned, ladderProgress } from './notebook-logic.mjs';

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

test('one new card is something just learned, a refresh changes nothing', () => {
  const [a, b, c] = ['a', 'b', 'c'].map((id) => ({ id }));
  assert.equal(justLearned([a], [a, b]), b);
  assert.equal(justLearned(undefined, [a]), a);
  assert.equal(justLearned([a, b], [{ id: 'a', fading: true }, b]), undefined, 'the same notes, one fading');
  assert.equal(justLearned([a], [a, b, c]), null, 'a loaded game');
  assert.equal(justLearned([a, b], []), null, 'a new game');
});
