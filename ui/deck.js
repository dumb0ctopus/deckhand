import { invoke, listen, h, svg, glyph, mode, short, wheel, ICONS, BUTTON_NAMES } from './lib.js';

const $ = (id) => document.getElementById(id);
const TABS = [['home', 'Home'], ['apps', 'Apps'], ['controls', 'Controls'], ['settings', 'Settings']];
const state = { tab: 'home', open: false, moved: false, profile: 'desktop', view: 'plain', apps: null, films: [], windows: [], sound: {} };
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

// --- the room's colour ------------------------------------------------------------------------

const tints = new Map();
/** The colour a picture is mostly made of, leaving out its greys. */
async function tint(src) {
  if (!tints.has(src)) {
    tints.set(src, (async () => {
      const img = new Image();
      img.src = src;
      await img.decode();
      const c = new OffscreenCanvas(24, 24).getContext('2d', { willReadFrequently: true });
      c.drawImage(img, 0, 0, 24, 24);
      const d = c.getImageData(0, 0, 24, 24).data, sum = [0, 0, 0];
      let all = 0;
      for (let i = 0; i < d.length; i += 4) {
        const [r, g, b, a] = d.subarray(i, i + 4), most = Math.max(r, g, b);
        const w = (a / 255) * (most ? (most - Math.min(r, g, b)) / most : 0) ** 2 * most;
        all += w;
        sum[0] += r * w; sum[1] += g * w; sum[2] += b * w;
      }
      // Next to no colour in it: the room stays as it is.
      if (all < 1500) return null;
      const [r, g, b] = sum.map((v) => v / all);
      // Dark yellow is mud, so yellows lean towards amber and keep less of their colour.
      const mud = Math.max(0, Math.min(r, g) - b) / Math.max(r, g);
      return `oklch(from rgb(${[r, g, b].map(Math.round).join(' ')}) .235 min(c, ${(0.062 - 0.03 * mud).toFixed(3)}) calc(h - ${Math.round(30 * mud * (r >= g * 0.8))}))`;
    })().catch(() => null));
  }
  return tints.get(src);
}
let lit = 0;
async function light(el) {
  const mine = ++lit, src = el.look && (await picture(...el.look));
  const c = src && (await tint(src));
  if (mine === lit) document.body.style.setProperty('--room', c ?? 'initial');
}

// --- focus and scrolling ----------------------------------------------------------------------

/** A part of the screen with its own focus plate, scrolled by moving its sheet. */
class Pane {
  constructor(view) {
    this.view = view;
    this.sheet = view.querySelector('.sheet');
    this.plate = h('i', { class: 'plate' });
    this.sheet.prepend(this.plate);
    this.to = 0;
    this.focus = null;
  }
  all() { return [...this.sheet.querySelectorAll('[data-f]')]; }
  /** Home uses its tiles again, so one that loses the focus has to stop looking as if it has it. */
  blur() {
    this.focus?.classList.remove('focus');
    this.focus = null;
  }
  /** Where something ends up once everything has stopped moving. */
  at(el) {
    let x = 0, y = 0;
    for (let e = el; e && e !== this.sheet; e = e.offsetParent) {
      x += e.offsetLeft - (e.to ?? 0);
      y += e.offsetTop;
    }
    return { x, y, w: el.offsetWidth, h: el.offsetHeight };
  }
  scroll(y) {
    this.to = Math.max(0, Math.min(y, this.sheet.offsetHeight - this.view.clientHeight));
    this.sheet.style.transform = `translateY(${-this.to}px)`;
  }
  slide(track, x) {
    const room = this.view.clientWidth - 2 * this.side();
    track.to = Math.max(0, Math.min(x, track.offsetWidth - room));
    track.style.transform = `translateX(${-track.to}px)`;
  }
  side() { return parseFloat(getComputedStyle(this.sheet).paddingLeft) || 0; }
  /** Moves only when it has to, and always leaves the next thing along in sight. */
  reveal(el) {
    const track = el.closest('.track'), a = this.at(el);
    if (track) {
      const side = this.side(), x = a.x + track.to - side, peek = a.w * 0.6, room = this.view.clientWidth - 2 * side;
      if (x - peek < track.to) this.slide(track, el === track.firstElementChild ? 0 : x - peek);
      else if (x + a.w + peek > track.to + room) this.slide(track, x + a.w + peek - room);
    }
    const part = track ? el.closest('section') : el, b = this.at(part), high = this.view.clientHeight;
    const above = track ? 0 : b.h * 0.9, below = track ? 0 : b.h * 1.1;
    if (b.y - above < this.to) this.scroll(b.y - above < b.h ? 0 : b.y - above);
    else if (b.y + b.h + below > this.to + high) {
      const y = b.y + b.h + below - high;
      // Rows leave whole: never a sliver of one at the top.
      const tops = track ? [...this.sheet.children].filter((e) => e.matches('section')).map((e) => e.offsetTop) : [];
      this.scroll(tops.find((t) => t >= y) ?? y);
    }
  }
  cover() {
    if (!this.focus) return this.plate.style.setProperty('visibility', 'hidden');
    const t = this.focus.querySelector('[data-p]') ?? this.focus, a = this.at(t);
    const ring = t.matches('.shot') ? 0.36 : t.matches('.cap') ? 0.28 : 0;
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize), p = ring * rem;
    Object.assign(this.plate.style, {
      visibility: '', transform: `translate(${a.x - p}px, ${a.y - p}px)`, width: `${a.w + 2 * p}px`, height: `${a.h + 2 * p}px`,
      borderRadius: `${parseFloat(getComputedStyle(t).borderTopLeftRadius) + p}px`,
    });
  }
  /** What can be reached, line by line. A row that scrolls sideways is one line. */
  lines() {
    const out = [], tracks = new Map();
    for (const el of this.all()) {
      const track = el.closest('.track'), a = this.at(el);
      const line = track ? tracks.get(track) : out.find((l) => !l.track && Math.abs(l.y - a.y) < 8);
      if (line) line.items.push({ el, ...a });
      else {
        const l = { track, y: a.y, items: [{ el, ...a }] };
        out.push(l);
        if (track) tracks.set(track, l);
      }
    }
    return out.sort((p, q) => p.y - q.y);
  }
}
const main = new Pane($('screen')), side = new Pane($('picker').querySelector('.view'));
const pane = () => ($('picker').hidden ? main : side);

