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

/// What the pointer looks like, which says what is under it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Cursor {
    #[default]
    Arrow,
    Text,
    Link,
}

/// The quick wheel's slots, clockwise from the top. In the settings file they are "wheel+n" and so on.
pub const SLOTS: [&str; 8] = ["n", "ne", "e", "se", "s", "sw", "w", "nw"];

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
    /// The quick wheel, with the slot the stick points at. Called again when that changes.
    fn show_wheel(&mut self, pick: Option<usize>);
    fn hide_wheel(&mut self);
    /// Text was just selected: offer to copy it. False takes the offer away.
    fn offer(&mut self, on: bool);
    /// The left button was clicked in one place. `text` if the pointer was over text there.
    fn clicked(&mut self, text: bool);
    /// Whether a menu is open, for buttons that mean something else in one.
    fn menu_open(&mut self) -> bool;
    /// Look the selected text up on the web.
    fn search_selection(&mut self);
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
    pub cursor: Cursor,
    /// The keyboard shows emojis, which come in groups.
    pub emoji: bool,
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

/// The quick wheel. Held open by its button, or left open by a tap. While it is held, the other
/// buttons are shortcuts ("create+cross").
#[derive(Default)]
struct Wheel {
    since: f64,
    shown: bool,
    /// A shortcut was used, so letting go does nothing more.
    used: bool,
    pick: Option<usize>,
    /// Left open: it waits for Cross.
    stays: bool,
    touched: f64,
    /// Whether each stick has been at rest since it opened. One that was already pushed is still
    /// pointing or scrolling, not choosing.
    rested: [bool; 2],
}

