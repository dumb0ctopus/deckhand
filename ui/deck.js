import { invoke, listen, h, svg, glyph, mode, BUTTON_NAMES } from './lib.js';

const $ = (id) => document.getElementById(id);
const screen = $('screen');
const picker = $('picker');
const TABS = [['home', 'Home'], ['apps', 'Apps'], ['controls', 'Controls'], ['settings', 'Settings']];
const state = { tab: 'home', open: false, moved: false, profile: 'desktop', layer: false, apps: null, films: [], windows: [], sound: {} };
let boot = await invoke('boot');

// --- pictures, a few at a time ---------------------------------------------------------------

const pictures = new Map();
const queue = [];
let busy = 0;
function pump() {
  while (busy < 4 && queue.length) {
    const job = queue.shift();
    busy++;
    invoke('picture', { kind: job.kind, id: job.id }).catch(() => null).then((src) => {
      busy--;
      job.done(src);
      pump();
    });
  }
}
function picture(kind, id) {
  const key = `${kind}:${id}`;
  if (!pictures.has(key)) {
    const p = new Promise((done) => { queue.push({ kind, id, done }); pump(); });
    p.then((src) => { p.src = src; });
    pictures.set(key, p);
  }
  return pictures.get(key);
}
const seen = new IntersectionObserver((entries) => {
  for (const e of entries) if (e.isIntersecting) { seen.unobserve(e.target); e.target.load(); }
}, { rootMargin: '400px' });
/** A placeholder that becomes the picture once it is near the screen. */
function lazy(kind, id, cls, fallback) {
  const img = (src) => h('img', { class: cls, src, alt: '' });
  const ready = pictures.get(`${kind}:${id}`)?.src;
  if (ready) return img(ready);
  const ph = h('span', { class: 'ph' });
  ph.load = async () => {
    const src = await picture(kind, id);
    if (src) ph.replaceWith(img(src));
    else if (fallback) ph.replaceWith(fallback());
  };
  seen.observe(ph);
  return ph;
}

// --- focus -----------------------------------------------------------------------------------

let focus = null;
const root = () => (picker.hidden ? screen : picker);
function setFocus(el, { quiet } = {}) {
  if (!el || el === focus) return;
  focus?.classList.remove('focus');
  focus = el;
  el.classList.add('focus');
  const row = el.closest('.row');
  if (row) row.last = el;
  el.scrollIntoView({ block: 'center', inline: 'center', behavior: quiet ? 'instant' : 'smooth' });
  if (!quiet) invoke('tick', { edge: false });
  hints();
}
function move(dir) {
  const all = [...root().querySelectorAll('[data-f]')];
  if (!focus?.isConnected || !root().contains(focus)) return setFocus(all[0]);
  const sideways = dir === 'left' || dir === 'right';
  if (sideways && focus.adjust) return focus.adjust(dir === 'right' ? 1 : -1);
  const a = focus.getBoundingClientRect();
  const from = focus.closest('.row');
  let best = null, score = Infinity;
  for (const e of all) {
    if (e === focus || (!sideways && from && from === e.closest('.row'))) continue;
    const b = e.getBoundingClientRect();
    const dx = (b.left + b.right - a.left - a.right) / 2, dy = (b.top + b.bottom - a.top - a.bottom) / 2;
    const ahead = { left: -dx, right: dx, up: -dy, down: dy }[dir];
    if (ahead < 4) continue;
    // Sideways stays on the same line.
    if (sideways && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) < Math.min(a.height, b.height) * 0.3) continue;
    const s = sideways ? ahead + Math.abs(dy) * 2 : ahead * 3 + Math.abs(dx) * (e.closest('.row') ? 0.01 : 1);
    if (s < score) { score = s; best = e; }
  }
  if (!best) return invoke('tick', { edge: true });
  const row = best.closest('.row');
  // Coming back to a row returns to where you left it.
  if (row && row !== from) best = row.last?.isConnected ? row.last : row.querySelector('[data-f]');
  setFocus(best);
}

