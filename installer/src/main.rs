//! DeckHand's setup program. With the app attached to its end it installs; the copy it leaves behind
//! as Uninstall.exe has no app attached, and removes.
//!
//!   --silent              no window; the exit code says how it went
//!   --dir FOLDER          install somewhere else
//!   --render SCREEN FILE  draw one screen to a PNG (welcome, working, driver, done, failed, remove)

#![windows_subsystem = "windows"]

mod draw;
mod install;

use draw::*;
use install::{Choices, Package};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows::core::{w, Interface, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("DeckHandSetup");

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Install,
    Update,
    Remove,
}

#[derive(Clone, PartialEq)]
enum Screen {
    Ready,
    Working,
    Done,
    Failed(String),
}

/// How far the work has got, and how it ended.
type Work = Arc<Mutex<(f32, Option<std::result::Result<(), String>>)>>;

struct App {
    job: Job,
    screen: Screen,
    dir: PathBuf,
    package: Option<Arc<Package>>,
    /// Start with Windows, the desktop shortcut and game support; or, when removing, delete the
    /// settings too.
    checks: [bool; 3],
    /// The driver games need was there before, so there is nothing to offer.
    had_driver: bool,
    was_running: bool,
    work: Work,
    shown: f32,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    focus: Option<Hit>,
    hits: Hits,
    gfx: Gfx,
    rt: Option<ID2D1HwndRenderTarget>,
    hwnd: HWND,
    dpi: f32,
}

impl App {
    fn view(&self) -> View {
        let mut v = View { hover: self.hover, focus: self.focus, can_close: true, ..Default::default() };
        let name = "DeckHand";
        match (&self.screen, self.job) {
            (Screen::Ready, Job::Install | Job::Update) => {
                let update = self.job == Job::Update;
                v.title = if update { format!("Update to {}", install::VERSION) } else { format!("Install {name}") };
                v.body = match (update, self.was_running) {
                    (_, true) => "DeckHand is running. Setup closes it first, so finish what you're doing with the pad.",
                    (true, _) => "Your buttons and settings stay as they are.",
                    _ => "Drive this PC with your DualSense. DeckHand goes in your own user folder, so it needs no admin rights.",
                }
                .into();
                v.checks = vec![
                    ("Start with Windows and wait for the pad".into(), self.checks[0]),
                    ("Put a shortcut on the desktop".into(), self.checks[1]),
                ];
                if !self.had_driver {
                    v.checks.push(("Add game support (Windows will ask)".into(), self.checks[2]));
                }
                v.primary = Some(if update { "Update" } else { "Install" });
                v.secondary = Some("Cancel");
            }
            (Screen::Ready, Job::Remove) => {
                v.title = format!("Remove {name}?");
                v.body = "Your apps, films and Windows settings aren't touched.".into();
                v.checks = vec![("Delete my button changes and settings too".into(), self.checks[0])];
                v.primary = Some("Remove");
                v.secondary = Some("Keep it");
            }
            (Screen::Working, job) => {
                v.title = if job == Job::Remove { "Removing" } else { "Installing" }.into();
                v.body = self.dir.display().to_string();
                if job != Job::Remove && self.checks[2] && self.work.lock().unwrap().0 >= COPIED {
                    v.title = "Adding game support".into();
                    v.body = "This is the free ViGEmBus driver, which shows games an Xbox pad. Choose Yes when Windows \
                              asks. If you can't see the question, look for a shield on the taskbar."
                        .into();
                }
                v.progress = Some(self.shown);
                v.can_close = false;
            }
            (Screen::Done, Job::Remove) => {
                v.end = Some(End::Good);
                v.title = format!("{name} is gone");
                v.body = "The pad no longer controls this PC.".into();
                v.primary = Some("Close");
            }
            (Screen::Done, _) => {
                v.end = Some(End::Good);
                v.title = format!("{name} is ready");
                if install::has_webview() {
                    v.body = "Connect your pad by Bluetooth or USB, then press the PS button to open the deck.".into();
                    v.primary = Some("Open DeckHand");
                    v.secondary = Some("Close");
                } else {
                    v.body = "One thing is missing: Microsoft WebView2, which draws the deck. Install it, then open \
                              DeckHand from the Start menu."
                        .into();
                    v.primary = Some("Get WebView2");
                    v.secondary = Some("Close");
                }
                if self.checks[2] && !install::has_driver() {
                    v.body += "\n\nGame support wasn't added. You can add it later in the deck, under Settings.";
                }
            }
            (Screen::Failed(why), _) => {
                v.end = Some(End::Bad);
                v.title = "That didn't work".into();
                v.body = why.clone();
                v.primary = Some("Close");
            }
        }
        v
    }

