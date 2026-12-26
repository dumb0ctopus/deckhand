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
  t.innerHTML = `<svg class="line-art" viewBox="${box}" aria-hidden="true">${markup}</svg>`;
  return t.content.firstChild;
}

const PAD = '<path d="M7.5 7h9a4.5 4.5 0 0 1 4.4 3.6l1 5.2a2.3 2.3 0 0 1-4.1 1.8L15.5 15h-7l-2.3 2.6a2.3 2.3 0 0 1-4.1-1.8l1-5.2A4.5 4.5 0 0 1 7.5 7zM7 11h3M8.5 9.5v3M15.5 11h.01"/>';
/** What each set of controls, and each kind of notice, looks like. */
const MODES = {
  desktop: '<path d="M3.5 5h17v11.5h-17zM9 20h6M12 16.5V20"/>',
  menu: '<path d="M4.5 4.5h6v6h-6zM13.5 4.5h6v6h-6zM4.5 13.5h6v6h-6zM13.5 13.5h6v6h-6z"/>',
  browser: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c3 3 3 14 0 17M12 3.5c-3 3-3 14 0 17"/>',
  webvideo: '<path d="M3.5 5h17v14h-17zM10.5 9.5v5l4-2.5z"/>',
  player: '<path d="M8 5.5v13L19 12z"/>',
  game: PAD,
  native: PAD,
  connect: PAD,
  hold: '<path d="M9 6v12M15 6v12"/>',
  warn: '<path d="M12 6v8M12 18h.01"/>',
  open: '<path d="M8 16L17 7M10 7h7v7"/>',
};
export function mode(id) {
  return h('span', { class: 'mode', 'data-profile': id }, svg(MODES[id] ?? MODES.desktop));
}