function item(cls, act, ...kids) {
  const el = h('button', { class: cls, 'data-f': '', tabIndex: -1 }, ...kids);
  el.onclick = () => { setFocus(el, { quiet: true }); act(el); };
  return el;
}
/** Buttons that do something you'd regret ask for a second press. */
function twice(el, act) {
  if (el.classList.contains('sure')) return act();
  const name = el.querySelector('.name'), was = name.textContent;
  name.textContent = 'Press again';
  el.classList.add('sure');
  setTimeout(() => { name.textContent = was; el.classList.remove('sure'); }, 2200);
}

// --- home ------------------------------------------------------------------------------------

const ICONS = {
  start: '<path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z"/>',
  keyboard: '<path d="M3 6h18v12H3zM7 10h.01M11 10h.01M15 10h.01M8 14h8"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5"/>',
  taskview: '<path d="M4 5h9v9H4zM16 5h4v6h-4zM16 14h4v5h-4zM4 17h9"/>',
  desktop: '<path d="M3 5h18v11H3zM9 20h6M12 16v4"/>',
  quick: '<path d="M4 8h9M17 8h3M4 16h3M11 16h9"/><circle cx="15" cy="8" r="2"/><circle cx="9" cy="16" r="2"/>',
  notifications: '<path d="M6 17V11a6 6 0 0 1 12 0v6l2 1H4zM10 21h4"/>',
  screenshot: '<path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4"/><circle cx="12" cy="12" r="3"/>',
  lock: '<path d="M5 11h14v9H5zM8 11V8a4 4 0 0 1 8 0v3"/>',
  sleep: '<path d="M20 14A8 8 0 1 1 10 4a6.5 6.5 0 0 0 10 10z"/>',
  pad_off: '<path d="M12 4v8M7.5 6.5a7 7 0 1 0 9 0"/>',
  grid: '<path d="M5 5h.01M12 5h.01M19 5h.01M5 12h.01M12 12h.01M19 12h.01M5 19h.01M12 19h.01M19 19h.01"/>',
};
const section = (title, ...kids) => h('section', {}, h('h2', {}, title), ...kids);
const row = (...kids) => h('div', { class: 'row' }, ...kids);
const view = (src) => h('img', { class: 'view', src, alt: '' });

function windowCard(w) {
  const el = item('card', () => invoke('activate', { id: w.id }),
    h('div', { class: 'shot' }, w.shot ?? lazy('file', w.icon, 'icon')),
    h('div', { class: 'meta' }, lazy('file', w.icon, ''), h('div', { class: 'name' }, w.app),
      h('div', { class: 'sub' }, w.minimized ? `Minimised. ${w.title}` : w.title)));
  el.key = `win-${w.id}`;
  el.hints = [['cross', 'Switch to it'], ['square', 'Close it']];
  el.alt = async () => {
    await invoke('close_window', { id: w.id });
    setTimeout(refreshWindows, 500);
  };
  return el;
}

function appTile(a, pinned) {
  const el = item('app', () => invoke('open_app', { id: a.id }),
    h('div', { class: 'cap' }, lazy('app', a.id, '')), h('div', { class: 'name' }, a.name), pinned && state.tab === 'apps' && h('i', { class: 'pin' }));
  el.key = `app-${a.id}`;
  el.hints = [['cross', 'Open'], ['square', pinned ? 'Take off Home' : 'Put on Home']];
  el.alt = async () => {
    const now = pins().map((p) => p.id);
    const ids = now.includes(a.id) ? now.filter((i) => i !== a.id) : [...now, a.id];
    boot = { ...boot, ...(await invoke('set_pinned', { ids })) };
    render({ keep: true });
  };
  return el;
}

const FAVOURITES = [/^whatsapp/i, /^(google )?chrome$/i, /^brave$/i, /^microsoft edge$/i, /^vlc/i, /^spotify/i, /^steam$/i,
  /^file explorer$/i, /^settings$/i, /^telegram/i, /^discord$/i, /^youtube/i, /^netflix/i, /^photos$/i, /^visual studio code$/i,
  /^microsoft store$/i, /^calculator$/i];
function pins() {
  const all = state.apps ?? [];
  if (boot.config.pinned) return boot.config.pinned.map((id) => all.find((a) => a.id === id)).filter(Boolean);
  return FAVOURITES.map((re) => all.find((a) => re.test(a.name))).filter(Boolean).slice(0, 10);
}

