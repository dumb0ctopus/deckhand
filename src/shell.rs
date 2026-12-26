//! What the deck needs from Windows: open windows, installed apps, icons, thumbnails, power.

use base64::Engine as _;
use serde::Serialize;
use std::ffi::c_void;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Runs shell work on its own single-threaded COM apartment, which many shell extensions need.
pub fn sta<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let r = f();
        CoUninitialize();
        r
    })
    .join()
    .ok()
}

pub fn hwnd(id: isize) -> HWND {
    HWND(id as *mut c_void)
}

fn take_pwstr(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

// --- windows ----------------------------------------------------------------------------------

pub fn window_pid(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..n as usize]))
    }
}

pub fn window_class(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

fn window_title(h: HWND) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

pub fn monitor_rect(h: HWND, work: bool) -> RECT {
    unsafe {
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut i);
        if work { i.rcWork } else { i.rcMonitor }
    }
}

/// Where a window can be seen to be, without the invisible borders that some have.
pub fn frame(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
        let _ = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut c_void, 16);
    }
    r
}

pub fn monitor_at(x: i32, y: i32) -> RECT {
    unsafe {
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut i);
        i.rcMonitor
    }
}

/// Covers its whole monitor and has no title bar. A merely maximised window doesn't count.
pub fn is_fullscreen(h: HWND) -> bool {
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r).is_err() || ["Progman", "WorkerW"].contains(&window_class(h).as_str()) {
            return false;
        }
        let m = monitor_rect(h, false);
        let covers = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
        let caption = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        covers && !caption
    }
}

/// Whether the pointer is on the taskbar, or on a preview, menu or tray panel that popped out of it.
pub fn pointer_on_taskbar(x: i32, y: i32) -> bool {
    const PARTS: [&str; 6] = [
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "TaskListThumbnailWnd",
        "XamlExplorerHostIslandWindow",
        "TopLevelWindowForOverflowXamlIsland",
        "NotifyIconOverflowWindow",
    ];
    let top = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
    PARTS.contains(&window_class(top).as_str())
}

fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as *mut c_void, 4);
    }
    c != 0
}

#[derive(Serialize, Clone)]
pub struct Win {
    pub id: isize,
    pub title: String,
    pub app: String,
    pub exe: String,
    /// Shell parsing name to ask for an icon with.
    pub icon: String,
    pub minimized: bool,
}

/// The same windows Alt+Tab shows, most recently used first.
pub fn windows() -> Vec<Win> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        let out = &mut *(out.0 as *mut Vec<HWND>);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        let listed = ex & WS_EX_APPWINDOW.0 != 0 || (!owned && ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0);
        if IsWindowVisible(h).as_bool() && listed && GetWindowTextLengthW(h) > 0 && !cloaked(h) {
            out.push(h);
        }
        BOOL(1)
    }
    let mut v: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    let me = std::process::id();
    v.into_iter()
        .filter(|h| window_pid(*h) != me && window_class(*h) != "Progman")
        .filter_map(|h| {
            let path = process_path(window_pid(h))?;
            let exe = path.rsplit('\\').next().unwrap_or("").to_lowercase();
            let id = aumid(h);
            let store = id.as_ref().filter(|i| i.contains('!')).map(|i| format!("shell:AppsFolder\\{i}"));
            let app = store
                .as_deref()
                .and_then(display_name)
                .unwrap_or_else(|| app_name(&path));
            Some(Win {
                id: h.0 as isize,
                title: window_title(h),
                app,
                exe,
                icon: store.unwrap_or(path),
                minimized: unsafe { IsIconic(h) }.as_bool(),
            })
        })
        .collect()
}

/// The packaged-app identity of a window, which its process name often hides.
fn aumid(h: HWND) -> Option<String> {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    const KEY: PROPERTYKEY = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 5,
    };
    unsafe {
        let own = SHGetPropertyStoreForWindow::<IPropertyStore>(h)
            .and_then(|s| s.GetValue(&KEY))
            .map(|v| v.to_string())
            .ok()
            .filter(|s| !s.is_empty());
        if own.is_some() {
            return own;
        }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, window_pid(h)).ok()?;
        let mut b = [0u16; 256];
        let mut n = b.len() as u32;
        let r = windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr())));
        let _ = CloseHandle(p);
        (r == ERROR_SUCCESS && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
    }
}

fn display_name(parsing: &str) -> Option<String> {
    unsafe {
        let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(parsing), None).ok()?;
        i.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(take_pwstr)
    }
}

/// What a program calls itself, "Google Chrome" and not "chrome".
pub fn app_name(path: &str) -> String {
    static KNOWN: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    let mut known = KNOWN.lock().unwrap();
    known.entry(path.into()).or_insert_with(|| described(path).unwrap_or_else(|| friendly_exe(path))).clone()
}

