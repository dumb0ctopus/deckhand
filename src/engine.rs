//! Turns pad reports into pointer, keyboard and interface actions.
//! Pure logic: all effects go through `Out`, so it runs under test without a pad or a desktop.

use crate::config::Config;
use crate::inject::{parse_combo, Mouse};
use crate::pad::{btn, PadState, Touch, BUTTONS};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Ui {
    #[default]
    None,
    Deck,
    Keyboard,
}

pub trait Out {
    fn move_by(&mut self, dx: i32, dy: i32);
    fn button(&mut self, b: Mouse, down: bool);
    fn wheel(&mut self, v: i32, h: i32);
    fn key(&mut self, vk: u16, down: bool);
    fn chord(&mut self, keys: &[u16]);
    /// A navigation event for whichever interface is open.
    fn nav(&mut self, key: &'static str, repeat: bool);
    fn set_ui(&mut self, ui: Ui);
    fn toggle_pause(&mut self);
    /// Show or hide the reminder of what Create + a button does.
    fn layer_hint(&mut self, on: bool);
    /// The pad as the game in front should see it, or None to put it at rest.
    fn game(&mut self, s: Option<&PadState>);
    /// Someone keeps pressing buttons that can't do what they seem to want.
    fn remind(&mut self, what: Reminder);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reminder {
    /// Pointing and pressing in a film, where the buttons drive the player.
    Player,
    Paused,
}

pub struct Ctx<'a> {
    pub profile: &'a str,
    pub exe: &'a str,
    pub cfg: &'a Config,
    pub ui: Ui,
    pub paused: bool,
    /// The pointer is on the taskbar or something that popped out of it.
    pub on_taskbar: bool,
}

const VK_ALT: u16 = 0x12;
const VK_CTRL: u16 = 0x11;
const VK_SHIFT: u16 = 0x10;
const VK_TAB: u16 = 0x09;
const VK_ESC: u16 = 0x1b;
const CREATE: usize = btn::CREATE.trailing_zeros() as usize;

/// What a pressed button is doing until it is let go. Remembering it here, not looking the
/// binding up again, is what keeps a drag alive when the click itself changes the profile.
#[derive(Clone, Debug, Default, PartialEq)]
enum Held {
    #[default]
    Idle,
    Mouse(Mouse),
    Key { vk: u16, next: f64 },
    Repeat { keys: Vec<u16>, next: f64, every: f64 },
    Scrub { keys: Vec<u16>, left: bool, next: f64 },
    Air,
    Precise,
}

#[derive(Default)]
struct Repeater {
    dir: usize,
    next: f64,
}

impl Repeater {
    /// Some(is_repeat) when direction `dir` (0 = none) should fire now.
    fn fire(&mut self, dir: usize, now: f64, delay: f64, every: f64) -> Option<bool> {
        if dir != self.dir {
            self.dir = dir;
            self.next = now + delay;
            return (dir != 0).then_some(false);
        }
        if dir != 0 && now >= self.next {
            self.next = now + every;
            return Some(true);
        }
        None
    }
}

/// Create is a modifier while held, and has its own action when tapped alone.
struct Layer {
    since: f64,
    used: bool,
    hinted: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Gesture {
    #[default]
    Undecided,
    Scroll,
    Pinch,
}

#[derive(Default)]
struct TouchTrack {
    last: [Option<Touch>; 2],
    started: f64,
    travel: f32,
    spread: f32,
    fingers: usize,
    pressed: bool,
    gesture: Gesture,
    /// A second touch right after a tap: a double-click that becomes a drag if it moves.
    dragging: bool,
    tapped_at: f64,
    /// Scroll speed, in wheel units per second, that carries on after the fingers lift.
    fling: [f32; 2],
}

/// Counts presses that look like someone trying to do what this profile can't.
#[derive(Default)]
struct Stuck {
    pointed: f32,
    pointed_at: f64,
    presses: u32,
    last: f64,
    quiet_until: f64,
}

#[derive(Default)]
pub struct Engine {
    prev: u32,
    /// Buttons already down when the mode changed; ignored until released.
    consumed: u32,
    trig: u32,
    held: [Held; 18],
    ui: Ui,
    passive: bool,
    gaming: bool,
    on_taskbar: bool,
    stuck: Stuck,
    layer: Option<Layer>,
    ps_since: Option<f64>,
    ps_done: bool,
    alt_until: Option<f64>,
    acc: [f32; 2],
    wheel_acc: [f32; 2],
    zoom_acc: f32,
    boost: f32,
    nav: Repeater,
    seek: Repeater,
    volume: Repeater,
    touch: TouchTrack,
    freeze_until: f64,
    bias: [f32; 3],
    smooth: [f32; 2],
    prev_r2: f32,
}

/// Both kinds: played through the virtual Xbox pad, or left to read the pad itself.
pub fn is_game(profile: &str) -> bool {
    matches!(profile, "game" | "native")
}

/// Radial deadzone, then a curve that keeps small tilts precise.
pub fn shape(x: f32, y: f32) -> (f32, f32) {
    const DEAD: f32 = 0.12;
    let m = (x * x + y * y).sqrt();
    if m <= DEAD {
        return (0.0, 0.0);
    }
    let t = ((m.min(1.0) - DEAD) / (1.0 - DEAD)).powf(2.1);
    (x / m * t, y / m * t)
}

/// 0 = centred, 1..=4 = up, down, left, right.
fn direction(x: f32, y: f32) -> usize {
    if x.abs().max(y.abs()) < 0.55 {
        0
    } else if y.abs() >= x.abs() {
        if y < 0.0 { 1 } else { 2 }
    } else if x < 0.0 {
        3
    } else {
        4
    }
}

/// The key a semantic player action means in the player that is in front.
fn player_keys(exe: &str, action: &str) -> Option<&'static str> {
    let vlc = exe == "vlc.exe";
    let mpv = exe.starts_with("mpv");
    let mpc = exe.starts_with("mpc-");
    Some(match action {
        "toggle" if vlc || mpv || mpc => "space",
        "toggle" => "mediaplay",
        "back" | "scrub_back" => if vlc { "alt+left" } else { "left" },
        "forward" | "scrub_forward" => if vlc { "alt+right" } else { "right" },
        "prev" => if vlc { "p" } else if mpv { "shift+," } else if mpc { "pageup" } else { "mediaprev" },
        "next" => if vlc { "n" } else if mpv { "shift+." } else if mpc { "pagedown" } else { "medianext" },
        "subs" => if vlc { "v" } else if mpv { "j" } else if mpc { "s" } else { return None },
        "audio" => if vlc { "b" } else if mpv { "shift+3" } else if mpc { "a" } else { return None },
        "full" => if vlc || mpv { "f" } else { "f11" },
        "exit" => "esc",
        "slower" => if vlc || mpv { "[" } else if mpc { "ctrl+down" } else { return None },
        "faster" => if vlc || mpv { "]" } else if mpc { "ctrl+up" } else { return None },
        _ => return None,
    })
}

impl Engine {
    pub fn step(&mut self, s: &PadState, now: f64, dt: f32, c: &Ctx, out: &mut dyn Out) {
        self.learn_bias(s);
        let down = s.buttons | self.triggers(s, c);
        let passive = c.ui == Ui::None && (c.paused || is_game(c.profile));
        let gaming = passive && !c.paused && c.profile == "game";
        if (c.ui, passive, gaming) != (self.ui, self.passive, self.gaming) {
            self.release_all(out);
            self.ui = c.ui;
            self.passive = passive;
            self.gaming = gaming;
            self.consumed = down;
            self.nav = Repeater { dir: direction(s.lx, s.ly), next: f64::MAX };
        }
        self.consumed &= down;
        let eff = down & !self.consumed & !btn::PS;
        let pressed = eff & !self.prev;
        let released = self.prev & !eff;
        self.prev = eff;

        self.ps_button(down & btn::PS != 0, now, c, out);
        self.end_window_switch(now, out);
        self.watch_for_trouble(s, pressed, now, c, out);
        // On the taskbar the buttons click, whatever is playing behind it.
        let on_taskbar = c.on_taskbar && c.ui == Ui::None && matches!(c.profile, "player" | "webvideo");
        if on_taskbar != self.on_taskbar {
            self.on_taskbar = on_taskbar;
            self.seek = Repeater { dir: self.seek.dir, next: f64::MAX };
            self.volume = Repeater { dir: self.volume.dir, next: f64::MAX };
        }
        let c = &Ctx { profile: if on_taskbar { "desktop" } else { c.profile }, ..*c };
        if gaming {
            out.game(Some(&PadState { buttons: eff, ..*s }));
        }
        if !passive {
            match c.ui {
                Ui::Deck => self.deck(s, eff, pressed, now, dt, c, out),
                Ui::Keyboard => self.keyboard(s, eff, pressed, now, dt, c, out),
                Ui::None => self.act(s, pressed, released, now, dt, c, out),
            }
            self.touchpad(s, eff, now, dt, c, out);
        }
        self.prev_r2 = s.r2;
    }