function watched(ms) {
  const m = Math.floor(ms / 60000);
  return m >= 60 ? `${Math.floor(m / 60)} h ${m % 60} min in` : `${Math.max(m, 1)} min in`;
}
function filmCard(f) {
  const el = item('card', () => invoke('play', { path: f.path, at: f.at }),
    h('div', { class: 'shot' }, lazy('video', f.path, 'view', () => h('span', { class: 'sub' }, 'No preview')),
      (f.at > 0 || f.up_next) && h('span', { class: 'progress' }, f.at > 0 ? watched(f.at) : 'Up next')),
    h('div', { class: 'meta plain' }, h('div', { class: 'name' }, f.title), h('div', { class: 'sub' }, f.folder)));
  el.key = `film-${f.path}`;
  el.hints = [['cross', f.at > 0 ? 'Resume' : 'Play']];
  return el;
}

function volumeTile() {
  const { volume: v } = state.sound;
  const el = item(`tile sound${v.muted ? ' muted' : ''}`, () => setVolume({ muted: !state.sound.volume.muted }),
    h('div', { class: 'name' }, v.muted ? 'Muted' : `Volume ${v.level}`),
    h('div', { class: 'level' }, h('i', { style: `width:${v.level}%` })));
  el.key = 'volume';
  el.hints = [['cross', v.muted ? 'Unmute' : 'Mute']];
  return el;
}
function musicTile() {
  const { playing: p } = state.sound;
  const el = item('tile music', () => music('toggle'), h('div', { class: 'name' }, p.title),
    h('div', { class: 'sub' }, [p.playing ? 'Playing' : 'Paused', p.artist].filter(Boolean).join(', ')));
  el.key = 'music';
  el.hints = [['cross', p.playing ? 'Pause' : 'Play'], ['square', 'Next track']];
  el.alt = () => music('next');
  return el;
}
async function setVolume(v) {
  state.sound.volume = await invoke('set_volume', v);
  redrawHome();
}
async function music(what) {
  await invoke('media_command', { what });
  setTimeout(async () => { state.sound = await invoke('sound') ?? {}; redrawHome(); }, 350);
}
const system = (what) => () => invoke('system', { what });
const sure = (what) => (el) => twice(el, system(what));
const PC = [
  ['start', 'Start menu', system('start')], ['keyboard', 'Keyboard', () => invoke('set_ui', { ui: 'keyboard' })],
  ['search', 'Search', system('search')], ['taskview', 'Task view', system('taskview')],
  ['quick', 'Quick settings', system('quick')], ['notifications', 'Notifications', system('notifications')],
  ['desktop', 'Show desktop', system('desktop')], ['screenshot', 'Screenshot', system('screenshot')],
  ['lock', 'Lock', system('lock')], ['sleep', 'Sleep', sure('sleep')], ['pad_off', 'Turn off pad', sure('pad_off')],
];
function pcTile(icon, name, act) {
  const el = item('tile', act, svg(ICONS[icon]), h('div', { class: 'name' }, name));
  el.key = `pc-${icon}`;
  return el;
}

let kept = new Map();
/** Redrawing Home keeps every part that still shows the same thing, so nothing on screen blinks. */
function home() {
  const was = kept;
  kept = new Map();
  const keep = (key, shows, draw) => {
    const sig = JSON.stringify(shows), old = was.get(key);
    const part = old?.sig === sig ? old : { sig, el: draw() };
    kept.set(key, part);
    return part.el;
  };
  const band = (title, kids) => {
    const el = keep(title, null, () => section(title, row()));
    place(el.lastChild, kids);
    return el;
  };
  const windows = state.windows.map((w) => (w.el = keep(`win-${w.id}`, [w.app, w.title, w.icon, w.minimized], () => windowCard(w))));
  const more = keep('all-apps', null, () => {
    const el = item('app', () => go('apps'), h('div', { class: 'cap' }, h('span', { class: 'ph' }, svg(ICONS.grid))), h('div', { class: 'name' }, 'All apps'));
    el.key = 'all-apps';
    return el;
  });
  const { volume, playing } = state.sound;
  const films = boot.config.show_films ? state.films : [];
  return [
    band('Open now', windows.length ? windows : [keep('empty', null, () => h('p', { class: 'empty' }, 'Nothing is open. Pick an app below.'))]),
    band('Apps', [...pins().map((a) => keep(`app-${a.id}`, a.name, () => appTile(a, true))), more]),
    band('This PC', [volume && keep('volume', volume, volumeTile), playing && keep('music', playing, musicTile),
      ...PC.filter(([icon]) => icon !== 'pad_off' || (boot.status.connected && boot.status.bluetooth))
        .map((t) => keep(`pc-${t[0]}`, null, () => pcTile(...t)))].filter(Boolean)),
    films.length > 0 && band('Keep watching', films.map((f) => keep(`film-${f.path}`, f, () => filmCard(f)))),
  ];
}
/** Makes `kids` the children of `parent`, leaving alone those that are already in place. */
function place(parent, kids) {
  for (const k of [...parent.children]) if (!kids.includes(k)) k.remove();
  kids.forEach((k, i) => { if (parent.children[i] !== k) parent.insertBefore(k, parent.children[i] ?? null); });
}

