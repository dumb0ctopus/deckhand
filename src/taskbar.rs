//! DeckHand's button on the taskbar. The deck and the keyboard are overlays, which don't get one, so a
//! window that always stays minimised holds the place. Clicking the button asks that window to open,
//! and it opens the deck instead.

use crate::engine::Ui;
use crate::host;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::OnceLock;
use tauri::AppHandle;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

static APP: OnceLock<AppHandle> = OnceLock::new();
static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Never blocks the window, because opening the deck waits for other threads.
fn later(f: impl FnOnce(&AppHandle) + Send + 'static) {
    std::thread::spawn(move || APP.get().map(f));
}

extern "system" fn window(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_QUERYOPEN => {
            later(|app| host::set_ui(app, Ui::Deck));
            LRESULT(0)
        }
        // Close window, on the button's menu.
        WM_CLOSE => {
            later(|app| app.exit(0));
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, msg, w, l) },
    }
}

pub fn start(app: AppHandle, on: bool) {
    let _ = APP.set(app);
    std::thread::spawn(move || unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let icon = |metric| {
            let side = GetSystemMetrics(metric);
            // The number Tauri gives the program's icon.
            LoadImageW(Some(instance.into()), PCWSTR(32512 as _), IMAGE_ICON, side, side, LR_DEFAULTCOLOR)
                .map(|i| HICON(i.0))
                .unwrap_or_default()
        };
        let class = w!("DeckHandTaskbar");
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window),
            hInstance: instance.into(),
            hIcon: icon(SM_CXICON),
            hIconSm: icon(SM_CXSMICON),
            lpszClassName: class,
            ..Default::default()
        });
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let Ok(h) =
            CreateWindowExW(WS_EX_APPWINDOW, class, w!("DeckHand"), style, 0, 0, 0, 0, None, None, Some(instance.into()), None)
        else {
            return;
        };
        WINDOW.store(h.0 as isize, Relaxed);
        show(on);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

pub fn show(on: bool) {
    let h = HWND(WINDOW.load(Relaxed) as _);
    if !h.is_invalid() {
        unsafe {
            let _ = ShowWindowAsync(h, if on { SW_SHOWMINNOACTIVE } else { SW_HIDE });
        }
    }
}