    /// Lets go of everything. Called on disconnect, pause, and when an interface opens.
    pub fn release_all(&mut self, out: &mut dyn Out) {
        for i in 0..self.held.len() {
            self.release(i, out);
        }
        if self.alt_until.take().is_some() {
            out.key(VK_ALT, false);
        }
        if self.touch.dragging {
            out.button(Mouse::Left, false);
        }
        if self.layer.take().is_some_and(|l| l.hinted) {
            out.layer_hint(false);
        }
        if std::mem::take(&mut self.gaming) {
            out.game(None);
        }
        self.touch = TouchTrack::default();
        self.prev = 0;
        self.boost = 0.0;
        self.smooth = [0.0; 2];
    }

    fn triggers(&mut self, s: &PadState, c: &Ctx) -> u32 {
        // With the adaptive click on, fire just past the snap instead of before it.
        let r2 = match c.profile {
            "player" => 0.12,
            _ if c.cfg.trigger_feel => 0.5,
            _ => 0.35,
        };
        for (v, bit, on) in [(s.l2, btn::L2, 0.12), (s.r2, btn::R2, r2)] {
            if v >= on {
                self.trig |= bit;
            } else if v < on * 0.6 {
                self.trig &= !bit;
            }
        }
        self.trig
    }

    fn ps_button(&mut self, down: bool, now: f64, c: &Ctx, out: &mut dyn Out) {
        const HOLD: f64 = 0.6;
        let game = is_game(c.profile) && !c.paused;
        let toggle_deck = if c.ui == Ui::Deck { Ui::None } else { Ui::Deck };
        match (down, self.ps_since) {
            (true, None) => {
                self.ps_since = Some(now);
                self.ps_done = false;
            }
            (true, Some(t)) if !self.ps_done && now - t >= HOLD => {
                self.ps_done = true;
                if game || c.ui != Ui::None {
                    out.set_ui(toggle_deck);
                } else {
                    out.toggle_pause();
                }
            }
            (false, Some(_)) => {
                // In a game a tap belongs to the game (and to Steam).
                if !self.ps_done && !(c.ui == Ui::None && (game || c.paused)) {
                    out.set_ui(toggle_deck);
                }
                self.ps_since = None;
            }
            _ => {}
        }
    }