// --- all apps --------------------------------------------------------------------------------

function apps() {
  if (!state.apps) return [h('p', { class: 'empty' }, 'Reading the Start menu…')];
  const pinned = new Set(pins().map((p) => p.id));
  let last;
  // The list is already sorted; the first app of each letter carries the letter.
  return [h('div', { class: 'grid' }, state.apps.map((a) => {
    const el = appTile(a, pinned.has(a.id));
    const letter = /^[a-z]/i.test(a.name) ? a.name[0].toUpperCase() : '#';
    if (letter !== last) {
      last = el.dataset.letter = letter;
      el.append(h('span', { class: 'letter' }, letter));
    }
    return el;
  }))];
}
function jumpLetter(d) {
  const all = [...screen.querySelectorAll('[data-f]')], from = all.indexOf(focus);
  const next = d > 0 ? all.find((e, i) => i > from && e.dataset.letter) : all.findLast((e, i) => i < from && e.dataset.letter);
  if (next) setFocus(next);
  else invoke('tick', { edge: true });
}

// --- controls --------------------------------------------------------------------------------

const ORDER = ['cross', 'circle', 'square', 'triangle', 'up', 'down', 'left', 'right', 'l1', 'r1', 'l2', 'r2', 'l3', 'r3', 'options', 'create', 'pad', 'mute'];
const BITS = ['cross', 'circle', 'square', 'triangle', 'up', 'down', 'left', 'right', 'l1', 'r1', 'l2', 'r2', 'l3', 'r3', 'create', 'options', 'pad', 'mute', 'ps'];
const label = (a) => boot.actions.find((x) => x[0] === a)?.[1] ?? a;
const NOTES = {
  desktop: 'Left stick and touchpad point. Right stick scrolls. On the touchpad: tap to click, tap then slide to drag, two fingers to scroll, pinch to zoom.',
  menu: 'Used while the Start menu, search or task view is open.',
  browser: 'Used in Chrome, Edge, Brave, Firefox and other browsers.',
  webvideo: 'Used when a browser is fullscreen.',
  player: 'Used in VLC, mpv and MPC. The right stick skips sideways and changes volume up and down.',
  game: 'The game sees an Xbox pad: Cross is A, Circle is B, Square is X, Triangle is Y. Create and the touchpad press are both Back. Hold PS for the deck.',
  native: 'For games that support this pad themselves. DeckHand keeps out of the way. Hold PS for the deck.',
};
const PAD_ART = `
  <path class="part" id="p-l2" d="M92 34q4-24 34-26 22 0 26 22z"/><path class="part" id="p-r2" d="M348 30q4-22 26-22 30 2 34 26z"/>
  <path class="part" id="p-l1" d="M84 50q20-18 74-14l-2 10q-42-2-70 14z"/><path class="part" id="p-r1" d="M416 50q-20-18-74-14l2 10q42-2 70 14z"/>
  <path class="body" d="M96 50q40-16 76-6h156q36-10 76 6 34 18 50 90 22 96 14 142-6 36-34 36-22 0-40-30l-26-44q-8-14-26-14H158q-18 0-26 14l-26 44q-18 30-40 30-28 0-34-36-8-46 14-142 16-72 50-90z"/>
  <path class="inner" d="M172 128h156l10 26q14-12 32-12 40 2 40 42 0 26-20 38-12 10-30 8H140q-18 2-30-8-20-12-20-38 0-40 40-42 18 0 32 12z"/>
  <path class="light" d="M163 48h-3l12 84h4zM337 48h3l-12 84h-4z"/>
  <path class="part" id="p-pad" d="M170 46h160l-10 72q-2 14-16 14H196q-14 0-16-14z"/>
  <circle class="dot" id="t0" r="6" visibility="hidden"/><circle class="dot" id="t1" r="6" visibility="hidden"/>
  <path class="key" id="p-up" d="M103 78h18v16l-9 10-9-10z"/><path class="key" id="p-down" d="M103 142h18v-16l-9-10-9 10z"/>
  <path class="key" id="p-left" d="M80 101v18h16l10-9-10-9z"/><path class="key" id="p-right" d="M144 101v18h-16l-10-9 10-9z"/>
  <circle class="key" id="p-triangle" cx="388" cy="82" r="14"/><circle class="key" id="p-cross" cx="388" cy="138" r="14"/>
  <circle class="key" id="p-square" cx="360" cy="110" r="14"/><circle class="key" id="p-circle" cx="416" cy="110" r="14"/>
  <path class="sym" d="M388 75l7 12h-14zM382 132l12 12M394 132l-12 12M354 104h12v12h-12z"/><circle class="sym" cx="416" cy="110" r="6.5"/>
  <rect class="part" id="p-create" x="150" y="60" width="7" height="17" rx="3.5"/><rect class="part" id="p-options" x="343" y="60" width="7" height="17" rx="3.5"/>
  <circle class="part" cx="172" cy="190" r="33"/><circle class="part" cx="328" cy="190" r="33"/>
  <circle class="key" id="p-l3" cx="172" cy="190" r="23"/><circle class="key" id="p-r3" cx="328" cy="190" r="23"/>
  <circle class="part" id="p-ps" cx="250" cy="172" r="11"/><rect class="part" id="p-mute" x="238" y="194" width="24" height="7" rx="3.5"/>`;

