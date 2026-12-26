import { invoke, listen, h, svg, glyph, ICONS } from './lib.js';
import { GROUPS, TONES, can, emojiFor, toned } from './emoji.js';

const LETTERS = ['1234567890', 'qwertyuiop', "asdfghjkl'", 'zxcvbnm,.?'];
const SYMBOLS = ['1234567890', '!@#$%^&*()', '-_=+[]{}\\|', ';:"\'/<>~`€'];
/** Twelve columns: letters in ten of them, and what works on them at the sides. The first row has the
    microphone and Done at its ends, this wide. */
const SIDE = 1.5, DONE = 12 - SIDE;
const box = document.getElementById('keys'), plate = box.querySelector('.plate');
let open = false, grid = [], focus = null, wantX = null;
// Shift is held, or was tapped for one letter; Caps stays on.
let held = false, used = false, once = false, caps = false, symbols = false;
/** What Paste would put there, and what Copy would take. Null when nobody says. */
let clip = { kind: 'empty' }, selected = null, secret = false, oneLine = false;
/** The text in front of the caret. Null when the caret has moved and nobody has looked yet. */
let before = null, words = [], spaced = false;
/** The last word may be new: nothing has finished it yet. */
let fresh = false;
/** Set while voice typing has something to show: { state, level, text, … }. */
let voice = null, saidLast = 0;