    /// Three presses in a row that can't have done what was wanted earn a short reminder.
    fn watch_for_trouble(&mut self, s: &PadState, pressed: u32, now: f64, c: &Ctx, out: &mut dyn Out) {
        let what = match c.profile {
            _ if c.ui != Ui::None => None,
            _ if c.paused => Some(Reminder::Paused),
            // Only after moving the pointer somewhere: otherwise they are just pausing and skipping.
            "player" | "webvideo" if !c.on_taskbar => Some(Reminder::Player),
            _ => None,
        };
        let k = &mut self.stuck;
        let moving = shape(s.lx, s.ly) != (0.0, 0.0) || s.touch[0].is_some();
        if moving {
            if now - k.pointed_at > 1.5 {
                k.pointed = 0.0;
            }
            k.pointed += (now - k.pointed_at).clamp(0.0, 0.05) as f32;
            k.pointed_at = now;
        }
        if now - k.last > 4.0 {
            k.presses = 0;
        }
        let Some(what) = what else {
            k.presses = 0;
            return;
        };
        let aimed = k.pointed > 0.25 && now - k.pointed_at < 5.0;
        let counts = btn::CROSS | btn::SQUARE | btn::CIRCLE | btn::TRIANGLE | btn::R2;
        if pressed & counts != 0 && (what == Reminder::Paused || aimed) {
            k.presses += 1;
            k.last = now;
            if k.presses >= 3 && now >= k.quiet_until {
                k.presses = 0;
                k.quiet_until = now + 45.0;
                out.remind(what);
            }
        }
    }

    // --- interfaces ---------------------------------------------------------------------------

    fn nav_dir(&mut self, s: &PadState, eff: u32, now: f64, delay: f64, every: f64, out: &mut dyn Out) {
        let dir = [(btn::UP, 1), (btn::DOWN, 2), (btn::LEFT, 3), (btn::RIGHT, 4)]
            .iter()
            .find(|(b, _)| eff & b != 0)
            .map_or_else(|| direction(s.lx, s.ly), |d| d.1);
        if let Some(rep) = self.nav.fire(dir, now, delay, every) {
            out.nav(["", "up", "down", "left", "right"][dir], rep);
        }
    }

    /// The touchpad press clicks in the deck and keyboard too, where `act` isn't running.
    fn pad_click(&mut self, eff: u32, pressed: u32, now: f64, out: &mut dyn Out) {
        let i = btn::PAD.trailing_zeros() as usize;
        if pressed & btn::PAD != 0 {
            out.button(Mouse::Left, true);
            self.held[i] = Held::Mouse(Mouse::Left);
            self.freeze_until = now + 0.12;
        } else if eff & btn::PAD == 0 {
            self.release(i, out);
        }
    }

    fn deck(&mut self, s: &PadState, eff: u32, pressed: u32, now: f64, dt: f32, c: &Ctx, out: &mut dyn Out) {
        self.nav_dir(s, eff, now, 0.36, 0.1, out);
        for (b, k) in [
            (btn::CROSS, "ok"),
            (btn::CIRCLE, "back"),
            (btn::SQUARE, "alt"),
            (btn::TRIANGLE, "more"),
            (btn::L1, "prev"),
            (btn::R1, "next"),
            (btn::L2, "pageup"),
            (btn::R2, "pagedown"),
            (btn::OPTIONS, "menu"),
        ] {
            if pressed & b != 0 {
                out.nav(k, false);
            }
        }
        self.pad_click(eff, pressed, now, out);
        self.stick_pointer(s.rx, s.ry, dt, c, out);
    }

    fn keyboard(&mut self, s: &PadState, eff: u32, pressed: u32, now: f64, dt: f32, c: &Ctx, out: &mut dyn Out) {
        self.nav_dir(s, eff, now, 0.26, 0.07, out);
        for (b, k) in [
            (btn::CROSS, "ok"),
            (btn::TRIANGLE, "space"),
            (btn::R2, "enter"),
            (btn::L2, "shift"),
            (btn::L3, "caps"),
            (btn::R3, "symbols"),
        ] {
            if pressed & b != 0 {
                out.nav(k, false);
            }
        }
        if pressed & (btn::CIRCLE | btn::OPTIONS) != 0 {
            out.set_ui(Ui::None);
        }
        // Real held keys, so they repeat like a keyboard's.
        for (b, vk) in [(btn::SQUARE, 0x08u16), (btn::L1, 0x25), (btn::R1, 0x27)] {
            let i = b.trailing_zeros() as usize;
            if pressed & b != 0 {
                out.key(vk, true);
                self.held[i] = Held::Key { vk, next: now + 0.35 };
            } else if eff & b == 0 {
                self.release(i, out);
            }
        }
        self.repeat_held(s, now, out);
        self.pad_click(eff, pressed, now, out);
        // The right stick still points, to pick another field without closing the keyboard.
        self.stick_pointer(s.rx, s.ry, dt, c, out);
    }

    // --- acting on the PC ---------------------------------------------------------------------