function drawPad(s) {
  if (!$('p-cross')) return;
  BITS.forEach((b, i) => $(`p-${b}`).classList.toggle('hit', !!(s.buttons & (1 << i)) || (b === 'l2' && s.l2 > 0.1) || (b === 'r2' && s.r2 > 0.1)));
  $('p-l3').setAttribute('transform', `translate(${s.lx * 11} ${s.ly * 11})`);
  $('p-r3').setAttribute('transform', `translate(${s.rx * 11} ${s.ry * 11})`);
  s.touch.forEach((t, i) => {
    const d = $(`t${i}`);
    d.setAttribute('visibility', t ? 'visible' : 'hidden');
    if (t) {
      d.setAttribute('cx', 184 + (t.x / 1920) * 132);
      d.setAttribute('cy', 54 + (t.y / 1080) * 70);
    }
  });
}

function controls() {
  const p = state.profile;
  const chip = (key, on, act, text, mark) => {
    const el = item(`chip${on ? ' on' : ''}${mark ? '' : ' plain'}`, () => { act(); render({ keep: true }); }, mark, text);
    el.key = key;
    return el;
  };
  const chips = boot.profiles.map(([id, name]) => chip(`chip-${id}`, id === p, () => { state.profile = id; }, name, mode(id)));
  chips.push(chip('layer', state.layer, () => { state.layer = !state.layer; }, 'While holding Create'));
  const art = svg(PAD_ART, '26 0 448 326');
  art.classList.add('pad-art');
  const list = ORDER.filter((b) => !(state.layer && b === 'create')).map((b) => {
    const id = state.layer ? `create+${b}` : b;
    const action = boot.bindings[p][id];
    const mine = boot.config.bindings[p]?.[id] !== undefined;
    const el = item(`bind${action === 'none' ? ' off' : ''}`, () => pick(p, id, b, action),
      glyph(b), h('span', { class: 'name' }, label(action)), mine && h('span', { class: 'sub' }, 'Changed'));
    el.key = `bind-${b}`;
    el.hints = mine ? [['cross', 'Change'], ['square', 'Reset']] : [['cross', 'Change']];
    if (mine) el.alt = () => bind(p, id, null);
    return el;
  });
  return [h('div', { class: 'controls' },
    h('div', {}, art, h('p', { class: 'note' }, NOTES[p])),
    h('div', {}, h('div', { class: 'chips' }, chips), h('div', { class: 'list' }, list)))];
}
async function bind(profile, button, action) {
  boot = { ...boot, ...(await invoke('set_binding', { profile, button, action })) };
  render({ keep: true });
}
function pick(profile, id, b, current) {
  picker.back = focus;
  const list = h('div', { class: 'list' });
  let on;
  for (const [group, acts] of Map.groupBy(boot.actions, (a) => a[2])) {
    list.append(h('h2', {}, group));
    for (const [a, name] of acts) {
      const c = item(`choice${a === current ? ' on' : ''}`, () => { closePicker(); bind(profile, id, a); }, name);
      if (a === current) on = c;
      list.append(c);
    }
  }
  picker.replaceChildren(h('div', {}, h('h1', {}, state.layer && glyph('create'), glyph(b), BUTTON_NAMES[b]), list));
  picker.hidden = false;
  setFocus(on ?? list.querySelector('[data-f]'), { quiet: true });
}
function closePicker() {
  picker.hidden = true;
  setFocus(picker.back, { quiet: true });
}