    fn act(&mut self, hit: Hit) {
        match (&self.screen, hit) {
            (_, Hit::Minimize) => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            (Screen::Ready, Hit::Check(i)) => self.checks[i] ^= true,
            (Screen::Ready, Hit::Primary) => self.begin(),
            (Screen::Done, Hit::Primary) if self.job != Job::Remove => {
                if install::has_webview() { install::open_app(&self.dir) } else { install::get_webview() }
                self.quit();
            }
            (Screen::Working, _) => {}
            _ => self.quit(),
        }
        self.redraw();
    }

    fn begin(&mut self) {
        self.screen = Screen::Working;
        self.focus = None;
        let (work, dir, job, checks) = (self.work.clone(), self.dir.clone(), self.job, self.checks);
        let package = self.package.clone();
        std::thread::spawn(move || {
            let r = run(job, &dir, package.as_deref(), checks, |f| work.lock().unwrap().0 = f);
            work.lock().unwrap().1 = Some(r);
        });
    }

    fn tick(&mut self) {
        if self.screen != Screen::Working {
            return;
        }
        let (goal, end) = {
            let w = self.work.lock().unwrap();
            (w.0, w.1.clone())
        };
        if let Some(Err(why)) = end {
            self.screen = Screen::Failed(why);
        } else {
            self.shown += ((goal - self.shown) * 0.12).max(0.002).min(goal - self.shown).max(0.0);
            if end.is_some() && self.shown > 0.995 {
                self.screen = Screen::Done;
            }
        }
        self.redraw();
    }

    fn quit(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn paint(&mut self) -> Result<()> {
        unsafe {
            let mut r = RECT::default();
            GetClientRect(self.hwnd, &mut r)?;
            let size = D2D_SIZE_U { width: r.right as u32, height: r.bottom as u32 };
            if self.rt.is_none() {
                let window =
                    D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: size, ..Default::default() };
                self.rt = Some(self.gfx.d2d.CreateHwndRenderTarget(&target_properties(self.dpi), &window)?);
            }
            let rt = self.rt.clone().unwrap();
            rt.Resize(&size)?;
            rt.BeginDraw();
            let hits = draw(&rt, &self.gfx, &self.view());
            if rt.EndDraw(None, None).is_err() {
                self.rt = None;
            }
            self.hits = hits?;
        }
        Ok(())
    }

    fn hit(&self, l: LPARAM) -> Option<Hit> {
        let k = 96.0 / self.dpi;
        let (x, y) = ((l.0 as i16) as f32 * k, ((l.0 >> 16) as i16) as f32 * k);
        self.hits.iter().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|h| h.0)
    }

    fn next_focus(&mut self, back: bool) {
        // In the order they are read, leaving out the title bar.
        let all: Vec<Hit> =
            self.hits.iter().map(|h| h.0).filter(|h| !matches!(h, Hit::Close | Hit::Minimize)).collect();
        if all.is_empty() {
            return;
        }
        let n = all.len();
        let i = self.focus.and_then(|f| all.iter().position(|h| *h == f));
        self.focus = Some(all[match (i, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        }]);
        self.redraw();
    }
}

