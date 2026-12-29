import { btn, display, node, openDialog, panel, rich, title } from './dom.js';
import { renderTitle } from './screens/title.js';
import { renderLoading } from './screens/loading.js';
import { createHud } from './screens/hud.js';
import { createDialogue } from './screens/dialogue.js';
import { createSpeechChips } from './world-labels.js';
import { renderNotebook } from './screens/notebook.js';
import { renderSettings } from './screens/settings.js';
import { renderPause } from './screens/pause.js';
import { renderSlots } from './screens/slots.js';
import { renderDevice } from './screens/device.js';
import { renderMargin } from './screens/margin.js';
import { renderError, renderHidden } from './screens/error.js';
import { justLearned } from './notebook-logic.mjs';

export function initUI({ send, onMessage, onLabels, onSurface = () => {} }) {
  const root = document.getElementById('ui-root');
  if (!root || typeof send !== 'function' || typeof onMessage !== 'function'
    || typeof onLabels !== 'function') {
    throw new Error('UI bridge is incomplete');
  }

  const state = {
    screen: 'title',
    hud: null,
    quest: null,
    prompt: null,
    dialogue: null,
    margin: null,
    notebook: { cards: [], ladder: {} },
    settings: {},
    slots: [],
    map: null,
    field: 'math',
    back: null,
    hint: 0,
    strokes: [],
    labels: [],
  };

  const cmd = (command, extra = {}) => send({ c: command, ...extra });
  let dialog = null;
  let dialogOpener = null;
  let pausedByLockAt = -1e9;

  // The core sends HUD frames behind the title too, so a HUD message alone does not mean a game is running.
  const inPlay = () => !!state.hud && state.hud.mode !== 'title';

  function close() {
    // A page opened from the pause menu goes back to it.
    if (state.back && inPlay()) {
      state.screen = state.back;
      state.back = null;
      render();
      return;
    }
    state.back = null;
    if (state.screen === 'hidden' && state.beforeHidden !== 'hud') {
      // Back to whatever was open when the tab went to the background.
      state.screen = state.beforeHidden;
      // The world stood still behind every page but these two.
      if (['margin', 'device'].includes(state.screen)) cmd('resume');
      render();
      return;
    }
    // Closing the Margin or a device walks away from its encounter (a recorded soft
    // failure); every other surface just resumes play.
    const leavingEncounter = ['margin', 'device'].includes(state.screen);
    state.screen = inPlay() ? 'hud' : 'title';
    if (inPlay()) {
      cmd(leavingEncounter ? 'close' : 'resume');
    }
    render();
  }

  const ctx = {
    root,
    state,
    send,
    cmd,
    close,
    node,
    btn,
    title,
    rich,
    display: (tag, text, size, drawOn) => display(state, tag, text, size, drawOn),
    panel: (name) => {
      const box = panel({ root, close }, name);
      if (['notebook', 'device', 'settings', 'pause'].includes(state.screen)
        || state.screen.startsWith('slots-')) {
        dialog = openDialog(box, { onClose: close, returnFocus: dialogOpener });
      }
      return box;
    },
    render,
    showStats: false,
  };
  ctx.hud = createHud(ctx);
  ctx.dialogue = createDialogue(ctx);
  ctx.speechChips = createSpeechChips(ctx);
  // The same way in as the N key, so both do whatever that key does.
  ctx.openNotebook = () => document.dispatchEvent(new KeyboardEvent('keydown', { key: 'n' }));
  ctx.startGame = () => {
    state.starting = true;
    cmd('new_game');
  };

  // The key hint stays out of the way of a dialogue, the Margin and every menu.
  function syncChrome() {
    ctx.hud.setSuppressed(state.screen !== 'hud' || ctx.dialogue.open);
    onSurface(state.screen !== 'hud' ? 'panel' : ctx.dialogue.open ? 'talk' : '');
  }

  function render() {
    const modal = ['notebook', 'device', 'settings', 'pause'].includes(state.screen)
      || state.screen.startsWith('slots-');
    if (dialog) {
      dialog.close(false);
      dialog = null;
    } else if (modal && !dialogOpener) {
      dialogOpener = document.activeElement;
    }
    const restoreFocus = !modal && dialogOpener;
    if (!modal) dialogOpener = null;
    const inGame = inPlay() && state.screen !== 'title' && state.screen !== 'loading';
    if (!inGame) {
      ctx.speechChips.clear();
    }
    root.replaceChildren(...(inGame ? [ctx.hud.el, ctx.speechChips.el, ctx.dialogue.el] : []));
    if (restoreFocus?.isConnected) restoreFocus.focus();
    syncChrome();
    if (state.screen === 'title') {
      renderTitle(ctx);
      return;
    }
    if (state.screen === 'loading') {
      renderLoading(ctx);
      return;
    }
    if (state.screen === 'margin') {
      renderMargin(ctx);
    } else if (state.screen === 'notebook') {
      renderNotebook(ctx);
    } else if (state.screen === 'device') {
      renderDevice(ctx);
    } else if (state.screen === 'settings') {
      renderSettings(ctx);
    } else if (state.screen === 'pause') {
      renderPause(ctx);
    } else if (state.screen.startsWith('slots-')) {
      renderSlots(ctx);
    } else if (state.screen === 'error') {
      renderError(ctx);
    } else if (state.screen === 'hidden') {
      renderHidden(ctx);
    }
    root.append(ctx.hud.toastEl);
  }

  onMessage((message) => {
    if (!message || typeof message !== 'object') {
      return;
    }
    switch (message.t) {
      case 'loading':
        state.loading = message;
        state.screen = 'loading';
        break;
      case 'hud': {
        const wasInPlay = inPlay();
        state.hud = message;
        ctx.hud.setHud(message);
        const leavesTitle = state.screen === 'title'
          && (message.mode === 'playing' || state.starting);
        // The core keeps `load` on its HUD frames while the loading steps run; the first frame without it ends the loading screen.
        const loadingDone = state.screen === 'loading' && message.load == null;
        if (loadingDone || leavesTitle) {
          state.starting = false;
          state.screen = 'hud';
          break;
        }
        // Quitting a game: the core is back over the title.
        if (message.mode === 'title' && wasInPlay) {
          state.back = null;
          state.screen = 'title';
          break;
        }
        return;
      }
      case 'quest':
        state.quest = message;
        ctx.hud.setQuest(message);
        return;
      case 'map':
        state.map = message;
        ctx.hud.setMap(message);
        return;
      case 'prompt':
        state.prompt = message;
        ctx.hud.setPrompt(message);
        return;
      case 'dialogue':
        state.dialogue = message;
        ctx.dialogue.set(message);
        syncChrome();
        return;
      case 'notebook': {
        const learned = justLearned(state.notebook.cards, message.cards);
        state.notebook = message;
        if (learned === undefined) break; // the same notes, only older
        state.fresh = state.screen !== 'loading' ? learned : null;
        if (state.fresh) ctx.hud.showEureka(state.fresh);
        else ctx.hud.hideEureka();
        break;
      }
      case 'device':
        if (!message.open) {
          if (state.screen !== 'device') return;
          state.screen = 'hud';
          break;
        }
        state.device = message;
        if (state.screen === 'device') {
          ctx.updateDevice?.();
          return;
        }
        state.screen = 'device';
        break;
      case 'margin':
        state.margin = message;
        if (message.open) {
          state.screen = 'margin';
        } else if (state.screen === 'margin') {
          state.screen = 'hud';
        }
        break;
      case 'settings':
        state.settings = message;
        root.style.setProperty('--text-scale', Math.max(1, Math.min(1.5, Number(message.text_size) || 1)));
        root.classList.toggle('reduce-motion', !!message.reduce_motion);
        if (state.screen === 'settings') {
          ctx.updateSettings?.();
          return;
        }
        break;
      case 'saved':
        state.slots = message.slots || [];
        break;
      case 'error':
        state.error = message.message;
        state.screen = 'error';
        break;
      case 'toast':
        // The Eureka panel already says so, at length.
        if (state.fresh && message.text === `New note: ${state.fresh.title}`) return;
        ctx.hud.toast(String(message.text ?? ''));
        return;
      default:
        return;
    }
    render();
  });

  onLabels((labels) => {
    state.labels = Array.isArray(labels) ? labels : [];
    ctx.speechChips.set(state.labels);
    ctx.hud.setLabels(state.labels);
    ctx.dialogue.placeBubble();
  });

  document.addEventListener('keydown', (event) => {
    if (event.repeat) {
      return;
    }
    if (state.screen === 'title') {
      if (['Enter', ' '].includes(event.key) && event.target.tagName !== 'BUTTON') {
        event.preventDefault();
        ctx.startGame();
      }
      return;
    }
    if (state.screen === 'hud' && ctx.dialogue.handleKey(event)) {
      event.preventDefault();
      return;
    }
    if (event.key === 'F3') {
      event.preventDefault();
      ctx.showStats = !ctx.showStats;
      ctx.hud.setStats(ctx.showStats);
      return;
    }
    if (event.key.toLowerCase() === 'q' && state.screen === 'hud') {
      ctx.hud.toggleQuest();
      return;
    }
    if (event.key.toLowerCase() === 'e' && state.screen === 'hud' && state.prompt?.id != null) {
      cmd('interact', { id: state.prompt.id });
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      if (performance.now() - pausedByLockAt < 300) return;
      if (state.screen === 'hud') {
        state.screen = 'pause';
        cmd('pause');
      } else {
        event.stopPropagation(); // the world hears keys again from here on, and Escape means "walk away" there
        close();
      }
      render();
    } else if (event.key.toLowerCase() === 'n' && state.screen === 'hud') {
      state.screen = 'notebook';
      cmd('pause');
      render();
    }
  });

  document.addEventListener('visibilitychange', () => {
    if (document.hidden && inPlay() && !['hidden', 'loading', 'error'].includes(state.screen)) {
      state.beforeHidden = state.screen;
      state.screen = 'hidden';
      cmd('pause');
      render();
    }
  });

  render();
  return {
    show(screen) {
      state.screen = screen;
      render();
    },
    /** Escape while looking around: browsers free the pointer and keep the key to themselves. */
    pointerFreed() {
      if (state.screen !== 'hud' || ctx.dialogue.open) return;
      pausedByLockAt = performance.now();
      state.screen = 'pause';
      cmd('pause');
      render();
    },
  };
}