const type = (text) => invoke('type_text', { text });
const keys = (combo) => invoke('press_keys', { combo });
/** Without the last of what looks like one character, which an emoji may need several for. */
const shorter = (s) => s.slice(0, [...new Intl.Segmenter().segment(s)].at(-1)?.index ?? 0);
const typed = () => before?.match(/[\p{L}\p{N}'’@._-]*$/u)[0] ?? '';

// --- words ------------------------------------------------------------------------------------

let asked = 0;
/** The emoji for the last word, if there is one. */
let picture = null;
async function guess() {
  const mine = ++asked;
  const found = secret || before === null ? [] : await invoke('suggest', { before });
  if (mine !== asked) return;
  // A sentence starts with a capital, as on a phone. Shift takes it away again.
  const start = !secret && !oneLine && !symbols && before !== null && /(^|[.!?]\s+|\n)$/.test(before);
  const pic = secret ? null : emojiFor(before?.match(/([\p{L}'’]+) ?$/u)?.[1] ?? '');
  const now = pic && can(pic) ? pic : null;
  const same = String(found) === String(words) && picture === now && (held || start === once);
  words = found.slice(0, 3);
  picture = now;
  if (!held) once = start;
  if (!same) draw();
}
/** Adds to what is known to be in front of the caret, and learns the words that this finished. */
function wrote(text) {
  before = (before ?? '') + text;
  fresh = /[\p{L}\p{N}'’@._-]$/u.test(text);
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
  fresh = false;
  await keys('enter');
  spaced = false;
  lost(420);
}
function erased() {
  if (!before) return lost();
  before = shorter(before);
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
  if (words.length || picture) { words = []; picture = null; draw(); }
}
async function edit(combo) {
  await keys(combo);
  lost(260);
}
async function look() {
  const t = await invoke('typing');
  if (!open) return;
  clip = t.clip;
  selected = t.selected;
  secret = t.private;
  oneLine = t.one_line;
  before ??= t.before ?? '';
  draw();
  guess();
}

// --- emojis -----------------------------------------------------------------------------------

/** The rows of them that fit, and the groups in the order of their tabs. */
const ROWS = 4;
const TABS = [['recent', 'Used lately', 'history'], ['smileys', 'Smileys', 'smile'], ['people', 'People', 'hand'], ['nature', 'Nature', 'leaf'],
  ['food', 'Food and drink', 'cup'], ['fun', 'Fun', 'ball'], ['travel', 'Travel', 'car'], ['things', 'Things', 'bulb'], ['symbols', 'Hearts and signs', 'heart']];
/** Until there are enough of their own. */
const LIKED = [...'😂❤👍😭🙏😊🔥😍🥰🎉😘🤣😅👏💪😁🤔✨😎💯🙌😉🥺👀😢😡🙈🎂🌹☕✅😴🤗🙄💔🎶🍕🍻🚀🌞'].map((e) => (e === '❤' ? '❤️' : e));
/** Which group is shown, or null for letters; its emojis; and the first row of them that is in view. */
let group = null, shown = [], from = 0;
/** Where they were on the letters, to go back there. */
let letter = null;
/** Kept on this PC, by the page. */
let own = { recent: [], tone: 0 };
const names = new Map(Object.values(GROUPS).flat().map((x) => [x.e, x.name]));
function recall() {
  try { own = { recent: [], tone: 0, ...JSON.parse(localStorage.emoji ?? '{}') }; } catch { /* Starts afresh. */ }
}
function keep(now) {
  own = { ...own, ...now };
  try { localStorage.emoji = JSON.stringify(own); } catch { /* Then only until it closes. */ }
}
function show_group(id) {
  const was = group;
  if (id && !was) letter = { row: focus.row, key: focus.key };
  group = id;
  from = 0;
  // A tap on Shift while it is held for something else isn't one.
  used = true;
  if (id) {
    const all = id === 'recent' ? [...new Set([picture, ...own.recent, ...LIKED].filter((e) => names.has(e)))].slice(0, ROWS * 10) : GROUPS[id].map((x) => x.e);
    shown = all.filter(can);
  }
  if (!was !== !id) invoke('emoji', { on: !!id });
  draw();
  if (id) look_at(grid[1][1]);
  else if (was) look_at(grid[letter.row].find((k) => k.key === letter.key) ?? home());
}
const turn = (d) => group && show_group(TABS[(TABS.findIndex((t) => t[0] === group) + d + TABS.length) % TABS.length][0]);
async function put_emoji(e) {
  const made = toned(e, own.tone);
  // Straight after a word it would look like a part of it.
  const all = e === picture && /[\p{L}\p{N}]$/u.test(before ?? '') ? ` ${made}` : made;
  await type(all);
  wrote(all);
  spaced = false;
  used = true;
  if (!secret) keep({ recent: [e, ...own.recent.filter((x) => x !== e)].slice(0, ROWS * 10) });
  guess();
}
function next_tone() {
  keep({ tone: (own.tone + 1) % TONES.length });
  draw();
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
  const was = voice?.state, near = voice?.mic ?? 0;
  if (v.state === 'listening') {
    voice = { ...(was === 'listening' ? voice : { text: '' }), ...v };
    document.body.style.setProperty('--level', v.level);
    if (was === 'listening') return near !== (v.mic ?? 0) && draw();
    invoke('tick', { edge: true });
  } else if (v.state === 'hearing') {
    // What was typed a moment ago gives way to what is being said now.
    // The mark that ends the last sentence only comes with the next one.
    v.text = v.text.replace(/^[.,?!;:]\s*/, '');
    if (voice) voice.text = v.text;
    const el = box.querySelector('.live');
    if (el) { el.firstChild.textContent = v.text; el.classList.remove('hint'); return; }
  } else if (v.state === 'ending') {
    voice = { ...voice, state: 'ending', level: 0 };
  } else if (v.state === 'off') {
    if (was === 'need' || was === 'download' && !v.id) return;
    voice = v.slow ? { state: 'note', text: 'This PC only just keeps up with that voice. Parakeet, in Settings, is much quicker.' } : null;
  } else if (v.state === 'ready') {
    voice = { state: 'note', text: 'Voice typing is ready. Press Mute and speak.' };
  } else if (v.state === 'need') {
    const c = v.choices.all.find((c) => c.id === v.id);
    voice = { state: 'need', id: v.id, text: 'Speak instead of typing. What you say stays on this PC.', mb: c.mb };
  } else {
    voice = v.state === 'download' ? v : { state: 'note', text: v.text };
  }
  if (open) draw();
});

// --- keys -------------------------------------------------------------------------------------

/** `c` and `span` count columns; half a column is fine. */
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
  else symbols = group ? true : !symbols;
  once = false;
  if (group) return show_group(null);
  draw();
}
/** What stands between the microphone and Done: suggestions, or whatever voice typing has to say. */
function beside() {
  const wide = (cls, ...kids) => h('div', { class: `wide ${cls}` }, ...kids);
  if (hearing()) return [wide(`live${voice.text ? '' : ' hint'}`, h('bdi', {}, voice.text || [`Say something${['', ' to the pad', ' to the earpiece'][voice.mic ?? 0]}`, h('span', { class: 'more' }, ', or "scratch that" to take it back')]))];
  if (voice?.state === 'need') {
    return [wide('note', voice.text),
      key('get', [DONE - 3.5, 2], 'do yes', fetchVoice, svg(ICONS.down ?? ICONS.mic), `Get it, ${voice.mb} MB`),
      key('later', [DONE - 1.5, 1.5], 'do', () => { voice = null; draw(); }, 'Not now')];
  }
  if (voice?.state === 'download') {
    const bar = h('i', { class: 'bar' }, h('i'));
    bar.firstChild.style.width = `${voice.pct}%`;
    return [wide('note', h('span', {}, voice.pct < 80 ? `Downloading voice typing, ${voice.pct}%. You can go on typing.` : `Nearly there, unpacking: ${voice.pct}%`), bar),
      key('stop', [DONE - 1.5, 1.5], 'do', () => { invoke('cancel_voice'); voice = null; draw(); }, 'Cancel')];
  }
  if (voice?.state === 'note') return [wide('note', voice.text), key('ok', [DONE - 1.5, 1.5], 'do', () => { voice = null; draw(); }, 'OK')];
  if (secret) return [wide('hint', 'Nothing you type here is suggested or kept')];
  if (!words.length && !picture) return [wide('hint', before === null ? '' : 'Words to pick show up here as you type')];
  // The first is what Options picks, so it always has the same place.
  const places = picture ? [[1.5, 3], [4.5, 2.5], [7, 2.5]] : [[1.5, 3], [4.5, 3], [7.5, 3]];
  return [...words.map((w, i) => key(`word${i}`, places[i], 'word', () => finish(w), i === 0 && glyph('options'), h('span', {}, w))),
    // With no words, it is what Options picks.
    picture && key('picture', words.length ? [9.5] : [1.5, 3], 'word emoji', () => put_emoji(picture), !words.length && glyph('options'), toned(picture, own.tone))].filter(Boolean);
}
/** Between the microphone and Done while emojis are shown: their groups. */
const tabs = () => TABS.map(([id, name, icon], i) => {
  const k = key(id, [SIDE + i], `tab${id === group ? ' on' : ''}`, () => show_group(id), svg(ICONS[icon]));
  k.ariaLabel = name;
  return k;
});
const emojis = () => Array.from({ length: ROWS }, (_, r) => shown.slice((from + r) * 10, (from + r + 1) * 10).map((e, i) => {
  const k = key(`${i}`, [i + 1], 'emoji', () => put_emoji(e), toned(e, own.tone));
  k.ariaLabel = names.get(e);
  return k;
}));
/** What works on the text, down the sides and along the bottom: a picture, and under it the button on
    the pad that does the same, or else its name. */
const work = (id, at, name, act, picture, button, cls = '') =>
  Object.assign(key(id, at, `do side ${cls}`, act, picture, button ? glyph(button) : h('span', {}, name)), { ariaLabel: name });
function draw() {
  const upper = (held || once) !== caps, full = clip.kind !== 'empty', on = hearing();
  const mic = key('mic', [0, SIDE], `do mic${on ? ' on' : ''}${secret ? ' none' : ''}`, () => talk(!on),
    on ? h('span', { class: 'waves' }, ...[1, 2, 3, 4, 5].map(() => h('i'))) : svg(ICONS.mic), glyph('mute'));
  mic.ariaLabel = on ? 'Stop listening' : 'Speak';
  const row = group && !voice ? tabs() : beside();
  const text = row.filter((k) => !k.at);
  const lines = group ? emojis() : (symbols ? SYMBOLS : LETTERS).map((line, r) => [...line].map((c, i) => {
    const t = !symbols && upper ? (c === "'" ? '"' : c.toUpperCase()) : c;
    return key(`${i}`, [i + 1], !r ? 'cap digit' : symbols || upper ? 'cap' : 'cap low', () => put(t), t);
  }));
  const pic = (id) => svg(ICONS[id]);
  // As high as two rows, so it is in both.
  const tall = work('enter', [11], 'Enter', enter, pic('enter'), 'r2', 'enter');
  const left = [
    work('paste', [0], 'Paste', () => full && edit('ctrl+v'), pic('paste'), null, full ? '' : 'none'),
    work('copy', [0], 'Copy', () => edit('ctrl+c'), pic('copy')),
    work('undo', [0], 'Undo', () => edit('ctrl+z'), pic('undo')),
    group ? work('shift', [0], 'Skin tone', next_tone, h('span', { class: 'emoji' }, toned('✋', own.tone)), 'l2')
      : work('shift', [0], caps ? 'Capitals stay on' : 'Shift', () => { once = !once; draw(); }, pic(caps ? 'caps' : 'shift'), 'l2', upper ? 'on' : ''),
  ];
  const right = [
    work('delete', [11], 'Delete', () => { keys('backspace'); erased(); }, pic('erase'), 'square'),
    tall, tall,
    work('all', [11], 'All', () => edit('ctrl+a'), pic('all')),
  ];
  const go = (dir) => () => (group ? turn(dir === 'left' ? -1 : 1) : (keys(held ? `shift+${dir}` : dir), lost()));
  grid = [
    [mic, ...row.filter((k) => k.at), key('done', [DONE, SIDE], 'do', () => invoke('set_ui', { ui: 'none' }), glyph('circle'), 'Done')],
    ...lines.map((l, i) => [left[i], ...l, right[i]]),
    [
      work('symbols', [0], 'Signs', () => toggle('symbols'), h('span', { class: 'sign' }, symbols && !group ? 'abc' : '#+='), 'r3', symbols && !group ? 'on' : ''),
      work('emoji', [1], group ? 'Letters' : 'Emojis', () => show_group(group ? null : 'recent'), group ? h('span', { class: 'sign' }, 'abc') : pic('smile'), 'create'),
      key('at', [2], 'cap at', () => put('@'), '@'),
      // An address needs this, a chat doesn't.
      oneLine && key('.com', [3], 'cap com', () => { type('.com'); wrote('.com'); guess(); }, '.com'),
      Object.assign(key('space', oneLine ? [4, 6] : [3, 7], 'cap space', space, glyph('triangle'), h('i')), { ariaLabel: 'Space' }),
      work('left', [10], group ? 'Page before' : held ? 'Select' : 'Move', go('left'), pic('back'), 'l1'),
      work('right', [11], group ? 'Next page' : held ? 'Select' : 'Move', go('right'), pic('forward'), 'r1'),
    ].filter(Boolean),
  ];
  // The page counts in half columns.
  const lay = (el, r, from, to, rows = 1) => { el.style.gridArea = `${r + 1} / ${from * 2 + 1} / ${r + 1 + rows} / ${to * 2 + 1}`; };
  grid.forEach((l, r) => l.forEach((k) => {
    if (k.row !== undefined) return;
    k.row = r;
    lay(k, r, k.at.c, k.at.c + k.at.span, k === tall ? 2 : 1);
  }));
  const end = grid[0][1].at.c;
  text.forEach((el) => lay(el, 0, SIDE, end));
  const over = h('div', { class: 'wide peek' });
  lay(over, 0, SIDE, DONE);
  text.push(over);
  if (group && shown.length > ROWS * 10) {
    // How far down the list this is.
    const all = Math.ceil(shown.length / 10), bar = h('i', { class: 'far' }, h('i'));
    Object.assign(bar.firstChild.style, { height: `${100 * ROWS / all}%`, top: `${100 * from / all}%` });
    text.push(bar);
  }
  document.body.classList.toggle('emojis', !!group);
  const was = focus;
  box.replaceChildren(plate, ...grid.flat(), ...text);
  // The same place on the keyboard, whatever is there now. But never Done: a second press on what
  // just went away would close the keyboard.
  const near = () => under(like(was, grid[was.row]).filter((k) => k.key !== 'done'), was.at.c + was.at.span / 2);
  look_at(was && grid[was.row] ? grid[was.row].find((k) => k.key === was.key) ?? near() : home());
}
/** The middle of the letters, to start from. */
const home = () => grid[3].find((k) => k.key === '4');
/** From an emoji to another one, if there is any, and not to what stands beside them. */
const like = (el, line) => {
  const same = group && el.matches('.emoji') ? line.filter((k) => k.matches('.emoji')) : [];
  return same.length ? same : line;
};
/** The key in `line` that is straight above or below `x`, counted in columns. Between two, the left one. */
const under = (line, x) => {
  const far = (k) => Math.max(k.at.c - x, x - k.at.c - k.at.span, 0);
  return line.reduce((a, b) => (far(b) < far(a) ? b : a));
};
/** Over the words while Paste or Copy has focus: the very thing it would paste or copy. */
function peek() {
  const what = focus.key === 'paste' ? (secret && clip.kind === 'text' ? 'What you copied' : { text: clip.text, picture: 'A picture', files: 'Files', hidden: 'Something private' }[clip.kind])
    : focus.key === 'copy' ? selected : null;
  const none = { paste: 'Nothing copied yet', copy: selected === '' ? 'Nothing is selected' : null }[focus.key];
  const el = box.querySelector('.peek');
  if (!el) return;
  el.textContent = what || none || '';
  el.classList.toggle('hint', !what);
  box.classList.toggle('peeking', !!el.textContent);
}
/** Something else may have been selected or copied since. */
async function look_again() {
  const t = await invoke('typing');
  if (!open || !t) return;
  clip = t.clip;
  selected = t.selected;
  peek();
}
function look_at(el) {
  const was = focus?.key;
  focus?.classList.remove('focus');
  focus = el;
  el.classList.add('focus');
  peek();
  if (el.key !== was && ['paste', 'copy'].includes(el.key)) look_again();
  // To the fraction of a pixel, or it sits beside its key.
  const r = el.getBoundingClientRect(), all = box.getBoundingClientRect();
  Object.assign(plate.style, { transform: `translate(${r.left - all.left}px, ${r.top - all.top}px)`, width: `${r.width}px`, height: `${r.height}px` });
}
function move(dir, again) {
  const line = grid[focus.row], i = line.indexOf(focus), d = dir === 'right' || dir === 'down' ? 1 : -1;
  let to;
  if (dir === 'left' || dir === 'right') {
    // Round the end, but only on purpose: holding the stick stops there.
    to = line[i + d] ?? (again ? null : line.at(d > 0 ? 0 : -1));
    if (to) { wantX = null; to.row = focus.row; }
  } else {
    wantX ??= focus.at.c + focus.at.span / 2;
    // More emojis than fit: the list moves, and the place in it stays where it is.
    const more = d > 0 ? focus.row === ROWS && (from + ROWS) * 10 < shown.length : focus.row === 1 && from > 0;
    if (group && more && focus.matches('.emoji')) {
      from += d;
      draw();
      return invoke('tick', { edge: false });
    }
    let r = focus.row;
    do {
      r += d;
      const next = grid[r] ?? (again ? null : grid.at(d > 0 ? 0 : -1));
      to = next && under(like(focus, next), wantX);
    } while (to && to === focus);
    if (to?.key === 'enter') to.row = r;
  }
  if (!to) return;
  look_at(to);
  invoke('tick', { edge: false });
}

const pointing = (on) => document.body.classList.toggle('point', on);
const DO = {
  ok: () => press(focus),
  space: () => press(grid.at(-1).find((k) => k.key === 'space')),
  enter: () => press(grid[2].at(-1)),
  shift: () => (group ? next_tone() : shift(true)),
  unshift: () => held && shift(false),
  caps: () => !group && toggle('caps'),
  symbols: () => toggle('symbols'),
  accept: () => press(grid[0].find((k) => ['word0', 'picture'].includes(k.key))),
  emoji: () => press(grid.at(-1).find((k) => k.key === 'emoji')),
  prev: () => turn(-1),
  next: () => turn(1),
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
addEventListener('wheel', (e) => {
  const to = Math.max(0, Math.min(from + Math.sign(e.deltaY), Math.ceil(shown.length / 10) - ROWS));
  if (group && to !== from) { from = to; draw(); }
}, { passive: true });
addEventListener('resize', () => focus && look_at(focus));
/** Dark, unless it was asked to look like Windows. */
const dress = ({ config }) => document.documentElement.classList.toggle('match', config.keyboard_match_windows);
listen('config', (e) => dress(e.payload));
invoke('boot').then(dress);
listen('status', (e) => { document.body.dataset.profile = e.payload.profile; });
listen('open', (e) => {
  open = e.payload;
  if (!open && fresh && before && !secret) invoke('learn', { before, new: 0 });
  fresh = false;
  document.body.classList.toggle('closed', !e.payload);
  if (!e.payload) return;
  held = used = once = caps = symbols = spaced = false;
  before = null;
  words = [];
  picture = group = null;
  recall();
  saidLast = 0;
  if (voice?.state !== 'download') voice = null;
  focus = wantX = null;
  away = 0;
  pointing(false);
  draw();
  look();
});
// Looked up now, so the first press on Create doesn't wait for it.
requestIdleCallback(() => can('🙂'));
draw();