/** `quiet` is for redraws and the pointer, which don't scroll or buzz. */
function setFocus(el, { quiet, still } = {}) {
  const p = pane();
  if (!el) return;
  const moved = el !== p.focus;
  if (moved) {
    p.blur();
    p.focus = el;
    el.classList.add('focus');
  }
  if (!still) p.reveal(el);
  p.cover();
  p.sheet.classList.toggle('sure', el.classList.contains('sure'));
  if (moved && !quiet) invoke('tick', { edge: false });
  if (p === main) {
    light(el);
    el.lit?.();
    if (!quiet || p.wantX == null) p.wantX = null;
  }
  say();
}
const edge = (again) => { if (!again) invoke('tick', { edge: true }); };
function move(dir, again) {
  const p = pane(), lines = p.lines();
  const i = lines.findIndex((l) => l.items.some((t) => t.el === p.focus));
  if (i < 0) return setFocus(lines[0]?.items[0].el);
  const items = lines[i].items, j = items.findIndex((t) => t.el === p.focus), me = items[j];
  if (dir === 'left' || dir === 'right') {
    const d = dir === 'right' ? 1 : -1;
    p.wantX = null;
    if (p.focus.adjust) return p.focus.adjust(d, again);
    return items[j + d] ? setFocus(items[j + d].el) : edge(again);
  }
  const line = lines[i + (dir === 'down' ? 1 : -1)];
  if (!line) return edge(again);
  // Straight up or down from where you are, or from where you were before a shorter line.
  const x = p.wantX ?? me.x + me.w / 2, wide = p.view.clientWidth;
  const seen = line.track ? line.items.filter((t) => t.x > -8 && t.x + t.w < wide + 8) : line.items;
  const far = (t) => Math.abs(t.x + t.w / 2 - x);
  const best = (seen.length ? seen : line.items).reduce((a, b) => (far(b) < far(a) ? b : a));
  setFocus(best.el);
  p.wantX = x;
}

function item(cls, act, ...kids) {
  const el = h('button', { class: cls, 'data-f': '', tabIndex: -1 }, ...kids);
  el.onclick = () => { setFocus(el, { quiet: true, still: true }); act(el); };
  return el;
}
/** Things you'd regret ask for a second press. */
function twice(el, act) {
  if (el.classList.contains('sure')) return act();
  const p = pane();
  const set = (on) => {
    el.classList.toggle('sure', on);
    if (p.focus === el) { p.sheet.classList.toggle('sure', on); say(); }
  };
  set(true);
  setTimeout(() => set(false), 2600);
}

// --- the stage --------------------------------------------------------------------------------

/** Says what has focus, in letters you can read from the sofa, and what the buttons do to it. */
function say() {
  const f = main.focus, s = f?.say?.() ?? {}, sure = f?.classList.contains('sure');
  const name = sure ? 'Press again' : s.name ?? '';
  $('name').textContent = name;
  $('name').classList.toggle('long', name.length > 24);
  $('about').textContent = sure ? s.sure ?? s.name : s.about ?? '';
  const list = pane() === side ? [['cross', 'Choose'], ['circle', 'Back']] : [...(s.keys ?? [['cross', 'Select']]), ['circle', 'Back']];
  const press = { cross: 'ok', circle: 'back', square: 'alt', triangle: 'more', left: 'left', right: 'right' };
  $('hints').replaceChildren(...list.map(([b, t]) => h('button', { tabIndex: -1, onclick: () => nav(press[b]) }, glyph(b), t)));
}

const steps = (n, on) => h('div', { class: 'steps' }, Array.from({ length: n }, (_, i) => h('i', { class: i < on ? 'on' : '' })));
/** L2 and R2 always work the strip beside the title. */
function strip() {
  const box = $('strip'), kids = [];
  if (state.tab === 'home' && state.sound.volume) {
    const { level, muted } = state.sound.volume;
    const bar = steps(20, Math.round(level / 5));
    bar.onclick = (e) => { const r = bar.getBoundingClientRect(); setVolume({ level: Math.round(((e.clientX - r.left) / r.width) * 20) * 5 }); };
    kids.push(h('div', { class: 'art' }, svg(muted ? ICONS.mute : ICONS.sound)), h('div', { class: muted ? 'off' : '' }, bar), h('span', { class: 'count' }, muted ? 'Mute' : level));
  } else if (state.tab === 'apps' && state.apps) {
    const now = main.focus?.dataset.at, all = [...new Set(main.all().map((e) => e.dataset.at))];
    kids.push(h('div', { class: 'letters' }, all.map((l) => h('button', { class: l === now ? 'on' : '', tabIndex: -1,
      onclick: () => setFocus(main.all().find((e) => e.dataset.at === l)) }, l))));
  } else if (state.tab === 'controls') {
    kids.push(h('div', { class: 'modes' }, boot.profiles.map(([id, name]) => h('button', { class: id === state.profile ? 'on' : '', tabIndex: -1,
      'aria-label': name, onclick: () => showProfile(id) }, mode(id), id === state.profile && name))));
  } else if (state.tab === 'settings') {
    const now = main.focus?.closest('.set')?.dataset.name;
    kids.push(h('div', { class: 'modes words' }, [...main.sheet.querySelectorAll('.set')].map((s) => h('button', { class: s.dataset.name === now ? 'on' : '',
      tabIndex: -1, onclick: () => setFocus(s.querySelector('[data-f]')) }, s.dataset.name))));
  }
  box.replaceChildren(...(kids.length ? [glyph('l2'), ...kids, glyph('r2')] : []));
}
function page(d, again) {
  if (state.tab === 'home') {
    if (state.sound.volume) setVolume({ level: Math.min(100, Math.max(0, Math.round(state.sound.volume.level / 5 + d) * 5)) });
  } else if (state.tab === 'apps') {
    const all = main.all(), now = main.focus?.dataset.at, groups = [...new Set(all.map((e) => e.dataset.at))];
    const next = groups[groups.indexOf(now) + d];
    if (next) setFocus(all.find((e) => e.dataset.at === next));
    else edge(again);
  } else if (state.tab === 'controls') {
    if (again) return;
    const i = boot.profiles.findIndex((p) => p[0] === state.profile);
    showProfile(boot.profiles[(i + d + boot.profiles.length) % boot.profiles.length][0]);
    invoke('tick', { edge: false });
  } else {
    const all = [...main.sheet.querySelectorAll('.set')], next = all[all.indexOf(main.focus?.closest('.set')) + d];
    if (next) setFocus(next.querySelector('[data-f]'));
    else edge(again);
  }
}

