import { listen, h, glyph, mode } from './lib.js';

const hud = document.getElementById('hud');
listen('hud', ({ payload: p }) => {
  if (!p) return hud.classList.add('closed');
  hud.className = p.kind;
  hud.replaceChildren(...(p.kind === 'layer'
    ? p.rows.map((r) => h('div', { class: 'bit' }, glyph(r.button), r.label))
    : [mode(p.profile), h('div', { class: 'words' }, h('b', {}, p.title), h('span', {}, p.detail))]));
});
