//! The live side: the pad thread, the foreground watcher, and showing or hiding the overlays.

use crate::config::{self, Config};
use crate::engine::{is_game, Ctx, Cursor, Engine, Out, Reminder, Ui, SLOTS};
use crate::gamepad::{Driver, Gamepad};
use crate::inject::{self, Mouse};
use crate::pad::{Output, Pad, PadState, Report, Trigger, BUTTONS};
use crate::{padmic, padsound};
use crate::shell;
use crate::text::{self, Clip, Field};
use serde::Serialize;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Status {
    pub connected: bool,
    pub bluetooth: bool,
    pub battery: Option<u8>,
    pub charging: bool,
    pub profile: String,
    pub profile_label: String,
    pub app: String,
    pub exe: String,
    pub paused: bool,
    /// Whether games can be offered an Xbox pad.
    pub driver: Driver,
}

#[derive(Clone, Debug)]
struct Front {
    exe: String,
    profile: String,
}

pub struct Shared {
    /// Swapped whole, so the pad thread never holds the lock while it works.
    pub config: RwLock<Arc<Config>>,
    pub status: Mutex<Status>,
    pub paused: AtomicBool,
    /// The Controls screen wants to see raw input.
    pub watch: AtomicBool,
    ui: AtomicU8,
    ui_gen: AtomicU32,
    hud_gen: AtomicU32,
    front: Mutex<Front>,
    /// The last foreground window that wasn't ours.
    pub last_window: AtomicIsize,
    rumble: Mutex<Option<(u8, u8, u64)>>,
    pub pad_serial: Mutex<Option<String>>,
    pub gamepad: Gamepad,
    clicks: AtomicU32,
    /// The keyboard shows emojis.
    pub emoji: AtomicBool,
    /// The keyboard opened by itself, so it also closes by itself.
    auto_keyboard: AtomicBool,
    pub typing_password: AtomicBool,
    /// Where that is on the screen, as far as is known.
    typed_into: Mutex<Option<RECT>>,
    /// What will be typed into is at the top of the screen.
    keyboard_low: AtomicBool,
    /// The keyboard is at the top, out of the way of what is typed into.
    keyboard_top: AtomicBool,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            config: RwLock::new(Arc::new(Config::load())),
            status: Mutex::new(Status {
                profile: "desktop".into(),
                profile_label: "Desktop".into(),
                ..Default::default()
            }),
            paused: AtomicBool::new(false),
            watch: AtomicBool::new(false),
            ui: AtomicU8::new(0),
            ui_gen: AtomicU32::new(0),
            hud_gen: AtomicU32::new(0),
            front: Mutex::new(Front { exe: String::new(), profile: "desktop".into() }),
            last_window: AtomicIsize::new(0),
            rumble: Mutex::new(None),
            pad_serial: Mutex::new(None),
            gamepad: Gamepad::start(),
            clicks: AtomicU32::new(0),
            emoji: AtomicBool::new(false),
            auto_keyboard: AtomicBool::new(false),
            typing_password: AtomicBool::new(false),
            typed_into: Mutex::new(None),
            keyboard_low: AtomicBool::new(false),
            keyboard_top: AtomicBool::new(false),
        }
    }

    pub fn ui(&self) -> Ui {
        match self.ui.load(Relaxed) {
            1 => Ui::Deck,
            2 => Ui::Keyboard,
            _ => Ui::None,
        }
    }

    pub fn rumble(&self, strong: u8, weak: u8, ms: u64) {
        if self.config.read().unwrap().haptics {
            *self.rumble.lock().unwrap() = Some((strong, weak, ms));
        }
    }
}

pub fn shared(app: &AppHandle) -> tauri::State<'_, Shared> {
    app.state::<Shared>()
}

fn update_status(app: &AppHandle, f: impl FnOnce(&mut Status)) {
    let sh = shared(app);
    let mut s = sh.status.lock().unwrap();
    let before = s.clone();
    f(&mut s);
    if *s != before {
        let _ = app.emit("status", s.clone());
    }
}

// --- overlays ---------------------------------------------------------------------------------

fn front_window(app: &AppHandle) -> windows::Win32::Foundation::HWND {
    shell::hwnd(shared(app).last_window.load(Relaxed))
}

pub fn set_ui(app: &AppHandle, ui: Ui) {
    let sh = shared(app);
    let before = sh.ui();
    if before == ui {
        return;
    }
    let gen = sh.ui_gen.fetch_add(1, Relaxed) + 1;
    if ui == Ui::Deck && sh.front.lock().unwrap().profile == "menu" {
        // Start and Search draw above every normal window, so close them first.
        inject::chord(&[0x1b]);
    }
    if before == Ui::Keyboard {
        crate::voice::talk(app, false);
    }
    if ui != Ui::Keyboard {
        sh.auto_keyboard.store(false, Relaxed);
        sh.typing_password.store(false, Relaxed);
        sh.emoji.store(false, Relaxed);
    }
    sh.ui.store(match ui { Ui::None => 0, Ui::Deck => 1, Ui::Keyboard => 2 }, Relaxed);

    let old = match before { Ui::Deck => Some("deck"), Ui::Keyboard => Some("osk"), Ui::None => None };
    if let Some(label) = old {
        sh.watch.store(false, Relaxed);
        let _ = app.emit_to(label, "open", false);
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(160));
            let reopened = shared(&app).ui_gen.load(Relaxed) != gen && shared(&app).ui() == before;
            if !reopened {
                if let Some(w) = app.get_webview_window(label) {
                    let _ = w.hide();
                }
            }
        });
    }
    let new = match ui { Ui::Deck => "deck", Ui::Keyboard => "osk", Ui::None => {
        // Clicking an overlay can make it the active window; give the focus back.
        let last = front_window(app);
        unsafe {
            if shell::window_pid(GetForegroundWindow()) == std::process::id() && !last.is_invalid() {
                shell::activate(last);
            }
        }
        return;
    } };
    if let Some(w) = app.get_webview_window(new) {
        let m = shell::monitor_rect(front_window(app), ui == Ui::Keyboard);
        let (mw, mh) = (m.right - m.left, m.bottom - m.top);
        if ui == Ui::Deck {
            let _ = w.set_position(PhysicalPosition::new(m.left, m.top));
            let _ = w.set_size(PhysicalSize::new(mw as u32, mh as u32));
        } else {
            crate::voice::warm(app);
            let app = app.clone();
            std::thread::spawn(move || open_keyboard(&app, gen));
            return;
        }
        let _ = w.show();
        let _ = w.set_always_on_top(true);
        let _ = app.emit_to(new, "open", true);
    }
}