// --- home -------------------------------------------------------------------------------------

const section = (title, ...kids) => h('section', {}, h('h2', {}, title), ...kids);
const view = (src) => h('img', { class: 'view', src, alt: '' });
const stay = (what, args) => async () => { await invoke(what, args); setTimeout(refreshWindows, 500); };

function windowCard(w) {
  const el = item('card', () => invoke('activate', { id: w.id }),
    h('div', { class: 'shot', 'data-p': '' }, w.shot ?? lazy('file', w.icon, 'icon'), (w.front || w.minimized) && h('span', { class: 'tag' }, w.front ? 'You are here' : 'Minimised')),
    h('div', { class: 'name' }, lazy('file', w.icon, ''), h('span', {}, w.app)));
  el.key = `win-${w.id}`;
  el.look = ['file', w.icon];
  el.say = () => ({ name: w.app, about: w.title, keys: [['cross', w.front ? 'Back to it' : 'Switch to it'], ['square', 'Close it'], ['triangle', 'More']] });
  el.alt = stay('close_window', { id: w.id });
  const put = (to) => () => invoke('arrange', { id: w.id, to });
  el.menu = () => [
    ['Fill the screen', 'full', put('full')], ['Left half of the screen', 'left', put('left')], ['Right half of the screen', 'right', put('right')],
    !w.minimized && ['Minimise', 'away', stay('arrange', { id: w.id, to: 'away' })], ['Close', 'close', el.alt],
  ];
  return el;
}

async function setPins(ids) {
  boot = { ...boot, ...(await invoke('set_pinned', { ids })) };
  render({ keep: true });
}
function appTile(a, pinned) {
  const el = item('app', () => invoke('open_app', { id: a.id, name: a.name }),
    h('div', { class: 'cap', 'data-p': '' }, lazy('app', a.id, '')), h('div', { class: 'name' }, a.name), pinned && state.tab === 'apps' && h('i', { class: 'pin' }));
  el.key = `app-${a.id}`;
  el.look = ['app', a.id];
  const home = state.tab === 'home';
  el.say = () => ({ name: a.name, about: home ? 'App' : pinned ? 'On Home' : 'Not on Home',
    keys: [['cross', 'Open'], ['square', pinned ? 'Take off Home' : 'Put on Home'], home && ['triangle', 'More']].filter(Boolean) });
  el.alt = () => {
    const now = pins().map((p) => p.id);
    setPins(now.includes(a.id) ? now.filter((i) => i !== a.id) : [...now, a.id]);
  };
  const shift = (d) => () => {
    const ids = pins().map((p) => p.id), i = ids.indexOf(a.id), j = Math.min(Math.max(i + d, 0), ids.length - 1);
    ids.splice(j, 0, ids.splice(i, 1)[0]);
    setPins(ids);
  };
  if (home) el.menu = () => [['Move left', 'back', shift(-1), true], ['Move right', 'forward', shift(1), true], ['Move to the front', 'prev', shift(-99)], ['Take off Home', 'pin', el.alt]];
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
    h('div', { class: 'shot', 'data-p': '' }, lazy('video', f.path, 'view', () => h('span', { class: 'sub' }, 'No preview')),
      (f.at > 0 || f.up_next) && h('span', { class: 'tag' }, f.at > 0 ? watched(f.at) : 'Up next')),
    h('div', { class: 'name' }, h('span', {}, f.title)));
  el.key = `film-${f.path}`;
  el.look = ['video', f.path];
  el.say = () => ({ name: f.title, about: [f.at > 0 ? watched(f.at) : f.up_next && 'Up next', f.folder].filter(Boolean).join(', '),
    keys: f.at > 0 ? [['cross', 'Resume'], ['square', 'From the start']] : [['cross', 'Play']] });
  if (f.at > 0) el.alt = () => invoke('play', { path: f.path, at: 0 });
  return el;
}

