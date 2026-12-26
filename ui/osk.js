import { invoke, listen, h, svg, glyph, ICONS } from './lib.js';

const LETTERS = ['1234567890', 'qwertyuiop', "asdfghjkl'", 'zxcvbnm,.?'];
const SYMBOLS = ['1234567890', '!@#$%^&*()', '-_=+[]{}\\|', ';:"\'/<>~`€'];
const box = document.getElementById('keys'), plate = box.querySelector('.plate');
let open = false, grid = [], focus = null, wantX = null;
// Shift is held, or was tapped for one letter; Caps stays on.
let held = false, used = false, once = false, caps = false, symbols = false;
let clip = { kind: 'empty' }, secret = false, oneLine = false;
/** The text in front of the caret. Null when the caret has moved and nobody has looked yet. */
let before = null, words = [], spaced = false;
/** Set while voice typing has something to show: { state, level, text, … }. */
let voice = null, saidLast = 0;

const type = (text) => invoke('type_text', { text });
const keys = (combo) => invoke('press_keys', { combo });
const typed = () => before?.match(/[\p{L}\p{N}'’@._-]*$/u)[0] ?? '';

// --- words ------------------------------------------------------------------------------------

let asked = 0;
async function guess() {
  const mine = ++asked;
  const found = secret || before === null ? [] : await invoke('suggest', { before });
  if (mine !== asked) return;
  // A sentence starts with a capital, as on a phone. Shift takes it away again.
  const start = !secret && !oneLine && !symbols && before !== null && /(^|[.!?]\s+|\n)$/.test(before);
  const same = String(found) === String(words) && (held || start === once);
  words = found.slice(0, 3);
  if (!held) once = start;
  if (!same) draw();
}
/** Adds to what is known to be in front of the caret, and learns the words that this finished. */
function wrote(text) {
  before = (before ?? '') + text;
  if (!secret && /[^\p{L}\p{N}'’@._-]/u.test(text)) invoke('learn', { before, new: [...text].length });
}
async function put(c) {
  // "word ." after a finished word becomes "word. "
  const close = spaced && /^[.,?!;:]$/.test(c);
  if (close) {
    await keys('backspace');
    before = before?.slice(0, -1);
  }
  await type(close ? `${c} ` : c);
  wrote(close ? `${c} ` : c);
  spaced = close;
  used = true;
  if (once) { once = false; draw(); }
  guess();
}
async function finish(w) {
  const was = typed();
  let same = 0;
  while (same < was.length && was[same] === w[same]) same++;
  if (was.length > same) await invoke('erase', { count: was.length - same });
  await type(`${w.slice(same)} `);
  before = (before ?? '').slice(0, (before ?? '').length - was.length);
  wrote(`${w} `);
  spaced = true;
  guess();
}
function space() {
  type(' ');
  wrote(' ');
  spaced = false;
  guess();
}
async function enter() {
  // Before Enter, which may take the focus out of a password box.
  if (before) await invoke('learn', { before, new: 0 });
  await keys('enter');
  spaced = false;
  lost(420);
}
function erased() {
  if (!before) return lost();
  before = before.slice(0, -1);
  spaced = false;
  guess();
}
let looking = 0;
/** The caret went somewhere else: find out what is in front of it now. */
function lost(wait = 180) {
  before = null;
  spaced = false;
  clearTimeout(looking);
  looking = setTimeout(look, wait);
  if (words.length) { words = []; draw(); }
}
async function edit(combo) {
  await keys(combo);
  lost(260);
}
async function look() {
  const t = await invoke('typing');
  if (!open) return;
  clip = t.clip;
  secret = t.private;
  oneLine = t.one_line;
  before ??= t.before ?? '';
  draw();
  guess();
}

// --- voice ------------------------------------------------------------------------------------

const hearing = () => ['listening', 'ending'].includes(voice?.state);
function talk(on) {
  if (secret) return;
  if (voice?.state === 'need') return on && fetchVoice();
  invoke('talk', { on });
}
const fetchVoice = () => {
  const id = voice.id;
  voice = { state: 'download', id, pct: 0 };
  draw();
  invoke('get_voice', { id }).catch(() => {});
};
/** Types what was said, one thing after another. */
let saying = Promise.resolve();
const say = (text) => { saying = saying.then(() => put_in(text)).catch(() => {}); };
async function put_in(text) {
  const { kind, what } = await invoke('dictate', { before, said: text, oneLine });
  if (kind === 'type') {
    await type(what);
    wrote(what);
    saidLast = [...what].length;
    spaced = false;
    return guess();
  }
  if (kind === 'scratch' && saidLast) {
    await invoke('erase', { count: saidLast });
    before = before?.slice(0, -saidLast) ?? null;
    saidLast = 0;
    return guess();
  }
  if (kind === 'stop') return talk(false);
  if (kind === 'keys') return what === 'enter' ? enter() : edit(what);
}
listen('voice', ({ payload: v }) => {
  if (v.state === 'said') return say(v.text);
  if (!open && v.state !== 'download') { voice = null; return; }
  const was = voice?.state;
  if (v.state === 'listening') {
    voice = { ...(was === 'listening' ? voice : { text: '' }), ...v };
    document.body.style.setProperty('--level', v.level);
    if (was === 'listening') return;
    invoke('tick', { edge: true });
  } else if (v.state === 'hearing') {
    // What was typed a moment ago gives way to what is being said now.
    // The mark that ends the last sentence only comes with the next one.
    v.text = v.text.replace(/^[.,?!;:]\s*/, '');
    if (voice) voice.text = v.text;
    const el = box.querySelector('.live');
    if (el) { el.textContent = v.text; el.classList.remove('hint'); return; }
  } else if (v.state === 'ending') {
    voice = { ...voice, state: 'ending', level: 0 };
  } else if (v.state === 'off') {
    if (was === 'need' || was === 'download' && !v.id) return;
    voice = v.slow ? { state: 'note', text: 'This PC only just keeps up with that voice. Parakeet, in Settings, is much quicker.' } : null;
  } else if (v.state === 'ready') {
    voice = { state: 'note', text: 'Voice typing is ready. Press Mute and speak.' };
  } else if (v.state === 'need') {
    const c = v.choices.all.find((c) => c.id === v.id);
    voice = { state: 'need', id: v.id, text: `Speak instead of typing. ${c.name.split(',')[0]} listens on this PC, so what you say stays here.`, mb: c.mb };
  } else {
    voice = v.state === 'download' ? v : { state: 'note', text: v.text };
  }
  if (open) draw();
});

// --- keys -------------------------------------------------------------------------------------

function key(id, [c, span = 1], cls, act, ...kids) {
  const el = h('button', { class: `k ${cls}`, tabIndex: -1 }, ...kids);
  Object.assign(el, { key: id, act, onclick: () => { look_at(el); press(el); } });
  el.at = { c, span };
  return el;
}
function press(el) {
  if (!el) return;
  el.classList.add('hit');
  setTimeout(() => el.classList.remove('hit'), 90);
  invoke('tick', { edge: false });
  el.act();
}
function shift(down) {
  if (down) { held = true; used = false; } else {
    held = false;
    // A tap does the next letter; a hold does those typed meanwhile.
    if (!used) once = !once;
  }
  draw();
}
function toggle(what) {
  if (what === 'caps') caps = !caps;
  else symbols = !symbols;
  once = false;
  draw();
}
/** What stands beside the microphone: suggestions, or whatever voice typing has to say. */
function beside() {
  const wide = (cls, ...kids) => { const el = h('div', { class: `wide ${cls}` }, ...kids); el.span = 8; return [el]; };
  const note = (el, ...more) => { el[0].span = 8 - more.length * 2; return [...el, ...more]; };
  if (hearing()) return wide(`live${voice.text ? '' : ' hint'}`, voice.text || 'Say something, or "scratch that" to take it back');
  if (voice?.state === 'need') {
    return note(wide('note', voice.text),
      key('get', [6, 2], 'do yes', fetchVoice, svg(ICONS.down ?? ICONS.mic), `Get it, ${voice.mb} MB`),
      key('later', [8, 2], 'do', () => { voice = null; draw(); }, 'Not now'));
  }
  if (voice?.state === 'download') {
    const bar = h('i', { class: 'bar' }, h('i'));
    bar.firstChild.style.width = `${voice.pct}%`;
    return note(wide('note', h('span', {}, voice.pct < 80 ? `Downloading voice typing, ${voice.pct}%. You can go on typing.` : `Nearly there, unpacking: ${voice.pct}%`), bar),
      key('stop', [8, 2], 'do', () => { invoke('cancel_voice'); voice = null; draw(); }, 'Cancel'));
  }
  if (voice?.state === 'note') return note(wide('note', voice.text), key('ok', [8, 2], 'do', () => { voice = null; draw(); }, 'OK'));
  if (secret) return wide('hint', 'Nothing you type here is suggested or kept');
  if (!words.length) return wide('hint', before === null ? '' : 'Words to pick show up here as you type');
  // The first is what Options picks, so it always has the same place.
  return words.map((w, i) => key(`word${i}`, [[2, 5, 8][i], i < 2 ? 3 : 2], 'word', () => finish(w), i === 0 && glyph('options'), h('span', {}, w)));
}
function draw() {
  const upper = (held || once) !== caps, full = clip.kind !== 'empty';
  const about = secret && clip.kind === 'text' ? '' : { text: clip.text, picture: 'a picture', files: 'files', hidden: 'something private' }[clip.kind];
  const way = held ? 'Select' : 'Move';
  const top = [
    key('paste', [0, 5], `paste${full ? '' : ' none'}`, () => full && edit('ctrl+v'), svg(ICONS.paste), 'Paste', h('span', {}, full ? about : 'nothing copied yet')),
    key('all', [5], 'tool', () => edit('ctrl+a'), svg(ICONS.all), 'All'),
    key('copy', [6], 'tool', () => edit('ctrl+c'), svg(ICONS.copy), 'Copy'),
    key('undo', [7], 'tool', () => edit('ctrl+z'), svg(ICONS.undo), 'Undo'),
    key('left', [8], 'tool', () => { keys(held ? 'shift+left' : 'left'); lost(); }, glyph('l1'), svg(ICONS.back)),
    key('right', [9], 'tool', () => { keys(held ? 'shift+right' : 'right'); lost(); }, svg(ICONS.forward), glyph('r1')),
  ];
  top.at(-1).ariaLabel = top.at(-2).ariaLabel = way;
  const on = hearing();
  const mic = key('mic', [0, 2], `mic${on ? ' on' : ''}${secret ? ' none' : ''}`, () => talk(!on),
    glyph('mute'), on ? h('span', { class: 'waves' }, ...[1, 2, 3, 4, 5].map(() => h('i'))) : svg(ICONS.mic), on ? 'Listening' : 'Speak');
  const row = beside();
  const middle = [mic, ...row.filter((k) => k.at)], extra = row.filter((k) => !k.at);
  const lines = (symbols ? SYMBOLS : LETTERS).map((line) => [...line].map((c, i) => {
    const t = !symbols && upper ? (c === "'" ? '"' : c.toUpperCase()) : c;
    return key(`${i}`, [i], '', () => put(t), t);
  }));
  grid = [top, middle, ...lines, [
    key('shift', [0], `do${upper ? ' on' : ''}`, () => { once = !once; draw(); }, glyph('l2'), caps ? 'Caps' : 'Shift'),
    key('symbols', [1], `do${symbols ? ' on' : ''}`, () => toggle('symbols'), glyph('r3'), symbols ? 'abc' : '#+='),
    key('at', [2], '', () => put('@'), '@'),
    key('space', [3, 3], 'do', space, glyph('triangle'), 'Space'),
    key('.com', [6], 'do', () => { type('.com'); wrote('.com'); guess(); }, '.com'),
    key('delete', [7], 'do', () => { keys('backspace'); erased(); }, glyph('square'), 'Delete'),
    key('enter', [8], 'do', enter, glyph('r2'), 'Enter'),
    key('done', [9], 'do', () => invoke('set_ui', { ui: 'none' }), glyph('circle'), 'Done'),
  ]];
  grid.forEach((l, r) => l.forEach((k) => { k.row = r; k.style.gridArea = `${r + 1} / ${k.at.c + 1} / ${r + 2} / ${k.at.c + k.at.span + 1}`; }));
  extra.forEach((el) => { el.style.gridArea = `2 / 3 / 3 / ${3 + el.span}`; });
  const was = focus;
  box.replaceChildren(plate, ...grid.flat(), ...extra);
  // The same place on the keyboard, whatever is there now.
  const mid = was && was.at.c + was.at.span / 2;
  look_at(was ? grid[was.row].find((k) => k.key === was.key) ?? under(grid[was.row], mid) : grid[4][4]);
}
/** The key in `line` that is straight above or below `x`, counted in columns. */
const under = (line, x) => line.reduce((a, b) => {
  const far = (k) => Math.max(k.at.c - x, x - k.at.c - k.at.span, 0) + Math.abs(k.at.c + k.at.span / 2 - x) / 100;
  return far(b) < far(a) ? b : a;
});
function look_at(el) {
  focus?.classList.remove('focus');
  focus = el;
  el.classList.add('focus');
  Object.assign(plate.style, { transform: `translate(${el.offsetLeft}px, ${el.offsetTop}px)`, width: `${el.offsetWidth}px`, height: `${el.offsetHeight}px` });
}
function move(dir, again) {
  const line = grid[focus.row], i = line.indexOf(focus), d = dir === 'right' || dir === 'down' ? 1 : -1;
  let to;
  if (dir === 'left' || dir === 'right') {
    // Round the end, but only on purpose: holding the stick stops there.
    to = line[i + d] ?? (again ? null : line.at(d > 0 ? 0 : -1));
    if (to) wantX = null;
  } else {
    wantX ??= focus.at.c + focus.at.span / 2;
    const next = grid[focus.row + d] ?? (again ? null : grid.at(d > 0 ? 0 : -1));
    to = next && under(next, wantX);
  }
  if (!to) return;
  look_at(to);
  invoke('tick', { edge: false });
}

const pointing = (on) => document.body.classList.toggle('point', on);
const DO = {
  ok: () => press(focus),
  space: () => press(grid.at(-1).find((k) => k.key === 'space')),
  enter: () => press(grid.at(-1).find((k) => k.key === 'enter')),
  shift: () => shift(true),
  unshift: () => held && shift(false),
  caps: () => toggle('caps'),
  symbols: () => toggle('symbols'),
  accept: () => press(grid[1].find((k) => k.key === 'word0')),
  talk: () => talk(!hearing()),
  hush: () => hearing() && talk(false),
  point: () => pointing(true),
  keys: () => pointing(false),
  erased,
  moved: () => lost(),
  selected: () => { used = true; lost(); },
};
listen('nav', ({ payload: { key: k, repeat } }) => {
  if (!open) return;
  if (['up', 'down', 'left', 'right'].includes(k)) move(k, repeat);
  else DO[k]?.();
});
let away = 0;
addEventListener('pointermove', (e) => {
  away += Math.abs(e.movementX) + Math.abs(e.movementY);
  const el = away > 12 && e.target.closest('.k');
  if (el && el !== focus) { wantX = null; look_at(el); }
});
addEventListener('resize', () => focus && look_at(focus));
listen('status', (e) => { document.body.dataset.profile = e.payload.profile; });
listen('open', (e) => {
  open = e.payload;
  document.body.classList.toggle('closed', !e.payload);
  if (!e.payload) return;
  held = used = once = caps = symbols = spaced = false;
  before = null;
  words = [];
  saidLast = 0;
  if (voice?.state !== 'download') voice = null;
  focus = wantX = null;
  away = 0;
  pointing(false);
  draw();
  look();
});
draw();