/// Shows the keyboard where it leaves what is typed into in view. Only the other program knows where
/// that is, and it may be slow to say, so it isn't waited for long.
fn open_keyboard(app: &AppHandle, gen: u32) {
    let sh = shared(app);
    let Some(w) = app.get_webview_window("osk") else { return };
    let low = sh.keyboard_low.swap(false, Relaxed);
    let work = shell::monitor_rect(front_window(app), true);
    // Until it is known, the pointer was probably just used to pick it.
    sh.keyboard_top.store(!low && inject::cursor().1 > work.top + (work.bottom - work.top) * 55 / 100, Relaxed);
    let mut typed_into = None;
    if !low && sh.front.lock().unwrap().profile != "menu" {
        let (tell, told) = std::sync::mpsc::channel();
        text::ask_spot(move |s| { let _ = tell.send(s); });
        let spot = told.recv_timeout(Duration::from_millis(150)).ok().flatten();
        typed_into = spot.and_then(|s| in_view(s, work));
    }
    *sh.typed_into.lock().unwrap() = typed_into;
    if sh.ui_gen.load(Relaxed) != gen {
        return;
    }
    place_keyboard(app);
    let _ = w.show();
    let _ = w.set_always_on_top(true);
    let _ = app.emit_to("osk", "open", true);
    // It was closed in the meantime.
    if sh.ui_gen.load(Relaxed) != gen && sh.ui() != Ui::Keyboard {
        let _ = app.emit_to("osk", "open", false);
        let _ = w.hide();
    }
}

/// The part of it that has to stay in view: a text box, or only the line in a whole page of text.
fn in_view(s: text::Spot, work: RECT) -> Option<RECT> {
    let tall = s.field.bottom - s.field.top > (work.bottom - work.top) * 35 / 100;
    let part = if tall { s.line? } else { s.field };
    covers(&work, &part).then_some(part)
}

fn covers(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// Moves the open keyboard if it hides what is typed into now.
pub fn keep_clear(app: &AppHandle, spot: Option<text::Spot>) {
    let sh = shared(app);
    if sh.ui() != Ui::Keyboard || sh.front.lock().unwrap().profile == "menu" {
        return;
    }
    let work = shell::monitor_rect(front_window(app), true);
    let Some(part) = spot.and_then(|s| in_view(s, work)) else { return };
    *sh.typed_into.lock().unwrap() = Some(part);
    let Some(w) = app.get_webview_window("osk") else { return };
    if let (Ok(p), Ok(s)) = (w.outer_position(), w.outer_size()) {
        let now = RECT { left: p.x, top: p.y, right: p.x + s.width as i32, bottom: p.y + s.height as i32 };
        if covers(&now, &part) {
            place_keyboard(app);
        }
    }
}

/// Start and Search draw above every normal window, so the keyboard stands beside them.
fn place_keyboard(app: &AppHandle) {
    let sh = shared(app);
    let Some(w) = app.get_webview_window("osk") else { return };
    let menu = sh.front.lock().unwrap().profile == "menu";
    let over = menu.then(|| shell::frame(unsafe { GetForegroundWindow() }));
    let work = shell::monitor_rect(front_window(app), true);
    let typed_into = sh.typed_into.lock().unwrap().filter(|_| !menu);
    let k = keyboard_place(work, over, typed_into, sh.keyboard_top.load(Relaxed));
    let _ = w.set_position(PhysicalPosition::new(k.left, k.top));
    let _ = w.set_size(PhysicalSize::new((k.right - k.left) as u32, (k.bottom - k.top) as u32));
}

/// Low, or else high, whichever leaves `typed_into` in view. If that isn't known, `top` decides.
fn keyboard_place(work: RECT, over: Option<RECT>, typed_into: Option<RECT>, top: bool) -> RECT {
    let (mw, mh) = (work.right - work.left, work.bottom - work.top);
    let (mut w, h) = ((mw * 60 / 100).max(900).min(mw), (mh * 52 / 100).max(470).min(mh));
    let (mut from, mut to, mut floor) = (work.left, work.right, work.bottom);
    if let Some(o) = over {
        let (left, right) = (o.left - work.left, work.right - o.right);
        let side = left.max(right);
        // Something that covers the whole screen has no side.
        if side >= 320 && side < mw {
            (from, to) = if right >= left { (o.right, work.right) } else { (work.left, o.left) };
            w = w.min(side - 24);
            // A taskbar that hides itself comes out with Start, which ends where it begins.
            if o.bottom > work.bottom - mh / 5 {
                floor = floor.min(o.bottom);
            }
        }
    }
    // In a slim gap its keys would become tall and thin.
    let h = h.min(w * 88 / 100);
    let x = from + (to - from - w) / 2;
    let (low, high) = (floor - h - 12, work.top + 12);
    let at = |y| RECT { left: x, top: y, right: x + w, bottom: y + h };
    let Some(t) = typed_into else { return at(if top { high } else { low }) };
    const GAP: i32 = 8;
    let t = RECT { top: t.top - GAP, bottom: t.bottom + GAP, ..t };
    if let Some(y) = [low, high].into_iter().find(|&y| !covers(&at(y), &t)) {
        return at(y);
    }
    // It's in the middle: a smaller one, on the side with more room.
    let (above, below) = (t.top - high, floor - 12 - t.bottom);
    let small = above.max(below).clamp(h * 55 / 100, h);
    let (w, x) = (w * small / h, x + (w - w * small / h) / 2);
    let y = if above > below { t.top - small } else { t.bottom }.clamp(high, floor - 12 - small);
    RECT { left: x, top: y, right: x + w, bottom: y + small }
}

/// Where a notice goes.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    /// Low in the middle of the screen.
    Low,
    /// Just under the pointer, or above it near the bottom of the screen.
    Pointer,
    /// Around the pointer.
    Wheel,
}

