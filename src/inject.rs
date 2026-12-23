//! Synthetic mouse and keyboard input.

use std::sync::OnceLock;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouse {
    Left,
    Right,
    Middle,
}

/// With DECKHAND_DRY set, input is logged instead of sent, so tests never touch the desktop.
fn dry() -> bool {
    static D: OnceLock<bool> = OnceLock::new();
    *D.get_or_init(|| std::env::var_os("DECKHAND_DRY").is_some())
}

fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// Bounds of all monitors together: x, y, width, height.
pub fn virtual_screen() -> (i32, i32, i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
        )
    }
}

/// Absolute, because relative moves go through Windows' pointer acceleration.
pub fn move_to(x: i32, y: i32) {
    if dry() {
        return;
    }
    let (vx, vy, vw, vh) = virtual_screen();
    let norm = |p: i32, o: i32, size: i32| (((p - o) as f64 + 0.5) * 65536.0 / size as f64) as i32;
    send(&[mouse(
        norm(x, vx, vw),
        norm(y, vy, vh),
        0,
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    )]);
}

pub fn button(b: Mouse, down: bool) {
    if dry() {
        println!("inject mouse {b:?} {}", if down { "down" } else { "up" });
        return;
    }
    let f = match (b, down) {
        (Mouse::Left, true) => MOUSEEVENTF_LEFTDOWN,
        (Mouse::Left, false) => MOUSEEVENTF_LEFTUP,
        (Mouse::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (Mouse::Right, false) => MOUSEEVENTF_RIGHTUP,
        (Mouse::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
        (Mouse::Middle, false) => MOUSEEVENTF_MIDDLEUP,
    };
    send(&[mouse(0, 0, 0, f)]);
}

pub fn wheel(v: i32, h: i32) {
    if dry() {
        println!("inject wheel {v} {h}");
        return;
    }
    if v != 0 {
        send(&[mouse(0, 0, v, MOUSEEVENTF_WHEEL)]);
    }
    if h != 0 {
        send(&[mouse(0, 0, h, MOUSEEVENTF_HWHEEL)]);
    }
}

fn key_input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn vk_input(vk: u16, down: bool) -> INPUT {
    // Navigation keys, Win, PrintScreen and media keys need the extended flag, or Windows
    // treats them as their number-pad twins.
    let ext = matches!(vk, 0x21..=0x28 | 0x2c..=0x2e | 0x5b | 0x5c | 0xad..=0xb3);
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut f = KEYBD_EVENT_FLAGS(0);
    if ext {
        f |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        f |= KEYEVENTF_KEYUP;
    }
    key_input(vk, scan, f)
}

pub fn key(vk: u16, down: bool) {
    if dry() {
        println!("inject key {vk:#04x} {}", if down { "down" } else { "up" });
        return;
    }
    send(&[vk_input(vk, down)]);
}

/// Presses a combination in order and releases it in reverse, as one uninterruptible batch.
pub fn chord(keys: &[u16]) {
    if dry() {
        println!("inject chord {keys:02x?}");
        return;
    }
    let mut v: Vec<INPUT> = keys.iter().map(|k| vk_input(*k, true)).collect();
    v.extend(keys.iter().rev().map(|k| vk_input(*k, false)));
    send(&v);
}

pub fn text(s: &str) {
    if dry() {
        println!("inject text {} chars", s.chars().count());
        return;
    }
    let v: Vec<INPUT> = s
        .encode_utf16()
        .flat_map(|u| {
            [key_input(0, u, KEYEVENTF_UNICODE), key_input(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]
        })
        .collect();
    send(&v);
}

/// Makes this process the last one to have produced input, which is what
/// Windows checks before it lets a background program change the foreground window.
pub fn claim_foreground_right() {
    send(&[mouse(0, 0, 0, MOUSE_EVENT_FLAGS(0))]);
}

/// "ctrl+shift+tab" -> virtual key codes, or None if any part is unknown.
pub fn parse_combo(s: &str) -> Option<Vec<u16>> {
    s.split('+').map(|p| vk(p.trim())).collect()
}

fn vk(name: &str) -> Option<u16> {
    let one = {
        let mut c = name.chars();
        match (c.next(), c.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        }
    };
    if let Some(c) = one {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_uppercase() as u16);
        }
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x6f + n);
        }
    }
    Some(match name {
        "ctrl" => 0x11,
        "shift" => 0x10,
        "alt" => 0x12,
        "win" => 0x5b,
        "enter" => 0x0d,
        "esc" => 0x1b,
        "tab" => 0x09,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" => 0x2e,
        "insert" => 0x2d,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "printscreen" => 0x2c,
        "volup" => 0xaf,
        "voldown" => 0xae,
        "volmute" => 0xad,
        "medianext" => 0xb0,
        "mediaprev" => 0xb1,
        "mediaplay" => 0xb3,
        "[" => 0xdb,
        "]" => 0xdd,
        "=" => 0xbb,
        "-" => 0xbd,
        "," => 0xbc,
        "." => 0xbe,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos() {
        assert_eq!(parse_combo("ctrl+shift+tab"), Some(vec![0x11, 0x10, 0x09]));
        assert_eq!(parse_combo("f11"), Some(vec![0x7a]));
        assert_eq!(parse_combo("f"), Some(vec![0x46]));
        assert_eq!(parse_combo("ctrl+nope"), None);
    }
}
