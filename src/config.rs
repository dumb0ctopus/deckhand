//! Settings, button bindings, and which profile an app gets.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Speeds run 1..=10; 5 is the tuned default.
    pub pointer_speed: f32,
    pub scroll_speed: f32,
    pub touch_speed: f32,
    pub air_speed: f32,
    pub air_flip_x: bool,
    pub air_flip_y: bool,
    pub natural_scroll: bool,
    pub tap_to_click: bool,
    pub haptics: bool,
    pub trigger_feel: bool,
    /// Links slow the pointer down.
    pub link_brake: bool,
    /// Clicking a text box opens the keyboard.
    pub auto_keyboard: bool,
    /// Light keys while Windows is light. Otherwise the keyboard is always dark.
    pub keyboard_match_windows: bool,
    /// Suggest words this person has used before. They are kept on this PC only.
    pub learn_words: bool,
    /// Which speech model turns voice into text. None is the one that suits this PC.
    pub voice_model: Option<String>,
    /// "pad" or "pc". None picks the nearer one.
    pub microphone: Option<String>,
    /// Play the PC's sound in an earpiece that is plugged into the pad, and not from the speakers.
    pub pad_sound: bool,
    /// Pass the pad's microphone on to other apps, through VB-CABLE. Off, as that may be in use for something else.
    pub pad_mic_for_apps: bool,
    /// One of the big model's languages. None lets it work out which is spoken.
    pub voice_language: Option<String>,
    pub lightbar: bool,
    /// Show VLC history and the Videos folder on Home.
    pub show_films: bool,
    pub show_on_taskbar: bool,
    /// Offer games a virtual Xbox pad.
    pub game_pad: bool,
    /// Executable name -> profile, for apps the user has set by hand.
    pub app_profiles: BTreeMap<String, String>,
    /// Only what differs from the defaults: profile -> button -> action.
    pub bindings: BTreeMap<String, BTreeMap<String, String>>,
    /// None until the user pins something; the deck then picks sensible apps itself.
    pub pinned: Option<Vec<String>>,
    /// How often each set of controls has been introduced, so that the explaining stops.
    pub introduced: BTreeMap<String, u32>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            pointer_speed: 5.0,
            scroll_speed: 5.0,
            touch_speed: 5.0,
            air_speed: 5.0,
            air_flip_x: false,
            air_flip_y: false,
            natural_scroll: false,
            tap_to_click: true,
            haptics: true,
            trigger_feel: true,
            link_brake: true,
            auto_keyboard: true,
            keyboard_match_windows: false,
            learn_words: true,
            voice_model: None,
            microphone: None,
            pad_sound: true,
            pad_mic_for_apps: false,
            voice_language: None,
            lightbar: true,
            show_films: true,
            show_on_taskbar: true,
            game_pad: true,
            app_profiles: BTreeMap::new(),
            bindings: BTreeMap::new(),
            pinned: None,
            introduced: BTreeMap::new(),
        }
    }
}

/// Where settings and learned words are kept.
pub fn folder() -> PathBuf {
    path().parent().map(PathBuf::from).unwrap_or_default()
}

fn path() -> PathBuf {
    std::env::var_os("DECKHAND_CONFIG").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("DeckHand").join("config.json")
    })
}

impl Config {
    pub fn load() -> Config {
        let p = path();
        let Ok(text) = std::fs::read_to_string(&p) else { return Config::default() };
        serde_json::from_str(&text).unwrap_or_else(|_| {
            // Keep a hand-edited file that no longer parses instead of overwriting it.
            let _ = std::fs::rename(&p, p.with_extension("broken.json"));
            Config::default()
        })
    }

    pub fn save(&self) -> Result<(), String> {
        let p = path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let tmp = p.with_extension("tmp");
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &p)).map_err(|e| e.to_string())
    }

    /// `button` is a name from `pad::BUTTONS`, "create+<name>" while the wheel's button is held, or
    /// "wheel+<slot>" for a place on the wheel.
    pub fn action(&self, profile: &str, button: &str) -> &str {
        self.bindings
            .get(profile)
            .and_then(|m| m.get(button))
            .map(String::as_str)
            .unwrap_or_else(|| default_action(profile, button))
    }
}

pub const PROFILES: [(&str, &str); 7] = [
    ("desktop", "Desktop"),
    ("menu", "Menus"),
    ("browser", "Browser"),
    ("webvideo", "Web video"),
    ("player", "Movies"),
    ("game", "Game"),
    ("native", "Game, own support"),
];

pub fn profile_label(id: &str) -> &'static str {
    PROFILES.iter().find(|p| p.0 == id).map_or("Desktop", |p| p.1)
}

