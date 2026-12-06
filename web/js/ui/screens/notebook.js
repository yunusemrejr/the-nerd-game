import { filterCards, ladderProgress } from '../notebook-logic.mjs';
import { mathmlFragment } from '../mathml.js';

export function renderNotebook(ctx) {
  const { state, render, node, btn, display, panel } = ctx;
  const appendMetadata = (parent, card) => {
    if (Number.isInteger(card.tier) && card.tier >= 0 && card.tier <= 9) {
      parent.append(node('span', 'tier-chip', `Tier ${card.tier}`));
    }
    if (Array.isArray(card.tags)) {
      card.tags.filter((tag) => typeof tag === 'string' && tag.trim()).forEach((tag) => {
        parent.append(node('span', 'tier-chip', tag));
      });
    }
  };
  const box = panel('Notebook');
  box.classList.add('notebook');
  const fields = [['math', 'Math'], ['physics', 'Physics'], ['cs', 'Computer science']];
  const tabs = node('div', 'tabs');
  tabs.setAttribute('role', 'tablist');
  tabs.setAttribute('aria-label', 'Field');
  fields.forEach(([field, label], index) => {
    const tab = btn(label, () => { state.field = field; state.notebookCard = null; render(); });
    tab.setAttribute('role', 'tab');
    tab.setAttribute('aria-selected', String(state.field === field));
    tab.tabIndex = state.field === field ? 0 : -1;
    tab.addEventListener('keydown', (event) => {
      if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
      event.preventDefault();
      const next = event.key === 'Home' ? 0 : event.key === 'End' ? fields.length - 1
        : (index + (event.key === 'ArrowRight' ? 1 : -1) + fields.length) % fields.length;
      state.field = fields[next][0];
      state.notebookCard = null;
      render();
      document.querySelector('.notebook [role=tab][aria-selected=true]')?.focus();
    });
    tabs.append(tab);
  });
  box.append(tabs);
  const body = node('div', 'notebook-body');
  const sidebar = node('div', 'notebook-index');
  const ladder = ladderProgress(state.notebook.ladder?.[state.field]);
  sidebar.append(node('h3', null, 'Genius Ladder'));
  const rungs = node('ol', 'ladder');
  for (let i = 0; i < 10; i++) {
    const rung = node('li', i === ladder.tier ? 'current' : null, String(i));
    if (i === ladder.tier) rung.setAttribute('aria-current', 'step');
    rungs.append(rung);
  }
  sidebar.append(rungs, node('p', 'ladder-label', `Tier ${ladder.tier} · ${Math.round(ladder.progress * 100)}% to next tier`));
  const progress = node('progress');
  progress.max = 1;
  progress.value = ladder.progress;
  progress.setAttribute('aria-label', 'Progress to next tier');
  sidebar.append(progress);
  const cards = Array.isArray(state.notebook.cards) ? state.notebook.cards : [];
  const search = node('input');
  search.type = 'search';
  search.placeholder = 'Search notes';
  search.setAttribute('aria-label', 'Search notes');
  search.value = state.notebookQuery || '';
  const list = node('div', 'notebook-list');
  const updateList = () => {
    list.replaceChildren();
    const matches = filterCards(cards, state.field, search.value);
    if (!matches.length) list.append(node('p', null, cards.some((card) => card.field === state.field)
      ? 'No notes match your search.' : 'No notes yet.'));
    matches.forEach((card) => {
      const open = btn(card.title || 'Untitled', () => { state.notebookCard = card.id; render(); });
      open.className = 'notebook-card-link';
      appendMetadata(open, card);
      list.append(open);
    });
  };
  search.addEventListener('input', () => { state.notebookQuery = search.value; updateList(); });
  sidebar.append(search, list);
  updateList();
  body.append(sidebar);
  const card = cards.find((item) => item.field === state.field && item.id === state.notebookCard);
  if (card) {
    box.classList.add('has-card');
    const article = node('article', 'card');
    const back = btn('Back to notes', () => { state.notebookCard = null; render(); });
    back.className = 'notebook-back';
    article.append(back, display('h2', card.title || '', 25));
    const metadata = node('div', 'card-metadata');
    appendMetadata(metadata, card);
    article.append(metadata);
    if (card.scene) article.append(node('p', 'card-scene', card.scene));
    const appendRich = (text) => {
      const p = node('p');
      try {
        for (const part of mathmlFragment(String(text))) {
          p.append(part.type === 'math' ? part.dom : document.createTextNode(
            part.value.replace(/\{\{\s*m:\s*([\s\S]*?)\s*\}\}/g, '$1'),
          ));
        }
      } catch {
        p.textContent = String(text).replace(/\{\{m:\s*([\s\S]*?)\}\}/g, '$1');
      }
      return p;
    };
    if (card.intuition) article.append(node('h3', null, 'Intuition'), appendRich(card.intuition));
    if (Array.isArray(card.terms) && card.terms.length) {
      article.append(node('h3', null, 'Terms'));
      const terms = node('div', 'notebook-terms');
      card.terms.forEach((term) => {
        const detail = node('details');
        detail.append(node('summary', null, term.word), node('p', null, term.meaning));
        terms.append(detail);
      });
      article.append(terms);
    }
    for (const [key, label] of [['formal', 'Formal'], ['worked', 'Worked example'], ['deeper', 'Go deeper']]) {
      if (card[key]) article.append(node('h3', null, label), appendRich(card[key]));
    }
    for (const next of card.next || []) {
      const target = cards.find((item) => item.concept === next);
      const link = btn(target ? target.title : `${next} · not met yet`, () => {
        state.field = target.field; state.notebookCard = target.id; render();
      });
      link.disabled = !target;
      article.append(link);
    }
    if (card.mistake) {
      const mistake = node('aside', 'notebook-mistake');
      mistake.append(node('h3', null, 'A common mistake'), appendRich(card.mistake));
      article.append(mistake);
    }
    body.append(article);
  }
  box.append(body);
}