fn described(path: &str) -> Option<String> {
    unsafe {
        let p = HSTRING::from(path);
        let n = GetFileVersionInfoSizeW(&p, None);
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(&p, None, n, b.as_mut_ptr() as _).ok()?;
        let ask = |key: &str| {
            let (mut at, mut len) = (std::ptr::null_mut(), 0);
            let ok = VerQueryValueW(b.as_ptr() as _, &HSTRING::from(key), &mut at, &mut len).as_bool();
            // It says how long it is itself, so make sure that all of it is there.
            let left = (b.as_ptr() as usize + b.len()).saturating_sub(at as usize) / 2;
            (ok && len > 0).then_some((at, (len as usize).min(left)))
        };
        let (lang, _) = ask("\\VarFileInfo\\Translation").filter(|l| l.1 >= 2)?;
        let lang = std::slice::from_raw_parts(lang as *const u16, 2);
        let (text, len) = ask(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", lang[0], lang[1]))?;
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(text as *const u16, len));
        let s = s.trim_end_matches('\0').trim();
        // Some describe themselves at length, or not in words meant for people.
        (!s.is_empty() && s.len() <= 28 && !s.contains(".exe") && s != "Windows Explorer").then(|| s.to_string())
    }
}

fn friendly_exe(path: &str) -> String {
    let stem = Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    match stem.to_lowercase().as_str() {
        "explorer" => "File Explorer".into(),
        "vlc" => "VLC".into(),
        "msedge" => "Edge".into(),
        "windowsterminal" => "Terminal".into(),
        "code" => "VS Code".into(),
        _ => {
            let mut c = stem.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

pub fn activate(h: HWND) {
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return;
        }
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        crate::inject::claim_foreground_right();
        let _ = SetForegroundWindow(h);
        if GetForegroundWindow() != h {
            // Borrow the input state of whoever holds the foreground, then try again.
            let them = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let us = GetCurrentThreadId();
            let _ = AttachThreadInput(us, them, true);
            let _ = BringWindowToTop(h);
            let _ = SetForegroundWindow(h);
            let _ = AttachThreadInput(us, them, false);
        }
    }
}

pub fn minimize(h: HWND) {
    unsafe {
        let _ = ShowWindowAsync(h, SW_MINIMIZE);
    }
}

/// Asks the window to close, so apps still get to offer to save.
pub fn close(h: HWND) {
    unsafe {
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

// --- pictures ---------------------------------------------------------------------------------

fn data_url(img: image::DynamicImage, jpeg: bool) -> Option<String> {
    let mut out = std::io::Cursor::new(Vec::new());
    let mime = if jpeg {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 78).encode_image(&img.to_rgb8()).ok()?;
        "jpeg"
    } else {
        img.write_to(&mut out, image::ImageFormat::Png).ok()?;
        "png"
    };
    Some(format!("data:image/{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner())))
}

/// Reads a 32-bit bitmap as RGBA.
unsafe fn pixels(dc: HDC, bmp: HBITMAP, w: i32, h: i32) -> Option<image::RgbaImage> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let n = GetDIBits(dc, bmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut c_void), &mut info, DIB_RGB_COLORS);
    if n == 0 {
        return None;
    }
    buf.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    image::RgbaImage::from_raw(w as u32, h as u32, buf)
}

/// A small picture of a window as it looks now, even when other windows cover it.
pub fn capture(h: HWND) -> Option<String> {
    unsafe {
        if IsIconic(h).as_bool() || IsHungAppWindow(h).as_bool() {
            return None;
        }
        let mut full = RECT::default();
        GetWindowRect(h, &mut full).ok()?;
        let r = frame(h);
        let (fw, fh) = (full.right - full.left, full.bottom - full.top);
        let (w, ht) = (r.right - r.left, r.bottom - r.top);
        if w < 40 || ht < 40 || fw > 8192 || fh > 8192 {
            return None;
        }
        let tw = 480.min(w);
        let th = (ht * tw / w).max(1);
        let screen = GetDC(None);
        let (src, dst) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
        let (big, small) = (CreateCompatibleBitmap(screen, fw, fh), CreateCompatibleBitmap(screen, tw, th));
        let (o1, o2) = (SelectObject(src, big.into()), SelectObject(dst, small.into()));
        const RENDER_FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
        let ok = PrintWindow(h, src, RENDER_FULL_CONTENT).as_bool();
        SetStretchBltMode(dst, HALFTONE);
        let _ = StretchBlt(dst, 0, 0, tw, th, Some(src), r.left - full.left, r.top - full.top, w, ht, SRCCOPY);
        SelectObject(dst, o2);
        let img = if ok { pixels(dst, small, tw, th) } else { None };
        SelectObject(src, o1);
        let _ = DeleteObject(big.into());
        let _ = DeleteObject(small.into());
        let _ = DeleteDC(src);
        let _ = DeleteDC(dst);
        ReleaseDC(None, screen);
        let img = img?;
        // Some apps draw nothing when asked; an all-black card says less than the app's icon.
        if img.pixels().step_by(97).all(|p| p.0[0] as u16 + p.0[1] as u16 + p.0[2] as u16 <= 6) {
            return None;
        }
        data_url(img.into(), true)
    }
}

/// An icon (or, for a video, a frame from it) for anything the shell can name.
pub fn picture(parsing: &str, size: i32, thumbnail: bool) -> Option<String> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(parsing), None).ok()?;
        let flags = if thumbnail { SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK } else { SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK };
        let bmp = f.GetImage(SIZE { cx: size, cy: size }, flags).ok()?;
        let mut b = BITMAP::default();
        GetObjectW(bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut c_void));
        let dc = GetDC(None);
        let img = pixels(dc, bmp, b.bmWidth, b.bmHeight.abs());
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        let mut img = img?;
        if !thumbnail {
            // The shell premultiplies alpha; PNG doesn't.
            for p in img.pixels_mut() {
                let a = p.0[3] as u32;
                if a > 0 && a < 255 {
                    for c in &mut p.0[..3] {
                        *c = (*c as u32 * 255 / a).min(255) as u8;
                    }
                }
            }
        }
        data_url(image::DynamicImage::from(img), thumbnail)
    }
}

