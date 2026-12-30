//! What setup does to the PC, all of it inside the user's own profile, and how it is undone.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::core::{w, Interface, GUID, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, SW_SHOWNORMAL, WM_CLOSE};
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

pub const VERSION: &str = env!("APP_VERSION");
const NAME: &str = "DeckHand";
const EXE: &str = "DeckHand.exe";
const UNINSTALLER: &str = "Uninstall.exe";
const MARK: &[u8; 8] = b"DECKHAND";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DeckHand";
const WEBVIEW: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

type Res<T> = Result<T, String>;

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// Where the last install went, or the usual place for apps that belong to one user.
pub fn default_dir() -> PathBuf {
    let before = CURRENT_USER.open(UNINSTALL).and_then(|k| k.get_string("InstallLocation")).ok();
    before.map(PathBuf::from).filter(|p| p.join(EXE).is_file()).unwrap_or_else(|| {
        known(&FOLDERID_LocalAppData).unwrap_or_default().join("Programs").join(NAME)
    })
}

pub fn installed(dir: &Path) -> bool {
    dir.join(EXE).is_file()
}

fn start_menu() -> Option<PathBuf> {
    Some(known(&FOLDERID_Programs)?.join("DeckHand.lnk"))
}

fn desktop() -> Option<PathBuf> {
    Some(known(&FOLDERID_Desktop)?.join("DeckHand.lnk"))
}

pub fn on_desktop() -> bool {
    desktop().is_some_and(|p| p.exists())
}

pub fn starts_with_windows() -> bool {
    CURRENT_USER.open(RUN).and_then(|k| k.get_string(NAME)).is_ok() || for_everyone(RUN).is_some()
}

/// Up to 0.3.0, DeckHand could set itself to start for everyone on the PC, from wherever it was then. Only if setup runs
/// as administrator can that be found here and undone. Else the app does it when it next has those rights.
fn for_everyone(list: &str) -> Option<windows_registry::Key> {
    LOCAL_MACHINE.options().read().write().open(list).ok().filter(|k| k.get_value(NAME).is_ok())
}

fn forget_for_everyone() {
    for k in [RUN, RUN_APPROVED].into_iter().filter_map(for_everyone) {
        let _ = k.remove_value(NAME);
    }
}

/// The setup file is this program, then the app, then the app's length and a mark.
pub struct Package {
    program: Vec<u8>,
    app: Vec<u8>,
}

pub fn package() -> Option<Package> {
    split(fs::read(std::env::current_exe().ok()?).ok()?)
}

fn split(mut all: Vec<u8>) -> Option<Package> {
    let end = all.len().checked_sub(16)?;
    if &all[end + 8..] != MARK {
        return None;
    }
    let len = usize::try_from(u64::from_le_bytes(all[end..end + 8].try_into().ok()?)).ok()?;
    let start = end.checked_sub(len)?;
    all.truncate(end);
    let app = all.split_off(start);
    app.starts_with(b"MZ").then_some(Package { program: all, app })
}

/// Every DeckHand that is running, wherever it was started from: two can't share the pad.
fn running() -> Vec<u32> {
    let mut found = Vec::new();
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(EXE) {
                found.push(e.th32ProcessID);
            }
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
    }
    found
}

pub fn is_running() -> bool {
    !running().is_empty()
}