pub fn profile_color(id: &str) -> [u8; 3] {
    match id {
        "browser" => [0, 150, 110],
        "webvideo" | "player" => [190, 60, 0],
        "game" => [190, 10, 60],
        _ => [0, 60, 255],
    }
}

pub fn default_action(profile: &str, button: &str) -> &'static str {
    if crate::engine::is_game(profile) {
        return "none";
    }
    if let Some(b) = button.strip_prefix("create+") {
        return match b {
            "up" => "key:win+tab",
            "down" => "key:win+d",
            "left" => "key:win+ctrl+left",
            "right" => "key:win+ctrl+right",
            "cross" => "key:ctrl+c",
            "triangle" => "key:ctrl+v",
            "square" => "key:ctrl+a",
            "circle" => "key:ctrl+z",
            "l1" => "key:win+left",
            "r1" => "key:win+right",
            "l2" => "key:ctrl+-",
            "r2" => "key:ctrl+=",
            "l3" => "key:win+up",
            "r3" => "key:win+a",
            "options" => "key:alt+f4",
            "pad" => "key:win+e",
            "mute" => "voice",
            _ => "none",
        };
    }
    if let Some(s) = button.strip_prefix("wheel+") {
        return wheel_action(profile, s);
    }
    let video = matches!(profile, "webvideo" | "player");
    match (profile, button) {
        ("menu", "cross") => "key:enter",
        ("player", "cross") => "player.toggle",
        ("player", "circle") => "player.exit",
        ("player", "square") => "player.subs",
        ("player", "triangle") => "player.full",
        ("player", "left") => "player.back",
        ("player", "right") => "player.forward",
        ("player", "l1") => "player.prev",
        ("player", "r1") => "player.next",
        ("player", "l2") => "player.scrub_back",
        ("player", "r2") => "player.scrub_forward",
        ("player", "l3") => "player.slower",
        ("player", "r3") => "player.faster",
        ("player", "options") => "player.audio",
        ("webvideo", "cross") => "key:space",
        ("webvideo", "square") => "key:c",
        ("webvideo", "triangle") => "key:f",
        ("browser", "l1") => "key:ctrl+shift+tab",
        ("browser", "r1") => "key:ctrl+tab",
        (_, "up") if video => "vol.up",
        (_, "down") if video => "vol.down",
        (_, "cross") => "click.left",
        ("webvideo" | "menu", "circle") => "key:esc",
        (_, "circle") => "back",
        (_, "square") => "click.right",
        (_, "triangle") => "keyboard",
        (_, "up") => "key:up",
        (_, "down") => "key:down",
        (_, "left") => "key:left",
        (_, "right") => "key:right",
        (_, "l1") => "switch.prev",
        (_, "r1") => "switch.next",
        (_, "l2") => "air",
        (_, "r2") => "click.left",
        (_, "l3") => "click.middle",
        (_, "r3") => "key:enter",
        (_, "create") => "wheel",
        (_, "options") => "key:win",
        (_, "pad") => "click.left",
        (_, "mute") => "vol.mute",
        _ => "none",
    }
}

/// Copy and Paste keep their places wherever there is text.
fn wheel_action(profile: &str, slot: &str) -> &'static str {
    match (profile, slot) {
        ("webvideo", "n") => "key:f",
        ("webvideo", "ne") => "key:shift+.",
        ("webvideo", "e") => "key:shift+n",
        ("webvideo", "se") => "vol.mute",
        ("webvideo", "s") => "key:c",
        ("webvideo", "w") => "key:alt+left",
        ("webvideo", "nw") => "key:shift+,",
        ("player", "n") => "player.full",
        ("player", "ne") => "player.faster",
        ("player", "e") => "player.next",
        ("player", "se") => "player.audio",
        ("player", "s") => "player.subs",
        ("player", "w") => "player.prev",
        ("player", "nw") => "player.slower",
        ("browser", "n") => "address",
        ("browser", "ne") => "key:ctrl+t",
        ("browser", "se") => "key:ctrl+w",
        ("browser", "s") => "key:f5",
        ("browser", "sw") => "key:ctrl+shift+t",
        ("browser", "nw") => "key:ctrl+a",
        (_, "n") => "key:ctrl+a",
        (_, "ne") => "key:win+v",
        (_, "e") => "key:ctrl+v",
        (_, "se") => "key:alt+f4",
        (_, "s") => "key:ctrl+z",
        (_, "sw") => "key:win+printscreen",
        (_, "w") => "key:ctrl+c",
        (_, "nw") => "key:ctrl+x",
        _ => "none",
    }
}

