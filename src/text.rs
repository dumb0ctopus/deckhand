//! What DeckHand knows about text on screen: what the pointer is over, whether a text box was
//! clicked, what is in front of the caret, and what is on the clipboard.

use crate::engine::Cursor;
use serde::Serialize;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Programs that draw their own pointer count as an arrow.
pub fn cursor() -> Cursor {
    static SHAPES: OnceLock<[isize; 2]> = OnceLock::new();
    let [text, link] = *SHAPES.get_or_init(|| unsafe {
        [IDC_IBEAM, IDC_HAND].map(|c| LoadCursorW(None, c).map_or(0, |c| c.0 as isize))
    });
    let mut i = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    if unsafe { GetCursorInfo(&mut i) }.is_err() || i.hCursor.is_invalid() {
        return Cursor::Arrow;
    }
    match i.hCursor.0 as isize {
        c if c == text => Cursor::Text,
        c if c == link => Cursor::Link,
        _ => Cursor::Arrow,
    }
}

/// Whether the program in front has a menu open. Only sees menus that Windows itself draws.
pub fn menu_open() -> bool {
    let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let menus = GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE;
    unsafe { GetGUIThreadInfo(0, &mut i) }.is_ok() && i.flags.0 & menus.0 != 0
}

// --- text boxes -------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    No,
    Text,
    /// What is typed there is nobody's business, so no suggestions.
    Password,
}

fn field(a: &IUIAutomation) -> windows::core::Result<Field> {
    unsafe {
        let e = a.GetFocusedElement()?;
        let read_only = e
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|p| p.CurrentIsReadOnly())
            .map(|b| b.as_bool());
        let kind = e.CurrentControlType()?;
        let types = if kind == UIA_EditControlTypeId {
            read_only != Ok(true)
        } else if kind == UIA_ComboBoxControlTypeId {
            read_only == Ok(false)
        } else if kind == UIA_DocumentControlTypeId {
            // A web page is a document you can't write in. Without a value, it's an editor's page.
            read_only != Ok(true)
        } else {
            // A part of a web page that can be written in, but doesn't say what it is.
            kind == UIA_GroupControlTypeId && e.CurrentHasKeyboardFocus()?.as_bool()
        };
        Ok(match types {
            false => Field::No,
            true if e.CurrentIsPassword()?.as_bool() => Field::Password,
            true => Field::Text,
        })
    }
}

/// What is being typed into, as far as the program in front will say.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Caret {
    /// The end of the text in front of the caret.
    pub before: Option<String>,
    /// A search box or the like, where Enter finishes.
    pub one_line: bool,
    pub password: bool,
}

fn caret(a: &IUIAutomation) -> windows::core::Result<Caret> {
    unsafe {
        let e = a.GetFocusedElement()?;
        if e.CurrentIsPassword()?.as_bool() {
            return Ok(Caret { password: true, ..Default::default() });
        }
        let kind = e.CurrentControlType()?;
        let many = e.CurrentAriaProperties().is_ok_and(|p| p.to_string().contains("multiline=true"));
        let one_line = !many && (kind == UIA_EditControlTypeId || kind == UIA_ComboBoxControlTypeId);
        let read = || -> windows::core::Result<String> {
            let p: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId)?;
            let at = p.GetSelection()?.GetElement(0)?;
            // From the start of what is selected, back a little way.
            at.MoveEndpointByRange(TextPatternRangeEndpoint_End, &at.Clone()?, TextPatternRangeEndpoint_Start)?;
            at.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -200)?;
            Ok(at.GetText(400)?.to_string().replace('\r', "\n").replace(['\u{fffc}', '\u{200b}'], ""))
        };
        Ok(Caret { before: read().ok(), one_line, password: false })
    }
}

/// Asks, on a thread of its own, whether what has the focus can be typed into. Another program
/// answers, so it can take a while; `then` runs when it has.
pub fn ask_field(then: impl FnOnce(Field) + Send + 'static) {
    ask(move |a| then(a.and_then(|a| field(a).ok()).unwrap_or(Field::No)));
}

/// The same, for what is around the caret. None when the other program doesn't say.
pub fn ask_caret(then: impl FnOnce(Option<Caret>) + Send + 'static) {
    ask(move |a| then(a.and_then(|a| caret(a).ok())));
}

fn ask(job: impl FnOnce(Option<&IUIAutomation>) + Send + 'static) {
    type Job = Box<dyn FnOnce(Option<&IUIAutomation>) + Send>;
    static ASK: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let ask = ASK.get_or_init(|| {
        let (send, jobs) = channel::<Job>();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let a: Option<IUIAutomation> = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok();
            if let Some(a) = a.as_ref().and_then(|a| windows::core::Interface::cast::<IUIAutomation2>(a).ok()) {
                let _ = a.SetConnectionTimeout(600);
                let _ = a.SetTransactionTimeout(600);
            }
            for job in jobs {
                job(a.as_ref());
            }
        });
        Mutex::new(send)
    });
    let _ = ask.lock().unwrap().send(Box::new(job));
}

// --- clipboard --------------------------------------------------------------------------------

/// Changes every time something is copied.
pub fn clipboard_mark() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Clip {
    Empty,
    /// The start of the text, on one line.
    Text { text: String },
    Picture,
    Files,
    /// A password manager or the like asked for it not to be shown.
    Hidden,
}

struct Open;
impl Open {
    fn new() -> Option<Open> {
        // Another program may have it open for a moment.
        for _ in 0..8 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

unsafe fn bytes(format: u32) -> Option<Vec<u8>> {
    let h = HGLOBAL(GetClipboardData(format).ok()?.0);
    let p = GlobalLock(h) as *const u8;
    if p.is_null() {
        return None;
    }
    let v = std::slice::from_raw_parts(p, GlobalSize(h)).to_vec();
    let _ = GlobalUnlock(h);
    Some(v)
}

const CF_UNICODETEXT: u32 = 13;

/// The text on the clipboard, up to `max` characters.
pub fn clipboard_text(max: usize) -> Option<String> {
    let _open = Open::new()?;
    let b = unsafe { bytes(CF_UNICODETEXT) }?;
    let units = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0);
    Some(char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).take(max).collect())
}

pub fn clipboard() -> Clip {
    const CF_BITMAP: u32 = 2;
    const CF_HDROP: u32 = 15;
    let has = |f: u32| unsafe { IsClipboardFormatAvailable(f) }.is_ok();
    let named = |n: PCWSTR| unsafe { RegisterClipboardFormatW(n) };
    let private = has(named(w!("ExcludeClipboardContentFromMonitorProcessing"))) || {
        let f = named(w!("CanIncludeInClipboardHistory"));
        has(f) && Open::new().and_then(|_o| unsafe { bytes(f) }).is_some_and(|b| b.iter().take(4).all(|b| *b == 0))
    };
    if private {
        return Clip::Hidden;
    }
    if has(CF_UNICODETEXT) {
        let text = clipboard_text(300).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        return if text.is_empty() { Clip::Empty } else { Clip::Text { text: text.chars().take(80).collect() } };
    }
    if has(CF_HDROP) {
        Clip::Files
    } else if has(CF_BITMAP) {
        Clip::Picture
    } else {
        Clip::Empty
    }
}