function pcTile(key, name, about, icon, act, keys = [['cross', 'Open']]) {
  const el = item('app small', act, h('div', { class: 'cap', 'data-p': '' }, svg(ICONS[icon])), h('div', { class: 'name' }, name));
  el.key = `pc-${key}`;
  el.say = () => ({ name, about, sure: `${name}?`, keys });
  return el;
}
function musicTile() {
  const { playing: p } = state.sound;
  const el = item('app small wide', () => music('toggle'), h('div', { class: 'cap', 'data-p': '' }, svg(p.playing ? ICONS.pause : ICONS.play), h('span', {}, p.title)),
    h('div', { class: 'name' }, p.playing ? 'Playing' : 'Paused'));
  el.key = 'music';
  el.say = () => ({ name: p.title, about: p.artist, keys: [['cross', p.playing ? 'Pause' : 'Play'], ['square', 'Next'], ['triangle', 'More']] });
  el.alt = () => music('next');
  el.menu = () => [['Next', 'next', () => music('next')], ['Previous', 'prev', () => music('prev')]];
  return el;
}
/** Shows the new level at once; Windows' answer follows. */
let volumes = 0;
async function setVolume(v) {
  const mine = ++volumes;
  state.sound.volume = { ...state.sound.volume, ...v };
  strip();
  const now = await invoke('set_volume', v);
  if (mine !== volumes || !now) return;
  state.sound.volume = now;
  strip();
  if ('muted' in v) redrawHome();
}
async function music(what) {
  await invoke('media_command', { what });
  setTimeout(async () => { state.sound = await invoke('sound') ?? {}; redrawHome(); strip(); }, 350);
}
const system = (what) => () => invoke('system', { what });
const sure = (what) => (el) => twice(el, system(what));
const PC = [
  ['start', 'Start', 'The Start menu', 'start', system('start')],
  ['search', 'Search', 'Find anything on this PC or the web', 'search', system('search')],
  ['keyboard', 'Keyboard', 'Type into the app behind the deck', 'keyboard', () => invoke('set_ui', { ui: 'keyboard' })],
  ['desktop', 'Desktop', 'Hides every window, or brings them back', 'desktop', system('desktop')],
  ['taskview', 'Task view', 'Every window side by side, and your desktops', 'taskview', system('taskview')],
  ['quick', 'Quick settings', 'Wi-Fi, Bluetooth, brightness', 'quick', system('quick')],
  ['notifications', 'Notifications', 'And the calendar', 'notifications', system('notifications')],
  ['screenshot', 'Screenshot', 'Saves a picture of the screen', 'screenshot', system('screenshot'), [['cross', 'Take it']]],
  ['lock', 'Lock', 'Locks this PC', 'lock', system('lock'), [['cross', 'Lock']]],
  ['sleep', 'Sleep', 'Puts this PC to sleep', 'sleep', sure('sleep'), [['cross', 'Sleep']]],
  ['pad_off', 'Pad off', 'Saves its battery. Press PS to wake it', 'power', sure('pad_off'), [['cross', 'Turn off']]],
];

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
    const el = keep(title, null, () => section(title, h('div', { class: 'track' })));
    place(el.lastChild, kids);
    return el;
  };
  const windows = state.windows.map((w) => (w.el = keep(`win-${w.id}`, [w.app, w.title, w.icon, w.minimized, w.front], () => windowCard(w))));
  const more = keep('all-apps', null, () => {
    const el = item('app', () => go('apps'), h('div', { class: 'cap', 'data-p': '' }, svg(ICONS.grid)), h('div', { class: 'name' }, 'All apps'));
    el.key = 'all-apps';
    el.say = () => ({ name: 'All apps', about: 'Everything in the Start menu', keys: [['cross', 'See them']] });
    return el;
  });
  const { volume, playing } = state.sound;
  const mute = volume && keep('mute', volume.muted, () => pcTile('mute', volume.muted ? 'Unmute' : 'Mute', 'All sound from this PC', volume.muted ? 'sound' : 'mute',
    () => setVolume({ muted: !state.sound.volume.muted }), [['cross', volume.muted ? 'Unmute' : 'Mute']]));
  const films = boot.config.show_films ? state.films : [];
  return [
    windows.length > 0 && band('Open now', windows),
    band('Apps', [...pins().map((a) => keep(`app-${a.id}`, a.name, () => appTile(a, true))), more]),
    band('This PC', [playing && keep('music', playing, musicTile), mute,
      ...PC.filter(([id]) => id !== 'pad_off' || (boot.status.connected && boot.status.bluetooth))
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
  return [h('div', { class: 'grid' }, state.apps.map((a) => {
    const el = appTile(a, pinned.has(a.id));
    el.dataset.at = /^[a-z]/i.test(a.name) ? a.name[0].toUpperCase() : '#';
    el.lit = strip;
    return el;
  }))];
}

// --- controls --------------------------------------------------------------------------------

const LEFTS = ['l2', 'l1', 'create', 'up', 'left', 'right', 'down', 'l3', 'pad'];
const RIGHTS = ['r2', 'r1', 'options', 'triangle', 'square', 'circle', 'cross', 'r3', 'mute'];
const SLOTS = { nw: 'Up and left', n: 'Up', w: 'Left', ne: 'Up and right', sw: 'Down and left', e: 'Right', s: 'Down', se: 'Down and right' };
const AROUND = ['n', 'ne', 'e', 'se', 's', 'sw', 'w', 'nw'];
const VIEWS = [['plain', 'Buttons'], ['create', 'With Create held'], ['wheel', 'Quick wheel']];
const BITS = ['cross', 'circle', 'square', 'triangle', 'up', 'down', 'left', 'right', 'l1', 'r1', 'l2', 'r2', 'l3', 'r3', 'create', 'options', 'pad', 'mute', 'ps'];
const label = (a) => boot.actions.find((x) => x[0] === a)?.[1] ?? a;
const NOTES = {
  desktop: 'Left stick and touchpad point. Right stick scrolls.',
  menu: 'For Start, search and task view.',
  browser: 'For Chrome, Edge, Brave, Firefox and the like. Right stick scrolls.',
  webvideo: 'For a browser that fills the screen.',
  player: 'For VLC, mpv and MPC. Right stick skips, and changes the volume.',
  game: 'The game sees an Xbox pad. Hold PS for the deck.',
  native: 'For games that support this pad themselves. Hold PS for the deck.',
};
const PAD_ART = `
  <path class="part" id="p-l2" d="M92 34q4-24 34-26 22 0 26 22z"/><path class="part" id="p-r2" d="M348 30q4-22 26-22 30 2 34 26z"/>
  <path class="part" id="p-l1" d="M84 50q20-18 74-14l-2 10q-42-2-70 14z"/><path class="part" id="p-r1" d="M416 50q-20-18-74-14l2 10q42-2 70 14z"/>
  <path class="body" d="M96 50q40-16 76-6h156q36-10 76 6 34 18 50 90 22 96 14 142-6 36-34 36-22 0-40-30l-26-44q-8-14-26-14H158q-18 0-26 14l-26 44q-18 30-40 30-28 0-34-36-8-46 14-142 16-72 50-90z"/>
  <path class="inner" d="M172 128h156l10 26q14-12 32-12 40 2 40 42 0 26-20 38-12 10-30 8H140q-18 2-30-8-20-12-20-38 0-40 40-42 18 0 32 12z"/>
  <path class="light" d="M161 47h5l11 72q2 14 17 18-20-1-23-18zM339 47h-5l-11 72q-2 14-17 18 20-1 23-18z"/><path class="led" d="M205 137h8M232.5 137h8M246 137h8M259.5 137h8M287 137h8"/>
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


function showProfile(id) {
  state.profile = id;
  render({ keep: true });
}
function showView(id) {
  state.view = id;
  render({ keep: true });
}
function controls() {
  const p = state.profile, name = boot.profiles.find((x) => x[0] === p)[1];
  const onWheel = state.view === 'wheel';
  let art;
  const bindRow = (b) => {
    const id = onWheel ? `wheel+${b}` : state.view === 'create' ? `create+${b}` : b;
    const action = boot.bindings[p][id] ?? 'none', mine = boot.config.bindings[p]?.[id] !== undefined;
    const icon = onWheel ? h('span', { class: 'glyph' }, svg('<path d="M12 19V5M6 11l6-6 6 6"/>')) : glyph(b);
    if (onWheel) icon.firstChild.style.transform = `rotate(${AROUND.indexOf(b) * 45}deg)`;
    const what = onWheel ? SLOTS[b] : BUTTON_NAMES[b];
    const fixed = state.view === 'create' && b === 'create';
    const el = item(`bind${action === 'none' ? ' off' : ''}`, () => !fixed && pick(p, id, b, action, icon.cloneNode(true)),
      icon, h('span', { class: 'name' }, fixed ? 'Held' : label(action)), mine && h('i', { class: 'own' }));
    el.key = `bind-${b}`;
    el.say = () => ({ name: fixed ? 'Create' : label(action),
      about: `${state.view === 'create' && !fixed ? 'Create and ' : ''}${what}, ${onWheel ? 'on the quick wheel, ' : ''}in ${name} controls${mine ? '. You changed this.' : ''}`,
      keys: [!fixed && ['cross', 'Change'], mine && ['square', 'Put back'], ['triangle', VIEWS[(VIEWS.findIndex((v) => v[0] === state.view) + 1) % 3][1]]].filter(Boolean) });
    el.lit = () => {
      if (onWheel) return art.place(AROUND.indexOf(b));
      art.querySelectorAll('.look').forEach((e) => e.classList.remove('look'));
      art.querySelector(`#p-${b}`)?.classList.add('look');
    };
    if (mine) el.alt = () => bind(p, id, null);
    return el;
  };
  if (onWheel) {
    art = wheel(AROUND.map((s) => { const a = boot.bindings[p][`wheel+${s}`] ?? 'none'; return a === 'none' ? { text: '' } : short(a, label(a)); }));
  } else {
    art = svg(PAD_ART, '26 0 448 326');
    art.setAttribute('class', 'pad-art');
  }
  const [lefts, rights] = onWheel ? [['n', 'nw', 'w', 'sw'], ['ne', 'e', 'se', 's']] : [LEFTS, RIGHTS];
  return [h('div', { class: 'map' },
    h('div', { class: 'lefts' }, lefts.map(bindRow)),
    h('div', { class: 'middle' }, art, h('div', { class: 'views' }, glyph('triangle'),
      VIEWS.map(([id, t]) => h('button', { class: id === state.view ? 'on' : '', tabIndex: -1, onclick: () => showView(id) }, t))),
    h('p', { class: 'sub' }, NOTES[p])),
    h('div', { class: 'rights' }, rights.map(bindRow)))];
}
async function bind(profile, button, action) {
  boot = { ...boot, ...(await invoke('set_binding', { profile, button, action })) };
  render({ keep: true });
}
function pick(profile, id, b, current, icon) {
  const list = [];
  let on;
  for (const [group, acts] of Map.groupBy(boot.actions, (a) => a[2])) {
    list.push(h('h2', {}, group));
    for (const [a, name] of acts) {
      const { icon: art } = short(a, name);
      const c = item('choice', () => { closePicker(); bind(profile, id, a); }, art && svg(art), name, a === current && h('span', { class: 'own' }, svg(ICONS.check)));
      if (a === current) on = c;
      list.push(c);
    }
  }
  const what = id.startsWith('wheel+') ? SLOTS[b] : BUTTON_NAMES[b];
  openPicker([id.startsWith('create+') && glyph('create'), icon.textContent !== what && icon, what], list, on);
}

