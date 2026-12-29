export function filterCards(cards, field, query = '') {
  const needle = String(query).trim().toLocaleLowerCase();
  return (Array.isArray(cards) ? cards : []).filter((card) => card.field === field
    && [card.title, ...(Array.isArray(card.tags) ? card.tags : [])]
      .some((value) => String(value ?? '').toLocaleLowerCase().includes(needle)));
}

/**
 * The one card that `after` has and `before` has not: something just learned. Null when there is no such
 * card or there are many (another game), undefined when both hold the same cards.
 */
export function justLearned(before, after) {
  const [had, has] = [before, after].map((cards) => (Array.isArray(cards) ? cards : []));
  const known = new Set(had.map((card) => card.id));
  const fresh = has.filter((card) => !known.has(card.id));
  if (!fresh.length && has.length === had.length) return undefined;
  return fresh.length === 1 ? fresh[0] : null;
}

export function cardMetadata(card = {}) {
  const labels = [];
  if (card.fading === true) labels.push('Fading');
  if (Number.isInteger(card.tier) && card.tier >= 0 && card.tier <= 9) labels.push(`Tier ${card.tier}`);
  if (Array.isArray(card.tags)) labels.push(...card.tags.filter((tag) => typeof tag === 'string' && tag.trim()));
  return labels;
}

export function ladderProgress(ladder = {}) {
  const tier = Number.isFinite(Number(ladder.tier)) ? Number(ladder.tier) : 0;
  const progress = Number.isFinite(Number(ladder.progress)) ? Number(ladder.progress) : 0;
  return { tier: Math.max(0, Math.min(9, Math.floor(tier))),
    progress: Math.max(0, Math.min(1, progress)) };
}