fn stop_running() -> Res<()> {
    // Asked first, so that it can put Windows' speakers and microphone back as they were.
    unsafe {
        if let Ok(w) = FindWindowW(w!("DeckHandTaskbar"), None) {
            let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
            for _ in 0..60 {
                if !is_running() {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    for pid in running() {
        unsafe {
            let Ok(p) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) else { continue };
            let _ = TerminateProcess(p, 0);
            WaitForSingleObject(p, 4000);
            let _ = CloseHandle(p);
        }
    }
    if is_running() { Err("DeckHand is still running. Quit it from the tray, then try again.".into()) } else { Ok(()) }
}

/// Writes beside the old file and then swaps, so a failure never leaves half an app.
fn put(path: &Path, data: &[u8], mut progress: impl FnMut(f32)) -> Res<()> {
    let why = |e: std::io::Error| format!("Couldn't write {}. {e}", path.display());
    let fresh = path.with_extension("new");
    let mut f = fs::File::create(&fresh).map_err(why)?;
    for (i, chunk) in data.chunks(1 << 18).enumerate() {
        f.write_all(chunk).map_err(why)?;
        progress(((i + 1) << 18) as f32 / data.len() as f32);
    }
    f.sync_all().map_err(why)?;
    drop(f);
    // A virus scanner may hold the old file for a moment.
    for _ in 0..20 {
        if fs::rename(&fresh, path).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    fs::rename(&fresh, path).map_err(|e| {
        let _ = fs::remove_file(&fresh);
        why(e)
    })
}

fn shortcut(at: &Path, exe: &Path) -> windows::core::Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe))?;
        link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap_or(exe)))?;
        link.SetDescription(w!("Drive this PC with a DualSense"))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

#[derive(Clone, Copy)]
pub struct Choices {
    pub startup: bool,
    pub desktop: bool,
}

pub fn install(p: &Package, dir: &Path, c: Choices, mut progress: impl FnMut(f32)) -> Res<()> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    stop_running()?;
    fs::create_dir_all(dir).map_err(|e| format!("Couldn't make {}. {e}", dir.display()))?;
    let exe = dir.join(EXE);
    put(&exe, &p.app, |f| progress(f.min(1.0) * 0.9))?;
    put(&dir.join(UNINSTALLER), &p.program, |_| {})?;

    if let Some(l) = start_menu() {
        shortcut(&l, &exe).map_err(|e| format!("Couldn't add DeckHand to the Start menu. {}", e.message()))?;
    }
    if let Some(l) = desktop() {
        if c.desktop {
            let _ = shortcut(&l, &exe);
        } else {
            let _ = fs::remove_file(l);
        }
    }
    register(p, dir, c.startup).map_err(|e| format!("Couldn't register DeckHand with Windows. {}", e.message()))?;
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    progress(1.0);
    Ok(())
}

fn register(p: &Package, dir: &Path, startup: bool) -> windows_registry::Result<()> {
    let exe = dir.join(EXE).display().to_string();
    let remove = dir.join(UNINSTALLER).display().to_string();
    let k = CURRENT_USER.create(UNINSTALL)?;
    k.set_string("DisplayName", NAME)?;
    k.set_string("DisplayVersion", VERSION)?;
    k.set_string("Publisher", NAME)?;
    k.set_string("DisplayIcon", &exe)?;
    k.set_string("InstallLocation", dir.display().to_string())?;
    k.set_string("UninstallString", format!("\"{remove}\""))?;
    k.set_string("QuietUninstallString", format!("\"{remove}\" --silent"))?;
    k.set_u32("EstimatedSize", ((p.app.len() + p.program.len()) / 1024) as u32)?;
    k.set_u32("NoModify", 1)?;
    k.set_u32("NoRepair", 1)?;

    // The same entry the app's own Start with Windows switch makes.
    let run = CURRENT_USER.create(RUN)?;
    if startup {
        run.set_string(NAME, format!("\"{exe}\""))?;
    } else {
        let _ = run.remove_value(NAME);
    }
    forget_for_everyone();
    // Forget an old choice made in Task Manager, which would win over this one.
    if let Ok(k) = CURRENT_USER.create(RUN_APPROVED) {
        let _ = k.remove_value(NAME);
    }
    Ok(())
}

