export function filterCards(cards, field, query = '') {
  const needle = String(query).trim().toLocaleLowerCase();
  return (Array.isArray(cards) ? cards : []).filter((card) => card.field === field
    && [card.title, ...(Array.isArray(card.tags) ? card.tags : [])]
      .some((value) => String(value ?? '').toLocaleLowerCase().includes(needle)));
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