fn run(
    job: Job,
    dir: &Path,
    package: Option<&Package>,
    checks: [bool; 3],
    mut progress: impl FnMut(f32),
) -> std::result::Result<(), String> {
    match (job, package) {
        (Job::Remove, _) => install::remove(dir, checks[0], progress),
        (_, Some(p)) => {
            let share = if checks[2] { COPIED } else { 1.0 };
            install::install(p, dir, Choices { startup: checks[0], desktop: checks[1] }, |f| progress(f * share))?;
            // DeckHand works without the driver, so not getting it doesn't fail the install.
            if checks[2] {
                install::add_driver();
                progress(1.0);
            }
            Ok(())
        }
        _ => Err(DAMAGED.into()),
    }
}

/// How far along setup is when only the driver is left to add.
const COPIED: f32 = 0.6;
const DAMAGED: &str = "This download is incomplete. Get the setup file again from DeckHand's releases page.";

extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*(l.0 as *const CREATESTRUCTW)).lpCreateParams as isize);
        }
        let Some(app) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App).as_mut() else {
            return DefWindowProcW(hwnd, msg, w, l);
        };
        match msg {
            // The whole window is ours to draw.
            WM_NCCALCSIZE if w.0 != 0 => return LRESULT(0),
            WM_NCHITTEST => {
                let mut p = POINT { x: (l.0 as i16) as i32, y: ((l.0 >> 16) as i16) as i32 };
                let _ = ScreenToClient(hwnd, &mut p);
                let on_control = app.hit(LPARAM(((p.y << 16) | (p.x & 0xffff)) as isize)).is_some();
                let bar = p.y as f32 * 96.0 / app.dpi < TITLE_BAR;
                return LRESULT(if bar && !on_control { HTCAPTION } else { HTCLIENT } as isize);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let _ = app.paint();
                let _ = ValidateRect(Some(hwnd), None);
            }
            WM_TIMER => app.tick(),
            WM_DPICHANGED => {
                app.dpi = (w.0 & 0xffff) as f32;
                app.rt = None;
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
                app.redraw();
            }
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut t);
                let hit = app.hit(l);
                if hit != app.hover {
                    app.hover = hit;
                    app.redraw();
                }
            }
            WM_MOUSELEAVE => {
                app.hover = None;
                app.redraw();
            }
            WM_LBUTTONDOWN => {
                app.focus = None;
                app.pressed = app.hit(l);
                app.redraw();
            }
            WM_LBUTTONUP => {
                if let Some(hit) = app.pressed.take().filter(|h| Some(*h) == app.hit(l)) {
                    app.act(hit);
                }
            }
            WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) {
                VK_TAB => app.next_focus(GetKeyState(VK_SHIFT.0 as i32) < 0),
                VK_DOWN | VK_RIGHT => app.next_focus(false),
                VK_UP | VK_LEFT => app.next_focus(true),
                VK_SPACE => {
                    if let Some(h) = app.focus {
                        app.act(h);
                    }
                }
                VK_RETURN => app.act(app.focus.unwrap_or(Hit::Primary)),
                VK_ESCAPE => app.act(Hit::Close),
                _ => {}
            },
            WM_CLOSE => app.act(Hit::Close),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        LRESULT(0)
    }
}

fn show(mut app: Box<App>) -> Result<i32> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let icon = |metric| {
            let side = GetSystemMetrics(metric);
            LoadImageW(Some(instance.into()), PCWSTR(1 as _), IMAGE_ICON, side, side, LR_DEFAULTCOLOR)
                .map(|h| HICON(h.0))
                .unwrap_or_default()
        };
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icon(SM_CXICON),
            hIconSm: icon(SM_CXSMICON),
            lpszClassName: CLASS,
            ..Default::default()
        });

        // In the middle of the screen the pointer is on.
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut m);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        app.dpi = dpi as f32;
        let size = |v: f32| (v * app.dpi / 96.0).round() as i32;
        let (ww, wh, r) = (size(WIDTH), size(HEIGHT), m.rcWork);
        let (x, y) = (r.left + (r.right - r.left - ww) / 2, r.top + (r.bottom - r.top - wh) / 2);

        let title = if app.job == Job::Remove { w!("Remove DeckHand") } else { w!("DeckHand Setup") };
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let me: *mut App = &mut *app;
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW, CLASS, title, style, x, y, ww, wh, None, None, Some(instance.into()), Some(me as _),
        )?;
        (*me).hwnd = hwnd;
        // Keeps the system's shadow and animations round a window it doesn't draw.
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyTopHeight: 1, ..Default::default() });
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        let _ = SetWindowPos(hwnd, None, x, y, ww, wh, SWP_FRAMECHANGED | SWP_NOZORDER);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        SetTimer(Some(hwnd), 1, 16, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(if matches!((*me).screen, Screen::Failed(_)) { 1 } else { 0 })
    }
}

