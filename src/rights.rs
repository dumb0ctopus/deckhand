//! Running as administrator. Windows ignores input that an ordinary program sends to one with more
//! rights, such as Task Manager, so DeckHand can restart itself with those rights, and back.

use crate::shell;
use serde::Serialize;
use std::sync::OnceLock;
use std::time::Duration;
use windows::core::{w, Interface, Result, BSTR, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, SW_SHOWNORMAL};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Rights {
    /// Not an administrator's account, or Windows' permission prompts are off: nothing to offer.
    Fixed,
    /// An ordinary program that the user could let run as administrator.
    Ordinary,
    Admin,
}

pub fn rights() -> Rights {
    static R: OnceLock<Rights> = OnceLock::new();
    *R.get_or_init(|| unsafe {
        let mut token = HANDLE::default();
        let mut kind = TOKEN_ELEVATION_TYPE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return Rights::Fixed;
        }
        let mut n = 0;
        let size = size_of::<TOKEN_ELEVATION_TYPE>() as u32;
        let r = GetTokenInformation(token, TokenElevationType, Some(&mut kind as *mut _ as _), size, &mut n);
        let _ = CloseHandle(token);
        if r.is_ok() && kind == TokenElevationTypeFull {
            Rights::Admin
        } else if r.is_ok() && kind == TokenElevationTypeLimited {
            Rights::Ordinary
        } else {
            Rights::Fixed
        }
    })
}

pub fn is_admin() -> bool {
    rights() == Rights::Admin
}

/// Given to the copy that takes over, so it waits for this one to let go of the pad.
const HANDOVER: &str = "--handover";

enum Other {
    None,
    Running,
    /// It runs as administrator and this one doesn't, so they can't talk.
    OutOfReach,
}

/// Looks for another DeckHand by the name the single-instance plugin holds.
fn other() -> Other {
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("dev.deckhand.app-sim")) } {
        Ok(h) => {
            let _ = unsafe { CloseHandle(h) };
            Other::Running
        }
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => Other::OutOfReach,
        Err(_) => Other::None,
    }
}

/// Call before anything else starts.
pub fn start() {
    if is_admin() {
        // Any program of the user's can set these, so they mustn't steer one with more rights.
        for (name, _) in std::env::vars_os() {
            let n = name.to_string_lossy().to_uppercase();
            if n.starts_with("DECKHAND_") || n.starts_with("WEBVIEW2_") {
                std::env::remove_var(&name);
            }
        }
    }
    if std::env::args().any(|a| a == HANDOVER) {
        for _ in 0..100 {
            if matches!(other(), Other::None) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    // The plugin can't see that copy, and two can't share the pad.
    if matches!(other(), Other::OutOfReach) {
        std::process::exit(0);
    }
}

/// Starts a copy that runs as administrator. False if the user said no.
pub fn raise() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    crate::inject::claim_foreground_right();
    unsafe {
        let r = ShellExecuteW(
            None,
            w!("runas"),
            &HSTRING::from(exe.as_path()),
            &HSTRING::from(HANDOVER),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        r.0 as usize > 32
    }
}

/// Starts an ordinary copy.
pub fn lower() -> bool {
    std::env::current_exe().is_ok_and(|exe| open_as_user(&exe.to_string_lossy(), Some(HANDOVER)).is_ok())
}

/// Has the desktop, which runs with ordinary rights, open something, so that it doesn't get ours.
pub fn open_as_user(target: &str, args: Option<&str>) -> Result<()> {
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let (nowhere, mut hwnd) = (VARIANT::default(), 0);
        let desktop = all.FindWindowSW(&nowhere, &nowhere, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let view: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = view.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
        let _ = AllowSetForegroundWindow(shell::window_pid(HWND(hwnd as isize as _)));
        let args = args.map(VARIANT::from).unwrap_or_default();
        shell.ShellExecute(&BSTR::from(target), &args, &nowhere, &nowhere, &VARIANT::from(SW_SHOWNORMAL.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run by hand: `cargo test -- --ignored opens`. It flashes a console window.
    #[test]
    #[ignore]
    fn opens_through_the_desktop() {
        let out = std::env::temp_dir().join(format!("deckhand-{}.txt", std::process::id()));
        let args = format!("/c whoami /groups > \"{}\"", out.display());
        shell::sta(move || open_as_user("cmd.exe", Some(&args)).unwrap()).unwrap();
        std::thread::sleep(Duration::from_secs(3));
        let said = std::fs::read_to_string(&out).unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(said.contains("S-1-16-8192"), "not an ordinary program: {said}");
    }
}
