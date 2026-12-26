import { listen, h, svg, glyph, mode, short, wheel, ICONS } from './lib.js';

const hud = document.getElementById('hud');
let up = null;

const words = (p) => h('div', { class: 'words' }, h('b', {}, p.title), p.detail && h('span', {}, p.detail));
const act = (button, text, quiet) => h('div', { class: `do${quiet ? ' quiet' : ''}` }, glyph(button), text);
/** What Paste would put down. */
const clip = (c) => ({ text: c.text, picture: 'A picture', files: 'Files', hidden: 'Something private' })[c.kind] ?? 'Nothing copied yet';

const DRAW = {
  toast: (p) => [mode(p.profile), words(p)],
  chip: (p) => [mode(p.profile), h('b', {}, p.title)],
  note: (p) => [h('span', { class: `sign${p.done ? '' : ' no'}` }, svg(p.done ? ICONS.check : ICONS.close)), words(p)],
  offer: (p) => [act('triangle', 'Copy'), act('square', p.web ? 'Search' : 'Cut'), act('circle', 'Not now', true)],
  wheel: (p) => {
    const slots = p.slots.map((s) => (s.action === 'none' ? { text: '' } : short(s.action, s.label)));
    const art = wheel(slots), hub = h('div', { class: 'hub' });
    up = (pick) => {
      art.place(pick);
      const s = p.slots[pick];
      hub.replaceChildren(...(s && s.action !== 'none'
        ? [h('b', {}, slots[pick].text), s.action === 'key:ctrl+v' && h('span', {}, clip(p.clip))].filter(Boolean)
        : [h('b', { class: 'idle' }, 'Point the right stick at one')]));
    };
    up(p.pick);
    return [art, hub];
  },
};

listen('hud', ({ payload: p }) => {
  if (!p) return hud.classList.add('closed');
  if (p.unit) document.documentElement.style.fontSize = `${p.unit * 18}px`;
  up = null;
  document.body.className = { wheel: 'around', note: 'pointer', offer: 'pointer' }[p.kind] ?? '';
  document.body.classList.toggle('above', !!p.above);
  hud.replaceChildren(...DRAW[p.kind](p));
  if (p.profile) hud.dataset.profile = p.profile;
  hud.className = p.kind === 'wheel' ? 'wheel-box' : p.kind;
});
listen('pick', ({ payload }) => up?.(payload));
