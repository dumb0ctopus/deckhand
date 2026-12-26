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
use windows::Win32::System::Ole::SafeArrayDestroy;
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

/// Whether it can be typed into.
unsafe fn takes_text(e: &IUIAutomationElement) -> windows::core::Result<bool> {
    let read_only = e
        .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        .and_then(|p| p.CurrentIsReadOnly())
        .map(|b| b.as_bool());
    // What only has to be clicked or scrolled has no text of its own to work on, though it may take the focus.
    let has_text = || e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).is_ok();
    let kind = e.CurrentControlType()?;
    Ok(if kind == UIA_EditControlTypeId {
        read_only != Ok(true)
    } else if kind == UIA_ComboBoxControlTypeId {
        read_only == Ok(false) && has_text()
    } else if kind == UIA_DocumentControlTypeId {
        // A web page is a document you can't write in. Without a value, it's an editor's page.
        read_only != Ok(true)
    } else {
        // A part of a web page that can be written in, but doesn't say what it is.
        kind == UIA_GroupControlTypeId && has_text()
    })
}

/// Whether `at` is in it. Chats keep their text box ready while something else is clicked or selected.
unsafe fn holds(a: &IUIAutomation, e: &IUIAutomationElement, at: (i32, i32)) -> windows::core::Result<bool> {
    let around = a.RawViewWalker()?;
    let mut e = e.clone();
    for _ in 0..8 {
        let r = e.CurrentBoundingRectangle()?;
        if stands_for_itself(&r) && !e.CurrentIsOffscreen()?.as_bool() {
            return Ok(near(&r, at));
        }
        // Code editors and terminals keep a tiny box out of sight for the keys. People click what is around it.
        match around.GetParentElement(&e) {
            Ok(p) => e = p,
            Err(_) => break,
        }
    }
    Ok(true)
}

fn stands_for_itself(r: &RECT) -> bool {
    r.right - r.left >= 40 && r.bottom - r.top >= 8
}

/// In it, or on the edge that is drawn around it.
fn near(r: &RECT, (x, y): (i32, i32)) -> bool {
    const EDGE: i32 = 16;
    (r.left - EDGE..r.right + EDGE).contains(&x) && (r.top - EDGE..r.bottom + EDGE).contains(&y)
}

fn field(a: &IUIAutomation, at: Option<(i32, i32)>) -> windows::core::Result<Field> {
    unsafe {
        let e = a.GetFocusedElement()?;
        Ok(if !takes_text(&e)? || at.is_some_and(|at| !holds(a, &e, at).unwrap_or(true)) {
            Field::No
        } else if e.CurrentIsPassword()?.as_bool() {
            Field::Password
        } else {
            Field::Text
        })
    }
}

/// What is being typed into, as far as the program in front will say.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Caret {
    /// The end of the text in front of the caret.
    pub before: Option<String>,
    /// The start of what is selected, empty when nothing is.
    pub selected: Option<String>,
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
        let selection = || -> windows::core::Result<IUIAutomationTextRange> {
            let p: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId)?;
            p.GetSelection()?.GetElement(0)
        };
        let at = selection();
        let selected = at.as_ref().ok().and_then(|at| at.GetText(300).ok()).map(|t| one_line_of(&t.to_string()));
        let read = || -> windows::core::Result<String> {
            let at = at?;
            // From the start of what is selected, back a little way.
            at.MoveEndpointByRange(TextPatternRangeEndpoint_End, &at.Clone()?, TextPatternRangeEndpoint_Start)?;
            at.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -200)?;
            Ok(at.GetText(400)?.to_string().replace('\r', "\n").replace(['\u{fffc}', '\u{200b}'], ""))
        };
        Ok(Caret { before: read().ok(), selected, one_line, password: false })
    }
}

/// Where on the screen something is being typed.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    /// The whole text box, or the whole page of an editor.
    pub field: RECT,
    /// The line with the caret in it, as wide as the field. Not every program says.
    pub line: Option<RECT>,
}

fn spot(a: &IUIAutomation, e: &IUIAutomationElement) -> windows::core::Result<Option<Spot>> {
    unsafe {
        if !takes_text(e)? || e.CurrentIsOffscreen()?.as_bool() {
            return Ok(None);
        }
        let field = e.CurrentBoundingRectangle()?;
        let line = || -> windows::core::Result<Option<RECT>> {
            let p: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId)?;
            let at = p.GetSelection()?.GetElement(0)?;
            // Nothing is selected most of the time, and nothing has no place. The letter beside it does.
            for unit in [TextUnit_Character, TextUnit_Line] {
                let at = at.Clone()?;
                at.ExpandToEnclosingUnit(unit)?;
                if let Some(r) = first_rect(a, &at)? {
                    return Ok(Some(RECT { left: field.left, right: field.right, ..r }));
                }
            }
            Ok(None)
        };
        Ok(Some(Spot { field, line: line().ok().flatten() }))
    }
}