    fn act(&mut self, s: &PadState, pressed: u32, released: u32, now: f64, dt: f32, c: &Ctx, out: &mut dyn Out) {
        if pressed & btn::CREATE != 0 {
            self.layer = Some(Layer { since: now, used: false, hinted: false });
        }
        for (i, name) in BUTTONS.iter().enumerate().take(18).filter(|(i, _)| *i != CREATE) {
            if released & (1 << i) != 0 {
                self.release(i, out);
            }
            if pressed & (1 << i) != 0 {
                if let Some(l) = &mut self.layer {
                    l.used = true;
                    let action = c.cfg.action(c.profile, &format!("create+{name}")).to_string();
                    self.press(i, name, &action, now, c, out);
                } else if !self.switcher_press(name, now, out) {
                    // Pressing with two fingers on the touchpad right-clicks, like a laptop's.
                    let two = *name == "pad" && s.touch.iter().flatten().count() == 2;
                    let action = if two { "click.right" } else { c.cfg.action(c.profile, name) };
                    self.press(i, name, action, now, c, out);
                }
            }
        }
        if let Some(l) = &mut self.layer {
            if !l.used && !l.hinted && now - l.since > 0.45 {
                l.hinted = true;
                out.layer_hint(true);
            }
        }
        if released & btn::CREATE != 0 {
            if let Some(l) = self.layer.take() {
                if l.hinted {
                    out.layer_hint(false);
                }
                // Holding to read the hint and letting go again should do nothing.
                if !l.used && !l.hinted {
                    self.press(CREATE, "create", c.cfg.action(c.profile, "create"), now, c, out);
                    self.release(CREATE, out);
                }
            }
        }
        self.repeat_held(s, now, out);

        self.stick_pointer(s.lx, s.ly, dt, c, out);
        if self.held.contains(&Held::Air) {
            self.air(s, dt, c, out);
        } else {
            self.smooth = [0.0; 2];
        }
        if c.profile == "player" {
            let seek = match direction(s.rx, 0.0) { 3 => 1, 4 => 2, _ => 0 };
            let every = 0.55 - 0.42 * s.rx.abs() as f64;
            if self.seek.fire(seek, now, every, every).is_some() {
                let k = player_keys(c.exe, if seek == 1 { "back" } else { "forward" });
                if let Some(k) = k.and_then(parse_combo) {
                    out.chord(&k);
                }
            }
            let vol = if seek == 0 { direction(0.0, s.ry) } else { 0 };
            if self.volume.fire(vol, now, 0.22, 0.07).is_some() {
                out.chord(&[if vol == 1 { 0xaf } else { 0xae }]);
            }
        } else {
            let (x, y) = shape(s.rx, s.ry);
            let k = 3400.0 * c.cfg.scroll_speed / 5.0 * dt;
            self.scroll(-y * k, x * k, out);
        }
    }

    /// While Alt+Tab is up, the d-pad moves through it, Cross picks and Circle cancels.
    fn switcher_press(&mut self, name: &str, now: f64, out: &mut dyn Out) -> bool {
        if self.alt_until.is_none() {
            return false;
        }
        let arrow = match name { "up" => 0x26, "down" => 0x28, "left" => 0x25, "right" => 0x27, _ => 0 };
        if arrow != 0 {
            out.chord(&[arrow]);
            self.alt_until = Some(now + 1.5);
        } else if name == "cross" || name == "circle" {
            if name == "circle" {
                out.chord(&[VK_ESC]);
            }
            out.key(VK_ALT, false);
            self.alt_until = None;
        } else {
            return false;
        }
        true
    }

    fn press(&mut self, i: usize, name: &str, action: &str, now: f64, c: &Ctx, out: &mut dyn Out) {
        let click = |b: Mouse, out: &mut dyn Out| {
            out.button(b, true);
            Held::Mouse(b)
        };
        self.held[i] = match action {
            "click.left" => click(Mouse::Left, out),
            "click.right" => click(Mouse::Right, out),
            "click.middle" => click(Mouse::Middle, out),
            "air" => Held::Air,
            "precise" => Held::Precise,
            "deck" => {
                out.set_ui(Ui::Deck);
                Held::Idle
            }
            "keyboard" => {
                out.set_ui(Ui::Keyboard);
                Held::Idle
            }
            "vol.mute" => {
                out.chord(&[0xad]);
                Held::Idle
            }
            "vol.up" | "vol.down" => {
                let keys = vec![if action == "vol.up" { 0xaf } else { 0xae }];
                out.chord(&keys);
                Held::Repeat { keys, next: now + 0.3, every: 0.07 }
            }
            "switch.next" | "switch.prev" => {
                if self.alt_until.is_none() {
                    out.key(VK_ALT, true);
                }
                if action == "switch.next" {
                    out.chord(&[VK_TAB]);
                } else {
                    out.chord(&[VK_SHIFT, VK_TAB]);
                }
                self.alt_until = Some(now + 0.9);
                Held::Idle
            }
            a => {
                if let Some(p) = a.strip_prefix("player.") {
                    let Some(keys) = player_keys(c.exe, p).and_then(parse_combo) else { return };
                    out.chord(&keys);
                    match p {
                        "scrub_back" | "scrub_forward" => Held::Scrub { keys, left: name != "r2", next: now + 0.45 },
                        "back" | "forward" => Held::Repeat { keys, next: now + 0.4, every: 0.2 },
                        _ => Held::Idle,
                    }
                } else if let Some(keys) = a.strip_prefix("key:").and_then(parse_combo) {
                    match keys[..] {
                        // Space, paging, arrows, Backspace and Delete repeat like on a keyboard.
                        [vk] if matches!(vk, 0x08 | 0x20..=0x28 | 0x2e) => {
                            out.key(vk, true);
                            Held::Key { vk, next: now + 0.35 }
                        }
                        // Zoom keeps going while held.
                        [VK_CTRL, 0xbb | 0xbd] => {
                            out.chord(&keys);
                            Held::Repeat { keys, next: now + 0.4, every: 0.15 }
                        }
                        _ => {
                            out.chord(&keys);
                            Held::Idle
                        }
                    }
                } else {
                    Held::Idle
                }
            }
        };
        if matches!(self.held[i], Held::Mouse(_)) && name == "pad" {
            // Pressing the touchpad nudges the finger; don't let that move the pointer.
            self.freeze_until = now + 0.12;
        }
    }

    fn release(&mut self, i: usize, out: &mut dyn Out) {
        match std::mem::take(&mut self.held[i]) {
            Held::Mouse(b) => out.button(b, false),
            Held::Key { vk, .. } => out.key(vk, false),
            _ => {}
        }
    }

    fn repeat_held(&mut self, s: &PadState, now: f64, out: &mut dyn Out) {
        for h in &mut self.held {
            match h {
                Held::Key { vk, next } if now >= *next => {
                    out.key(*vk, true);
                    *next = now + 0.045;
                }
                Held::Repeat { keys, next, every } if now >= *next => {
                    out.chord(keys);
                    *next = now + *every;
                }
                Held::Scrub { keys, left, next } if now >= *next => {
                    out.chord(keys);
                    let pull = if *left { s.l2 } else { s.r2 } as f64;
                    *next = now + 0.6 - 0.5 * pull;
                }
                _ => {}
            }
        }
    }