fn show_hud(app: &AppHandle, mut payload: serde_json::Value, spot: Spot, ms: Option<u64>) {
    let sh = shared(app);
    let gen = sh.hud_gen.fetch_add(1, Relaxed) + 1;
    if let Some(w) = app.get_webview_window("hud") {
        let (px, py) = inject::cursor();
        let m = if spot == Spot::Low { shell::monitor_rect(front_window(app), true) } else { shell::monitor_at(px, py) };
        // Sized against the screen, not in pixels, so that it reads the same from the sofa on any of them.
        let k = (m.bottom - m.top) as f64 / 1080.0;
        let px_of = |n: f64| (n * k) as i32;
        let (hw, hh) = match spot {
            Spot::Low => (px_of(1240.0), px_of(300.0)),
            Spot::Pointer => (px_of(900.0), px_of(120.0)),
            Spot::Wheel => (px_of(640.0), px_of(640.0)),
        };
        let (hw, hh) = (hw.min(m.right - m.left), hh.min(m.bottom - m.top));
        let above = py + px_of(30.0) + hh > m.bottom;
        let (x, y) = match spot {
            Spot::Low => ((m.left + m.right - hw) / 2, m.bottom - hh - 8),
            Spot::Pointer => (px - hw / 2, if above { py - px_of(24.0) - hh } else { py + px_of(30.0) }),
            Spot::Wheel => (px - hw / 2, py - hh / 2),
        };
        payload["unit"] = json!(k / w.scale_factor().unwrap_or(1.0));
        payload["above"] = json!(above);
        let _ = w.set_size(PhysicalSize::new(hw as u32, hh as u32));
        let _ = w.set_position(PhysicalPosition::new(
            x.clamp(m.left, (m.right - hw).max(m.left)),
            y.clamp(m.top, (m.bottom - hh).max(m.top)),
        ));
        let _ = w.show();
        let _ = w.set_always_on_top(true);
        let _ = app.emit_to("hud", "hud", payload);
    }
    if let Some(ms) = ms {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            if shared(&app).hud_gen.load(Relaxed) == gen {
                hide_hud(&app);
            }
        });
    }
}

fn hide_hud(app: &AppHandle) {
    let sh = shared(app);
    let gen = sh.hud_gen.fetch_add(1, Relaxed) + 1;
    let _ = app.emit_to("hud", "hud", json!(null));
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(220));
        if shared(&app).hud_gen.load(Relaxed) == gen {
            if let Some(w) = app.get_webview_window("hud") {
                let _ = w.hide();
            }
        }
    });
}

/// Stays up long enough to read: about 14 characters a second, after a moment to notice it.
fn reading_time(text: &str) -> u64 {
    (1800 + text.chars().count() as u64 * 70).clamp(4500, 9000)
}

pub fn toast(app: &AppHandle, profile: &str, title: &str, detail: &str) {
    let ms = reading_time(&format!("{title}{detail}"));
    let what = json!({ "kind": "toast", "profile": profile, "title": title, "detail": detail });
    show_hud(app, what, Spot::Low, Some(ms));
}

/// A word or two that needs no reading.
pub fn chip(app: &AppHandle, profile: &str, title: &str, ms: u64) {
    show_hud(app, json!({ "kind": "chip", "profile": profile, "title": title }), Spot::Low, Some(ms));
}

/// What just happened, where the eyes already are.
pub fn note(app: &AppHandle, done: bool, title: &str, detail: &str) {
    let what = json!({ "kind": "note", "done": done, "title": title, "detail": detail });
    show_hud(app, what, Spot::Pointer, Some(if done { 1500 } else { 2600 }));
}

/// Presses keys together. Copying and pasting also says how it went.
pub fn chord(app: &AppHandle, keys: &[u16]) {
    const CTRL: u16 = 0x11;
    // A terminal has other plans for Ctrl+C.
    let shell = shared(app).front.lock().unwrap().exe == "windowsterminal.exe";
    let send = |k: u16| if shell { inject::chord(&[CTRL, 0x10, k]) } else { inject::chord(&[CTRL, k]) };
    match keys {
        [CTRL, k @ (0x43 | 0x58)] => {
            let before = text::clipboard_mark();
            send(*k);
            follow_copy(app, before, if *k == 0x43 { "Copied" } else { "Cut" });
        }
        [CTRL, 0x56] if text::clipboard() == Clip::Empty => note(app, false, "Nothing to paste", "Copy something first."),
        [CTRL, 0x56] => send(0x56),
        // The address bar, which is at the top.
        [CTRL, 0x4c] => {
            shared(app).keyboard_low.store(true, Relaxed);
            inject::chord(keys);
        }
        [0x5b, 0x2c] => {
            inject::chord(keys);
            let app = app.clone();
            std::thread::spawn(move || {
                // Not before it has been taken, or this would be in the picture.
                std::thread::sleep(Duration::from_millis(900));
                note(&app, true, "Screenshot saved", "In Pictures, Screenshots");
            });
        }
        _ => inject::chord(keys),
    }
}