unsafe fn first_rect(a: &IUIAutomation, of: &IUIAutomationTextRange) -> windows::core::Result<Option<RECT>> {
    let all = of.GetBoundingRectangles()?;
    let mut list = std::ptr::null_mut::<RECT>();
    let n = a.SafeArrayToRectNativeArray(all, &mut list);
    let first = (matches!(n, Ok(1..)) && !list.is_null()).then(|| *list).filter(|r| r.bottom > r.top);
    CoTaskMemFree(Some(list as *const _));
    let _ = SafeArrayDestroy(all);
    Ok(first)
}

/// Asks where something is being typed. None when that isn't known.
pub fn ask_spot(then: impl FnOnce(Option<Spot>) + Send + 'static) {
    ask(move |a| then(a.and_then(|a| spot(a, &unsafe { a.GetFocusedElement() }.ok()?).ok()).flatten()));
}

/// Asks, on a thread of its own, whether what has the focus can be typed into, and with `at` whether that
/// is in it. Another program answers, so it can take a while; `then` runs when it has.
pub fn ask_field(at: Option<(i32, i32)>, then: impl FnOnce(Field) + Send + 'static) {
    ask(move |a| then(a.and_then(|a| field(a, at).ok()).unwrap_or(Field::No)));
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

/// Enough of it to recognise it by, on one line.
fn one_line_of(text: &str) -> String {
    let seen = text.replace(['\u{fffc}', '\u{200b}'], "");
    seen.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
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
        let text = one_line_of(&clipboard_text(300).unwrap_or_default());
        return if text.is_empty() { Clip::Empty } else { Clip::Text { text } };
    }
    if has(CF_HDROP) {
        Clip::Files
    } else if has(CF_BITMAP) {
        Clip::Picture
    } else {
        Clip::Empty
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_beside_a_text_box_is_not_a_click_in_it() {
        let chat = RECT { left: 600, top: 900, right: 1400, bottom: 960 };
        assert!(stands_for_itself(&chat));
        assert!(near(&chat, (700, 930)) && near(&chat, (1405, 895)), "in it, and on its edge");
        assert!(!near(&chat, (700, 600)) && !near(&chat, (500, 930)), "the messages above, and the list beside it");
        // What a code editor and a terminal keep for the keys.
        for r in [RECT { left: 300, top: 200, right: 301, bottom: 219 }, RECT::default()] {
            assert!(!stands_for_itself(&r));
        }
    }

    #[test]
    fn a_glimpse_of_a_text_is_short_and_on_one_line() {
        assert_eq!(one_line_of("  two\r\n\tlines \u{200b}\n"), "two lines");
        assert_eq!(one_line_of("\u{fffc} \n"), "", "a picture in a message box is no text");
        assert_eq!(one_line_of(&"é".repeat(200)).chars().count(), 80);
    }

    /// Run by hand with a window called "fieldtest" that has a text box or something else for each name.
    #[test]
    #[ignore]
    fn knows_text_boxes_from_the_rest() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let a: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            let h = FindWindowW(None, w!("fieldtest")).unwrap();
            let all = a.ElementFromHandle(h).unwrap().FindAll(TreeScope_Descendants, &a.CreateTrueCondition().unwrap()).unwrap();
            let mut seen = 0;
            for e in (0..all.Length().unwrap()).filter_map(|i| all.GetElement(i).ok()) {
                let name = e.CurrentName().unwrap_or_default().to_string();
                let Some(n) = name.strip_prefix("t-") else { continue };
                seen += 1;
                let write = ["editable-plain", "editable-textbox", "editable-plaintext", "editable-empty", "input", "search", "textarea", "combo"].contains(&n);
                let r = e.CurrentBoundingRectangle().unwrap();
                let at = spot(&a, &e).unwrap();
                println!("{n}: {at:?}");
                assert_eq!(at.map(|s| s.field), write.then_some(r), "{n}");
                if ["editable-plain", "input", "textarea"].contains(&n) {
                    let p: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId).unwrap();
                    let line = first_rect(&a, &p.DocumentRange().unwrap()).unwrap().expect("its text is somewhere");
                    println!("{n}: its text is at {line:?}");
                    assert!(line.top >= r.top && line.bottom <= r.bottom && line.left >= r.left && line.right <= r.right, "{n}");
                }
                println!("{n}: {:?}, in it {:?}, below it {:?}", takes_text(&e), holds(&a, &e, (r.left + 5, r.top + 5)), holds(&a, &e, (r.left + 5, r.bottom + 60)));
                assert_eq!(takes_text(&e), Ok(write), "{n}");
                assert_eq!(holds(&a, &e, (r.left + 5, r.top + 5)), Ok(true), "{n}");
                assert_eq!(holds(&a, &e, (r.left + 5, r.bottom + 60)), Ok(false), "{n}");
            }
            assert!(seen > 12, "{seen}");
        }
    }
}