// --- settings --------------------------------------------------------------------------------

function settings() {
  const c = boot.config;
  const set = async (key, value) => {
    boot = { ...boot, ...(await invoke('set_option', { key, value })) };
    render({ keep: true });
  };
  const line = (key, name, sub, value, act) => {
    const el = item('opt', act, h('div', {}, h('div', { class: 'name' }, name), sub && h('div', { class: 'sub' }, sub)), value);
    el.key = key;
    return el;
  };
  const slider = (key, name, sub) => {
    const level = h('div', { class: 'level' }, h('i', { style: `width:${c[key] * 10}%` }));
    const el = line(key, name, sub, level, () => {});
    el.adjust = (d) => {
      const v = Math.min(10, Math.max(1, boot.config[key] + d));
      invoke('tick', { edge: v === boot.config[key] });
      if (v !== boot.config[key]) set(key, v);
    };
    level.onclick = (e) => {
      const r = level.getBoundingClientRect();
      set(key, Math.max(1, Math.round(((e.clientX - r.left) / r.width) * 10)));
    };
    el.hints = [['left', 'Slower'], ['right', 'Faster']];
    return el;
  };
  const toggle = (key, name, sub, on = c[key]) => {
    const el = line(key, name, sub, h('span', { class: `switch${on ? ' on' : ''}` }, h('i')), () => set(key, !on));
    el.hints = [['cross', on ? 'Turn off' : 'Turn on']];
    return el;
  };

  const { exe, app, profile_label: picked } = boot.status;
  let perApp;
  if (exe) {
    const choices = [null, ...boot.profiles.map((p) => p[0]).filter((p) => p !== 'menu')];
    const now = c.app_profiles[exe] ?? null;
    const cycle = async (d) => {
      const profile = choices[(choices.indexOf(now) + d + choices.length) % choices.length];
      boot = { ...boot, ...(await invoke('set_app_profile', { exe, profile })) };
      render({ keep: true });
    };
    perApp = line('perapp', `Controls for ${app}`,
      now ? 'You chose this.' : `Automatic picked ${picked}.`,
      h('span', { class: 'value' }, now ? boot.profiles.find((p) => p[0] === now)[1] : 'Automatic'), () => cycle(1));
    perApp.adjust = cycle;
    perApp.hints = [['left', 'Previous'], ['right', 'Next']];
  }
  // Without the driver, the offer to add it stands where the switch would be.
  let games;
  if (boot.status.driver === 'missing') {
    games = line('driver', state.adding ? 'Adding game support…' : 'Add game support',
      state.support ?? 'Shows games an Xbox pad, using the free ViGEmBus driver. Windows will ask for permission.', '', async () => {
        if (state.adding) return;
        state.adding = true;
        state.support = 'Say yes to the Windows prompt with a mouse or keyboard: the pad can\'t reach it.';
        redraw();
        state.support = await invoke('add_game_support').then(() => null, (why) => String(why));
        state.adding = false;
        redraw();
      });
  } else {
    games = toggle('game_pad', 'Show games an Xbox pad', 'Most games expect one. If a game sees two pads, pick Game, own support for it above.');
  }
  // Windows keeps ordinary programs from controlling the ones that run as administrator.
  const admin = boot.rights === 'admin';
  const reach = boot.rights !== 'fixed' && line('admin', 'Control administrator apps',
    state.reach ?? (admin ? 'On until DeckHand closes. Apps you open still start as normal.'
      : 'Lets the pad use Task Manager and others like it, until DeckHand closes. Windows will ask for permission.'),
    h('span', { class: `switch${admin ? ' on' : ''}` }, h('i')), async () => {
      if (state.moving) return;
      state.moving = true;
      state.reach = admin ? 'Restarting…' : 'Say yes to the Windows prompt with a mouse or keyboard: the pad can\'t reach it.';
      redraw();
      // When it works, this copy closes and another takes over.
      state.reach = await invoke('set_admin', { on: !admin }).then(() => state.reach, (why) => String(why));
      state.moving = false;
      redraw();
    });
  if (reach) reach.hints = [['cross', admin ? 'Turn off' : 'Turn on']];
  const quit = line('quit', 'Quit DeckHand', 'The pad stops controlling the PC.', '', (el) => twice(el, () => invoke('system', { what: 'quit' })));
  return [h('div', { class: 'settings' },
    section('Pointing', perApp,
      slider('pointer_speed', 'Stick pointer speed'),
      slider('touch_speed', 'Touchpad pointer speed'),
      slider('air_speed', 'Tilt aiming speed', 'Hold L2 and turn the pad to aim.'),
      slider('scroll_speed', 'Scroll speed'),
      toggle('tap_to_click', 'Tap the touchpad to click', 'Two fingers right-clicks.'),
      toggle('natural_scroll', 'Scroll like a phone', 'Two fingers drag the page itself.'),
      toggle('air_flip_x', 'Flip tilt left and right'),
      toggle('air_flip_y', 'Flip tilt up and down')),
    h('div', {},
      section('Feel',
        toggle('haptics', 'Vibration'),
        toggle('trigger_feel', 'Trigger resistance', 'R2 snaps like a mouse button.'),
        toggle('lightbar', 'Lightbar shows the mode')),
      section('Games', games),
      section('DeckHand',
        toggle('show_films', 'Keep watching on Home', 'Shows files from VLC\'s history and your Videos folder.'),
        toggle('show_on_taskbar', 'Show on the taskbar', 'Its button opens the deck.'),
        toggle('autostart', 'Start with Windows', 'Waits in the tray until the pad connects.', boot.autostart),
        reach,
        quit)))];
}

