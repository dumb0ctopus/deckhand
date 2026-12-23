// Stands in for the Rust side so the interface can be opened in a normal browser.
// Arrow keys, Enter, Escape, X, Q/E and Z/C play the part of the pad.
const heard = {};
const art = (hue) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 480 270"><rect width="480" height="270" fill="hsl(${hue} 30% 80%)"/><rect x="30" y="40" width="250" height="18" fill="hsl(${hue} 40% 40%)"/><rect x="30" y="80" width="400" height="10" fill="#fff"/><rect x="30" y="104" width="360" height="10" fill="#fff"/></svg>`)}`;
const icon = (hue) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect x="6" y="6" width="84" height="84" rx="22" fill="hsl(${hue} 60% 50%)"/><circle cx="48" cy="48" r="20" fill="#fff"/></svg>`)}`;
const hue = (s) => [...s].reduce((a, c) => a + c.charCodeAt(0) * 7, 0) % 360;
const names = ['WhatsApp', 'Google Chrome', 'Brave', 'VLC media player', 'Spotify', 'File Explorer', 'Settings', 'Calculator', 'Android Studio', 'Blender', 'Notepad', 'Paint', 'Photos', 'Snipping Tool', 'Terminal', 'Visual Studio Code', 'Word', 'Xbox', '7-Zip File Manager', 'Camera', 'Clock', 'Docker Desktop', 'Excel', 'Figma'];
const profiles = [['desktop', 'Desktop'], ['menu', 'Menus'], ['browser', 'Browser'], ['webvideo', 'Web video'], ['player', 'Movies'], ['game', 'Game'], ['native', 'Game, own support']];
const actions = [['none', 'Nothing', 'General'], ['keyboard', 'On-screen keyboard', 'General'], ['click.left', 'Left click', 'Pointer'], ['click.right', 'Right click', 'Pointer'], ['air', 'Aim by tilting (hold)', 'Pointer'], ['key:win', 'Start menu', 'Windows'], ['switch.next', 'Next window', 'Windows'], ['key:win+tab', 'Task view', 'Windows'], ['key:esc', 'Escape', 'Keys'], ['key:enter', 'Enter', 'Keys'], ['key:ctrl+c', 'Copy', 'Editing'], ['vol.mute', 'Mute', 'Sound']];
const buttons = ['cross', 'circle', 'square', 'triangle', 'up', 'down', 'left', 'right', 'l1', 'r1', 'l2', 'r2', 'l3', 'r3', 'create', 'options', 'pad', 'mute'];
const config = { pointer_speed: 5, scroll_speed: 5, touch_speed: 6, air_speed: 4, tap_to_click: true, natural_scroll: false, haptics: true, trigger_feel: true, lightbar: true, show_films: true, show_on_taskbar: true, game_pad: true, air_flip_x: false, air_flip_y: false, app_profiles: {}, bindings: { desktop: { circle: 'key:esc' } }, pinned: null };
const bindings = () => Object.fromEntries(profiles.map(([p]) => [p, Object.fromEntries(buttons.flatMap((b, i) => [b, `create+${b}`].map((k) => [k, config.bindings[p]?.[k] ?? (p === 'game' || p === 'native' ? 'none' : actions[(i + 2) % actions.length][0])])))]));
const saved = () => ({ config: structuredClone(config), bindings: bindings() });
let volume = { level: 45, muted: false };
const api = {
  boot: () => ({ ...saved(), actions, profiles, autostart: false, rights: 'ordinary', status: { connected: true, bluetooth: true, battery: 65, charging: false, profile: 'desktop', profile_label: 'Desktop', app: 'whatsapp', exe: 'whatsapp.exe', paused: false, driver: 'missing' } }),
  windows: () => ['WhatsApp', 'Google Chrome', 'File Explorer', 'Visual Studio Code', 'Spotify', 'Terminal', 'Word'].map((n, i) => ({ id: i, app: n, title: `${n}, a window with quite a long title`, exe: 'x', icon: n, minimized: i === 4 })),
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
const KEYS = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', Enter: 'ok', Escape: 'back', x: 'alt', q: 'prev', e: 'next', z: 'pageup', c: 'pagedown' };
addEventListener('keydown', (e) => { if (KEYS[e.key]) { e.preventDefault(); emit('nav', { key: KEYS[e.key], repeat: e.repeat }); } });
document.documentElement.style.background = '#54607a';
setTimeout(() => emit('open', true), 100);