/** One picture for each thing a button, a wheel slot or a tile can do. */
export const ICONS = {
  start: '<path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z"/>',
  keyboard: '<path d="M3 6h18v12H3zM7 10h.01M11 10h.01M15 10h.01M8 14h8"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5"/>',
  taskview: '<path d="M4 5h9v9H4zM16 5h4v6h-4zM16 14h4v5h-4zM4 17h9"/>',
  desktop: '<path d="M3 5h18v11H3zM9 20h6M12 16v4"/>',
  quick: '<path d="M4 8h9M17 8h3M4 16h3M11 16h9"/><circle cx="15" cy="8" r="2"/><circle cx="9" cy="16" r="2"/>',
  notifications: '<path d="M6 17v-6a6 6 0 0 1 12 0v6l2 1H4zM10 21h4"/>',
  screenshot: '<path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4"/><circle cx="12" cy="12" r="3"/>',
  lock: '<path d="M5 11h14v9H5zM8 11V8a4 4 0 0 1 8 0v3"/>',
  sleep: '<path d="M20 14A8 8 0 1 1 10 4a6.5 6.5 0 0 0 10 10z"/>',
  power: '<path d="M12 4v8M7.5 6.5a7 7 0 1 0 9 0"/>',
  grid: '<path stroke-width="3.2" d="M5 5h.01M12 5h.01M19 5h.01M5 12h.01M12 12h.01M19 12h.01M5 19h.01M12 19h.01M19 19h.01"/>',
  copy: '<path d="M9 9h11v11H9zM15 9V4H4v11h5"/>',
  paste: '<path d="M9 5H5v15h14V5h-4M9 3h6v4H9zM12 11v6M9.5 14.5L12 17l2.5-2.5"/>',
  cut: '<circle cx="6.5" cy="17.5" r="2.5"/><circle cx="17.5" cy="17.5" r="2.5"/><path d="M8.2 15.5L17 4M15.8 15.5L7 4"/>',
  all: '<path d="M4 4h3M10.5 4h3M17 4h3v3M20 10.5v3M20 17v3h-3M13.5 20h-3M7 20H4v-3M4 13.5v-3M4 7V4M9 9h6v6H9z"/>',
  undo: '<path d="M8 4L4 8l4 4M4 8h10a6 6 0 0 1 0 12h-3"/>',
  redo: '<path d="M16 4l4 4-4 4M20 8H10a6 6 0 0 0 0 12h3"/>',
  history: '<path d="M5 6v4h4M5.5 9.5A8 8 0 1 1 4 13M12 8v5l3 2"/>',
  close: '<path d="M6 6l12 12M18 6L6 18"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  refresh: '<path d="M19 5v5h-5M18.5 9.5A8 8 0 1 0 20 13"/>',
  reopen: '<path d="M4 7h7l2 3h7v9H4zM9 14.5h6M12.5 12l2.5 2.5-2.5 2.5"/>',
  full: '<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>',
  faster: '<path d="M4 6l7 6-7 6zM13 6l7 6-7 6z"/>',
  slower: '<path d="M20 6l-7 6 7 6zM11 6l-7 6 7 6z"/>',
  next: '<path d="M6 5l9 7-9 7zM18.5 5v14"/>',
  prev: '<path d="M18 5l-9 7 9 7zM5.5 5v14"/>',
  captions: '<path d="M3 5h18v14H3zM10.5 10.5a2.2 2.2 0 1 0 0 3M17.5 10.5a2.2 2.2 0 1 0 0 3"/>',
  sound: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11"/>',
  mic: '<path d="M12 3.5a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0v-5a3 3 0 0 1 3-3zM5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3"/>',
  mute: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM16 9.5l5 5M21 9.5l-5 5"/>',
  back: '<path d="M10 5l-7 7 7 7M3 12h18"/>',
  forward: '<path d="M14 5l7 7-7 7M21 12H3"/>',
  play: '<path d="M7 5l12 7-12 7z"/>',
  pause: '<path d="M8 5v14M16 5v14"/>',
  left: '<path d="M3 5h18v14H3zM12 5v14M6 9h3M6 12h3"/>',
  right: '<path d="M3 5h18v14H3zM12 5v14M15 9h3M15 12h3"/>',
  away: '<path d="M5 18h14"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7"/>',
  none: '<circle cx="12" cy="12" r="8"/><path d="M6.5 17.5l11-11"/>',
  wheel: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="3.5"/><path d="M12 3v5.5M12 15.5V21M3 12h5.5M15.5 12H21"/>',
  click: '<rect x="6" y="3" width="12" height="18" rx="6"/><path d="M12 3v7H6"/>',
  menu: '<rect x="6" y="3" width="12" height="18" rx="6"/><path d="M12 3v7h6"/>',
  middle: '<rect x="6" y="3" width="12" height="18" rx="6"/><path d="M12 7v4"/>',
  aim: '<circle cx="12" cy="12" r="7"/><path d="M12 2v5M12 17v5M2 12h5M17 12h5"/>',
  slow: '<path d="M4 17a8 8 0 1 1 16 0M12 17l-4-5"/>',
  folder: '<path d="M3 6h7l2 3h9v10H3z"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.2 2.2M16.2 16.2l2.2 2.2M18.4 5.6l-2.2 2.2M7.8 16.2l-2.2 2.2"/>',
  up: '<path d="M12 20V4M5 11l7-7 7 7"/>',
  down: '<path d="M12 4v16M5 13l7 7 7-7"/>',
  enter: '<path d="M20 5v8H5M10 8l-5 5 5 5"/>',
  esc: '<path d="M10 5H4v14h6M9 12h12M17 8l4 4-4 4"/>',
  space: '<path d="M4 10v5h16v-5"/>',
  tab: '<path d="M3 12h13M11 7l5 5-5 5M20 6v12"/>',
  untab: '<path d="M21 12H8M13 7l-5 5 5 5M4 6v12"/>',
  shift: '<path d="M12 4l7.5 8H16v7H8v-7H4.5z"/>',
  caps: '<path d="M12 3l7.5 8H16v5H8v-5H4.5zM8 20h8"/>',
  smile: '<circle cx="12" cy="12" r="8.5"/><path d="M8.3 14.2a4.4 4.4 0 0 0 7.4 0M9.2 9.7v.01M14.8 9.7v.01"/>',
  hand: '<path d="M8 12.5V6.2a1.4 1.4 0 0 1 2.8 0V11M10.8 10.5V4.7a1.4 1.4 0 0 1 2.8 0V11M13.6 11V6a1.4 1.4 0 0 1 2.8 0v7.5a6.5 6.5 0 0 1-6.2 6.7c-2.6 0-4-1.5-5.2-3.9l-1.3-2.7a1.3 1.3 0 0 1 2.3-1.3L8 14.5"/>',
  leaf: '<path d="M19.5 4.5C10 4.5 5 8.5 5 14a5 5 0 0 0 5 5c6 0 9.5-5.5 9.5-14.5zM4.5 20.5C7 15.5 10 12.5 14 10.5"/>',
  cup: '<path d="M5 9h12v5.5a5 5 0 0 1-5 5h-2a5 5 0 0 1-5-5zM17 10.5h1.5a2.25 2.25 0 0 1 0 4.5H17M8.5 3.5v2M13 3.5v2"/>',
  ball: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5v17M6 6c3.5 3 3.5 9 0 12M18 6c-3.5 3-3.5 9 0 12"/>',
  car: '<path d="M4 16.5v-4.2L6.2 7h11.6l2.2 5.3v4.2zM4 12.3h16M6 16.5v2M18 16.5v2M7.5 14.4h.01M16.5 14.4h.01"/>',
  bulb: '<path d="M9.5 17.5c0-2.5-3-3.7-3-7.5a5.5 5.5 0 0 1 11 0c0 3.8-3 5-3 7.5zM10 20.5h4"/>',
  heart: '<path d="M12 19.5C5.5 15 3.5 12 3.5 9a4.3 4.3 0 0 1 8.5-1.3A4.3 4.3 0 0 1 20.5 9c0 3-2 6-8.5 10.5z"/>',
  erase: '<path d="M8 5.5h12v13H8L3 12zM11.7 9.7l4.6 4.6M16.3 9.7l-4.6 4.6"/>',
  home: '<path d="M20 20L8 8M8 16V8h8M4 4h16"/>',
  end: '<path d="M4 4l12 12M16 8v8H8M4 20h16"/>',
  save: '<path d="M4 4h13l3 3v13H4zM8 4v5h7V4M8 20v-6h8v6"/>',
  bigger: '<circle cx="11" cy="11" r="7"/><path d="M20.5 20.5L16 16M11 8v6M8 11h6"/>',
  smaller: '<circle cx="11" cy="11" r="7"/><path d="M20.5 20.5L16 16M8 11h6"/>',
  quieter: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM16 12h5"/>',
  louder: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM18.5 9.5v5M16 12h5"/>',
  pin: '<path d="M8 4h8l-1.5 7 3 3h-11l3-3zM12 14v6"/>',
  note: '<circle cx="7.5" cy="17.5" r="2.5"/><circle cx="17.5" cy="15.5" r="2.5"/><path d="M10 17.5V6l10-2v11.5"/>',
};
/** Short words and a picture for actions, where there's no room for their full names. */
const SHORT = {
  'key:ctrl+c': ['Copy', 'copy'], 'key:ctrl+v': ['Paste', 'paste'], 'key:ctrl+x': ['Cut', 'cut'], 'key:ctrl+a': ['Select all', 'all'],
  'key:ctrl+z': ['Undo', 'undo'], 'key:ctrl+y': ['Redo', 'redo'], 'key:win+v': ['Clipboard', 'history'], 'key:alt+f4': ['Close window', 'close'],
  'key:win+printscreen': ['Screenshot', 'screenshot'], address: ['Search', 'search'], search: ['Search it', 'search'], 'key:ctrl+t': ['New tab', 'plus'],
  'key:ctrl+w': ['Close tab', 'close'], 'key:ctrl+shift+t': ['Reopen tab', 'reopen'], 'key:f5': ['Refresh', 'refresh'], 'key:f': ['Fullscreen', 'full'],
  'key:shift+.': ['Faster', 'faster'], 'key:shift+,': ['Slower', 'slower'], 'key:shift+n': ['Next video', 'next'], 'key:c': ['Captions', 'captions'],
  'vol.mute': ['Mute', 'mute'], voice: ['Voice typing', 'mic'], 'key:alt+left': ['Go back', 'back'], 'key:alt+right': ['Forward', 'forward'], back: ['Go back', 'back'],
  'player.full': ['Fullscreen', 'full'], 'player.faster': ['Faster', 'faster'], 'player.slower': ['Slower', 'slower'], 'player.next': ['Next', 'next'],
  'player.prev': ['Previous', 'prev'], 'player.audio': ['Audio track', 'sound'], 'player.subs': ['Subtitles', 'captions'], 'player.toggle': ['Play', 'play'],
  keyboard: ['Keyboard', 'keyboard'], 'key:win': ['Start menu', 'start'], 'key:win+tab': ['Task view', 'taskview'], 'key:win+d': ['Desktop', 'desktop'],
  'key:win+a': ['Quick settings', 'quick'], 'key:win+n': ['Notifications', 'notifications'], 'key:win+s': ['Search', 'search'],
  'key:win+left': ['Left half', 'left'], 'key:win+right': ['Right half', 'right'], 'key:win+up': ['Maximise', 'full'], 'key:win+down': ['Minimise', 'away'],
  'key:mediaplay': ['Play or pause', 'play'], 'key:medianext': ['Next track', 'next'], 'key:mediaprev': ['Last track', 'prev'], deck: ['Deck', 'grid'],
  none: ['Nothing', 'none'], wheel: ['Quick wheel', 'wheel'], 'click.left': ['Click', 'click'], 'click.right': ['Right click', 'menu'],
  'click.middle': ['Middle click', 'middle'], air: ['Tilt', 'aim'], precise: ['Slow', 'slow'], 'switch.next': ['Next window', 'taskview'],
  'switch.prev': ['Last window', 'taskview'], 'key:win+ctrl+left': ['Last desktop', 'untab'], 'key:win+ctrl+right': ['Next desktop', 'tab'],
  'key:win+e': ['Files', 'folder'], 'key:win+i': ['Settings', 'gear'], 'key:win+shift+s': ['Snip', 'cut'], 'key:enter': ['Enter', 'enter'],
  'key:esc': ['Escape', 'esc'], 'key:space': ['Space', 'space'], 'key:tab': ['Tab', 'tab'], 'key:shift+tab': ['Tab back', 'untab'],
  'key:backspace': ['Backspace', 'erase'], 'key:delete': ['Delete', 'erase'], 'key:up': ['Up', 'up'], 'key:down': ['Down', 'down'],
  'key:left': ['Left', 'back'], 'key:right': ['Right', 'forward'], 'key:pageup': ['Page up', 'up'], 'key:pagedown': ['Page down', 'down'],
  'key:home': ['Home', 'home'], 'key:end': ['End', 'end'], 'key:ctrl+s': ['Save', 'save'], 'key:ctrl+=': ['Zoom in', 'bigger'],
  'key:ctrl+-': ['Zoom out', 'smaller'], 'key:ctrl+tab': ['Next tab', 'tab'], 'key:ctrl+shift+tab': ['Last tab', 'untab'],
  'key:f11': ['Fullscreen', 'full'], 'vol.up': ['Louder', 'louder'], 'vol.down': ['Quieter', 'quieter'], 'player.back': ['Skip back', 'slower'],
  'player.forward': ['Skip', 'faster'], 'player.scrub_back': ['Rewind', 'slower'], 'player.scrub_forward': ['Fast-forward', 'faster'],
  'player.exit': ['Leave', 'esc'],
};
export const short = (action, label) => ({ text: SHORT[action]?.[0] ?? label, icon: ICONS[SHORT[action]?.[1]] });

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