pub fn remove(dir: &Path, settings_too: bool, mut progress: impl FnMut(f32)) -> Res<()> {
    stop_running()?;
    progress(0.3);
    let exe = dir.join(EXE);
    if exe.exists() {
        fs::remove_file(&exe).map_err(|e| format!("Couldn't delete {}. {e}", exe.display()))?;
    }
    let _ = fs::remove_file(dir.join(UNINSTALLER));
    // Only if it is empty: anything else in there isn't ours.
    let _ = fs::remove_dir(dir);
    progress(0.6);
    for l in [start_menu(), desktop()].into_iter().flatten() {
        let _ = fs::remove_file(l);
    }
    for key in [RUN, RUN_APPROVED] {
        if let Ok(k) = CURRENT_USER.create(key) {
            let _ = k.remove_value(NAME);
        }
    }
    forget_for_everyone();
    let _ = CURRENT_USER.remove_tree(UNINSTALL);
    // The browser engine's cache for the deck's windows.
    if let Some(p) = known(&FOLDERID_LocalAppData) {
        let _ = fs::remove_dir_all(p.join("dev.deckhand.app"));
    }
    if settings_too {
        if let Some(p) = known(&FOLDERID_RoamingAppData) {
            let _ = fs::remove_dir_all(p.join(NAME));
        }
    }
    progress(1.0);
    Ok(())
}

/// A program can't delete itself, so a copy in the temp folder does the removing.
pub fn hand_over(dir: &Path, silent: bool) -> Res<()> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let copy = std::env::temp_dir().join(format!("DeckHand-uninstall-{}.exe", std::process::id()));
    fs::copy(me, &copy).map_err(|e| e.to_string())?;
    let mut c = std::process::Command::new(copy);
    c.arg("--from").arg(dir);
    if silent {
        c.arg("--silent");
    }
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// The deck is drawn by WebView2, which every up-to-date Windows 11 already has.
pub fn has_webview() -> bool {
    let there = |k: windows_registry::Result<windows_registry::Key>| {
        k.and_then(|k| k.get_string("pv")).is_ok_and(|v| !v.is_empty() && v != "0.0.0.0")
    };
    there(LOCAL_MACHINE.open(format!(r"SOFTWARE\WOW6432Node\{WEBVIEW}")))
        || there(LOCAL_MACHINE.open(format!(r"SOFTWARE\{WEBVIEW}")))
        || there(CURRENT_USER.open(format!(r"Software\{WEBVIEW}")))
}

pub fn get_webview() {
    unsafe {
        let page = w!("https://developer.microsoft.com/microsoft-edge/webview2/#download");
        ShellExecuteW(None, w!("open"), page, None, None, SW_SHOWNORMAL);
    }
}

/// ViGEmBus, which lets DeckHand show games an Xbox pad.
pub fn has_driver() -> bool {
    LOCAL_MACHINE.open(r"SYSTEM\CurrentControlSet\Services\ViGEmBus").is_ok()
}

/// Windows' package manager fetches the driver from its maker and checks it. Look at has_driver to see
/// whether it worked: the user may have said no.
pub fn add_driver() {
    use std::os::windows::process::CommandExt;
    // By its full path: a bare name would also be looked for beside the setup file.
    let Some(winget) = known(&FOLDERID_LocalAppData).map(|p| p.join(r"Microsoft\WindowsApps\winget.exe")) else {
        return;
    };
    let _ = std::process::Command::new(winget)
        .args(["install", "--id", "ViGEm.ViGEmBus", "--exact", "--source", "winget", "--silent"])
        .args(["--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"])
        .creation_flags(CREATE_NO_WINDOW.0)
        .status();
}

pub fn open_app(dir: &Path) {
    let _ = std::process::Command::new(dir.join(EXE)).current_dir(dir).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(program: &[u8], app: &[u8]) -> Vec<u8> {
        [program, app, &(app.len() as u64).to_le_bytes(), MARK].concat()
    }

    #[test]
    fn splits_the_setup_file() {
        let p = split(joined(b"MZprogram", b"MZthe app")).unwrap();
        assert_eq!((&p.program[..], &p.app[..]), (&b"MZprogram"[..], &b"MZthe app"[..]));
    }

    #[test]
    fn refuses_a_damaged_download() {
        let whole = joined(b"MZprogram", b"MZthe app");
        assert!(split(whole[..whole.len() - 1].to_vec()).is_none());
        assert!(split(b"MZjust the program".to_vec()).is_none());
        assert!(split(vec![]).is_none());
        let mut lies = whole;
        let at = lies.len() - 16;
        lies[at..at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(split(lies).is_none());
    }
}
