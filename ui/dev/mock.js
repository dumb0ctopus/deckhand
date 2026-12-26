// Stands in for the Rust side so the interface can be opened in a normal browser.
// Arrow keys, Enter, Escape, X, Q/E and Z/C play the part of the pad.
const heard = {};
const art = (hue) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 480 270"><rect width="480" height="270" fill="hsl(${hue} 30% 80%)"/><rect x="30" y="40" width="250" height="18" fill="hsl(${hue} 40% 40%)"/><rect x="30" y="80" width="400" height="10" fill="#fff"/><rect x="30" y="104" width="360" height="10" fill="#fff"/></svg>`)}`;
const icon = (hue) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect x="6" y="6" width="84" height="84" rx="22" fill="hsl(${hue} 60% 50%)"/><circle cx="48" cy="48" r="20" fill="#fff"/></svg>`)}`;
const hue = (s) => [...s].reduce((a, c) => a + c.charCodeAt(0) * 7, 0) % 360;
const names = ['WhatsApp', 'Google Chrome', 'Brave', 'VLC media player', 'Spotify', 'File Explorer', 'Settings', 'Calculator', 'Android Studio', 'Blender', 'Notepad', 'Paint', 'Photos', 'Snipping Tool', 'Terminal', 'Visual Studio Code', 'Word', 'Xbox', '7-Zip File Manager', 'Camera', 'Clock', 'Docker Desktop', 'Excel', 'Figma'];
const profiles = [['desktop', 'Desktop'], ['menu', 'Menus'], ['browser', 'Browser'], ['webvideo', 'Web video'], ['player', 'Movies'], ['game', 'Game'], ['native', 'Game, own support']];
const actions = [['none', 'Nothing', 'General'], ['deck', 'Open the deck', 'General'], ['keyboard', 'On-screen keyboard', 'General'], ['voice', 'Voice typing', 'General'], ['wheel', 'Quick wheel', 'General'], ['back', 'Go back', 'General'], ['click.left', 'Left click', 'Pointer'], ['click.right', 'Right click', 'Pointer'], ['click.middle', 'Middle click', 'Pointer'], ['air', 'Aim by tilting (hold)', 'Pointer'], ['precise', 'Slow pointer (hold)', 'Pointer'], ['key:win', 'Start menu', 'Windows'], ['switch.next', 'Next window', 'Windows'], ['switch.prev', 'Previous window', 'Windows'], ['key:win+tab', 'Task view', 'Windows'], ['key:win+d', 'Show desktop', 'Windows'], ['key:win+ctrl+left', 'Previous virtual desktop', 'Windows'], ['key:win+ctrl+right', 'Next virtual desktop', 'Windows'], ['key:win+left', 'Snap window left', 'Windows'], ['key:win+right', 'Snap window right', 'Windows'], ['key:win+up', 'Maximise window', 'Windows'], ['key:win+down', 'Restore or minimise', 'Windows'], ['key:alt+f4', 'Close window', 'Windows'], ['key:win+a', 'Quick settings', 'Windows'], ['key:win+n', 'Notifications', 'Windows'], ['key:win+s', 'Windows search', 'Windows'], ['key:win+e', 'File Explorer', 'Windows'], ['key:win+i', 'Windows settings', 'Windows'], ['key:win+printscreen', 'Screenshot', 'Windows'], ['key:win+shift+s', 'Snip part of the screen', 'Windows'], ['key:enter', 'Enter', 'Keys'], ['key:esc', 'Escape', 'Keys'], ['key:space', 'Space', 'Keys'], ['key:tab', 'Tab', 'Keys'], ['key:shift+tab', 'Shift+Tab', 'Keys'], ['key:backspace', 'Backspace', 'Keys'], ['key:delete', 'Delete', 'Keys'], ['key:up', 'Arrow up', 'Keys'], ['key:down', 'Arrow down', 'Keys'], ['key:left', 'Arrow left', 'Keys'], ['key:right', 'Arrow right', 'Keys'], ['key:pageup', 'Page up', 'Keys'], ['key:pagedown', 'Page down', 'Keys'], ['key:home', 'Home', 'Keys'], ['key:end', 'End', 'Keys'], ['key:ctrl+c', 'Copy', 'Editing'], ['key:ctrl+v', 'Paste', 'Editing'], ['key:ctrl+x', 'Cut', 'Editing'], ['key:win+v', 'Clipboard history', 'Editing'], ['key:ctrl+a', 'Select all', 'Editing'], ['key:ctrl+z', 'Undo', 'Editing'], ['key:ctrl+y', 'Redo', 'Editing'], ['key:ctrl+s', 'Save', 'Editing'], ['key:ctrl+=', 'Zoom in', 'Editing'], ['key:ctrl+-', 'Zoom out', 'Editing'], ['address', 'Search or type an address', 'Browser'], ['search', 'Search for the selected text', 'Browser'], ['key:alt+left', 'Back', 'Browser'], ['key:alt+right', 'Forward', 'Browser'], ['key:ctrl+tab', 'Next tab', 'Browser'], ['key:ctrl+shift+tab', 'Previous tab', 'Browser'], ['key:ctrl+t', 'New tab', 'Browser'], ['key:ctrl+w', 'Close tab', 'Browser'], ['key:ctrl+shift+t', 'Reopen closed tab', 'Browser'], ['key:f5', 'Refresh', 'Browser'], ['key:f11', 'Browser fullscreen', 'Browser'], ['key:f', 'Web video fullscreen', 'Browser'], ['key:c', 'Web video captions', 'Browser'], ['key:shift+.', 'Web video faster', 'Browser'], ['key:shift+,', 'Web video slower', 'Browser'], ['key:shift+n', 'Next web video', 'Browser'], ['vol.up', 'Volume up', 'Sound'], ['vol.down', 'Volume down', 'Sound'], ['vol.mute', 'Mute', 'Sound'], ['key:mediaplay', 'Play or pause music', 'Sound'], ['key:medianext', 'Next track', 'Sound'], ['key:mediaprev', 'Previous track', 'Sound'], ['player.toggle', 'Play or pause', 'Movies'], ['player.back', 'Skip back', 'Movies'], ['player.forward', 'Skip forward', 'Movies'], ['player.scrub_back', 'Rewind (trigger speed)', 'Movies'], ['player.scrub_forward', 'Fast-forward (trigger speed)', 'Movies'], ['player.prev', 'Previous file', 'Movies'], ['player.next', 'Next file', 'Movies'], ['player.subs', 'Next subtitle track', 'Movies'], ['player.audio', 'Next audio track', 'Movies'], ['player.full', 'Fullscreen', 'Movies'], ['player.exit', 'Leave fullscreen', 'Movies'], ['player.slower', 'Play slower', 'Movies'], ['player.faster', 'Play faster', 'Movies']];
const buttons = ['cross', 'circle', 'square', 'triangle', 'up', 'down', 'left', 'right', 'l1', 'r1', 'l2', 'r2', 'l3', 'r3', 'create', 'options', 'pad', 'mute'];
const config = { pointer_speed: 5, scroll_speed: 5, touch_speed: 6, air_speed: 4, tap_to_click: true, natural_scroll: false, link_brake: true, auto_keyboard: true, keyboard_match_windows: false, learn_words: true, voice_model: null, microphone: null, pad_sound: true, pad_mic_for_apps: false, voice_language: null, haptics: true, trigger_feel: true, lightbar: true, show_films: true, show_on_taskbar: true, game_pad: true, air_flip_x: false, air_flip_y: false, app_profiles: {}, bindings: { desktop: { r3: 'key:space' } }, pinned: null };
const own = {
  desktop: { cross: 'click.left', circle: 'back', square: 'click.right', triangle: 'keyboard', up: 'key:up', down: 'key:down', left: 'key:left', right: 'key:right', l1: 'switch.prev', r1: 'switch.next', l2: 'air', r2: 'click.left', l3: 'click.middle', r3: 'key:enter', create: 'wheel', options: 'key:win', pad: 'click.left', mute: 'vol.mute' },
  create: { cross: 'key:ctrl+c', circle: 'key:ctrl+z', square: 'key:ctrl+a', triangle: 'key:ctrl+v', up: 'key:win+tab', down: 'key:win+d', left: 'key:win+ctrl+left', right: 'key:win+ctrl+right', l1: 'key:win+left', r1: 'key:win+right', l2: 'key:ctrl+-', r2: 'key:ctrl+=', l3: 'key:win+up', r3: 'key:win+a', options: 'key:alt+f4', pad: 'key:win+e', mute: 'voice' },
  wheel: { n: 'key:ctrl+a', ne: 'key:win+v', e: 'key:ctrl+v', se: 'key:alt+f4', s: 'key:ctrl+z', sw: 'key:win+printscreen', w: 'key:ctrl+c', nw: 'key:ctrl+x' },
  browser: { l1: 'key:ctrl+shift+tab', r1: 'key:ctrl+tab' },
};
const bindings = () => Object.fromEntries(profiles.map(([p]) => {
  const at = (k, set, b) => [k, config.bindings[p]?.[k] ?? (p === 'game' || p === 'native' ? 'none' : own[p]?.[k] ?? own[set][b] ?? 'none')];
  return [p, Object.fromEntries([...buttons.flatMap((b) => [at(b, 'desktop', b), at(`create+${b}`, 'create', b)]), ...Object.keys(own.wheel).map((s) => at(`wheel+${s}`, 'wheel', s))])];
}));
const saved = () => ({ config: structuredClone(config), bindings: bindings() });
let volume = { level: 45, muted: false };
const voices = { languages: ['en-US', 'fr-FR', 'de-DE', 'es-ES', 'pt-BR', 'ja-JP'], chosen: 'nemotron-en', recommended: 'nemotron-en', all: [
  { id: 'nemotron-en', name: 'Nemotron, English', about: 'By NVIDIA. The most accurate, and it shows words as you say them. Wants a fairly strong PC.', mb: 451, ready: true },
  { id: 'nemotron', name: 'Nemotron, global', about: 'By NVIDIA, for 32 languages. Shows words as you say them, in the one Windows is set to. Wants a fairly strong PC.', mb: 453, ready: false },
  { id: 'parakeet', name: 'Parakeet, small', about: 'By NVIDIA, for English. Quick on any PC, and nearly as accurate.', mb: 103, ready: true },
  { id: 'moonshine', name: 'Moonshine, small', about: 'Another small one for English. Writes numbers as digits.', mb: 106, ready: false },
  { id: 'windows', name: 'Windows voice typing', about: 'Nothing to download, but what you say goes to Microsoft.', mb: 0, ready: true },
] };
const api = {
  typing: () => ({ clip: { kind: 'text', text: 'Meet at the station at six, bring the tickets' }, private: false, before: globalThis.mockBefore ?? '', selected: globalThis.mockSelected ?? '', one_line: false }),
  suggest: ({ before }) => {
    const w = before.match(/[\w']*$/)[0].toLowerCase();
    return (w ? ['hello', 'help', 'held', 'the', 'there', 'they', 'good', 'goodbye', 'goodnight', 'going', 'what', 'when', 'tomorrow', 'tonight', 'today', 'station', 'at'].filter((x) => x.startsWith(w)) : before ? ['tomorrow', 'soon', 'in'] : ['I', 'Hello', 'The']).slice(0, 3);
  },
  dictate: ({ said }) => ({ kind: 'type', what: said }),
  voices: () => structuredClone(voices),
  cable: () => globalThis.mockCable ?? 'missing',
  add_cable: () => new Promise((yes, no) => setTimeout(() => (globalThis.mockAdds ? (globalThis.mockCable = globalThis.mockAdds, config.pad_mic_for_apps = true, mockEmit('config', saved()), yes()) : no('Windows wasn\'t given permission, so nothing was added.')), 1500)),
  boot: () => ({ ...saved(), actions, profiles, autostart: false, rights: 'ordinary', status: { connected: true, bluetooth: true, battery: 65, charging: false, profile: 'desktop', profile_label: 'Desktop', app: 'WhatsApp', exe: 'whatsapp.exe', paused: false, driver: 'missing' } }),
  windows: () => ['WhatsApp', 'Google Chrome', 'File Explorer', 'Visual Studio Code', 'Spotify', 'Terminal', 'Word'].map((n, i) => ({ id: i, app: n, title: `${n}, a window with quite a long title`, exe: 'x', icon: n, minimized: i === 4, front: i === 0 })),
  capture: ({ id }) => (id === 4 ? null : art(id * 50)),
  apps: () => names.map((n) => ({ id: n, name: n })).sort((a, b) => a.name.localeCompare(b.name)),
  picture: ({ kind, id }) => (kind === 'video' ? (hue(id) % 3 ? art(hue(id)) : null) : icon(hue(id))),
  films: () => [['A Show S01E03', 2163605], ['A Film', 5823261], ['A Show S01E04', 0], ['Another Film', 0]].map(([title, at], i) => ({ path: `${title}${i}`, title, folder: 'Videos', at, up_next: i === 2 })),
  sound: () => ({ volume, playing: { title: 'A song', artist: 'Someone', playing: true } }),
  set_admin: () => new Promise((_, no) => setTimeout(() => no('Windows didn\'t allow it, so nothing changed.'), 3000)),
  add_game_support: () => new Promise((_, no) => setTimeout(() => no("The driver wasn't installed."), 3000)),
  set_volume: (v) => (volume = { level: v.level ?? volume.level, muted: v.muted ?? volume.muted }),
  set_option: ({ key, value }) => { config[key] = value; return saved(); },
  set_pinned: ({ ids }) => { config.pinned = ids; return saved(); },
  set_binding: ({ profile, button, action }) => { (config.bindings[profile] ??= {})[button] = action ?? undefined; return saved(); },
  set_app_profile: ({ exe, profile }) => { config.app_profiles[exe] = profile; return saved(); },
};
const emit = (name, payload) => (heard[name] ?? []).forEach((f) => f({ payload }));
window.mockEmit = emit;
window.mockCalls = [];
window.__TAURI__ = {
  core: { invoke: async (cmd, args = {}) => { window.mockCalls.push([cmd, args]); return (await api[cmd]?.(args)) ?? null; } },
  webviewWindow: { getCurrentWebviewWindow: () => ({ listen: async (name, f) => { (heard[name] ??= []).push(f); } }) },
};
const KEYS = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', Enter: 'ok', Escape: 'back', x: 'alt', q: 'prev', e: 'next', z: 'pageup', c: 'pagedown', v: 'more' };
addEventListener('keydown', (e) => { if (KEYS[e.key]) { e.preventDefault(); emit('nav', { key: KEYS[e.key], repeat: e.repeat }); } });
document.documentElement.style.background = '#54607a';
setTimeout(() => emit('open', true), 100);