    fn end_window_switch(&mut self, now: f64, out: &mut dyn Out) {
        if self.alt_until.is_some_and(|t| now >= t) {
            out.key(VK_ALT, false);
            self.alt_until = None;
        }
    }

    // --- pointer ------------------------------------------------------------------------------

    fn push(&mut self, dx: f32, dy: f32, out: &mut dyn Out) {
        self.acc[0] += dx;
        self.acc[1] += dy;
        let (x, y) = (self.acc[0].trunc(), self.acc[1].trunc());
        if x != 0.0 || y != 0.0 {
            self.acc[0] -= x;
            self.acc[1] -= y;
            out.move_by(x as i32, y as i32);
        }
    }

    fn scroll(&mut self, v: f32, h: f32, out: &mut dyn Out) {
        const STEP: f32 = 30.0;
        self.wheel_acc[0] += v;
        self.wheel_acc[1] += h;
        let take = |a: &mut f32| {
            let n = (*a / STEP).trunc() * STEP;
            *a -= n;
            n as i32
        };
        let (v, h) = (take(&mut self.wheel_acc[0]), take(&mut self.wheel_acc[1]));
        if v != 0 || h != 0 {
            out.wheel(v, h);
        }
    }

    fn zoom(&mut self, v: f32, out: &mut dyn Out) {
        self.zoom_acc += v;
        let n = (self.zoom_acc / 120.0).trunc();
        if n != 0.0 {
            self.zoom_acc -= n * 120.0;
            out.key(VK_CTRL, true);
            out.wheel(n as i32 * 120, 0);
            out.key(VK_CTRL, false);
        }
    }

    fn stick_pointer(&mut self, x: f32, y: f32, dt: f32, c: &Ctx, out: &mut dyn Out) {
        let (sx, sy) = shape(x, y);
        // Holding the stick at the edge speeds up, so crossing the screen is quick.
        if (sx * sx + sy * sy).sqrt() > 0.93 {
            self.boost = (self.boost + dt / 0.5).min(1.0);
        } else {
            self.boost = 0.0;
        }
        let slow = if self.held.contains(&Held::Precise) { 0.3 } else { 1.0 };
        let k = 1250.0 * c.cfg.pointer_speed / 5.0 * (1.0 + 0.9 * self.boost) * slow * dt;
        if sx != 0.0 || sy != 0.0 {
            self.push(sx * k, sy * k, out);
        }
    }

    /// Tracks the gyro's resting offset whenever the pad is lying still.
    fn learn_bias(&mut self, s: &PadState) {
        let off = [0, 1, 2].map(|i| s.gyro[i] - self.bias[i]);
        if s.accel != [0.0; 3] && s.gyro.iter().all(|g| g.abs() < 6.0) && off.iter().all(|g| g.abs() < 1.5) {
            for i in 0..3 {
                self.bias[i] += off[i] * 0.002;
            }
        }
    }

    fn air(&mut self, s: &PadState, dt: f32, c: &Ctx, out: &mut dyn Out) {
        let g = [0, 1, 2].map(|i| s.gyro[i] - self.bias[i]);
        let len = s.accel.iter().map(|a| a * a).sum::<f32>().sqrt();
        // Turning is measured around gravity, so it works however the pad is held.
        let yaw = if len > 0.2 { (0..3).map(|i| g[i] * s.accel[i] / len).sum() } else { g[1] };
        let raw = [-yaw, -g[0]];
        let mag = (raw[0] * raw[0] + raw[1] * raw[1]).sqrt();
        // Steady the hand at low speed, stay immediate at high speed.
        let a = (mag / 40.0).clamp(0.08, 1.0);
        for i in 0..2 {
            self.smooth[i] += (raw[i] - self.smooth[i]) * a;
        }
        let gate = ((mag - 0.4) / 2.0).clamp(0.0, 1.0);
        // Squeezing R2 to click shakes the pad; hold the aim while that happens.
        let squeeze = if s.r2 > 0.05 && s.r2 > self.prev_r2 { 0.2 } else { 1.0 };
        let k = 30.0 * c.cfg.air_speed / 5.0 * gate * squeeze * dt;
        let fx = if c.cfg.air_flip_x { -1.0 } else { 1.0 };
        let fy = if c.cfg.air_flip_y { -1.0 } else { 1.0 };
        self.push(self.smooth[0] * k * fx, self.smooth[1] * k * fy, out);
    }

    // --- touchpad -----------------------------------------------------------------------------

    fn touchpad(&mut self, s: &PadState, eff: u32, now: f64, dt: f32, c: &Ctx, out: &mut dyn Out) {
        let n = s.touch.iter().flatten().count();
        let was = self.touch.last.iter().flatten().count();
        if n > 0 && was == 0 {
            let again = now - self.touch.tapped_at < 0.22 && self.touch.tapped_at > 0.0;
            self.touch = TouchTrack { started: now, dragging: again && n == 1, ..Default::default() };
            if self.touch.dragging {
                out.button(Mouse::Left, true);
            }
        }
        self.touch.fingers = self.touch.fingers.max(n);
        self.touch.pressed |= eff & btn::PAD != 0;

        if n == 0 && was > 0 {
            self.touch_end(now, c, out);
        }
        if n == 0 {
            self.fling(dt, out);
            self.touch.last = s.touch;
            return;
        }

        // Compare each finger with itself, so lifting one doesn't make the pointer jump.
        let (mut dx, mut dy, mut same) = (0.0f32, 0.0f32, 0);
        for t in s.touch.iter().flatten() {
            if let Some(p) = self.touch.last.iter().flatten().find(|p| p.id == t.id) {
                dx += t.x as f32 - p.x as f32;
                dy += t.y as f32 - p.y as f32;
                same += 1;
            }
        }
        if same > 0 {
            dx /= same as f32;
            dy /= same as f32;
            let d = (dx * dx + dy * dy).sqrt();
            self.touch.travel += d;
            if n == 2 && same == 2 {
                self.two_fingers(s, dx, dy, dt, c, out);
            } else if n == 1 && d > 0.0 && now >= self.freeze_until {
                let k = c.cfg.touch_speed / 5.0 * (0.7 + d * 0.06).min(2.2);
                self.push(dx * k, dy * k, out);
            }
        }
        self.touch.last = s.touch;
    }