/// Explains a set of controls the first few times it comes up. After that its name is enough.
fn announce_profile(app: &AppHandle) {
    const TIMES: u32 = 3;
    let sh = shared(app);
    let f = sh.front.lock().unwrap().clone();
    let label = config::profile_label(&f.profile);
    let (virtual_pad, seen) = {
        let c = sh.config.read().unwrap();
        (c.game_pad, c.introduced.get(&f.profile).copied().unwrap_or(0))
    };
    if seen >= TIMES {
        return chip(app, &f.profile, label, 1600);
    }
    let detail = match f.profile.as_str() {
        "game" if virtual_pad && sh.gamepad.driver() == Driver::Ready => {
            "The game sees an Xbox pad. Hold PS for the deck."
        }
        "game" if virtual_pad => "If the game ignores the pad, hold PS and open Settings, then Games.",
        "game" | "native" => "The pad belongs to the game. Hold PS for the deck.",
        "browser" => "L1 and R1 change tabs. Circle goes back. Hold Create for copy, paste and more.",
        "webvideo" => "Cross plays and pauses. Left and right skip. Hold Create for more.",
        "player" => "Cross plays and pauses. Squeeze R2 to fast-forward. Hold Create for more.",
        _ => "Left stick points and Cross clicks. Hold Create for copy, paste and more.",
    };
    toast(app, &f.profile, label, detail);
    let cfg = {
        let mut slot = sh.config.write().unwrap();
        let mut c = Config::clone(&slot);
        c.introduced.insert(f.profile, seen + 1);
        *slot = Arc::new(c.clone());
        c
    };
    let _ = cfg.save();
}

// --- text boxes -------------------------------------------------------------------------------

/// Whether the pointer is on the keyboard itself.
fn over_keyboard(app: &AppHandle) -> bool {
    let (x, y) = inject::cursor();
    let at = app.get_webview_window("osk").and_then(|w| Some((w.outer_position().ok()?, w.outer_size().ok()?)));
    at.is_some_and(|(p, s)| (p.x..p.x + s.width as i32).contains(&x) && (p.y..p.y + s.height as i32).contains(&y))
}

/// After a click: opens the keyboard if it landed in a text box, or closes it if it left one.
fn follow_click(app: &AppHandle, text: bool) {
    let sh = shared(app);
    let ui = sh.ui();
    let mine = ui == Ui::Keyboard && sh.auto_keyboard.load(Relaxed);
    let click = sh.clicks.fetch_add(1, Relaxed) + 1;
    let auto = sh.config.read().unwrap().auto_keyboard && (mine || ui == Ui::None);
    // A keyboard that was opened by hand stays, but it has to know what it types into now.
    if !auto && (ui != Ui::Keyboard || over_keyboard(app)) {
        return;
    }
    let app = app.clone();
    // An open keyboard stays for as long as there is something to type into, whatever was clicked.
    let at = (ui == Ui::None).then(inject::cursor);
    std::thread::spawn(move || {
        // Long enough to see whether it becomes a double-click. A browser that was only just asked
        // about its page may need another try or two.
        for wait in [380, 600, 900] {
            std::thread::sleep(Duration::from_millis(wait));
            // A busy program can be late to change the pointer, so look again now that it had time.
            if ui == Ui::None && !text && text::cursor() != Cursor::Text {
                return;
            }
            let (tell, told) = std::sync::mpsc::channel();
            text::ask_field(at, move |f| { let _ = tell.send(f); });
            let f = told.recv_timeout(Duration::from_millis(1500)).unwrap_or(Field::No);
            let sh = shared(&app);
            if sh.clicks.load(Relaxed) != click || sh.ui() != ui {
                return;
            }
            match (ui, f) {
                (Ui::None, Field::Text | Field::Password) => {
                    sh.typing_password.store(f == Field::Password, Relaxed);
                    set_ui(&app, Ui::Keyboard);
                    sh.auto_keyboard.store(true, Relaxed);
                    return;
                }
                (Ui::Keyboard, _) if !auto || f != Field::No => {
                    if !over_keyboard(&app) {
                        sh.typing_password.store(f == Field::Password, Relaxed);
                        let _ = app.emit_to("osk", "nav", json!({ "key": "moved", "repeat": false }));
                    }
                    return;
                }
                (Ui::Keyboard, Field::No) if wait > 380 => return set_ui(&app, Ui::None),
                _ => {}
            }
        }
    });
}

/// Enter was typed: a search box is done with, a chat isn't.
pub fn follow_enter(app: &AppHandle) {
    if shared(app).auto_keyboard.load(Relaxed) {
        follow_click(app, true);
    }
}

/// Opens the keyboard for something that is about to be ready to type in.
pub fn keyboard_for(app: &AppHandle) {
    let sh = shared(app);
    sh.keyboard_low.store(true, Relaxed);
    set_ui(app, Ui::Keyboard);
    sh.auto_keyboard.store(true, Relaxed);
}

/// Says that something was copied, once it has been.
fn follow_copy(app: &AppHandle, before: u32, done: &'static str) {
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in 0..25 {
            std::thread::sleep(Duration::from_millis(20));
            if text::clipboard_mark() != before {
                std::thread::sleep(Duration::from_millis(30));
                return match text::clipboard() {
                    Clip::Text { text } => note(&app, true, done, &text),
                    _ => note(&app, true, done, ""),
                };
            }
        }
        note(&app, false, "Nothing is selected", "Hold Cross and drag over text first.");
    });
}

pub fn set_paused(app: &AppHandle, paused: bool) {
    let sh = shared(app);
    if sh.paused.swap(paused, Relaxed) == paused {
        return;
    }
    update_status(app, |s| s.paused = paused);
    sh.rumble(if paused { 90 } else { 40 }, 0, 60);
    if paused {
        toast(app, "hold", "Paused", "The pad won't touch the PC. Hold PS to resume.");
    } else {
        announce_profile(app);
    }
}

// --- which app is in front --------------------------------------------------------------------

