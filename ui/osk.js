import { invoke, listen, h, glyph } from './lib.js';

const LETTERS = ['1234567890', 'qwertyuiop', "asdfghjkl'", 'zxcvbnm,.?'];
const SYMBOLS = ['1234567890', '!@#$%^&*()', '-_=+[]{}\\|', ';:"\'/<>~`€'];
const box = document.getElementById('keys');
let at = [2, 4], shift = false, caps = false, symbols = false, open = false, grid = [];

const type = (text) => invoke('type_text', { text });

function key(id, cls, act, ...kids) {
  const el = h('button', { class: `k ${cls}`, tabIndex: -1 }, ...kids);
  Object.assign(el, { key: id, act, onclick: () => press(el) });
  return el;
}
function press(el) {
  el.classList.add('hit');
  setTimeout(() => el.classList.remove('hit'), 90);
  invoke('tick', { edge: false });
  el.act();
}
function toggle(what) {
  if (what === 'shift') shift = !shift;
  if (what === 'caps') { caps = !caps; shift = false; }
  if (what === 'symbols') { symbols = !symbols; shift = false; }
  draw();
}
function draw() {
  const upper = shift !== caps;
  grid = (symbols ? SYMBOLS : LETTERS).map((line) => [...line].map((c) => {
    const t = !symbols && upper ? (c === "'" ? '"' : c.toUpperCase()) : c;
    return key(c, '', () => { type(t); if (shift) toggle('shift'); }, t);
  }));
  grid.push([
    key('shift', `w${upper ? ' on' : ''}`, () => toggle('shift'), glyph('l2'), caps ? 'Caps' : 'Shift'),
    key('symbols', `w${symbols ? ' on' : ''}`, () => toggle('symbols'), symbols ? 'abc' : '#+='),
    key('at', '', () => type('@'), '@'),
    key('space', 'space', () => type(' '), glyph('triangle'), 'Space'),
    key('.com', 'com', () => type('.com'), '.com'),
    key('delete', 'w', () => invoke('press_keys', { combo: 'backspace' }), glyph('square'), 'Delete'),
    key('enter', 'w', () => invoke('press_keys', { combo: 'enter' }), glyph('r2'), 'Enter'),
    key('done', 'w', () => invoke('set_ui', { ui: 'none' }), glyph('circle'), 'Done'),
  ]);
  box.replaceChildren(...grid.map((l) => h('div', { class: 'line' }, l)));
  show();
}
function show() {
  box.querySelector('.focus')?.classList.remove('focus');
  grid[at[0]][at[1]].classList.add('focus');
}
function move(dir) {
  let [r, c] = at;
  if (dir === 'left' || dir === 'right') {
    c = (c + (dir === 'right' ? 1 : -1) + grid[r].length) % grid[r].length;
  } else {
    // The bottom line's keys have other widths, so go to whichever one is above or below.
    const a = grid[r][c].getBoundingClientRect(), x = (a.left + a.right) / 2;
    r = (r + (dir === 'down' ? 1 : -1) + grid.length) % grid.length;
    const gaps = grid[r].map((e) => { const b = e.getBoundingClientRect(); return Math.max(b.left - x, x - b.right, 0); });
    c = gaps.indexOf(Math.min(...gaps));
  }
  at = [r, c];
  show();
  invoke('tick', { edge: false });
}

listen('nav', ({ payload: { key: k } }) => {
  if (!open) return;
  if (['up', 'down', 'left', 'right'].includes(k)) move(k);
  else if (k === 'ok') press(grid[at[0]][at[1]]);
  else if (k === 'space' || k === 'enter') press(grid[4].find((e) => e.key === k));
  else toggle(k);
});
listen('status', (e) => { document.body.dataset.profile = e.payload.profile; });
listen('open', (e) => {
  open = e.payload;
  document.body.classList.toggle('closed', !e.payload);
  if (!e.payload) return;
  shift = caps = symbols = false;
  at = [2, 4];
  draw();
});
draw();