// --- frame -----------------------------------------------------------------------------------

const SCREENS = { home, apps, controls, settings };
/** `keep` redraws in place, holding on to the focus and scroll positions. */
function render({ keep } = {}) {
  const key = focus?.key, top = screen.scrollTop;
  const at = [...screen.querySelectorAll('[data-f]')].indexOf(focus);
  // A redraw isn't a move: whatever ends up in focus should look it at once, not fade in.
  document.body.classList.add('still');
  requestAnimationFrame(() => requestAnimationFrame(() => document.body.classList.remove('still')));
  place(screen, SCREENS[state.tab]().filter(Boolean));
  $('tabs').replaceChildren(glyph('l1'),
    ...TABS.map(([id, name]) => h('button', { class: id === state.tab ? 'on' : '', tabIndex: -1, onclick: () => go(id) }, name)),
    glyph('r1'));
  const now = [...screen.querySelectorAll('[data-f]')];
  const find = (k) => k && now.find((e) => e.key === k);
  if (!keep || screen.scrollTop !== top) screen.scrollTo({ top: keep ? top : 0, behavior: 'instant' });
  for (const r of screen.querySelectorAll('.row')) {
    r.last = keep ? find(r.last?.key) : null;
    if (!keep) r.scrollTo({ left: 0, behavior: 'instant' });
  }
  if (keep) {
    setFocus(find(key) || now[Math.min(Math.max(at, 0), now.length - 1)], { quiet: true });
  } else {
    setFocus((state.tab === 'controls' && screen.querySelector('.bind')) || now[0], { quiet: true });
  }
  hints();
}
function go(tab) {
  picker.hidden = true;
  state.tab = tab;
  if (tab === 'controls' && boot.status.profile !== 'menu') state.profile = boot.status.profile;
  invoke('watch_pad', { on: tab === 'controls' });
  render();
}
function hints() {
  const list = [...(focus?.hints ?? [['cross', 'Select']])];
  if (picker.hidden && state.tab === 'home') list.push(['l2', 'Quieter'], ['r2', 'Louder']);
  if (picker.hidden && state.tab === 'apps') list.push(['l2', 'Previous letter'], ['r2', 'Next letter']);
  $('hints').replaceChildren(...list.map(([b, t]) => h('span', { class: 'hint' }, glyph(b), t)),
    h('button', { tabIndex: -1, onclick: () => nav('back') }, glyph('circle'), picker.hidden ? 'Close' : 'Back'));
}
function vitals() {
  const s = boot.status;
  document.body.dataset.profile = s.profile;
  $('front').replaceChildren(mode(s.paused ? 'hold' : s.profile),
    h('div', {}, h('b', {}, s.paused ? 'Paused' : `${s.profile_label} controls`), h('span', {}, s.app ? `for ${s.app}` : '')));
  const gauge = h('i');
  gauge.style.setProperty('--level', `${s.battery}%`);
  $('battery').classList.toggle('low', s.battery <= 15);
  $('battery').replaceChildren(...(!s.connected ? ['No pad connected'] : s.battery == null ? []
    : [`${s.charging ? 'Charging, ' : ''}${s.battery}%`, gauge]));
  $('clock').textContent = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function nav(key) {
  state.moved = true;
  if (['up', 'down', 'left', 'right'].includes(key)) return move(key);
  if (key === 'ok') return focus?.click();
  if (key === 'back') return picker.hidden ? invoke('set_ui', { ui: 'none' }) : closePicker();
  if (!picker.hidden) return;
  if (key === 'alt') return focus?.alt?.();
  if (key === 'prev' || key === 'next') {
    const i = TABS.findIndex((t) => t[0] === state.tab) + (key === 'next' ? 1 : -1);
    return go(TABS[(i + TABS.length) % TABS.length][0]);
  }
  if (key === 'pageup' || key === 'pagedown') {
    const d = key === 'pagedown' ? 1 : -1;
    if (state.tab === 'apps') jumpLetter(d);
    else if (state.tab === 'home' && state.sound.volume) {
      setVolume({ level: Math.min(100, Math.max(0, state.sound.volume.level + d * 5)) });
    }
  }
}

// Until the pad moves, keep the focus on the first open window as things load in.
const redraw = () => state.tab === 'settings' && picker.hidden && render({ keep: true });
const redrawHome = () => state.tab === 'home' && render({ keep: state.moved });
async function refreshWindows() {
  const old = new Map(state.windows.map((w) => [w.id, w.shot]));
  state.windows = await invoke('windows');
  for (const w of state.windows) w.shot = old.get(w.id);
  redrawHome();
  for (const w of state.windows.slice(0, 12)) {
    if (!state.open) return;
    const src = await invoke('capture', { id: w.id });
    if (!src) continue;
    const img = view(src);
    await img.decode().catch(() => {});
    w.shot = img;
    w.el?.querySelector('.shot').replaceChildren(img);
  }
}
async function refreshApps() {
  state.apps = await invoke('apps');
  for (const p of pins()) picture('app', p.id);
}

listen('nav', (e) => state.open && nav(e.payload.key));
listen('pad', (e) => drawPad(e.payload));
listen('status', (e) => {
  const driver = boot.status.driver;
  boot.status = e.payload;
  vitals();
  if (driver !== e.payload.driver) redraw();
});
listen('config', (e) => { boot = { ...boot, ...e.payload }; });
listen('open', (e) => {
  state.open = e.payload;
  document.body.classList.toggle('closed', !e.payload);
  if (!e.payload) return;
  state.moved = false;
  vitals();
  go('home');
  invoke('sound').then((s) => { state.sound = s ?? {}; redrawHome(); });
  invoke('films').then((f) => { state.films = f; redrawHome(); });
  refreshApps().then(redrawHome);
  refreshWindows();
});
setInterval(vitals, 5000);
vitals();
render();
refreshApps().then(redrawHome);
refreshWindows();