/// The left mouse button while it is down.
#[derive(Clone, Copy)]
struct Grab {
    text: bool,
    moved: f32,
    /// The second click of a double-click.
    second: bool,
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
    wheel: Option<Wheel>,
    now: f64,
    cursor: Cursor,
    profile: String,
    profile_at: f64,
    /// When the d-pad last sent an arrow, and when something last opened a menu.
    arrow_at: f64,
    talk_at: f64,
    menu_at: Option<f64>,
    grab: Option<Grab>,
    clicked_at: f64,
    offer_until: Option<f64>,
    /// The keyboard is open, but the right stick is choosing somewhere to click.
    pointing: bool,
    page: Repeater,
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

/// Like `direction`, but it holds on to the way it is going (`was`). Thumbs never push straight, and
/// a slip to the side shouldn't change rows.
fn heading(was: usize, x: f32, y: f32) -> usize {
    let along = |d| match d { 1 => -y, 2 => y, 3 => -x, 4 => x, _ => 0.0 };
    let best = if y.abs() >= x.abs() { if y < 0.0 { 1 } else { 2 } } else if x < 0.0 { 3 } else { 4 };
    let (push, side) = (along(best), x.abs().min(y.abs()));
    let holds = was != 0 && along(was) > 0.3;
    if holds && (best == was || push < 0.75 || along(was) > push * 0.45) {
        was
    } else if push > 0.55 && push > side * 1.3 {
        best
    } else {
        0
    }
}

/// The wheel slot a stick points at. It leaves the slot it was on a little late, so it doesn't flicker.
fn slot(was: Option<usize>, x: f32, y: f32) -> Option<usize> {
    if x.hypot(y) < 0.55 {
        return was;
    }
    let turn = x.atan2(-y).to_degrees().rem_euclid(360.0);
    let off = |i: usize| (turn - i as f32 * 45.0 + 180.0).rem_euclid(360.0) - 180.0;
    was.filter(|i| off(*i).abs() < 30.0).or(Some((turn / 45.0).round() as usize % 8))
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
        (self.now, self.cursor) = (now, c.cursor);
        if self.profile != c.profile {
            self.profile = c.profile.into();
            self.profile_at = now;
            self.menu_at = None;
        }
        let down = s.buttons | self.triggers(s, c);
        let passive = c.ui == Ui::None && (c.paused || is_game(c.profile));
        let gaming = passive && !c.paused && c.profile == "game";
        if (c.ui, passive, gaming) != (self.ui, self.passive, self.gaming) {
            self.release_all(out);
            self.ui = c.ui;
            self.passive = passive;
            self.gaming = gaming;
            self.consumed = down;
            self.nav = Repeater { dir: heading(0, s.lx, s.ly), next: f64::MAX };
            self.pointing = false;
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
                Ui::Keyboard => self.keyboard(s, eff, pressed, released, now, dt, c, out),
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
        self.grab = None;
        self.close_wheel(out);
        self.end_offer(out);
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
        let air = self.held.contains(&Held::Air);
        let k = &mut self.stuck;
        let moving = air || shape(s.lx, s.ly) != (0.0, 0.0) || s.touch.iter().any(Option::is_some);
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
        // Cross clicks right after pointing, so in a film it isn't one of them.
        let film = what == Reminder::Player;
        let counts = btn::SQUARE | btn::CIRCLE | btn::TRIANGLE | btn::R2 | if film { 0 } else { btn::CROSS };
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

    /// `rows` slows moving up and down, where one step too many lands somewhere else entirely.
    fn nav_dir(&mut self, s: &PadState, eff: u32, now: f64, delay: f64, every: f64, rows: bool, out: &mut dyn Out) {
        let pads = [(btn::UP, 1), (btn::DOWN, 2), (btn::LEFT, 3), (btn::RIGHT, 4)];
        let on = |d: usize| pads.iter().any(|(b, i)| *i == d && eff & b != 0);
        // Rolling onto a second d-pad button doesn't turn until the first is let go.
        let dir = if on(self.nav.dir) {
            self.nav.dir
        } else {
            (1..=4).find(|d| on(*d)).unwrap_or_else(|| heading(self.nav.dir, s.lx, s.ly))
        };
        let k = if rows && dir <= 2 { 1.9 } else { 1.0 };
        if let Some(rep) = self.nav.fire(dir, now, delay, every * k) {
            out.nav(["", "up", "down", "left", "right"][dir], rep);
        }
    }

    /// The touchpad press clicks in the deck and keyboard too, where `act` isn't running.
    fn pad_click(&mut self, eff: u32, pressed: u32, now: f64, out: &mut dyn Out) {
        let i = btn::PAD.trailing_zeros() as usize;
        if pressed & btn::PAD != 0 {
            self.mouse(Mouse::Left, true, out);
            self.held[i] = Held::Mouse(Mouse::Left);
            self.freeze_until = now + 0.12;
        } else if eff & btn::PAD == 0 {
            self.release(i, out);
        }
    }

    fn deck(&mut self, s: &PadState, eff: u32, pressed: u32, now: f64, dt: f32, c: &Ctx, out: &mut dyn Out) {
        self.nav_dir(s, eff, now, 0.38, 0.11, true, out);
        for (b, k) in [
            (btn::CROSS, "ok"),
            (btn::CIRCLE, "back"),
            (btn::SQUARE, "alt"),
            (btn::TRIANGLE, "more"),
            (btn::L1, "prev"),
            (btn::R1, "next"),
            (btn::OPTIONS, "menu"),
        ] {
            if pressed & b != 0 {
                out.nav(k, false);
            }
        }
        let page = if eff & btn::R2 != 0 { 2 } else { usize::from(eff & btn::L2 != 0) };
        if let Some(rep) = self.page.fire(page, now, 0.4, 0.12) {
            out.nav(["", "pageup", "pagedown"][page], rep);
        }
        self.pad_click(eff, pressed, now, out);
        self.stick_pointer(s.rx, s.ry, dt, c, out);
    }

    fn keyboard(
        &mut self, s: &PadState, eff: u32, pressed: u32, released: u32, now: f64, dt: f32, c: &Ctx, out: &mut dyn Out,
    ) {
        for i in (0..self.held.len()).filter(|i| released & (1 << i) != 0) {
            self.release(i, out);
        }
        if self.run_wheel(s, eff, pressed, released, now, c, out) {
            return;
        }
        self.nav_dir(s, eff, now, 0.3, 0.085, false, out);
        if self.nav.dir != 0 && std::mem::take(&mut self.pointing) {
            out.nav("keys", false);
        }
        // Once the right stick has gone to a place on screen, Cross clicks there.
        if shape(s.rx, s.ry) != (0.0, 0.0) && !std::mem::replace(&mut self.pointing, true) {
            out.nav("point", false);
        }
        for (b, k) in [
            (btn::CROSS, "ok"),
            (btn::TRIANGLE, "space"),
            (btn::R2, "enter"),
            (btn::L2, "shift"),
            (btn::L3, "caps"),
            (btn::R3, "symbols"),
            (btn::OPTIONS, "accept"),
        ] {
            if pressed & b == 0 {
                continue;
            }
            if b == btn::CROSS && self.pointing {
                self.mouse(Mouse::Left, true, out);
                self.held[0] = Held::Mouse(Mouse::Left);
            } else {
                out.nav(k, false);
            }
        }
        if released & btn::L2 != 0 {
            out.nav("unshift", false);
        }
        // The one with a microphone on it. A tap listens until the next; holding it, only while held.
        if pressed & btn::MUTE != 0 {
            self.talk_at = now;
            out.nav("talk", false);
        }
        if released & btn::MUTE != 0 && now - self.talk_at > 0.45 {
            out.nav("hush", false);
        }
        if pressed & btn::CIRCLE != 0 {
            out.set_ui(Ui::None);
        }
        // Real held keys, so they repeat like a keyboard's. With L2 held, the arrows select.
        for (b, vk, name) in [(btn::SQUARE, 0x08u16, "erased"), (btn::L1, 0x25, "moved"), (btn::R1, 0x27, "moved")] {
            if pressed & b == 0 {
                continue;
            }
            let i = b.trailing_zeros() as usize;
            if vk != 0x08 && c.emoji {
                out.nav(if vk == 0x25 { "prev" } else { "next" }, false);
            } else if vk != 0x08 && eff & btn::L2 != 0 {
                let keys = vec![VK_SHIFT, vk];
                out.chord(&keys);
                self.held[i] = Held::Repeat { keys, next: now + 0.35, every: 0.045 };
                out.nav("selected", false);
            } else {
                out.key(vk, true);
                self.held[i] = Held::Key { vk, next: now + 0.35 };
                out.nav(name, false);
            }
        }
        self.repeat_held(s, now, out);
        self.pad_click(eff, pressed, now, out);
        // The right stick points, to pick another field without closing the keyboard.
        self.stick_pointer(s.rx, s.ry, dt, c, out);
    }

    // --- acting on the PC ---------------------------------------------------------------------

    fn act(&mut self, s: &PadState, pressed: u32, released: u32, now: f64, dt: f32, c: &Ctx, out: &mut dyn Out) {
        for i in (0..self.held.len()).filter(|i| released & (1 << i) != 0) {
            self.release(i, out);
        }
        if self.offer_until.is_some_and(|t| now >= t) {
            self.end_offer(out);
        }
        if self.run_wheel(s, self.prev, pressed, released, now, c, out) {
            self.repeat_held(s, now, out);
            return;
        }
        for (i, name) in BUTTONS.iter().enumerate().take(18).filter(|(i, _)| pressed & (1 << i) != 0) {
            if self.switcher_press(name, now, out) || self.offer_press(name, now, c, out) {
                continue;
            }
            // A stick that is pushed over clicks by accident.
            let (x, y) = if *name == "l3" { (s.lx, s.ly) } else { (s.rx, s.ry) };
            if matches!(*name, "l3" | "r3") && x.hypot(y) > 0.5 {
                continue;
            }
            // Pressing with two fingers on the touchpad right-clicks, like a laptop's.
            let two = *name == "pad" && s.touch.iter().flatten().count() == 2;
            let action = if two { "click.right" } else { self.meant(name, c.cfg.action(c.profile, name), c, out) };
            if matches!(*name, "up" | "down" | "left" | "right") {
                self.arrow_at = now;
            }
            self.press(i, name, action, now, c, out);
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

    /// What Cross and Circle should do just now. Cross clicks where you point and picks what you moved
    /// to with the d-pad; Circle closes a menu before it goes back.
    fn meant<'a>(&mut self, name: &str, action: &'a str, c: &Ctx, out: &mut dyn Out) -> &'a str {
        let (now, pointed) = (self.now, self.stuck.pointed_at);
        let in_menu = |e: &Engine, out: &mut dyn Out| e.menu_at.is_some_and(|t| now - t < 20.0) || out.menu_open();
        match (name, action) {
            ("cross", "key:enter") if c.profile == "menu" && pointed > self.arrow_at.max(self.profile_at) => "click.left",
            ("cross", "click.left") if self.arrow_at > pointed && in_menu(self, out) => "key:enter",
            // A film hides the pointer again soon after it stops, and Cross goes back to pausing.
            ("cross", "key:space" | "player.toggle") if self.stuck.pointed > 0.1 && now - pointed < 2.5 => "click.left",
            (_, "back") if in_menu(self, out) => "key:esc",
            (_, "back") if c.profile == "browser" || c.exe == "explorer.exe" => "key:alt+left",
            (_, "back") => "key:esc",
            _ => action,
        }
    }

    // --- the quick wheel ----------------------------------------------------------------------

    /// True while the wheel has the pad to itself.
    fn run_wheel(
        &mut self, s: &PadState, eff: u32, pressed: u32, released: u32, now: f64, c: &Ctx, out: &mut dyn Out,
    ) -> bool {
        const HOLD: f64 = 0.35;
        if self.wheel.is_none() && pressed & btn::CREATE != 0 {
            self.end_offer(out);
            self.wheel = Some(Wheel { since: now, touched: now, ..Default::default() });
        } else if self.wheel.as_ref().is_some_and(|w| w.stays && pressed & (btn::CREATE | btn::CIRCLE) != 0) {
            self.close_wheel(out);
            self.consumed |= pressed;
            return true;
        }
        let Some(w) = &mut self.wheel else { return false };

        let was = w.pick;
        for (i, (x, y)) in [(s.lx, s.ly), (s.rx, s.ry)].into_iter().enumerate() {
            w.rested[i] |= x.hypot(y) < 0.2;
            if w.rested[i] && x.hypot(y) >= 0.55 {
                w.pick = slot(w.pick, x, y);
                w.touched = now;
            }
        }
        let on = |b: u32| f32::from(eff & b != 0);
        if w.stays && pressed & (btn::UP | btn::DOWN | btn::LEFT | btn::RIGHT) != 0 {
            let (x, y) = (on(btn::RIGHT) - on(btn::LEFT), on(btn::DOWN) - on(btn::UP));
            if (x, y) != (0.0, 0.0) {
                w.pick = slot(None, x, y);
                w.touched = now;
            }
        }
        let mut chosen = false;
        if w.stays {
            chosen = pressed & (btn::CROSS | btn::R2) != 0 && w.pick.is_some();
            if now - w.touched > 8.0 {
                self.close_wheel(out);
                return true;
            }
        } else if released & btn::CREATE != 0 {
            if w.used {
                self.wheel = None;
                return true;
            }
            chosen = w.pick.is_some();
            if !chosen && now - w.since < HOLD && c.ui == Ui::Keyboard {
                self.close_wheel(out);
                out.nav("emoji", false);
                return true;
            }
            if !chosen && now - w.since < HOLD {
                let action = c.cfg.action(c.profile, "create");
                if action == "wheel" && w.shown {
                    (w.stays, w.touched) = (true, now);
                    return true;
                }
                self.close_wheel(out);
                self.press(CREATE, "create", action, now, c, out);
                self.release(CREATE, out);
                return true;
            }
            if !chosen {
                self.close_wheel(out);
                return true;
            }
        } else if pressed & btn::CIRCLE != 0 && w.pick.is_some() {
            w.used = true;
            w.pick = None;
            if std::mem::take(&mut w.shown) {
                out.hide_wheel();
            }
            return true;
        } else if pressed & btn::CROSS != 0 && w.pick.is_some() {
            chosen = true;
        } else if pressed & !btn::CREATE != 0 {
            w.used = true;
            if std::mem::take(&mut w.shown) {
                out.hide_wheel();
            }
            for (i, name) in BUTTONS.iter().enumerate().take(18).filter(|(i, _)| *i != CREATE && pressed & (1 << i) != 0) {
                let action = c.cfg.action(c.profile, &format!("create+{name}"));
                self.press(i, name, action, now, c, out);
            }
            return true;
        }
        if chosen {
            let action = c.cfg.action(c.profile, &format!("wheel+{}", SLOTS[w.pick.unwrap_or(0)]));
            let held = !w.stays && released & btn::CREATE == 0;
            self.close_wheel(out);
            if held {
                // Chosen with Cross; letting go of Create afterwards does nothing.
                self.wheel = Some(Wheel { since: now, used: true, ..Default::default() });
            }
            self.press(CREATE, "create", action, now, c, out);
            self.release(CREATE, out);
            return true;
        }
        // While typing, a tap is for emojis, so the wheel waits until it's clearly held.
        let wait = if c.ui == Ui::Keyboard && w.pick.is_none() { HOLD } else { 0.16 };
        if !w.used && (!w.shown && now - w.since > wait || w.shown && was != w.pick) {
            w.shown = true;
            out.show_wheel(w.pick);
        }
        true
    }

    fn close_wheel(&mut self, out: &mut dyn Out) {
        if self.wheel.take().is_some_and(|w| w.shown) {
            out.hide_wheel();
        }
    }

    // --- selected text ------------------------------------------------------------------------

    fn end_offer(&mut self, out: &mut dyn Out) {
        if self.offer_until.take().is_some() {
            out.offer(false);
        }
    }

    /// While the offer to copy is up, the buttons it names do that.
    fn offer_press(&mut self, name: &str, now: f64, c: &Ctx, out: &mut dyn Out) -> bool {
        if self.offer_until.is_none() {
            return false;
        }
        self.end_offer(out);
        let action = match name {
            "triangle" => "key:ctrl+c",
            "square" if c.profile == "browser" => "search",
            "square" => "key:ctrl+x",
            "circle" => return true,
            _ => return false,
        };
        self.press(CREATE, "create", action, now, c, out);
        self.release(CREATE, out);
        true
    }

    /// Every mouse button goes through here, to notice text being selected and menus opening.
    fn mouse(&mut self, b: Mouse, down: bool, out: &mut dyn Out) {
        out.button(b, down);
        match (b, down) {
            (Mouse::Right, true) => self.menu_at = Some(self.now),
            (Mouse::Left, true) => {
                self.menu_at = None;
                let second = self.now - self.clicked_at < 0.5 && self.clicked_at > 0.0;
                self.grab = Some(Grab { text: self.cursor == Cursor::Text, moved: 0.0, second });
            }
            (Mouse::Left, false) => {
                let Some(g) = self.grab.take() else { return };
                let still = g.moved < 12.0;
                self.clicked_at = if still { self.now } else { 0.0 };
                let working = self.ui == Ui::None && matches!(self.profile.as_str(), "desktop" | "browser");
                if working && g.text && (!still || g.second) {
                    self.offer_until = Some(self.now + 6.0);
                    out.offer(true);
                } else if still && self.ui != Ui::Deck {
                    out.clicked(g.text);
                }
            }
            _ => {}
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
        let button = match action {
            "click.left" => Some(Mouse::Left),
            "click.right" => Some(Mouse::Right),
            "click.middle" => Some(Mouse::Middle),
            _ => None,
        };
        if let Some(b) = button {
            self.mouse(b, true, out);
            self.held[i] = Held::Mouse(b);
            if name == "pad" {
                // Pressing the touchpad nudges the finger; don't let that move the pointer.
                self.freeze_until = now + 0.12;
            }
            return;
        }
        match action {
            "key:enter" | "key:esc" => self.menu_at = None,
            // The clipboard's history is a list to move through, like a menu.
            "key:win+v" => self.menu_at = Some(now),
            _ => {}
        }
        self.held[i] = match action {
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
            "voice" => {
                out.set_ui(Ui::Keyboard);
                out.nav("talk", false);
                Held::Idle
            }
            "address" => {
                out.chord(&[VK_CTRL, 0x4c]);
                out.set_ui(Ui::Keyboard);
                Held::Idle
            }
            "search" => {
                out.search_selection();
                Held::Idle
            }
            "wheel" => {
                self.wheel = Some(Wheel { since: now, touched: now, stays: true, shown: true, ..Default::default() });
                out.show_wheel(None);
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
    }

    fn release(&mut self, i: usize, out: &mut dyn Out) {
        match std::mem::take(&mut self.held[i]) {
            Held::Mouse(b) => self.mouse(b, false, out),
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
        if let Some(g) = &mut self.grab {
            g.moved += dx.hypot(dy);
        }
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
        let slow = if self.held.contains(&Held::Precise) {
            0.3
        } else if self.grab.is_some_and(|g| g.text) {
            0.55
        } else if c.cfg.link_brake && c.cursor == Cursor::Link && self.grab.is_none() {
            // Links hold on to the pointer a little, unless it is only passing over them.
            0.5 + 0.5 * ((x.hypot(y) - 0.7) / 0.25).clamp(0.0, 1.0)
        } else {
            1.0
        };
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
                self.mouse(Mouse::Left, true, out);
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
            self.mouse(Mouse::Left, false, out);
            return;
        }
        let tap = now - self.touch.started < 0.2
            && self.touch.travel < 45.0
            && !self.touch.pressed
            && self.touch.gesture == Gesture::Undecided;
        if tap && c.cfg.tap_to_click {
            let two = self.touch.fingers == 2;
            let b = if two { Mouse::Right } else { Mouse::Left };
            self.mouse(b, true, out);
            self.mouse(b, false, out);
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
    struct Log(Vec<String>, i32, i32, Option<u32>, bool);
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
        fn show_wheel(&mut self, pick: Option<usize>) {
            self.0.push(format!("wheel at {}", pick.map_or("-", |i| SLOTS[i])));
        }
        fn hide_wheel(&mut self) {
            self.0.push("wheel gone".into());
        }
        fn offer(&mut self, on: bool) {
            self.0.push(format!("offer {on}"));
        }
        fn clicked(&mut self, text: bool) {
            if text {
                self.0.push("clicked text".into());
            }
        }
        fn menu_open(&mut self) -> bool {
            self.4
        }
        fn search_selection(&mut self) {
            self.0.push("search".into());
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
        cursor: Cursor,
        emoji: bool,
        exe: &'static str,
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
                cursor: Cursor::Arrow,
                emoji: false,
                exe: "vlc.exe",
            };
            r.run(PadState::default(), 0.02);
            r
        }
        fn run(&mut self, s: PadState, secs: f64) {
            for _ in 0..(secs * 250.0).round() as usize {
                self.t += 0.004;
                let c = Ctx {
                    profile: self.profile,
                    exe: self.exe,
                    cfg: &self.cfg,
                    ui: self.ui,
                    paused: self.paused,
                    on_taskbar: self.on_taskbar,
                    cursor: self.cursor,
                    emoji: self.emoji,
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
            r.tap(btn::SQUARE);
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

    fn stick(x: f32, y: f32) -> PadState {
        PadState { rx: x, ry: y, ..Default::default() }
    }

    #[test]
    fn holding_create_and_flicking_does_what_the_wheel_shows() {
        let mut r = Rig::new("desktop");
        r.run(hold(btn::CREATE), 0.3);
        r.run(PadState { buttons: btn::CREATE, ..stick(-1.0, 0.1) }, 0.1);
        r.run(PadState { buttons: btn::CREATE, ..stick(0.9, 0.1) }, 0.1);
        // The stick springs back before the button comes up.
        r.run(hold(btn::CREATE), 0.05);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["wheel at -", "wheel at w", "wheel at e", "wheel gone", "chord [11, 56]"]);
        // Quick enough, it never shows.
        r.run(hold(btn::CREATE), 0.02);
        r.run(PadState { buttons: btn::CREATE, ..stick(-1.0, 0.0) }, 0.05);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["chord [11, 43]"]);
        // Read it and let go: nothing happens.
        r.run(hold(btn::CREATE), 0.8);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["wheel at -", "wheel gone"]);
        // Circle takes a choice back.
        r.run(hold(btn::CREATE), 0.3);
        r.run(PadState { buttons: btn::CREATE, ..stick(1.0, 0.0) }, 0.1);
        r.run(hold(btn::CREATE | btn::CIRCLE), 0.1);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["wheel at -", "wheel at e", "wheel gone"]);
    }

    #[test]
    fn a_tap_leaves_the_wheel_open_for_the_d_pad() {
        let mut r = Rig::new("browser");
        r.tap(btn::CREATE);
        assert_eq!(r.take(), ["wheel at -"]);
        r.tap(btn::UP);
        r.run(hold(btn::UP), 0.05);
        r.run(hold(btn::UP | btn::RIGHT), 0.05);
        r.run(PadState::default(), 0.05);
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["wheel at n", "wheel at ne", "wheel gone", "chord [11, 54]"], "a new tab, and no click");
        r.tap(btn::CREATE);
        r.tap(btn::CIRCLE);
        assert_eq!(r.take(), ["wheel at -", "wheel gone"], "and no going back");
        r.tap(btn::CREATE);
        r.run(PadState::default(), 9.0);
        assert_eq!(r.take(), ["wheel at -", "wheel gone"]);
    }

    #[test]
    fn create_with_a_button_is_a_shortcut() {
        let mut r = Rig::new("desktop");
        r.run(hold(btn::CREATE), 0.1);
        r.run(hold(btn::CREATE | btn::CROSS), 0.1);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["chord [11, 43]"], "copy only: no click and no wheel");
        // Still pointing when Create goes down: that stick isn't choosing.
        r.run(PadState { lx: 0.9, ..Default::default() }, 0.1);
        r.run(PadState { lx: 0.9, buttons: btn::CREATE, ..Default::default() }, 0.5);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["wheel at -", "wheel gone"]);
    }

    #[test]
    fn selecting_text_offers_to_copy_it() {
        let mut r = Rig::new("desktop");
        r.cursor = Cursor::Text;
        let drag = |r: &mut Rig| {
            r.run(hold(btn::CROSS), 0.05);
            r.run(PadState { lx: 0.7, buttons: btn::CROSS, ..Default::default() }, 0.5);
            r.run(PadState::default(), 0.1);
        };
        drag(&mut r);
        assert_eq!(r.take(), ["Left true", "Left false", "offer true"]);
        r.tap(btn::TRIANGLE);
        assert_eq!(r.take(), ["offer false", "chord [11, 43]"]);
        r.tap(btn::TRIANGLE);
        assert_eq!(r.take(), ["ui Keyboard"], "and Triangle is itself again");
        drag(&mut r);
        r.take();
        r.tap(btn::CIRCLE);
        assert_eq!(r.take(), ["offer false"], "just closes the offer");
        drag(&mut r);
        r.take();
        r.run(PadState::default(), 7.0);
        assert_eq!(r.take(), ["offer false"]);
        // Dragging a window about is not selecting.
        r.cursor = Cursor::Arrow;
        drag(&mut r);
        assert_eq!(r.take(), ["Left true", "Left false"]);
    }

    #[test]
    fn clicking_text_once_may_be_a_text_box_and_twice_selects_a_word() {
        let mut r = Rig::new("browser");
        r.cursor = Cursor::Text;
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["Left true", "Left false", "clicked text"]);
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["Left true", "Left false", "offer true"]);
        r.tap(btn::SQUARE);
        assert_eq!(r.take(), ["offer false", "search"]);
    }

