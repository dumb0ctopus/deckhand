#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cable;
mod config;
mod dictation;
mod driver;
mod engine;
mod gamepad;
mod host;
mod inject;
mod media;
mod pad;
mod padmic;
mod padsound;
mod repair;
mod rights;
mod shell;
mod taskbar;
mod text;
mod voice;
mod words;

use config::Config;
use engine::Ui;
use host::{shared, Shared};
use serde_json::{json, Value};
use std::sync::atomic::Ordering::Relaxed;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;

type Res<T> = Result<T, String>;

fn save(app: &AppHandle, f: impl FnOnce(&mut Config)) -> Res<Value> {
    let sh = shared(app);
    let cfg = {
        let mut slot = sh.config.write().unwrap();
        let mut c = Config::clone(&slot);
        f(&mut c);
        *slot = std::sync::Arc::new(c.clone());
        c
    };
    cfg.save()?;
    host::refresh_front(app);
    let v = json!({ "config": cfg, "bindings": bindings(&cfg) });
    let _ = app.emit("config", v.clone());
    Ok(v)
}

/// The action every button has in every profile, defaults filled in.
fn bindings(cfg: &Config) -> Value {
    config::PROFILES
        .iter()
        .map(|(p, _)| {
            let m: serde_json::Map<String, Value> = pad::BUTTONS
                .iter()
                .filter(|b| **b != "ps")
                .flat_map(|b| [b.to_string(), format!("create+{b}")])
                .filter(|b| b != "create+create")
                .chain(engine::SLOTS.map(|s| format!("wheel+{s}")))
                .map(|b| (b.clone(), json!(cfg.action(p, &b))))
                .collect();
            (p.to_string(), Value::Object(m))
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

#[tauri::command]
fn boot(app: AppHandle) -> Value {
    let sh = shared(&app);
    let cfg = Config::clone(&sh.config.read().unwrap());
    let status = sh.status.lock().unwrap().clone();
    json!({
        "status": status,
        "bindings": bindings(&cfg),
        "config": cfg,
        "actions": config::ACTIONS,
        "profiles": config::PROFILES,
        "autostart": app.autolaunch().is_enabled().unwrap_or(false),
        "rights": rights::rights(),
    })
}

/// Restarts DeckHand as administrator, or as an ordinary program again.
#[tauri::command(async)]
fn set_admin(app: AppHandle, on: bool) -> Res<()> {
    if on != rights::is_admin() {
        match shell::sta(move || if on { rights::raise() } else { rights::lower() }) {
            Some(true) => app.exit(0),
            _ if on => return Err("Windows didn't allow it, so nothing changed.".into()),
            _ => return Err("That didn't work. Quit DeckHand and open it again instead.".into()),
        }
    }
    Ok(())
}

#[tauri::command(async)]
fn windows() -> Vec<shell::Win> {
    shell::sta(shell::windows).unwrap_or_default()
}

#[tauri::command(async)]
fn capture(id: isize) -> Option<String> {
    shell::capture(shell::hwnd(id))
}

#[tauri::command(async)]
fn apps() -> Vec<shell::App> {
    shell::sta(shell::apps).unwrap_or_default()
}

/// `kind` is "app" for an app id, "file" for a path's icon, "video" for a frame.
#[tauri::command(async)]
fn picture(kind: String, id: String) -> Option<String> {
    shell::sta(move || match kind.as_str() {
        "app" => shell::picture(&format!("shell:AppsFolder\\{id}"), 96, false),
        "video" => shell::picture(&id, 480, true),
        _ => shell::picture(&id, 96, false),
    })
    .flatten()
}

#[tauri::command(async)]
fn films(app: AppHandle) -> Vec<media::Film> {
    let show = shared(&app).config.read().unwrap().show_films;
    if show { media::shelf() } else { Vec::new() }
}

#[tauri::command(async)]
fn sound() -> Value {
    shell::sta(|| json!({ "volume": media::volume(), "playing": media::now_playing() })).unwrap_or_default()
}

#[tauri::command(async)]
fn set_volume(level: Option<u8>, muted: Option<bool>) -> Option<media::Volume> {
    shell::sta(move || media::set_volume(level, muted)).flatten()
}

#[tauri::command(async)]
fn media_command(what: String) {
    shell::sta(move || media::media_command(&what));
}

/// Closes the deck, then does something that brings another window to the front.
fn leave(app: &AppHandle, f: impl FnOnce() -> bool + Send + 'static) -> Res<()> {
    host::set_ui(app, Ui::None);
    match shell::sta(f) {
        Some(true) => Ok(()),
        _ => {
            host::toast(app, "warn", "That didn't open", "Windows refused to start it.");
            Err("not opened".into())
        }
    }
}

#[tauri::command(async)]
fn activate(app: AppHandle, id: isize) -> Res<()> {
    leave(&app, move || {
        shell::activate(shell::hwnd(id));
        true
    })
}

#[tauri::command(async)]
fn close_window(id: isize) {
    shell::close(shell::hwnd(id));
}

#[tauri::command(async)]
fn open_app(app: AppHandle, id: String, name: String) -> Res<()> {
    leave(&app, move || shell::launch_app(&id))?;
    // Some take a while to show anything.
    host::chip(&app, "open", &format!("Opening {name}"), 2200);
    Ok(())
}

/// Puts a window somewhere, the way Windows' own shortcuts do.
#[tauri::command(async)]
fn arrange(app: AppHandle, id: isize, to: String) -> Res<()> {
    let key = match to.as_str() {
        "left" => 0x25,
        "right" => 0x27,
        "full" => 0x26,
        "away" => {
            shell::minimize(shell::hwnd(id));
            return Ok(());
        }
        _ => return Err("unknown".into()),
    };
    activate(app, id)?;
    std::thread::sleep(std::time::Duration::from_millis(200));
    inject::chord(&[0x5b, key]);
    Ok(())
}

#[tauri::command(async)]
fn play(app: AppHandle, path: String, at: u64) -> Res<()> {
    leave(&app, move || media::play(&path, at))
}

#[tauri::command(async)]
fn system(app: AppHandle, what: String) -> Res<()> {
    if what == "pad_off" {
        let serial = shared(&app).pad_serial.lock().unwrap().clone().ok_or("no pad")?;
        host::set_ui(&app, Ui::None);
        return shell::disconnect_bluetooth(&serial).then_some(()).ok_or_else(|| "The pad stayed connected".into());
    }
    host::set_ui(&app, Ui::None);
    // Let the deck finish closing, so the keys below reach the app behind it.
    std::thread::sleep(std::time::Duration::from_millis(220));
    let keys: &[u16] = match what.as_str() {
        "lock" => {
            shell::lock();
            return Ok(());
        }
        "sleep" => {
            shell::sleep();
            return Ok(());
        }
        "quit" => {
            app.exit(0);
            return Ok(());
        }
        "start" => &[0x5b],
        "taskview" => &[0x5b, 0x09],
        "desktop" => &[0x5b, 0x44],
        "quick" => &[0x5b, 0x41],
        "notifications" => &[0x5b, 0x4e],
        "search" => {
            inject::chord(&[0x5b, 0x53]);
            std::thread::sleep(std::time::Duration::from_millis(500));
            host::keyboard_for(&app);
            return Ok(());
        }
        "clipboard" => &[0x5b, 0x56],
        "screenshot" => &[0x5b, 0x2c],
        _ => return Err("unknown".into()),
    };
    inject::chord(keys);
    Ok(())
}

/// Installs the ViGEmBus driver with Windows' own package manager, which checks the download.
/// Windows asks for permission itself. Resolves once games can be offered an Xbox pad.
#[tauri::command(async)]
fn add_game_support(app: AppHandle) -> Res<()> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    if rights::is_admin() {
        // Any program of the user's could swap the file started below for its own.
        return Err("Turn off Control administrator apps first, then try again.".into());
    }
    // By its full path: a bare name would also be looked for beside DeckHand.exe.
    let winget = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join(r"Microsoft\WindowsApps\winget.exe");
    let done = std::process::Command::new(winget)
        .args(["install", "--id", "ViGEm.ViGEmBus", "--exact", "--source", "winget", "--silent"])
        .args(["--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"])
        .creation_flags(NO_WINDOW)
        .status()
        .map_err(|_| "Windows' package manager isn't available. Get ViGEmBus from its GitHub page instead.")?;
    for _ in 0..20 {
        if shared(&app).gamepad.driver() == gamepad::Driver::Ready {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    Err(if done.success() { "Installed. Restart the PC to finish." } else { "The driver wasn't installed." }.into())
}

#[tauri::command]
fn set_ui(app: AppHandle, ui: String) {
    let ui = match ui.as_str() {
        "deck" => Ui::Deck,
        "keyboard" => Ui::Keyboard,
        _ => Ui::None,
    };
    host::set_ui(&app, ui);
}

#[tauri::command]
fn set_paused(app: AppHandle, paused: bool) {
    host::set_paused(&app, paused);
}

#[tauri::command]
fn watch_pad(app: AppHandle, on: bool) {
    shared(&app).watch.store(on, Relaxed);
}

#[tauri::command]
fn tick(app: AppHandle, edge: bool) {
    if edge {
        shared(&app).rumble(80, 0, 30);
    } else {
        shared(&app).rumble(0, 45, 14);
    }
}

#[tauri::command]
fn type_text(text: String) {
    inject::text(&text);
}

/// Takes back the last `count` characters.
#[tauri::command]
fn erase(count: usize) {
    for _ in 0..count.min(2000) {
        inject::chord(&[0x08]);
    }
}

#[tauri::command]
fn press_keys(app: AppHandle, combo: String) -> Res<()> {
    host::chord(&app, &inject::parse_combo(&combo).ok_or("unknown key")?);
    if combo == "enter" {
        host::follow_enter(&app);
    }
    Ok(())
}

/// What the keyboard should offer: what can be pasted, and what the text in front of the caret is.
#[tauri::command(async)]
fn typing(app: AppHandle) -> Value {
    let (tell, told) = std::sync::mpsc::channel();
    text::ask_caret(move |c| { let _ = tell.send(c); });
    // The focus may have gone somewhere under the keyboard.
    let looks = app.clone();
    text::ask_spot(move |s| host::keep_clear(&looks, s));
    let caret = told.recv_timeout(std::time::Duration::from_millis(700)).ok().flatten();
    // However the keyboard was opened, and wherever the focus went since.
    let secret = &shared(&app).typing_password;
    if let Some(c) = &caret {
        secret.store(c.password, Relaxed);
    }
    let (private, caret) = (secret.load(Relaxed), caret.unwrap_or_default());
    repair::looked(caret.before.as_deref().filter(|_| !private), learns(&app));
    json!({
        "clip": text::clipboard(),
        "private": private,
        "before": caret.before.filter(|_| !private),
        "selected": caret.selected.filter(|_| !private),
        "one_line": caret.one_line,
    })
}

fn learns(app: &AppHandle) -> bool {
    let sh = shared(app);
    let on = sh.config.read().unwrap().learn_words;
    on && !sh.typing_password.load(Relaxed)
}

#[tauri::command(async)]
fn suggest(app: AppHandle, before: String) -> Vec<String> {
    words::suggest(&before, learns(&app))
}

/// The last `new` characters of `before` finished one word or more.
#[tauri::command(async)]
fn learn(app: AppHandle, before: String, new: usize) {
    if !learns(&app) {
        return;
    }
    // A page can move on to its password box by itself, so look again before keeping anything.
    let (tell, told) = std::sync::mpsc::channel();
    text::ask_field(None, move |f| { let _ = tell.send(f); });
    match told.recv_timeout(std::time::Duration::from_millis(700)) {
        Ok(text::Field::Password) => {
            shared(&app).typing_password.store(true, Relaxed);
            // The keyboard says so too.
            let _ = app.emit_to("osk", "nav", json!({ "key": "moved", "repeat": false }));
        }
        Ok(_) => {
            words::learn(&before, new);
            repair::learn(&before, new);
        }
        Err(_) => {}
    }
}

#[tauri::command(async)]
fn forget_words() {
    words::forget();
    repair::forget();
}

/// Whether the keyboard shows emojis, for what L1 and R1 do meanwhile.
#[tauri::command]
fn emoji(app: AppHandle, on: bool) {
    shared(&app).emoji.store(on, Relaxed);
}

/// Starts or stops listening.
#[tauri::command(async)]
fn talk(app: AppHandle, on: bool) {
    if on {
        repair::warm();
    }
    voice::talk(&app, on);
}

/// What to do about something that was said.
#[tauri::command]
fn dictate(before: Option<String>, said: String, one_line: bool) -> dictation::Said {
    let said = dictation::fit(before.as_deref(), &said, one_line);
    if let dictation::Said::Type(what) = &said {
        repair::said(before.as_deref(), what);
    }
    said
}

/// Whether VB-CABLE is here, which takes the pad's microphone to other apps.
#[tauri::command(async)]
fn cable(app: AppHandle) -> &'static str {
    match cable::state() {
        // Only then does it matter which one Windows uses.
        "choose" if !shared(&app).config.read().unwrap().pad_mic_for_apps || !padmic::NEAR.load(Relaxed) => "ready",
        s => s,
    }
}

/// Adds it, and turns on what it is for.
#[tauri::command(async)]
fn add_cable(app: AppHandle) -> Res<()> {
    if rights::is_admin() {
        // Any program of the user's could put a file of its own beside the one started.
        return Err("Turn off Control administrator apps first, then try again.".into());
    }
    driver::install()?;
    save(&app, |c| c.pad_mic_for_apps = true).map(drop)
}

/// Its maker's page, to get it there or to thank them.
#[tauri::command(async)]
fn cable_page(app: AppHandle) -> Res<()> {
    leave(&app, || shell::open(driver::PAGE, None))
}

#[tauri::command(async)]
fn voices(app: AppHandle) -> Value {
    voice::choices(&app)
}

#[tauri::command(async)]
fn get_voice(app: AppHandle, id: String) -> Res<()> {
    voice::install(&app, &id)
}

#[tauri::command]
fn cancel_voice() {
    voice::cancel();
}

#[tauri::command(async)]
fn remove_voice(id: String) -> Res<()> {
    voice::remove(&id)
}

#[tauri::command(async)]
fn set_option(app: AppHandle, key: String, value: Value) -> Res<Value> {
    if key == "autostart" {
        let a = app.autolaunch();
        if value == json!(true) { a.enable() } else { a.disable() }.map_err(|e| e.to_string())?;
        return Ok(json!({ "autostart": a.is_enabled().unwrap_or(false) }));
    }
    // Set by name through JSON, so an unknown key or a wrong type is rejected as a whole.
    let mut v = serde_json::to_value(&**shared(&app).config.read().unwrap()).map_err(|e| e.to_string())?;
    let slot = v.get_mut(&key).ok_or("unknown option")?;
    let value = match value.as_f64() {
        Some(n) if slot.is_number() => json!(n.clamp(1.0, 10.0)),
        _ => value,
    };
    *slot = value;
    let new: Config = serde_json::from_value(v).map_err(|e| e.to_string())?;
    if key == "show_on_taskbar" {
        taskbar::show(new.show_on_taskbar);
    }
    save(&app, |c| *c = new)
}

#[tauri::command(async)]
fn set_binding(app: AppHandle, profile: String, button: String, action: Option<String>) -> Res<Value> {
    let known = match button.strip_prefix("wheel+") {
        Some(s) => engine::SLOTS.contains(&s),
        None => {
            let b = button.strip_prefix("create+").unwrap_or(&button);
            b != "ps" && pad::BUTTONS.contains(&b)
        }
    };
    if !known
        || !config::PROFILES.iter().any(|p| p.0 == profile)
        || action.as_ref().is_some_and(|a| !config::ACTIONS.iter().any(|x| x.0 == a))
    {
        return Err("unknown binding".into());
    }
    save(&app, |c| {
        let m = c.bindings.entry(profile.clone()).or_default();
        match action {
            Some(a) if a != config::default_action(&profile, &button) => m.insert(button, a),
            _ => m.remove(&button),
        };
        c.bindings.retain(|_, m| !m.is_empty());
    })
}

#[tauri::command(async)]
fn set_app_profile(app: AppHandle, exe: String, profile: Option<String>) -> Res<Value> {
    if exe.is_empty() || profile.as_ref().is_some_and(|p| !config::PROFILES.iter().any(|x| x.0 == p)) {
        return Err("unknown profile".into());
    }
    save(&app, |c| {
        match profile {
            Some(p) => c.app_profiles.insert(exe, p),
            None => c.app_profiles.remove(&exe),
        };
    })
}

#[tauri::command(async)]
fn set_pinned(app: AppHandle, ids: Vec<String>) -> Res<Value> {
    save(&app, |c| c.pinned = Some(ids))
}

fn overlay(app: &tauri::App, label: &str, page: &str, w: f64, h: f64) -> tauri::Result<tauri::WebviewWindow> {
    let mut data = app.path().app_local_data_dir()?;
    if rights::is_admin() {
        // The browser engine can't share its files between copies with different rights.
        data.push("admin");
    }
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .data_directory(data)
        .title("DeckHand")
        .inner_size(w, h)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()
}

fn main() {
    rights::start();
    let mut builder = tauri::Builder::default();
    // A scripted copy may run beside the real one.
    if std::env::var_os("DECKHAND_SCRIPT").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| host::set_ui(app, Ui::Deck)));
    }
    builder
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .manage(Shared::new())
        .invoke_handler(tauri::generate_handler![
            boot, windows, capture, apps, picture, films, sound, set_volume, media_command, activate, close_window,
            open_app, play, system, set_ui, set_paused, watch_pad, add_game_support, set_admin, tick, type_text, erase, press_keys,
            typing, suggest, learn, forget_words, talk, dictate, emoji, cable, add_cable, cable_page, voices, get_voice, cancel_voice, remove_voice, arrange, set_option,
            set_binding, set_app_profile, set_pinned
        ])
        .setup(|app| {
            overlay(app, "deck", "deck.html", 1280.0, 720.0)?;
            overlay(app, "osk", "osk.html", 1000.0, 400.0)?;
            overlay(app, "hud", "hud.html", 1100.0, 340.0)?.set_ignore_cursor_events(true)?;

            let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
            let menu = Menu::with_items(
                app,
                &[&item("deck", "Open the deck")?, &item("pause", "Pause or resume the pad")?, &item("quit", "Quit")?],
            )?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().expect("bundled icon").clone())
                .tooltip("DeckHand")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "deck" => host::set_ui(app, Ui::Deck),
                    "pause" => host::set_paused(app, !shared(app).paused.load(Relaxed)),
                    _ => app.exit(0),
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state, .. } = e {
                        if button_state == tauri::tray::MouseButtonState::Up {
                            host::set_ui(tray.app_handle(), Ui::Deck);
                        }
                    }
                })
                .build(app)?;

            let on = shared(app.handle()).config.read().unwrap().show_on_taskbar;
            taskbar::start(app.handle().clone(), on);

            let h = app.handle().clone();
            std::thread::spawn(move || host::watch_front(h));
            let h = app.handle().clone();
            std::thread::spawn(move || host::run_pad(h));
            let h = app.handle().clone();
            std::thread::spawn(move || cable::run(h));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("DeckHand could not start")
        .run(|_, e| {
            if let tauri::RunEvent::Exit = e {
                cable::close();
                padmic::close();
                padsound::close();
            }
        });
}