    fn two_fingers(&mut self, s: &PadState, dx: f32, dy: f32, dt: f32, c: &Ctx, out: &mut dyn Out) {
        let gap = |t: &[Option<Touch>; 2]| match t {
            [Some(a), Some(b)] => (a.x as f32 - b.x as f32).hypot(a.y as f32 - b.y as f32),
            _ => 0.0,
        };
        let spread = gap(&s.touch) - gap(&self.touch.last);
        self.touch.spread += spread;
        if self.touch.gesture == Gesture::Undecided {
            if self.touch.spread.abs() > 90.0 && self.touch.spread.abs() > self.touch.travel {
                self.touch.gesture = Gesture::Pinch;
            } else if self.touch.travel > 40.0 && self.touch.travel > self.touch.spread.abs() {
                self.touch.gesture = Gesture::Scroll;
            }
        }
        match self.touch.gesture {
            Gesture::Pinch => self.zoom(spread * 1.2, out),
            Gesture::Scroll => {
                // "Natural" moves the page with the fingers, like a phone.
                let k = 1.1 * c.cfg.scroll_speed / 5.0 * if c.cfg.natural_scroll { 1.0 } else { -1.0 };
                let (v, h) = (dy * k, -dx * k);
                self.scroll(v, h, out);
                let a = (dt / 0.04).min(1.0);
                self.touch.fling[0] += (v / dt - self.touch.fling[0]) * a;
                self.touch.fling[1] += (h / dt - self.touch.fling[1]) * a;
            }
            Gesture::Undecided => {}
        }
    }

    fn touch_end(&mut self, now: f64, c: &Ctx, out: &mut dyn Out) {
        if self.touch.dragging {
            self.touch.dragging = false;
            out.button(Mouse::Left, false);
            return;
        }
        let tap = now - self.touch.started < 0.2
            && self.touch.travel < 45.0
            && !self.touch.pressed
            && self.touch.gesture == Gesture::Undecided;
        if tap && c.cfg.tap_to_click {
            let two = self.touch.fingers == 2;
            let b = if two { Mouse::Right } else { Mouse::Left };
            out.button(b, true);
            out.button(b, false);
            if !two {
                self.touch.tapped_at = now;
            }
        }
        if self.touch.fling[0].hypot(self.touch.fling[1]) < 300.0 {
            self.touch.fling = [0.0; 2];
        }
    }

    fn fling(&mut self, dt: f32, out: &mut dyn Out) {
        let [v, h] = self.touch.fling;
        if v == 0.0 && h == 0.0 {
            return;
        }
        self.scroll(v * dt, h * dt, out);
        let decay = (-4.5 * dt).exp();
        self.touch.fling = if v.hypot(h) < 60.0 { [0.0; 2] } else { [v * decay, h * decay] };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log(Vec<String>, i32, i32, Option<u32>);
    impl Out for Log {
        fn move_by(&mut self, dx: i32, dy: i32) {
            self.1 += dx;
            self.2 += dy;
        }
        fn button(&mut self, b: Mouse, d: bool) {
            self.0.push(format!("{b:?} {d}"));
        }
        fn wheel(&mut self, v: i32, h: i32) {
            self.0.push(format!("wheel {} {}", v.signum(), h.signum()));
        }
        fn key(&mut self, vk: u16, d: bool) {
            self.0.push(format!("key {vk:#x} {d}"));
        }
        fn chord(&mut self, k: &[u16]) {
            self.0.push(format!("chord {k:x?}"));
        }
        fn nav(&mut self, k: &'static str, r: bool) {
            self.0.push(format!("nav {k} {r}"));
        }
        fn set_ui(&mut self, ui: Ui) {
            self.0.push(format!("ui {ui:?}"));
        }
        fn toggle_pause(&mut self) {
            self.0.push("pause".into());
        }
        fn layer_hint(&mut self, on: bool) {
            self.0.push(format!("hint {on}"));
        }
        fn game(&mut self, s: Option<&PadState>) {
            let now = s.map(|s| s.buttons);
            if self.3 != now {
                self.3 = now;
                self.0.push(format!("game {now:x?}"));
            }
        }
        fn remind(&mut self, what: Reminder) {
            self.0.push(format!("remind {what:?}"));
        }
    }

    struct Rig {
        e: Engine,
        log: Log,
        t: f64,
        cfg: Config,
        profile: &'static str,
        ui: Ui,
        paused: bool,
        on_taskbar: bool,
    }
    impl Rig {
        fn new(profile: &'static str) -> Rig {
            let mut r = Rig {
                e: Engine::default(),
                log: Log::default(),
                t: 0.0,
                cfg: Config::default(),
                profile,
                ui: Ui::None,
                paused: false,
                on_taskbar: false,
            };
            r.run(PadState::default(), 0.02);
            r
        }
        fn run(&mut self, s: PadState, secs: f64) {
            for _ in 0..(secs * 250.0).round() as usize {
                self.t += 0.004;
                let c = Ctx {
                    profile: self.profile,
                    exe: "vlc.exe",
                    cfg: &self.cfg,
                    ui: self.ui,
                    paused: self.paused,
                    on_taskbar: self.on_taskbar,
                };
                self.e.step(&s, self.t, 0.004, &c, &mut self.log);
            }
        }
        fn tap(&mut self, b: u32) {
            self.run(hold(b), 0.05);
            self.run(PadState::default(), 0.05);
        }
        fn take(&mut self) -> Vec<String> {
            std::mem::take(&mut self.log.0)
        }
    }
    fn hold(b: u32) -> PadState {
        PadState { buttons: b, ..Default::default() }
    }
    fn at(id: u8, x: u16, y: u16) -> Option<Touch> {
        Some(Touch { id, x, y })
    }
    fn touch(a: Option<Touch>, b: Option<Touch>) -> PadState {
        PadState { touch: [a, b], ..Default::default() }
    }

    #[test]
    fn centred_pad_does_nothing() {
        let mut r = Rig::new("desktop");
        r.run(PadState { lx: 0.05, ry: -0.06, ..Default::default() }, 2.0);
        assert!(r.take().is_empty());
        assert_eq!((r.log.1, r.log.2), (0, 0));
    }

    #[test]
    fn click_survives_a_profile_change() {
        let mut r = Rig::new("desktop");
        r.run(hold(btn::CROSS), 0.1);
        r.profile = "browser";
        r.run(hold(btn::CROSS), 0.1);
        assert_eq!(r.take(), ["Left true"]);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["Left false"]);
    }