// --- picker ----------------------------------------------------------------------------------

function openPicker(title, list, on) {
  $('picking').replaceChildren(...title.filter(Boolean));
  side.sheet.replaceChildren(side.plate, ...list);
  side.blur();
  $('picker').hidden = false;
  settle();
  side.scroll(0);
  setFocus(on ?? side.all()[0], { quiet: true });
}
function closePicker() {
  $('picker').hidden = true;
  say();
}
/** What else can be done with the thing in focus. Some of it you may want to do again. */
function more() {
  const f = main.focus, list = f?.menu?.().filter(Boolean);
  if (!list) return edge();
  openPicker([f.say().name], list.map(([name, icon, act, again]) => item('choice', () => { if (!again) closePicker(); act(); }, svg(ICONS[icon]), name)));
}

// --- settings --------------------------------------------------------------------------------

function settings() {
  const c = boot.config;
  const set = async (key, value) => {
    state.refused = null;
    boot = { ...boot, ...(await invoke('set_option', { key, value }).catch((why) => { state.refused = { key, text: String(why) }; })) };
    render({ keep: true });
  };
  const line = (key, name, about, value, act, keys = [['cross', 'Select']]) => {
    const el = item('opt', act, h('div', { class: 'name' }, name), value);
    // Why it couldn't be changed just now.
    if (state.refused?.key === key) about = state.refused.text;
    el.key = key;
    el.lit = strip;
    el.say = () => ({ name, about, sure: about, keys });
    return el;
  };
  const between = (...kids) => h('span', { class: 'value' }, svg('<path d="M15 5l-7 7 7 7"/>'), ...kids, svg('<path d="M9 5l7 7-7 7"/>'));
  const slider = (key, name, about, less = 'Slower', more = 'Faster') => {
    const bar = steps(10, c[key]);
    const el = line(key, name, about, between(bar), () => {}, [['left', less], ['right', more]]);
    el.adjust = (d, again) => {
      const v = Math.min(10, Math.max(1, Math.round(boot.config[key]) + d));
      if (v === Math.round(boot.config[key])) return edge(again);
      invoke('tick', { edge: false });
      set(key, v);
    };
    bar.onclick = (e) => { const r = bar.getBoundingClientRect(); set(key, Math.min(10, Math.max(1, Math.ceil(((e.clientX - r.left) / r.width) * 10)))); };
    return el;
  };
  const knob = (on) => h('span', { class: `switch${on ? ' on' : ''}` }, h('i'));
  const toggle = (key, name, about, on = c[key]) => {
    const el = line(key, name, about, knob(on), () => set(key, !on), [['cross', on ? 'Turn off' : 'Turn on']]);
    // Right is on and left is off, as the switch looks.
    el.adjust = (d, again) => ((d > 0) === on ? edge(again) : (invoke('tick', { edge: false }), set(key, !on)));
    return el;
  };
  // One of a few, or of many: `options` are pairs of what is kept and what is shown.
  const pick = (key, name, about, options) => {
    const at = Math.max(0, options.findIndex(([v]) => v === (c[key] ?? null)));
    const go = (d) => { invoke('tick', { edge: false }); set(key, options[(at + d + options.length) % options.length][0]); };
    const el = line(key, name, about, between(options[at][1]), () => go(1), [['left', 'Previous'], ['right', 'Next']]);
    el.adjust = (d, again) => (!again || options.length > 6) && go(d);
    return el;
  };
  const group = (name, ...rows) => {
    const g = h('div', { class: 'set' }, h('h2', {}, name), h('div', {}, rows));
    g.dataset.name = name;
    return g;
  };

  const { exe, app, profile_label: picked } = boot.status;
  let perApp;
  if (exe) {
    const choices = [null, ...boot.profiles.map((p) => p[0]).filter((p) => p !== 'menu')];
    const now = c.app_profiles[exe] ?? null;
    const cycle = async (d) => {
      const profile = choices[(choices.indexOf(now) + d + choices.length) % choices.length];
      boot = { ...boot, ...(await invoke('set_app_profile', { exe, profile })) };
      invoke('tick', { edge: false });
      render({ keep: true });
    };
    perApp = line('perapp', `Controls for ${app}`, now ? 'You chose these. Automatic picks them by what the app is.' : `Automatic picked ${picked}. Change it if that isn't right.`,
      between(now ? boot.profiles.find((p) => p[0] === now)[1] : 'Automatic'), () => cycle(1), [['left', 'Previous'], ['right', 'Next']]);
    perApp.adjust = (d, again) => !again && cycle(d);
  }
  // Without the driver, the offer to add it stands where the switch would be.
  let games;
  if (boot.status.driver === 'missing') {
    games = line('driver', state.adding === 'games' ? 'Adding game support…' : 'Add game support',
      state.support ?? 'Shows games an Xbox pad, using the free ViGEmBus driver. Windows will ask for permission.', null, async () => {
        if (state.adding) return;
        state.adding = 'games';
        state.support = 'Say yes to the Windows prompt with a mouse or keyboard: the pad can\'t reach it.';
        redraw();
        state.support = await invoke('add_game_support').then(() => null, (why) => String(why));
        state.adding = false;
        redraw();
      }, [['cross', 'Add it']]);
  } else {
    games = toggle('game_pad', 'Show games an Xbox pad', 'Most games expect one. If a game sees two pads, set its controls to Game, own support.');
  }
  // Windows keeps ordinary programs from controlling the ones that run as administrator.
  const admin = boot.rights === 'admin';
  const reach = boot.rights !== 'fixed' && line('admin', 'Control administrator apps',
    state.reach ?? (admin ? 'On until DeckHand closes. Apps you open still start as normal.'
      : 'Lets the pad use Task Manager and others like it, until DeckHand closes. Windows will ask for permission.'),
    knob(admin), async () => {
      if (state.moving) return;
      state.moving = true;
      state.reach = admin ? 'Restarting…' : 'Say yes to the Windows prompt with a mouse or keyboard: the pad can\'t reach it.';
      redraw();
      // When it works, this copy closes and another takes over.
      state.reach = await invoke('set_admin', { on: !admin }).then(() => state.reach, (why) => String(why));
      state.moving = false;
      redraw();
    }, [['cross', admin ? 'Turn off' : 'Turn on']]);
  // One is in use; the rest are a download away, or already here.
  const v = state.voices, use = (id) => set('voice_model', id === v.recommended ? null : id).then(loadVoices);
  const voices = v?.all.map((c) => {
    const going = state.getting?.id === c.id, used = c.id === v.chosen;
    const value = going ? `${state.getting.pct}%` : used && c.ready ? 'In use' : c.ready ? (c.mb ? 'Downloaded' : 'Nothing to download') : `${c.mb} MB`;
    const about = [state.voiceError?.id === c.id ? state.voiceError.text : c.about, c.id === v.recommended && 'Suits this PC best.'].filter(Boolean).join(' ');
    const el = line(`voice-${c.id}`, c.name, going ? 'Downloading. You can leave this page; it carries on.' : about, h('span', { class: `value now${used && c.ready ? ' on' : ''}` }, value), async () => {
      if (going) return invoke('cancel_voice');
      if (c.ready) return used ? edge() : use(c.id);
      if (state.getting) return edge();
      state.voiceError = null;
      state.getting = { id: c.id, pct: 0 };
      redraw();
      const ok = await invoke('get_voice', { id: c.id }).then(() => true, () => false);
      if (ok) await use(c.id);
    }, [going ? ['cross', 'Cancel'] : !c.ready ? ['cross', 'Download'] : !used && ['cross', 'Use this one'], c.ready && c.mb > 0 && ['square', 'Remove']].filter(Boolean));
    if (c.ready && c.mb > 0) el.alt = () => twice(el, () => invoke('remove_voice', { id: c.id }).catch((why) => { state.voiceError = { id: c.id, text: String(why) }; }).then(() => (used ? set('voice_model', null) : null)).then(loadVoices));
    return el;
  }) ?? [];
  const called = new Intl.DisplayNames(['en'], { type: 'language' });
  const spoken = (v?.languages ?? []).map((l) => [l, called.of(l)]).sort((a, b) => a[1].localeCompare(b[1]));
  const languages = spoken.length ? [pick('voice_language', 'Language', c.voice_language ? 'Listens for this one only.' : 'Works out which one you are speaking. Choose one if it guesses wrong.',
    [[null, 'Automatic'], ...spoken])] : [];
  // The way to other apps is someone else's driver. Without it, the offer to get it stands where the switch would be.
  const others = 'Mic for other apps';
  const everywhere = state.cable === 'missing'
    ? line('cable', others, state.cabling
        ?? 'Lets calls and other apps hear you through the pad. Adds VB-CABLE by VB-Audio, which is free. They welcome donations.',
      h('span', { class: 'value now' }, state.adding === 'cable' ? 'Adding…' : 'Not added'), async () => {
        if (state.adding) return;
        state.adding = 'cable';
        state.cabling = 'Say yes to the Windows prompt with a mouse or keyboard: the pad can\'t reach it.';
        redraw();
        state.cabling = await invoke('add_cable').then(() => null, (why) => String(why));
        state.adding = false;
        await loadVoices();
      }, state.adding ? [] : [['cross', 'Add it'], ['square', 'Their page']])
    : state.cable === 'restart' ? line('cable', others, 'VB-CABLE has been added. Restart the PC, and it works from then on.', h('span', { class: 'value now' }, 'Restart the PC'), () => edge(), [])
    : state.cable && toggle('pad_mic_for_apps', others, !c.pad_mic_for_apps ? 'Lets calls, voice notes and other apps hear you through the pad.'
      : state.cable === 'speakers' ? 'Windows is playing its sound into VB-CABLE. Choose your speakers again in Windows\' sound settings.'
        : state.cable === 'choose' ? 'Windows is using another microphone. In the app, choose CABLE Output.'
          : 'The pad is this PC\'s microphone while it is connected. It only listens while an app does.');
  if (everywhere && state.cable === 'missing') everywhere.alt = () => invoke('cable_page').catch(() => {});
  const quit = line('quit', 'Quit DeckHand', 'The pad stops controlling this PC.', null, (el) => twice(el, () => invoke('system', { what: 'quit' })), [['cross', 'Quit']]);
  return [
    group('Pointer', perApp,
      slider('pointer_speed', 'Pointer speed', 'With the left stick. Hold the stick at its edge to go faster still.'),
      slider('scroll_speed', 'Scroll speed', 'With the right stick, or two fingers on the touchpad.'),
      toggle('link_brake', 'Slow down over links', 'The pointer holds on to links a little, so they are easier to hit.')),
    group('Typing',
      toggle('auto_keyboard', 'Open the keyboard by itself', 'When you click in a text box. Triangle always opens it.'),
      toggle('keyboard_match_windows', 'Keyboard matches Windows\' theme', 'It turns light when Windows is light. Off, it is always dark.'),
      toggle('learn_words', 'Suggest words I use', 'Remembers them on this PC only, and never from password boxes.'),
      line('forget', 'Forget the words I use', state.forgot ? 'Forgotten.' : 'Starts the suggestions afresh.', null, (el) => twice(el, async () => {
        await invoke('forget_words');
        // The keyboard keeps its emojis there.
        try { localStorage.emoji = JSON.stringify({ ...JSON.parse(localStorage.emoji ?? '{}'), recent: [] }); } catch { /* There are none. */ }
        state.forgot = true;
        redraw();
      }), [['cross', 'Forget them']])),
    group('Voice', ...voices, ...languages,
      pick('microphone', 'Microphone', MICS[c.microphone] ?? 'Hears you through the pad if an earpiece is plugged into it, or if this PC has no headset.',
        [[null, 'Automatic'], ['pad', 'The pad'], ['pc', 'This PC']]),
      toggle('pad_sound', 'Earpiece sound', 'Plug one into the pad and it plays this PC\'s sound. The speakers go quiet meanwhile.'), everywhere),
    group('Touchpad',
      slider('touch_speed', 'Touchpad speed', 'With one finger.'),
      toggle('tap_to_click', 'Tap to click', 'Two fingers right-click. Tap, then slide, to drag.'),
      toggle('natural_scroll', 'Scroll like a phone', 'Two fingers drag the page itself.')),
    group('Tilt',
      slider('air_speed', 'Tilt speed', 'Hold L2 and turn the pad to aim with it.'),
      toggle('air_flip_x', 'Flip left and right', 'If the pointer goes the wrong way when you turn.'),
      toggle('air_flip_y', 'Flip up and down', 'If the pointer goes the wrong way when you lean.')),
    group('Feel',
      toggle('haptics', 'Vibration', 'A small tick for each move and click.'),
      toggle('trigger_feel', 'Trigger resistance', 'R2 snaps like a mouse button.'),
      toggle('lightbar', 'Lightbar shows the mode', 'Blue for the desktop, green for the web, orange for films.')),
    group('Games', games),
    group('DeckHand',
      toggle('show_films', 'Keep watching on Home', 'Shows files from VLC\'s history and your Videos folder.'),
      toggle('show_on_taskbar', 'Show on the taskbar', 'Its button opens the deck.'),
      toggle('autostart', 'Start with Windows', 'Waits by the clock until the pad connects.', boot.autostart),
      reach,
      quit),
  ];
}