/// Everything a button can be set to in the Controls screen: id, label, group.
pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("none", "Nothing", "General"),
    ("deck", "Open the deck", "General"),
    ("keyboard", "On-screen keyboard", "General"),
    ("voice", "Voice typing", "General"),
    ("wheel", "Quick wheel", "General"),
    ("back", "Go back", "General"),
    ("click.left", "Left click", "Pointer"),
    ("click.right", "Right click", "Pointer"),
    ("click.middle", "Middle click", "Pointer"),
    ("air", "Aim by tilting (hold)", "Pointer"),
    ("precise", "Slow pointer (hold)", "Pointer"),
    ("key:win", "Start menu", "Windows"),
    ("switch.next", "Next window", "Windows"),
    ("switch.prev", "Previous window", "Windows"),
    ("key:win+tab", "Task view", "Windows"),
    ("key:win+d", "Show desktop", "Windows"),
    ("key:win+ctrl+left", "Previous virtual desktop", "Windows"),
    ("key:win+ctrl+right", "Next virtual desktop", "Windows"),
    ("key:win+left", "Snap window left", "Windows"),
    ("key:win+right", "Snap window right", "Windows"),
    ("key:win+up", "Maximise window", "Windows"),
    ("key:win+down", "Restore or minimise", "Windows"),
    ("key:alt+f4", "Close window", "Windows"),
    ("key:win+a", "Quick settings", "Windows"),
    ("key:win+n", "Notifications", "Windows"),
    ("key:win+s", "Windows search", "Windows"),
    ("key:win+e", "File Explorer", "Windows"),
    ("key:win+i", "Windows settings", "Windows"),
    ("key:win+printscreen", "Screenshot", "Windows"),
    ("key:win+shift+s", "Snip part of the screen", "Windows"),
    ("key:enter", "Enter", "Keys"),
    ("key:esc", "Escape", "Keys"),
    ("key:space", "Space", "Keys"),
    ("key:tab", "Tab", "Keys"),
    ("key:shift+tab", "Shift+Tab", "Keys"),
    ("key:backspace", "Backspace", "Keys"),
    ("key:delete", "Delete", "Keys"),
    ("key:up", "Arrow up", "Keys"),
    ("key:down", "Arrow down", "Keys"),
    ("key:left", "Arrow left", "Keys"),
    ("key:right", "Arrow right", "Keys"),
    ("key:pageup", "Page up", "Keys"),
    ("key:pagedown", "Page down", "Keys"),
    ("key:home", "Home", "Keys"),
    ("key:end", "End", "Keys"),
    ("key:ctrl+c", "Copy", "Editing"),
    ("key:ctrl+v", "Paste", "Editing"),
    ("key:ctrl+x", "Cut", "Editing"),
    ("key:win+v", "Clipboard history", "Editing"),
    ("key:ctrl+a", "Select all", "Editing"),
    ("key:ctrl+z", "Undo", "Editing"),
    ("key:ctrl+y", "Redo", "Editing"),
    ("key:ctrl+s", "Save", "Editing"),
    ("key:ctrl+=", "Zoom in", "Editing"),
    ("key:ctrl+-", "Zoom out", "Editing"),
    ("address", "Search or type an address", "Browser"),
    ("search", "Search for the selected text", "Browser"),
    ("key:alt+left", "Back", "Browser"),
    ("key:alt+right", "Forward", "Browser"),
    ("key:ctrl+tab", "Next tab", "Browser"),
    ("key:ctrl+shift+tab", "Previous tab", "Browser"),
    ("key:ctrl+t", "New tab", "Browser"),
    ("key:ctrl+w", "Close tab", "Browser"),
    ("key:ctrl+shift+t", "Reopen closed tab", "Browser"),
    ("key:f5", "Refresh", "Browser"),
    ("key:f11", "Browser fullscreen", "Browser"),
    ("key:f", "Web video fullscreen", "Browser"),
    ("key:c", "Web video captions", "Browser"),
    ("key:shift+.", "Web video faster", "Browser"),
    ("key:shift+,", "Web video slower", "Browser"),
    ("key:shift+n", "Next web video", "Browser"),
    ("vol.up", "Volume up", "Sound"),
    ("vol.down", "Volume down", "Sound"),
    ("vol.mute", "Mute", "Sound"),
    ("key:mediaplay", "Play or pause music", "Sound"),
    ("key:medianext", "Next track", "Sound"),
    ("key:mediaprev", "Previous track", "Sound"),
    ("player.toggle", "Play or pause", "Movies"),
    ("player.back", "Skip back", "Movies"),
    ("player.forward", "Skip forward", "Movies"),
    ("player.scrub_back", "Rewind (trigger speed)", "Movies"),
    ("player.scrub_forward", "Fast-forward (trigger speed)", "Movies"),
    ("player.prev", "Previous file", "Movies"),
    ("player.next", "Next file", "Movies"),
    ("player.subs", "Next subtitle track", "Movies"),
    ("player.audio", "Next audio track", "Movies"),
    ("player.full", "Fullscreen", "Movies"),
    ("player.exit", "Leave fullscreen", "Movies"),
    ("player.slower", "Play slower", "Movies"),
    ("player.faster", "Play faster", "Movies"),
];