    #[test]
    fn entering_a_game_releases_and_goes_quiet() {
        let mut r = Rig::new("desktop");
        r.run(hold(btn::CROSS), 0.1);
        r.profile = "native";
        r.run(hold(btn::CROSS), 0.1);
        assert_eq!(r.take(), ["Left true", "Left false"]);
        r.run(PadState { lx: 1.0, buttons: btn::CROSS, ..Default::default() }, 1.0);
        r.tap(btn::PS);
        assert!(r.take().is_empty());
        assert_eq!(r.log.1, 0);
        r.run(hold(btn::PS), 0.8);
        assert_eq!(r.take(), ["ui Deck"]);
    }

    #[test]
    fn a_game_gets_the_pad_until_the_deck_opens() {
        let mut r = Rig::new("desktop");
        r.run(hold(btn::CROSS), 0.1);
        r.take();
        r.profile = "game";
        r.run(hold(btn::CROSS), 0.1);
        assert_eq!(r.take(), ["Left false", "game Some(0)"], "a press from before the game stays out of it");
        r.run(PadState::default(), 0.05);
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["game Some(1)", "game Some(0)"]);
        r.run(hold(btn::PS | btn::CROSS), 0.8);
        assert_eq!(r.take(), ["game Some(1)", "ui Deck"], "PS itself is not passed on");
        r.ui = Ui::Deck;
        r.run(hold(btn::CROSS), 0.1);
        assert_eq!(r.take(), ["game None"]);
        r.ui = Ui::None;
        r.run(hold(btn::CROSS), 0.1);
        assert_eq!(r.take(), ["game Some(0)"], "the press that closed the deck stays out too");
        r.paused = true;
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["game None"]);
    }

    #[test]
    fn the_taskbar_can_be_clicked_from_a_film() {
        let mut r = Rig::new("player");
        r.on_taskbar = true;
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["Left true", "Left false"]);
        r.tap(btn::SQUARE);
        assert_eq!(r.take(), ["Right true", "Right false"]);
        r.on_taskbar = false;
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["chord [20]"]);
        // A click that started on the taskbar is still let go after the pointer leaves it.
        r.on_taskbar = true;
        r.run(hold(btn::CROSS), 0.1);
        r.on_taskbar = false;
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["Left true", "Left false"]);
    }

    #[test]
    fn pointing_and_pressing_in_a_film_earns_one_reminder() {
        let mut r = Rig::new("player");
        for _ in 0..6 {
            r.tap(btn::CROSS);
        }
        assert!(!r.take().iter().any(|l| l.starts_with("remind")), "pausing is not trouble");
        r.run(PadState { lx: 0.8, ..Default::default() }, 0.6);
        for _ in 0..8 {
            r.tap(btn::CROSS);
        }
        assert_eq!(r.take().iter().filter(|l| *l == "remind Player").count(), 1);
        r.run(PadState::default(), 60.0);
        r.paused = true;
        r.run(PadState::default(), 0.1);
        for _ in 0..3 {
            r.tap(btn::CROSS);
        }
        assert_eq!(r.take(), ["remind Paused"]);
    }

    #[test]
    fn ps_tap_opens_deck_and_hold_pauses() {
        let mut r = Rig::new("desktop");
        r.tap(btn::PS);
        assert_eq!(r.take(), ["ui Deck"]);
        r.run(hold(btn::PS), 1.0);
        r.run(PadState::default(), 0.05);
        assert_eq!(r.take(), ["pause"]);
        r.paused = true;
        r.tap(btn::CROSS);
        r.tap(btn::PS);
        assert!(r.take().is_empty());
        r.run(hold(btn::PS), 1.0);
        assert_eq!(r.take(), ["pause"]);
    }

    #[test]
    fn button_that_closes_the_deck_does_not_leak_through() {
        let mut r = Rig::new("desktop");
        r.ui = Ui::Deck;
        r.run(PadState::default(), 0.05);
        r.run(hold(btn::CROSS), 0.02);
        assert_eq!(r.take(), ["nav ok false"]);
        r.ui = Ui::None;
        r.run(hold(btn::CROSS), 0.3);
        r.run(PadState::default(), 0.05);
        assert!(r.take().is_empty());
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["Left true", "Left false"]);
    }

    #[test]
    fn deck_navigation_repeats() {
        let mut r = Rig::new("desktop");
        r.ui = Ui::Deck;
        r.run(PadState::default(), 0.05);
        r.run(hold(btn::RIGHT), 0.6);
        let l = r.take();
        assert_eq!(l[0], "nav right false");
        assert!(l.len() >= 3 && l[1] == "nav right true", "{l:?}");
    }

    #[test]
    fn start_menu_opens_and_is_driven_by_arrows_and_cross() {
        let mut r = Rig::new("desktop");
        r.tap(btn::OPTIONS);
        assert_eq!(r.take(), ["chord [5b]"]);
        r.profile = "menu";
        r.tap(btn::DOWN);
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["key 0x28 true", "key 0x28 false", "chord [d]"]);
    }

    #[test]
    fn create_is_a_layer_and_a_tap() {
        let mut r = Rig::new("desktop");
        r.tap(btn::CREATE);
        assert_eq!(r.take(), ["chord [5b, 2c]"]);
        r.run(hold(btn::CREATE), 0.1);
        r.run(hold(btn::CREATE | btn::CROSS), 0.1);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["chord [11, 43]"], "copy only: no click and no screenshot");
        r.run(hold(btn::CREATE), 0.8);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["hint true", "hint false"]);
    }

    #[test]
    fn alt_tab_holds_alt_until_idle() {
        let mut r = Rig::new("desktop");
        r.tap(btn::R1);
        r.tap(btn::R1);
        assert_eq!(r.take(), ["key 0x12 true", "chord [9]", "chord [9]"]);
        r.run(PadState::default(), 1.0);
        assert_eq!(r.take(), ["key 0x12 false"]);
    }

    #[test]
    fn vlc_controls() {
        let mut r = Rig::new("player");
        r.tap(btn::CROSS);
        r.tap(btn::RIGHT);
        assert_eq!(r.take(), ["chord [20]", "chord [12, 27]"]);
        let scrub = |r: &mut Rig, v: f32| {
            r.run(PadState { r2: v, ..Default::default() }, 2.0);
            r.run(PadState::default(), 0.1);
            r.take().len()
        };
        let (light, full) = (scrub(&mut r, 0.2), scrub(&mut r, 1.0));
        assert!(full > light * 2, "a full pull should scrub much faster: {light} vs {full}");
    }

    #[test]
    fn touchpad_moves_taps_and_ignores_finger_swaps() {
        let mut r = Rig::new("desktop");
        r.run(touch(at(1, 500, 500), None), 0.05);
        r.run(PadState::default(), 0.4);
        assert_eq!(r.take(), ["Left true", "Left false"]);
        r.run(touch(at(2, 500, 500), at(3, 900, 500)), 0.05);
        r.run(PadState::default(), 0.4);
        assert_eq!(r.take(), ["Right true", "Right false"]);
        r.run(touch(at(4, 500, 500), None), 0.3);
        r.run(touch(at(5, 1500, 900), None), 0.3);
        assert_eq!((r.log.1, r.log.2), (0, 0));
        r.run(touch(at(5, 1600, 900), None), 0.3);
        assert!(r.log.1 > 50 && r.log.2 == 0);
        r.run(PadState::default(), 0.05);
        assert!(r.take().is_empty(), "a long touch is not a tap");
    }

    #[test]
    fn tap_then_touch_drags() {
        let mut r = Rig::new("desktop");
        r.run(touch(at(1, 500, 500), None), 0.05);
        r.run(PadState::default(), 0.06);
        r.take();
        r.run(touch(at(2, 500, 500), None), 0.1);
        r.run(touch(at(2, 700, 500), None), 0.5);
        assert_eq!(r.take(), ["Left true"]);
        assert!(r.log.1 > 100);
        r.run(PadState::default(), 0.5);
        assert_eq!(r.take(), ["Left false"]);
    }

    #[test]
    fn two_fingers_scroll_with_momentum_and_pinch_zooms() {
        let mut r = Rig::new("desktop");
        for i in 0..40u16 {
            r.run(touch(at(1, 500, 300 + i * 10), at(2, 900, 300 + i * 10)), 0.004);
        }
        let during = r.take();
        assert!(during.len() > 5 && during.iter().all(|l| l == "wheel -1 0"), "{during:?}");
        r.run(PadState::default(), 2.0);
        assert!(r.take().len() > 5, "keeps rolling after the fingers lift");
        r.run(PadState::default(), 1.0);
        assert!(r.take().is_empty(), "and then stops");
        for i in 0..40u16 {
            r.run(touch(at(3, 900 - i * 10, 500), at(4, 1000 + i * 10, 500)), 0.004);
        }
        let l = r.take();
        assert!(l.len() >= 6 && l[..3] == ["key 0x11 true", "wheel 1 0", "key 0x11 false"], "{l:?}");
    }

    #[test]
    fn air_mouse_follows_a_turn_and_rests_when_still() {
        let mut r = Rig::new("desktop");
        let still = PadState { accel: [0.0, 1.0, 0.0], gyro: [0.5, -0.8, 0.0], ..Default::default() };
        r.run(still, 20.0);
        r.run(PadState { l2: 1.0, ..still }, 2.0);
        assert_eq!((r.log.1, r.log.2), (0, 0), "drifted while still");
        r.run(PadState { l2: 1.0, gyro: [0.0, -60.0, 0.0], ..still }, 0.5);
        assert!(r.log.1 > 400 && r.log.2.abs() < 20, "{} {}", r.log.1, r.log.2);
    }

    #[test]
    fn full_stick_crosses_the_screen_in_about_a_second() {
        let mut r = Rig::new("desktop");
        r.run(PadState { lx: 1.0, ..Default::default() }, 1.0);
        assert!((1500..2600).contains(&r.log.1), "{}", r.log.1);
    }

    #[test]
    fn release_all_lets_go_of_everything() {
        let mut r = Rig::new("desktop");
        r.run(hold(btn::CROSS | btn::UP | btn::R1), 0.1);
        r.take();
        let mut log = Log::default();
        r.e.release_all(&mut log);
        assert_eq!(log.0, ["Left false", "key 0x26 false", "key 0x12 false"]);
    }
}