/** The quick wheel: eight flat wedges, the first at the top. `place` turns one of them white. */
export function wheel(slots) {
  const at = (r, deg) => [300 + r * Math.sin(deg * Math.PI / 180), 300 - r * Math.cos(deg * Math.PI / 180)].map((n) => n.toFixed(1)).join(' ');
  // The gap is as wide at the rim as at the hub. A thick outline in the same colour rounds the corners.
  const lean = (r) => Math.asin(13 / r) * 180 / Math.PI;
  const [R, r] = [274, 134];
  const parts = slots.map((s, i) => {
    const a = i * 45 - 22.5, b = a + 45, [x, y] = at(204, i * 45).split(' ').map(Number);
    return `<g class="wedge"><path d="M${at(R, a + lean(R))}A${R} ${R} 0 0 1 ${at(R, b - lean(R))}L${at(r, b - lean(r))}A${r} ${r} 0 0 0 ${at(r, a + lean(r))}z"/>`
      + (s.icon ? `<svg class="line-art" x="${x - 21}" y="${y - 36}" width="42" height="42" viewBox="0 0 24 24">${s.icon}</svg>` : '')
      + `<text x="${x}" y="${y + (s.icon ? 31 : 7)}"></text></g>`;
  });
  const el = svg(parts.join(''), '0 0 600 600');
  el.setAttribute('class', 'wheel');
  // Set as text, never as markup.
  el.querySelectorAll('.wedge > text').forEach((t, i) => { t.textContent = slots[i].text; });
  el.place = (pick) => el.querySelectorAll('.wedge').forEach((w, i) => w.classList.toggle('on', i === pick));
  return el;
}