pub fn refresh_front(app: &AppHandle) {
    let sh = shared(app);
    let h = unsafe { GetForegroundWindow() };
    let pid = shell::window_pid(h);
    // Nothing (mid-switch), or one of our own overlays: keep what we knew.
    let h = if h.is_invalid() || pid == std::process::id() { front_window(app) } else { h };
    let Some(path) = shell::process_path(shell::window_pid(h)) else { return };
    let low = path.to_lowercase();
    let exe = low.rsplit('\\').next().unwrap_or("").to_string();
    let profile = {
        let cfg = sh.config.read().unwrap();
        config::pick_profile(&cfg, &low, &shell::window_class(h), shell::is_fullscreen(h)).to_string()
    };
    let another = profile != "menu" && sh.last_window.swap(h.0 as isize, Relaxed) != h.0 as isize;
    let (changed, menu) = {
        let mut f = sh.front.lock().unwrap();
        let was = std::mem::replace(&mut *f, Front { exe: exe.clone(), profile: profile.clone() });
        let (now, was) = (profile.as_str(), was.profile.as_str());
        (was != now && now != "menu" && was != "menu", (was == "menu") != (now == "menu"))
    };
    if menu && sh.ui() == Ui::Keyboard {
        place_keyboard(app);
    }
    // Plugged in before a game starts, because many only look for pads once.
    let connected = sh.status.lock().unwrap().connected;
    if another && connected && sh.config.read().unwrap().auto_keyboard {
        // Browsers only start to describe their pages once somebody asks, which takes a slow PC a
        // while. Asked now, they are ready by the time a text box is clicked.
        text::ask_field(None, |_| {});
    }
    sh.gamepad.plug(connected && sh.config.read().unwrap().game_pad);
    update_status(app, |s| {
        s.driver = sh.gamepad.driver();
        s.profile_label = config::profile_label(&profile).into();
        s.profile = profile;
        if s.profile != "menu" {
            s.app = shell::app_name(&path);
            s.exe = exe;
        }
    });
    if changed && connected && sh.ui() == Ui::None && !sh.paused.load(Relaxed) {
        announce_profile(app);
    }
}

pub fn watch_front(app: AppHandle) {
    loop {
        refresh_front(&app);
        std::thread::sleep(Duration::from_millis(180));
    }
}

// --- effects ----------------------------------------------------------------------------------

struct Live {
    app: AppHandle,
    /// Where we last put the pointer. Reading it back too soon returns a stale position.
    pointer: Option<(i32, i32, Instant)>,
    taskbar: (bool, Option<Instant>),
    cursor: (Cursor, Option<Instant>),
    wheel_up: bool,
}

impl Live {
    /// Asked for on every report, but Windows is only asked every 25 ms.
    fn on_taskbar(&mut self, now: Instant) -> bool {
        if self.taskbar.1.is_none_or(|t| now - t > Duration::from_millis(25)) {
            let (x, y) = inject::cursor();
            self.taskbar = (shell::pointer_on_taskbar(x, y), Some(now));
        }
        self.taskbar.0
    }

    fn cursor(&mut self, now: Instant) -> Cursor {
        if self.cursor.1.is_none_or(|t| now - t > Duration::from_millis(16)) {
            self.cursor = (text::cursor(), Some(now));
        }
        self.cursor.0
    }
}

impl Out for Live {
    fn move_by(&mut self, dx: i32, dy: i32) {
        let now = Instant::now();
        let (x, y) = match self.pointer {
            Some((x, y, t)) if now - t < Duration::from_millis(40) => (x, y),
            _ => inject::cursor(),
        };
        let (vx, vy, vw, vh) = inject::virtual_screen();
        let (x, y) = ((x + dx).clamp(vx, vx + vw - 1), (y + dy).clamp(vy, vy + vh - 1));
        inject::move_to(x, y);
        self.pointer = Some((x, y, now));
    }
    fn button(&mut self, b: Mouse, down: bool) {
        inject::button(b, down);
        if down {
            // What the last click led to doesn't matter any more: this may select text there.
            shared(&self.app).clicks.fetch_add(1, Relaxed);
            shared(&self.app).rumble(0, 60, 18);
        }
    }
    fn wheel(&mut self, v: i32, h: i32) {
        inject::wheel(v, h);
    }
    fn key(&mut self, vk: u16, down: bool) {
        inject::key(vk, down);
    }
    fn chord(&mut self, keys: &[u16]) {
        chord(&self.app, keys);
    }
    fn nav(&mut self, key: &'static str, repeat: bool) {
        let to = if shared(&self.app).ui() == Ui::Keyboard { "osk" } else { "deck" };
        let _ = self.app.emit_to(to, "nav", json!({ "key": key, "repeat": repeat }));
    }
    fn set_ui(&mut self, ui: Ui) {
        shared(&self.app).rumble(70, 0, 35);
        set_ui(&self.app, ui);
    }
    fn toggle_pause(&mut self) {
        let p = shared(&self.app).paused.load(Relaxed);
        set_paused(&self.app, !p);
    }
    fn game(&mut self, s: Option<&PadState>) {
        shared(&self.app).gamepad.send(s);
    }
    fn remind(&mut self, what: Reminder) {
        let (profile, title, detail) = match what {
            Reminder::Player => {
                ("player", "Buttons control the film", "Press PS to switch apps. Press the touchpad to click.")
            }
            Reminder::Paused => ("hold", "DeckHand is paused", "Hold PS to use the pad again."),
        };
        toast(&self.app, profile, title, detail);
    }
    fn show_wheel(&mut self, pick: Option<usize>) {
        if std::mem::replace(&mut self.wheel_up, true) {
            let _ = self.app.emit_to("hud", "pick", pick);
            return shared(&self.app).rumble(0, 45, 14);
        }
        let sh = shared(&self.app);
        let profile = sh.front.lock().unwrap().profile.clone();
        let cfg = sh.config.read().unwrap().clone();
        let slots: Vec<_> = SLOTS
            .iter()
            .map(|s| {
                let a = cfg.action(&profile, &format!("wheel+{s}"));
                let label = config::ACTIONS.iter().find(|x| x.0 == a).map_or("", |x| x.1);
                json!({ "action": a, "label": label })
            })
            .collect();
        let what = json!({ "kind": "wheel", "profile": profile, "slots": slots, "pick": pick, "clip": text::clipboard() });
        show_hud(&self.app, what, Spot::Wheel, None);
    }
    fn hide_wheel(&mut self) {
        self.wheel_up = false;
        hide_hud(&self.app);
    }
    fn offer(&mut self, on: bool) {
        if !on {
            return hide_hud(&self.app);
        }
        let web = shared(&self.app).front.lock().unwrap().profile == "browser";
        show_hud(&self.app, json!({ "kind": "offer", "web": web }), Spot::Pointer, None);
    }
    fn clicked(&mut self, text: bool) {
        follow_click(&self.app, text);
    }
    fn menu_open(&mut self) -> bool {
        text::menu_open()
    }
    fn search_selection(&mut self) {
        let before = text::clipboard_mark();
        inject::chord(&[0x11, 0x43]);
        let app = self.app.clone();
        std::thread::spawn(move || {
            for _ in 0..25 {
                std::thread::sleep(Duration::from_millis(20));
                if text::clipboard_mark() != before {
                    let text = text::clipboard_text(300).unwrap_or_default();
                    let browser = shell::process_path(shell::window_pid(front_window(&app)));
                    if let (false, Some(b)) = (text.trim().is_empty(), browser) {
                        shell::sta(move || shell::search_web(&b, &text));
                    }
                    return;
                }
            }
            note(&app, false, "Nothing is selected", "Hold Cross and drag over text first.");
        });
    }
}