const PLAYERS: [&str; 7] =
    ["vlc.exe", "mpv.exe", "mpvnet.exe", "mpc-hc64.exe", "mpc-hc.exe", "mpc-be64.exe", "microsoft.media.player.exe"];
const BROWSERS: [&str; 8] = [
    "chrome.exe", "msedge.exe", "brave.exe", "firefox.exe", "opera.exe", "vivaldi.exe", "arc.exe", "zen.exe",
];
/// Start, search, notification and Alt+Tab surfaces, driven by arrows and Enter.
const MENUS: [&str; 4] =
    ["startmenuexperiencehost.exe", "searchhost.exe", "searchapp.exe", "shellexperiencehost.exe"];
/// Things that go fullscreen without being games.
const NOT_GAMES: [&str; 26] = [
    "explorer.exe", "powerpnt.exe", "applicationframehost.exe", "code.exe", "windowsterminal.exe", "mstsc.exe",
    "lockapp.exe", "claude.exe", "whatsapp.exe", "whatsapp.root.exe", "telegram.exe", "discord.exe", "spotify.exe",
    "ms-teams.exe", "zoom.exe", "slack.exe", "photos.exe", "snippingtool.exe", "screenclippinghost.exe",
    "textinputhost.exe", "acrobat.exe", "sumatrapdf.exe", "obs64.exe", "steam.exe", "steamwebhelper.exe",
    "epicgameslauncher.exe",
];
const GAME_DIRS: [&str; 6] =
    ["\\steamapps\\common\\", "\\epic games\\", "\\xboxgames\\", "\\gog galaxy\\games\\", "\\riot games\\", "\\ea games\\"];

/// `path` is the full, lower-case executable path of the foreground app; `class` its window class.
pub fn pick_profile<'a>(cfg: &'a Config, path: &str, class: &str, fullscreen: bool) -> &'a str {
    let exe = path.rsplit('\\').next().unwrap_or(path);
    if MENUS.contains(&exe) || (exe == "explorer.exe" && class == "XamlExplorerHostIslandWindow") {
        return "menu";
    }
    if let Some(p) = cfg.app_profiles.get(exe) {
        return p;
    }
    if PLAYERS.contains(&exe) {
        "player"
    } else if BROWSERS.contains(&exe) {
        if fullscreen { "webvideo" } else { "browser" }
    } else if NOT_GAMES.contains(&exe) {
        "desktop"
    } else if fullscreen || GAME_DIRS.iter().any(|d| path.contains(d)) {
        "game"
    } else {
        "desktop"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inject::parse_combo, pad::BUTTONS};

    #[test]
    fn profiles() {
        let mut c = Config::default();
        let pick = |c: &Config, p: &str, full| pick_profile(c, p, "", full).to_string();
        assert_eq!(pick(&c, r"c:\program files (x86)\videolan\vlc\vlc.exe", true), "player");
        assert_eq!(pick(&c, r"c:\x\chrome.exe", false), "browser");
        assert_eq!(pick(&c, r"c:\x\chrome.exe", true), "webvideo");
        assert_eq!(pick(&c, r"d:\steam\steamapps\common\hades\hades.exe", false), "game");
        assert_eq!(pick(&c, r"d:\games\elden.exe", true), "game");
        assert_eq!(pick(&c, r"c:\windows\explorer.exe", true), "desktop");
        assert_eq!(pick(&c, r"c:\epic games\launcher\epicgameslauncher.exe", false), "desktop");
        assert_eq!(pick(&c, r"c:\windows\systemapps\x\startmenuexperiencehost.exe", true), "menu");
        assert_eq!(pick_profile(&c, r"c:\windows\explorer.exe", "XamlExplorerHostIslandWindow", true), "menu");
        c.app_profiles.insert("elden.exe".into(), "desktop".into());
        assert_eq!(pick(&c, r"d:\games\elden.exe", true), "desktop");
    }

    #[test]
    fn every_default_is_a_listed_action_with_valid_keys() {
        for (p, _) in PROFILES {
            for b in BUTTONS {
                for name in [b.to_string(), format!("create+{b}")].into_iter().chain(crate::engine::SLOTS.map(|s| format!("wheel+{s}"))) {
                    let a = default_action(p, &name);
                    assert!(ACTIONS.iter().any(|x| x.0 == a), "{p}/{name}: {a} is not in ACTIONS");
                }
            }
        }
        for (a, _, _) in ACTIONS {
            if let Some(k) = a.strip_prefix("key:") {
                assert!(parse_combo(k).is_some(), "{a}");
            }
        }
    }
}