/** The top of a DualSense: the touchpad, and the light in the gap round it. The mode's colour runs
    down both sides and dies away at the corners. Underneath are the five white lights, one, three
    and one, that show the battery. Ten units to a rem. */
const EDGE = 'M-219.5 -12L-210 35Q-205 60.5 -181 60.5';
const lamp = `<path class="glow" d="${EDGE}"/><path class="light" d="${EDGE}"/><path class="core" d="${EDGE}"/>`;
const LAMPS = (one) => [-140, -44, 0, 44, 140].map((x) => `<g transform="translate(${x} 60.5)">${one}</g>`).join('');
const TOUCHPAD = svg(`<defs><linearGradient id="fade" gradientUnits="userSpaceOnUse" x1="0" y1="24" x2="0" y2="57"><stop/><stop offset="1" stop-opacity="0"/></linearGradient><linearGradient id="fade-core" gradientUnits="userSpaceOnUse" x1="0" y1="8" x2="0" y2="50"><stop/><stop offset="1" stop-opacity="0"/></linearGradient></defs>
  <path class="gap" d="M-226 0L-216.5 38Q-211 67 -184 67H184Q211 67 216.5 38L226 0Z"/>
  <path class="pad" d="M-212 0L-204 33Q-199.5 54 -179 54H179Q199.5 54 204 33L212 0Z"/>
  <path class="tube" d="${EDGE}H181Q205 60.5 210 35L219.5 -12"/>
  ${lamp}<g transform="scale(-1 1)">${lamp}</g>
  ${LAMPS('<ellipse class="led glow" rx="20.5" ry="11"/>')}${LAMPS('<rect class="led" x="-20.5" y="-3.7" width="41" height="7.4" rx="3.7"/>')}`, '-260 0 520 80');