// --- apps -------------------------------------------------------------------------------------

#[derive(Serialize, Clone)]
pub struct App {
    pub id: String,
    pub name: String,
}

/// Everything in the Start menu's app list, Store apps included.
pub fn apps() -> Vec<App> {
    let list = || unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from("shell:AppsFolder"), None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut v = Vec::new();
        loop {
            let mut one = [None];
            let mut n = 0;
            if items.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(i) = one[0].take() else { break };
            let (Ok(name), Ok(id)) =
                (i.GetDisplayName(SIGDN_NORMALDISPLAY), i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING))
            else {
                continue;
            };
            v.push(App { id: take_pwstr(id), name: take_pwstr(name) });
        }
        windows::core::Result::Ok(v)
    };
    let mut v: Vec<App> = list().unwrap_or_default();
    v.retain(|a| {
        let (n, id) = (a.name.to_lowercase(), a.id.to_lowercase());
        let doc = [".url", ".chm", ".txt", ".htm", ".html", ".pdf", ".rtf"].iter().any(|e| id.ends_with(e));
        !(doc || id.starts_with("http") || n.contains("uninstall") || n.contains("readme") || n.is_empty())
    });
    v.sort_by_key(|a| a.name.to_lowercase());
    v.dedup_by(|a, b| a.id == b.id);
    v
}

pub fn open(target: &str, args: Option<&str>) -> bool {
    crate::inject::claim_foreground_right();
    if crate::rights::is_admin() {
        return crate::rights::open_as_user(target, args).is_ok();
    }
    let args = args.map(HSTRING::from);
    unsafe {
        let r = ShellExecuteW(
            None,
            PCWSTR::null(),
            &HSTRING::from(target),
            args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        r.0 as usize > 32
    }
}

/// Searches in the browser that is in use, with whichever search engine it is set to.
pub fn search_web(browser: &str, what: &str) -> bool {
    // It becomes part of a command line, so nothing in it may end the quotes.
    let what: String = what.replace('"', " ").replace(['\\', '\r', '\n', '\t'], " ");
    let what = what.trim();
    let firefox = browser.to_lowercase().ends_with("firefox.exe");
    open(browser, Some(&if firefox { format!("-search \"{what}\"") } else { format!("\"? {what}\"") }))
}

pub fn launch_app(id: &str) -> bool {
    open(&format!("shell:AppsFolder\\{id}"), None)
}

// --- power ------------------------------------------------------------------------------------

pub fn lock() {
    unsafe {
        let _ = windows::Win32::System::Shutdown::LockWorkStation();
    }
}

pub fn sleep() {
    unsafe {
        windows::Win32::System::Power::SetSuspendState(false, false, false);
    }
}

/// Drops the Bluetooth link, which switches the pad off. `serial` is its address in hex.
pub fn disconnect_bluetooth(serial: &str) -> bool {
    use windows::Win32::Devices::Bluetooth::*;
    use windows::Win32::System::IO::DeviceIoControl;
    const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x41000c;
    let hex: String = serial.chars().filter(char::is_ascii_hexdigit).collect();
    let Ok(addr) = u64::from_str_radix(&hex, 16) else { return false };
    if hex.len() != 12 {
        return false;
    }
    unsafe {
        let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut radio = HANDLE::default();
        let Ok(find) = BluetoothFindFirstRadio(&p, &mut radio) else { return false };
        let mut done = false;
        loop {
            done |= DeviceIoControl(
                radio,
                IOCTL_BTH_DISCONNECT_DEVICE,
                Some(&addr as *const _ as *const c_void),
                8,
                None,
                0,
                None,
                None,
            )
            .is_ok();
            let _ = CloseHandle(radio);
            if done || BluetoothFindNextRadio(find, &mut radio).is_err() {
                break;
            }
        }
        let _ = BluetoothFindRadioClose(find);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_apps_windows_and_icons() {
        // A build server has no desktop to list.
        if std::env::var_os("CI").is_some() {
            return;
        }
        let (apps, wins, icon) = sta(|| {
            let a = apps();
            let icon = a.first().and_then(|a| picture(&format!("shell:AppsFolder\\{}", a.id), 96, false));
            (a, windows(), icon)
        })
        .unwrap();
        assert!(apps.len() > 10, "{} apps", apps.len());
        assert!(!wins.is_empty());
        assert!(icon.unwrap().starts_with("data:image/png"));
    }
}
