// Shared by the three overlay windows.
if (!window.__TAURI__) await import('./dev/mock.js');
export const { invoke } = window.__TAURI__.core;
// Tied to this window: the global `listen` also hears events sent to the other overlays.
const here = window.__TAURI__.webviewWindow.getCurrentWebviewWindow();
export const listen = (name, f) => here.listen(name, f);

export function h(tag, props = {}, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v == null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k.startsWith('data-') || k.startsWith('aria-') || k === 'role') el.setAttribute(k, v);
    else el[k] = v;
  }
  el.append(...kids.flat(2).filter((k) => k != null && k !== false));
  return el;
}

export function svg(markup, box = '0 0 24 24') {
  const t = document.createElement('template');
  t.innerHTML = `<svg viewBox="${box}" aria-hidden="true">${markup}</svg>`;
  return t.content.firstChild;
}

const PAD = '<path d="M7.500 7h9a4.500 4.500 0 0 1 4.400 3.600l1 5.200a2.300 2.300 0 0 1-4.100 1.800L15.500 15h-7l-2.300 2.600a2.300 2.300 0 0 1-4.100-1.800l1-5.200A4.500 4.500 0 0 1 7.500 7zM7 11h3M8.500 9.500v3M15.500 11h.01"/>';
/** What each set of controls, and each kind of notice, looks like. */
const MODES = {
  desktop: '<path d="M3.500 5h17v11.500h-17zM9 20h6M12 16.500V20"/>',
  menu: '<path d="M4.500 4.500h6v6h-6zM13.500 4.500h6v6h-6zM4.500 13.500h6v6h-6zM13.500 13.500h6v6h-6z"/>',
  browser: '<circle cx="12" cy="12" r="8.500"/><path d="M3.500 12h17M12 3.500c3 3 3 14 0 17M12 3.500c-3 3-3 14 0 17"/>',
  webvideo: '<path d="M3.500 5h17v14h-17zM10.500 9.500v5l4-2.500z"/>',
  player: '<path d="M8 5.500v13L19 12z"/>',
  game: PAD,
  native: PAD,
  connect: PAD,
  hold: '<path d="M9 6v12M15 6v12"/>',
  warn: '<path d="M12 6v8M12 18h.01"/>',
};
export function mode(id) {
  return h('span', { class: 'mode', 'data-profile': id }, svg(MODES[id] ?? MODES.desktop));
}

const SHAPES = {
  cross: '<path d="M5 5l14 14M19 5L5 19"/>',
  circle: '<circle cx="12" cy="12" r="8"/>',
  square: '<path d="M5 5h14v14H5z"/>',
  triangle: '<path d="M12 4l9 16H3z"/>',
  up: '<path d="M12 19V5M6 11l6-6 6 6"/>',
  down: '<path d="M12 5v14M6 13l6 6 6-6"/>',
  left: '<path d="M19 12H5M11 6l-6 6 6 6"/>',
  right: '<path d="M5 12h14M13 6l6 6-6 6"/>',
};
const WORDS = { l1: 'L1', r1: 'R1', l2: 'L2', r2: 'R2', l3: 'L3', r3: 'R3', create: 'Create', options: 'Options', pad: 'Touchpad', mute: 'Mute', ps: 'PS' };
export const BUTTON_NAMES = {
  cross: 'Cross', circle: 'Circle', square: 'Square', triangle: 'Triangle',
  up: 'D-pad up', down: 'D-pad down', left: 'D-pad left', right: 'D-pad right',
  l1: 'L1', r1: 'R1', l2: 'L2', r2: 'R2', l3: 'Left stick press', r3: 'Right stick press',
  create: 'Create', options: 'Options', pad: 'Touchpad press', mute: 'Mute',
};

export function glyph(b) {
  return SHAPES[b]
    ? h('span', { class: 'glyph', role: 'img', 'aria-label': BUTTON_NAMES[b] }, svg(SHAPES[b]))
    : h('span', { class: 'glyph word' }, WORDS[b] ?? b);
}