TOUCHPAD.id = 'touchpad';
TOUCHPAD.removeAttribute('class');

// --- frame -----------------------------------------------------------------------------------

const SCREENS = { home, apps, controls, settings };
/** Whatever changes now is simply there; it doesn't glide or fade. */
function settle() {
  document.body.classList.add('still');
  requestAnimationFrame(() => requestAnimationFrame(() => document.body.classList.remove('still')));
}
/** `keep` redraws in place, holding on to the focus and scroll positions. */
function render({ keep } = {}) {
  const key = main.focus?.key, at = main.all().indexOf(main.focus), slid = [...main.sheet.querySelectorAll('.track')].map((t) => t.to ?? 0);
  settle();
  place(main.sheet, [main.plate, ...SCREENS[state.tab]().filter(Boolean)]);
  $('tabs').replaceChildren(TOUCHPAD, glyph('l1'),
    ...TABS.map(([id, name]) => h('button', { class: id === state.tab ? 'on' : '', tabIndex: -1, onclick: () => go(id) }, name)),
    glyph('r1'));
  [...main.sheet.querySelectorAll('.track')].forEach((t, i) => main.slide(t, keep ? t.to ?? slid[i] ?? 0 : 0));
  main.scroll(keep ? main.to : 0);
  const now = main.all(), was = keep && key && now.find((e) => e.key === key);
  const first = { home: state.windows.length > 1 && !keep ? now[1] : now[0], controls: now.find((e) => e.key === (state.view === 'wheel' ? 'bind-n' : 'bind-cross')) }[state.tab] ?? now[0];
  if (main.focus && !now.includes(main.focus)) main.blur();
  if (now.length) {
    // The picker may be open over this.
    const over = !$('picker').hidden;
    $('picker').hidden = true;
    setFocus(was || (keep && at >= 0 && key ? now[Math.min(at, now.length - 1)] : first), { quiet: true });
    $('picker').hidden = !over;
    if (over) say();
  } else {
    main.blur();
    main.cover();
    say();
  }
  strip();
}
function go(tab) {
  $('picker').hidden = true;
  state.tab = tab;
  state.view = 'plain';
  main.blur();
  main.wantX = null;
  if (tab === 'controls' && boot.status.profile !== 'menu') state.profile = boot.status.profile;
  invoke('watch_pad', { on: tab === 'controls' });
  render();
}
function vitals() {
  const s = boot.status;
  document.body.dataset.profile = s.profile;
  $('front').replaceChildren(mode(s.paused ? 'hold' : s.profile),
    h('div', {}, h('b', {}, s.paused ? 'Paused' : `${s.profile_label} controls`), h('span', {}, s.app ? `for ${s.app}` : '')));
  const gauge = h('i');
  gauge.style.setProperty('--level', `${s.battery}%`);
  // The real pad's lights show the same.
  const lit = s.connected && s.battery != null ? Math.max(1, Math.ceil(s.battery / 20)) : 0;
  TOUCHPAD.querySelectorAll('.led').forEach((l, i) => l.classList.toggle('on', i % 5 < lit));
  $('battery').classList.toggle('low', s.battery <= 15);
  $('battery').replaceChildren(...(!s.connected ? ['No pad connected'] : s.battery == null ? []
    : [`${s.charging ? 'Charging, ' : ''}${s.battery}%`, gauge]));
  $('clock').textContent = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function nav(key, again) {
  state.moved = true;
  if (['up', 'down', 'left', 'right'].includes(key)) return move(key, again);
  if (key === 'ok') return pane().focus?.click();
  if (key === 'back') return pane() === main ? invoke('set_ui', { ui: 'none' }) : closePicker();
  if (pane() === side) return;
  if (key === 'alt') return main.focus?.alt ? main.focus.alt() : edge();
  if (key === 'more' || key === 'menu') return state.tab === 'controls' ? showView(VIEWS[(VIEWS.findIndex((v) => v[0] === state.view) + 1) % 3][0]) : more();
  if (key === 'prev' || key === 'next') {
    const i = TABS.findIndex((t) => t[0] === state.tab) + (key === 'next' ? 1 : -1);
    invoke('tick', { edge: false });
    return go(TABS[(i + TABS.length) % TABS.length][0]);
  }
  if (key === 'pageup' || key === 'pagedown') page(key === 'pagedown' ? 1 : -1, again);
}

// The touchpad and right stick still point: what they point at gets the focus, and they scroll.
let away = 0;
addEventListener('pointermove', (e) => {
  away += Math.abs(e.movementX) + Math.abs(e.movementY);
  const el = away > 12 && e.target.closest('[data-f]');
  if (el && el !== pane().focus && pane().sheet.contains(el)) {
    state.moved = true;
    setFocus(el, { quiet: true, still: true });
  }
});
addEventListener('wheel', (e) => {
  const p = pane(), track = e.target.closest('section')?.querySelector('.track');
  if (track && Math.abs(e.deltaX) > Math.abs(e.deltaY)) p.slide(track, (track.to ?? 0) + e.deltaX);
  else p.scroll(p.to + e.deltaY);
  p.cover();
}, { passive: true });
addEventListener('resize', () => { if (main.focus) { settle(); main.reveal(main.focus); main.cover(); } });

// Until the pad moves, the focus waits on the window to go back to as things load in.
const redraw = () => state.tab === 'settings' && render({ keep: true });
const redrawHome = () => state.tab === 'home' && render({ keep: state.moved });
const MICS = { pad: 'Always hears you through the pad, or an earpiece plugged into it.', pc: 'Always hears you through this PC, even with an earpiece in the pad.' };
async function loadVoices() {
  [state.voices, state.cable] = await Promise.all([invoke('voices'), invoke('cable')]);
  redraw();
}
listen('voice', ({ payload: v }) => {
  if (v.state === 'download') {
    const first = state.getting?.id !== v.id;
    state.getting = v;
    if (first) return redraw();
    const el = main.all().find((e) => e.key === `voice-${v.id}`)?.querySelector('.now');
    if (el) el.textContent = `${v.pct}%`;
  } else if (state.getting && ['ready', 'error', 'off'].includes(v.state) && v.id === state.getting.id) {
    state.getting = null;
    state.voiceError = v.state === 'error' ? v : null;
    loadVoices();
  }
});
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
    const box = w.el?.querySelector('.shot');
    box?.replaceChildren(img, ...box.querySelectorAll('.tag'));
  }
}
async function refreshApps() {
  state.apps = await invoke('apps');
  for (const p of pins()) picture('app', p.id);
}

listen('nav', (e) => state.open && nav(e.payload.key, e.payload.repeat));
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
  away = 0;
  vitals();
  go('home');
  state.forgot = false;
  loadVoices();
  invoke('sound').then((s) => { state.sound = s ?? {}; redrawHome(); strip(); });
  invoke('films').then((f) => { state.films = f; redrawHome(); });
  refreshApps().then(redrawHome);
  refreshWindows();
});
loadVoices();
setInterval(vitals, 5000);
vitals();
render();
refreshApps().then(redrawHome);
refreshWindows();