    #[test]
    fn cross_picks_what_the_d_pad_moved_to_in_a_menu() {
        let mut r = Rig::new("desktop");
        r.run(PadState { lx: 0.8, ..Default::default() }, 0.2);
        r.tap(btn::SQUARE);
        r.tap(btn::DOWN);
        r.take();
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["chord [d]"]);
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["Left true", "Left false"], "the menu is gone");
        r.log.4 = true;
        r.tap(btn::DOWN);
        r.take();
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["chord [d]"], "a menu Windows says is open");
        r.run(PadState { lx: 0.8, ..Default::default() }, 0.2);
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["Left true", "Left false"], "pointing at it wins again");
        // In Start it is the other way round: Cross is Enter unless something was pointed at.
        r.log.4 = false;
        r.profile = "menu";
        r.tap(btn::CROSS);
        r.run(PadState { lx: 0.8, ..Default::default() }, 0.2);
        r.tap(btn::CROSS);
        assert_eq!(r.take(), ["chord [d]", "Left true", "Left false"]);
    }

    #[test]
    fn circle_closes_a_menu_before_it_goes_back() {
        let mut r = Rig::new("browser");
        r.tap(btn::SQUARE);
        r.take();
        r.tap(btn::CIRCLE);
        r.tap(btn::CIRCLE);
        assert_eq!(r.take(), ["chord [1b]", "chord [12, 25]"]);
        r.profile = "desktop";
        r.exe = "explorer.exe";
        r.tap(btn::CIRCLE);
        r.exe = "notepad.exe";
        r.tap(btn::CIRCLE);
        assert_eq!(r.take(), ["chord [12, 25]", "chord [1b]"]);
    }

    #[test]
    fn cross_clicks_in_a_film_right_after_pointing() {
        for (profile, pause) in [("webvideo", "key 0x20 true"), ("player", "chord [20]")] {
            let mut r = Rig::new(profile);
            r.run(PadState { lx: 0.8, ..Default::default() }, 0.4);
            r.tap(btn::CROSS);
            assert_eq!(r.take(), ["Left true", "Left false"], "Skip intro");
            r.run(PadState::default(), 3.0);
            r.run(hold(btn::CROSS), 0.05);
            assert_eq!(r.take(), [pause]);
        }
    }

    #[test]
    fn a_slip_to_the_side_does_not_change_rows() {
        let mut r = Rig::new("desktop");
        r.ui = Ui::Deck;
        r.run(PadState::default(), 0.05);
        // Pushed right, rolling up to 45 degrees and back, then sprung home.
        for (x, y) in [(0.9, 0.1), (0.8, -0.5), (0.7, -0.7), (0.9, -0.3), (0.4, -0.35), (0.0, -0.1)] {
            r.run(PadState { lx: x, ly: y, ..Default::default() }, 0.05);
        }
        assert_eq!(r.take(), ["nav right false"]);
        // Pushed straight at a corner, it waits to see which way is meant.
        r.run(PadState { lx: 0.7, ly: 0.7, ..Default::default() }, 0.1);
        assert!(r.take().is_empty());
        r.run(PadState { lx: 0.3, ly: 0.9, ..Default::default() }, 0.1);
        // A real turn still counts, without going back to the middle.
        r.run(PadState { lx: 0.95, ly: 0.1, ..Default::default() }, 0.1);
        assert_eq!(r.take(), ["nav down false", "nav right false"]);
        r.run(PadState::default(), 0.05);
        r.run(hold(btn::RIGHT), 0.05);
        r.run(hold(btn::RIGHT | btn::UP), 0.05);
        r.run(hold(btn::RIGHT), 0.05);
        assert_eq!(r.take(), ["nav right false"], "nor does a thumb rolling over the d-pad");
    }

    #[test]
    fn holding_down_moves_through_rows_slower_than_along_them() {
        let steps = |b: u32| {
            let mut r = Rig::new("desktop");
            r.ui = Ui::Deck;
            r.run(PadState::default(), 0.05);
            r.run(hold(b), 1.5);
            r.take().len()
        };
        let (along, rows) = (steps(btn::RIGHT), steps(btn::DOWN));
        assert!(rows >= 5 && along > rows + 3, "{along} {rows}");
    }

    #[test]
    fn the_keyboard_clicks_where_the_right_stick_went() {
        let mut r = Rig::new("desktop");
        r.ui = Ui::Keyboard;
        r.run(PadState::default(), 0.05);
        r.tap(btn::CROSS);
        r.run(stick(0.8, 0.0), 0.2);
        r.tap(btn::CROSS);
        r.tap(btn::LEFT);
        r.tap(btn::CROSS);
        assert_eq!(
            r.take(),
            ["nav ok false", "nav point false", "Left true", "Left false", "nav left false", "nav keys false", "nav ok false"]
        );
        r.tap(btn::L1);
        r.run(PadState { l2: 1.0, ..Default::default() }, 0.05);
        r.run(PadState { l2: 1.0, buttons: btn::R1, ..Default::default() }, 0.05);
        r.run(PadState::default(), 0.05);
        assert_eq!(
            r.take(),
            ["key 0x25 true", "nav moved false", "key 0x25 false", "nav shift false", "chord [10, 27]", "nav selected false", "nav unshift false"]
        );
    }

    #[test]
    fn create_shows_emojis_and_l1_r1_turn_their_pages() {
        let mut r = Rig::new("desktop");
        r.ui = Ui::Keyboard;
        r.run(PadState::default(), 0.05);
        r.tap(btn::CREATE);
        assert_eq!(r.take(), ["nav emoji false"], "and no glimpse of the wheel");
        r.run(hold(btn::CREATE), 0.5);
        r.run(PadState { buttons: btn::CREATE, ..stick(-1.0, 0.1) }, 0.1);
        r.run(PadState::default(), 0.1);
        assert_eq!(r.take(), ["wheel at -", "wheel at w", "wheel gone", "chord [11, 43]"], "held, it still copies");
        r.emoji = true;
        r.tap(btn::R1);
        r.tap(btn::L1);
        r.tap(btn::L2);
        assert_eq!(r.take()[..2], ["nav next false", "nav prev false"], "not the arrow keys of what is typed in");
        r.emoji = false;
        r.tap(btn::R1);
        assert!(r.take().iter().any(|l| l.starts_with("key 0x27")), "back to letters, back to moving in the text");
    }

    #[test]
    fn mute_talks_while_the_keyboard_is_open() {
        let mut r = Rig::new("desktop");
        r.ui = Ui::Keyboard;
        r.run(PadState::default(), 0.05);
        r.tap(btn::MUTE);
        assert_eq!(r.take(), ["nav talk false"], "a tap goes on listening");
        r.run(PadState { buttons: btn::MUTE, ..Default::default() }, 0.8);
        r.run(PadState::default(), 0.05);
        assert_eq!(r.take(), ["nav talk false", "nav hush false"], "holding stops when let go");
    }

    #[test]
    fn a_stick_that_is_pushed_over_does_not_click() {
        let mut r = Rig::new("browser");
        r.run(PadState { lx: 0.9, buttons: btn::L3, ..Default::default() }, 0.1);
        r.run(PadState::default(), 0.1);
        assert!(r.take().is_empty());
        r.tap(btn::L3);
        assert_eq!(r.take(), ["Middle true", "Middle false"]);
    }

    #[test]
    fn links_slow_the_pointer_unless_it_is_rushing_past() {
        let go = |cursor, x| {
            let mut r = Rig::new("browser");
            r.cursor = cursor;
            r.run(PadState { lx: x, ..Default::default() }, 0.4);
            r.log.1
        };
        assert!(go(Cursor::Link, 0.6) * 10 < go(Cursor::Arrow, 0.6) * 6);
        assert_eq!(go(Cursor::Link, 1.0), go(Cursor::Arrow, 1.0));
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