// --- the pad ----------------------------------------------------------------------------------

/// What the pad itself should look and feel like right now.
fn appearance(cfg: &Config, profile: &str, ui: Ui, paused: bool, battery: Option<u8>) -> Output {
    let quiet = ui == Ui::None && (paused || is_game(profile));
    let rgb = if !cfg.lightbar || (quiet && !paused && profile == "native") {
        [0, 0, 0]
    } else if paused {
        [14, 14, 14]
    } else {
        config::profile_color(profile)
    };
    let feel = cfg.trigger_feel && !quiet && ui == Ui::None;
    Output {
        rgb,
        // The five LEDs under the touchpad are the battery gauge.
        player_leds: if quiet { 0 } else { battery.map_or(0, |b| ((1u16 << b.div_ceil(20).max(1)) - 1) as u8) },
        // Whoever listens, it shows.
        mute_led: crate::voice::LISTENING.load(Relaxed) || crate::cable::LIVE.load(Relaxed),
        left: if feel && profile == "player" { Trigger::Soft } else { Trigger::Off },
        right: match (feel, profile) {
            (false, _) => Trigger::Off,
            (_, "player") => Trigger::Soft,
            _ => Trigger::Click,
        },
        rumble: (0, 0),
    }
}

struct Session {
    engine: Engine,
    live: Live,
    start: Instant,
    last: Instant,
    last_raw: Instant,
    shown: Option<Output>,
    shown_at: Instant,
    buzz_until: Option<Instant>,
    warned_battery: bool,
}

impl Session {
    fn new(app: &AppHandle) -> Session {
        let now = Instant::now();
        Session {
            engine: Engine::default(),
            live: Live {
                app: app.clone(),
                pointer: None,
                taskbar: (false, None),
                cursor: (Cursor::Arrow, None),
                wheel_up: false,
            },
            start: now,
            last: now,
            last_raw: now,
            shown: None,
            shown_at: now,
            buzz_until: None,
            warned_battery: false,
        }
    }

    fn step(&mut self, s: &PadState) {
        let app = self.live.app.clone();
        let sh = shared(&app);
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().clamp(0.0005, 0.05);
        self.last = now;
        let front = sh.front.lock().unwrap().clone();
        let cfg = sh.config.read().unwrap().clone();
        let ctx = Ctx {
            profile: &front.profile,
            exe: &front.exe,
            cfg: &cfg,
            ui: sh.ui(),
            paused: sh.paused.load(Relaxed),
            on_taskbar: matches!(front.profile.as_str(), "player" | "webvideo") && self.live.on_taskbar(now),
            cursor: self.live.cursor(now),
            emoji: sh.emoji.load(Relaxed),
        };
        self.engine.step(s, (now - self.start).as_secs_f64(), dt, &ctx, &mut self.live);

        if sh.watch.load(Relaxed) && now - self.last_raw > Duration::from_millis(33) {
            self.last_raw = now;
            let _ = app.emit_to("deck", "pad", s);
        }
        if let Some(b) = s.battery {
            update_status(&app, |st| {
                st.battery = Some(b);
                st.charging = s.charging;
            });
            if b <= 15 && !s.charging && !self.warned_battery {
                self.warned_battery = true;
                toast(&app, "warn", "Pad battery low", &format!("About {b}% left."));
            }
        }
    }

    /// The report to send now, if the pad's look or rumble has to change.
    /// The pad is told everything again.
    fn afresh(&mut self) {
        self.shown = None;
    }

    fn output(&mut self, battery: Option<u8>) -> Option<Output> {
        let sh = shared(&self.live.app);
        let profile = sh.front.lock().unwrap().profile.clone();
        let mut o = appearance(&sh.config.read().unwrap(), &profile, sh.ui(), sh.paused.load(Relaxed), battery);
        let now = Instant::now();
        let ended = self.buzz_until.is_some_and(|t| now >= t);
        if ended {
            self.buzz_until = None;
        }
        let buzz = sh.rumble.lock().unwrap().take();
        if let Some((a, b, ms)) = buzz {
            self.buzz_until = Some(now + Duration::from_millis(ms));
            o.rumble = (a, b);
        } else if self.buzz_until.is_some() {
            return None;
        } else if profile == "game" && sh.ui() == Ui::None && !sh.paused.load(Relaxed) {
            o.rumble = sh.gamepad.rumble();
        }
        // The pad stops shaking by itself after a few seconds unless it is told again.
        let fading = o.rumble != (0, 0) && now - self.shown_at > Duration::from_millis(1500);
        // A game with its own support gets nothing after the hand-over, so its effects stand.
        if self.shown == Some(o) && buzz.is_none() && !ended && !fading {
            return None;
        }
        self.shown = Some(o);
        self.shown_at = now;
        Some(o)
    }
}