/// For looking at a screen without clicking through to it.
fn render(app: &App, out: &Path) -> Result<()> {
    const SCALE: f32 = 2.0;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let (w, h) = ((WIDTH * SCALE) as u32, (HEIGHT * SCALE) as u32);
        let bitmap = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let rt = app.gfx.d2d.CreateWicBitmapRenderTarget(&bitmap, &target_properties(96.0 * SCALE))?;
        rt.BeginDraw();
        draw(&rt, &app.gfx, &app.view())?;
        rt.EndDraw(None, None)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(out), GENERIC_WRITE.0)?;
        let png = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        png.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        png.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        frame.WriteSource(&bitmap.cast::<IWICBitmapSource>()?, std::ptr::null())?;
        frame.Commit()?;
        png.Commit()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str, n: usize| args.iter().position(|a| a == name).and_then(|i| args.get(i + n)).cloned();
    let silent = args.iter().any(|a| a == "--silent");
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let package = install::package().map(Arc::new);
    let from = after("--from", 1).map(PathBuf::from);
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
    // Without an app attached this is either the uninstaller, or a download that was cut short.
    let removing = package.is_none() && (from.is_some() || install::installed(&beside));
    let rendering = after("--render", 1);
    if removing && from.is_none() && rendering.is_none() {
        std::process::exit(install::hand_over(&beside, silent).is_err() as i32);
    }

    let dir = from.or(after("--dir", 1).map(PathBuf::from)).unwrap_or_else(install::default_dir);
    let job = if removing {
        Job::Remove
    } else if install::installed(&dir) {
        Job::Update
    } else {
        Job::Install
    };
    let checks = match job {
        Job::Install => [true, install::on_desktop(), false],
        Job::Update => [install::starts_with_windows(), install::on_desktop(), false],
        Job::Remove => [false; 3],
    };
    if silent {
        let ok = run(job, &dir, package.as_deref(), checks, |_| {}).is_ok();
        std::process::exit(if ok { 0 } else { 1 });
    }

    let Ok(gfx) = Gfx::new() else { std::process::exit(2) };
    let damaged = package.is_none() && !removing;
    let mut app = Box::new(App {
        job,
        screen: if damaged { Screen::Failed(DAMAGED.into()) } else { Screen::Ready },
        dir,
        package,
        checks,
        had_driver: install::has_driver(),
        was_running: install::is_running(),
        work: Default::default(),
        shown: 0.0,
        hover: None,
        pressed: None,
        focus: None,
        hits: Vec::new(),
        gfx,
        rt: None,
        hwnd: HWND::default(),
        dpi: 96.0,
    });
    if let Some(name) = rendering {
        app.was_running = false;
        app.had_driver = false;
        app.checks = [name != "remove", false, name == "driver"];
        app.job = if name == "remove" { Job::Remove } else { Job::Install };
        app.shown = 0.64;
        app.work.lock().unwrap().0 = app.shown;
        app.screen = match name.as_str() {
            "working" | "driver" => Screen::Working,
            "done" => Screen::Done,
            "failed" => Screen::Failed(DAMAGED.into()),
            _ => Screen::Ready,
        };
        let out = after("--render", 2).map(PathBuf::from).unwrap_or_else(|| "screen.png".into());
        std::process::exit(render(&app, &out).is_err() as i32);
    }
    std::process::exit(show(app).unwrap_or(2));
}
