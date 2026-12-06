import { hasGlyph, textSVG } from './glyphs.js';
import { iconSVG } from './icons.js';
import { mathmlFragment } from './mathml.js';

const BUTTON_ICONS = {
  Settings: 'settings',
  Notebook: 'notebook',
  Hint: 'hint',
  Undo: 'undo',
  Pause: 'pause',
};

export function node(tag, className, text) {
  const element = document.createElement(tag);
  if (className) {
    element.className = className;
  }
  if (text != null) {
    element.textContent = String(text);
  }
  return element;
}

export function btn(label, onClick) {
  const button = node('button', null, label);
  if (BUTTON_ICONS[label]) {
    button.prepend(iconSVG(BUTTON_ICONS[label], { size: 20 }), document.createTextNode(' '));
  }
  button.type = 'button';
  button.addEventListener('click', onClick);
  return button;
}

export function title(parent, text) {
  parent.append(node('h2', null, text));
}

export function rich(text) {
  const paragraph = node('p');
  for (const part of mathmlFragment(String(text))) {
    paragraph.append(part.type === 'math' ? part.dom : document.createTextNode(part.value));
  }
  return paragraph;
}

export function display(state, tag, text, size, drawOn = false) {
  const heading = node(tag, 'display-heading');
  const value = String(text);
  const printable = Array.from(value.toUpperCase()).every((character) => (
    character === ' ' || hasGlyph(character)
  ));
  if (printable) {
    const reducedMotion = !!state.settings.reduce_motion
      || matchMedia('(prefers-reduced-motion: reduce)').matches;
    heading.append(textSVG(value, { size, drawOn, reducedMotion }));
  } else {
    heading.textContent = value;
  }
  return heading;
}

export function openDialog(root, { onClose, returnFocus = document.activeElement }) {
  root.setAttribute('role', 'dialog');
  root.setAttribute('aria-modal', 'true');
  root.tabIndex = -1;
  const heading = root.querySelector('h2');
  if (heading) {
    heading.id = 'active-dialog-title';
    root.setAttribute('aria-labelledby', heading.id);
  }
  const inerted = [];
  for (let child = root; child && child.parentElement; child = child.parentElement) {
    for (const sibling of child.parentElement.children) {
      if (sibling !== child && 'inert' in sibling) {
        inerted.push([sibling, sibling.inert]);
        sibling.inert = true;
      }
    }
  }
  const onKey = (event) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      onClose();
    } else if (event.key === 'Tab') {
      const items = [...root.querySelectorAll('button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], summary, [tabindex]')]
        .filter((item) => item.getClientRects().length && item.tabIndex >= 0);
      const index = items.indexOf(document.activeElement);
      if (!items.length || (event.shiftKey && index <= 0) || (!event.shiftKey && (index < 0 || index === items.length - 1))) {
        event.preventDefault();
        (items.length ? items[event.shiftKey ? items.length - 1 : 0] : root).focus();
      }
    }
  };
  root.addEventListener('keydown', onKey);
  queueMicrotask(() => {
    if (root.isConnected && !root.contains(document.activeElement)) {
      (root.querySelector('button:not([disabled]), input:not([disabled]), select:not([disabled])') || root).focus();
    }
  });
  return { close(restore = true) {
    root.removeEventListener('keydown', onKey);
    inerted.forEach(([element, previous]) => { element.inert = previous; });
    if (restore && returnFocus?.isConnected) returnFocus.focus();
  } };
}

export function panel({ root, close }, name) {
  const wrap = node('section', 'overlay');
  const box = node('div', 'paper dialog');
  wrap.append(box);
  root.append(wrap);
  const top = node('div', 'dialog-head');
  title(top, name);
  top.append(btn('Close', close));
  box.append(top);
  return box;
}