pub fn run_pad(app: AppHandle) {
    if let Some(p) = std::env::var_os("DECKHAND_SCRIPT") {
        // "-" takes moves as they're typed, so that a test can look at the screen between them.
        return if p == "-" {
            run_script(app, std::io::stdin().lines().map_while(Result::ok))
        } else {
            run_script(app, std::fs::read_to_string(p).unwrap_or_default().lines().map(String::from))
        };
    }
    let mut api = match hidapi::HidApi::new() {
        Ok(a) => a,
        Err(e) => return eprintln!("HID unavailable: {e}"),
    };
    // Says that the speakers are muted while an earpiece plays, should this be cut short.
    let note = config::folder().join("speakers.txt");
    padsound::give_back(&note);
    loop {
        let Some(mut pad) = Pad::open(&mut api) else {
            std::thread::sleep(Duration::from_millis(1000));
            continue;
        };
        let mut ses = Session::new(&app);
        let mut battery = None;
        let mut greeted = false;
        let mut heard = Instant::now();
        // When the pad was asked for its microphone, how often it was told to stop, and when it last
        // sent some.
        let (mut asked, mut stops, mut spoke) = (None::<Instant>, 0, None::<Instant>);
        // When something was last seen in its jack. It flickers while it is being pushed in.
        let (mut plugged, mut muted) = (None::<Instant>, false);
        let (mut plug, mut ear, mut tried) = (padsound::Plug::default(), None::<padsound::Player>, None::<Instant>);
        let mut clock = padsound::Clock::default();
        // It can be here both ways. On a cable, Windows has its sound and microphone, so that one is used while
        // there is one. It may also be on a cable to something else, which isn't looked for again and again.
        let (mut turned_up, mut looks, mut looked) = (false, 0, Instant::now());
        padmic::NEAR.store(pad.bluetooth, Relaxed);
        loop {
            let mut instead = None;
            match pad.read(15) {
                Ok(Some(Report::Sound(p))) => {
                    heard = Instant::now();
                    spoke = Some(heard);
                    padmic::heard(p);
                }
                Ok(Some(Report::State(s))) => {
                    heard = Instant::now();
                    battery = s.battery.or(battery);
                    if let Some(t) = s.clock {
                        clock.look(t, heard);
                    }
                    if s.contacts & 3 != 0 {
                        plugged = Some(heard);
                    }
                    padmic::EARPIECE.store(plugged.is_some_and(|t| t.elapsed() < Duration::from_secs(1)), Relaxed);
                    padmic::HEADSET.store(s.headset, Relaxed);
                    muted = s.contacts & 4 != 0;
                    let wanted = plug.look(s.contacts, heard) && shared(&app).config.read().unwrap().pad_sound;
                    let play = wanted && pad.bluetooth;
                    if wanted && !play && !turned_up {
                        pad.turn_up();
                    }
                    turned_up = wanted && !play;
                    if !pad.bluetooth || s.contacts & crate::pad::ON_USB == 0 {
                        looks = 0;
                    } else if looks < 8 && looked.elapsed() > Duration::from_millis(700) {
                        (looks, looked) = (looks + 1, heard);
                        instead = Pad::open(&mut api).filter(|p| !p.bluetooth);
                    }
                    if ear.as_ref().is_some_and(|e| e.over()) {
                        ear = None;
                    }
                    if !play {
                        (ear, tried) = (None, None);
                    } else if ear.is_none() && tried.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                        // Through a handle of its own, so that neither the sound nor the buttons wait. If the pad
                        // takes no sound, it isn't asked over and over.
                        tried = Some(heard);
                        ear = api.open_path(&pad.path).ok().map(|d| padsound::Player::start(d, Some(note.clone())));
                    }
                    if !greeted {
                        greeted = true;
                        *shared(&app).pad_serial.lock().unwrap() = Some(pad.serial.clone());
                        update_status(&app, |st| {
                            st.connected = true;
                            st.bluetooth = pad.bluetooth;
                        });
                        let how = if pad.bluetooth { "Bluetooth" } else { "USB" };
                        let detail = match battery {
                            Some(b) => format!("{how}, {b}% battery. Press PS for the deck."),
                            None => format!("{how}. Press PS for the deck."),
                        };
                        toast(&app, "connect", "Pad connected", &detail);
                        shared(&app).rumble(120, 60, 90);
                    }
                    ses.step(&s);
                }
                Ok(None) if heard.elapsed() > Duration::from_secs(3) => break,
                Ok(None) => {}
                // Without its cable, it may still be here over Bluetooth.
                Err(()) if !pad.bluetooth => {
                    instead = (0..6).find_map(|_| {
                        std::thread::sleep(Duration::from_millis(80));
                        Pad::open(&mut api).filter(|p| p.bluetooth)
                    });
                    if instead.is_none() {
                        break;
                    }
                }
                Err(()) => break,
            }
            if let Some(p) = instead {
                if let Some(e) = ear.take() {
                    e.stop();
                }
                if padmic::OPEN.swap(false, Relaxed) {
                    pad.listen(false);
                }
                // Its number stays: it is the one Bluetooth knows it by.
                let serial = std::mem::take(&mut pad.serial);
                pad = p;
                if !pad.bluetooth {
                    pad.serial = serial;
                }
                (tried, asked, stops, spoke, heard) = (None, None, 0, None, Instant::now());
                turned_up = false;
                clock = Default::default();
                padmic::NEAR.store(pad.bluetooth, Relaxed);
                ses.afresh();
                *shared(&app).pad_serial.lock().unwrap() = Some(pad.serial.clone());
                update_status(&app, |st| st.bluetooth = pad.bluetooth);
            }
            if let Some(o) = ses.output(battery) {
                pad.write(&o);
            }
            if pad.bluetooth {
                let want = padmic::wanted();
                let long = |t: Option<Instant>| t.is_none_or(|t| t.elapsed() > Duration::from_millis(400));
                // It may not have heard, or have been left on by an earlier run. Another program may want
                // it too, so it isn't told to stop for ever.
                let again = if want { long(spoke) || muted } else { !long(spoke) && stops < 3 };
                if want != padmic::OPEN.load(Relaxed) || again && long(asked) {
                    pad.listen(want);
                    padmic::OPEN.store(want, Relaxed);
                    asked = Some(Instant::now());
                    stops = if want { 0 } else { stops + 1 };
                }
            }
        }
        padmic::NEAR.store(false, Relaxed);
        padmic::OPEN.store(false, Relaxed);
        padmic::EARPIECE.store(false, Relaxed);
        ses.engine.release_all(&mut ses.live);
        shared(&app).gamepad.plug(false);
        *shared(&app).pad_serial.lock().unwrap() = None;
        update_status(&app, |st| {
            st.connected = false;
            st.battery = None;
        });
        if greeted {
            set_ui(&app, Ui::None);
            toast(&app, "connect", "Pad disconnected", "Press PS on the pad to reconnect.");
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Plays a scripted pad, for testing without hands. One command per line:
/// `wait MS`, `hold BUTTON[+BUTTON] MS`, `left X Y MS`, `right X Y MS`, `triggers L2 R2 MS`, `quit`.
fn run_script(app: AppHandle, script: impl Iterator<Item = String>) {
    std::thread::sleep(Duration::from_millis(1500));
    update_status(&app, |s| {
        s.connected = true;
        s.battery = Some(65);
    });
    let mut ses = Session::new(&app);
    for line in script.filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let f = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let mut s = PadState { battery: Some(65), ..Default::default() };
        let ms = match w[0] {
            "hold" => {
                for (i, b) in BUTTONS.iter().enumerate() {
                    if w[1].split('+').any(|x| x == *b) {
                        s.buttons |= 1 << i;
                    }
                }
                f(2)
            }
            "left" => { s.lx = f(1); s.ly = f(2); f(3) }
            "right" => { s.rx = f(1); s.ry = f(2); f(3) }
            "triggers" => { s.l2 = f(1); s.r2 = f(2); f(3) }
            "quit" => return app.exit(0),
            _ => f(1),
        };
        println!("script: {line}");
        let end = Instant::now() + Duration::from_millis(ms as u64);
        while Instant::now() < end {
            ses.step(&s);
            std::thread::sleep(Duration::from_millis(4));
        }
        ses.step(&PadState { battery: Some(65), ..Default::default() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn the_keyboard_stands_beside_start() {
        let work = r(0, 0, 1920, 1032);
        let k = keyboard_place(work, None, None, false);
        assert_eq!((k.left, k.right, k.bottom), (384, 1536, 1020));
        assert_eq!(keyboard_place(work, None, None, true).top, 12);
        // Start at the left, as Windows 10 had it.
        let k = keyboard_place(work, Some(r(0, 142, 858, 1032)), None, false);
        assert!(k.left >= 858 && k.right <= 1920 && k.right - k.left > 1000, "{k:?}");
        // Start in the middle.
        let k = keyboard_place(work, Some(r(531, 142, 1389, 1032)), None, false);
        assert!(k.left >= 1389 && k.right <= 1920, "{k:?}");
        // The taskbar was hidden, and came out with it.
        let k = keyboard_place(r(0, 0, 1920, 1080), Some(r(0, 142, 858, 1032)), None, false);
        assert!(k.bottom <= 1032 && k.top > 0, "{k:?}");
        // A small laptop.
        let k = keyboard_place(r(0, 0, 1366, 720), Some(r(340, 40, 1026, 720)), None, false);
        assert!(k.left >= 1026 && k.right <= 1366 && k.right - k.left >= 300, "{k:?}");
        // No room beside it, or no side at all.
        assert_eq!(keyboard_place(work, Some(r(0, 0, 1920, 1080)), None, false), keyboard_place(work, None, None, false));
        assert_eq!(keyboard_place(work, Some(r(300, 0, 1620, 1032)), None, false), keyboard_place(work, None, None, false));
        // A second screen to the left of the first.
        let k = keyboard_place(r(-2560, 0, 0, 1400), Some(r(-2560, 300, -1700, 1400)), None, false);
        assert!(k.left >= -1700 && k.right <= 0, "{k:?}");
    }

    #[test]
    fn the_keyboard_never_hides_what_is_typed_into() {
        let work = r(0, 0, 1920, 1032);
        let place = |t| keyboard_place(work, None, Some(t), false);
        let (low, high) = (keyboard_place(work, None, None, false), keyboard_place(work, None, None, true));
        assert_eq!(place(r(500, 900, 1400, 960)), high, "a chat's box at the bottom");
        assert_eq!(place(r(300, 60, 1600, 95)), low, "a search box at the top");
        assert_eq!(place(r(0, 700, 340, 740)), low, "a box beside where it goes");
        // Wherever a box is, and on any screen.
        for work in [work, r(0, 0, 1366, 728), r(0, 0, 3840, 2088), r(-2560, 200, 0, 1600)] {
            let (w, h) = (work.right - work.left, work.bottom - work.top);
            for top in (0..h - 60).step_by(7) {
                let t = r(work.left + w / 4, work.top + top, work.right - w / 4, work.top + top + 56);
                let k = keyboard_place(work, None, Some(t), false);
                assert!(!covers(&k, &t), "{k:?} over {t:?}");
                assert!(k.left >= work.left && k.right <= work.right && k.top >= work.top && k.bottom <= work.bottom, "{k:?}");
                assert!(k.bottom - k.top >= h * 28 / 100, "too small to read: {k:?} for {t:?}");
            }
        }
    }

    #[test]
    fn a_page_of_text_only_needs_its_line_in_view() {
        let work = r(0, 0, 1920, 1032);
        let (page, line, small) = (r(100, 80, 1800, 1000), r(100, 700, 1800, 724), r(500, 900, 1400, 960));
        assert_eq!(in_view(text::Spot { field: page, line: Some(line) }, work), Some(line));
        assert_eq!(in_view(text::Spot { field: page, line: None }, work), None);
        assert_eq!(in_view(text::Spot { field: small, line: Some(line) }, work), Some(small));
        assert_eq!(in_view(text::Spot { field: r(-9000, -9000, -8800, -8980), line: None }, work), None, "kept out of sight");
    }
}
