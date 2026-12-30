//! Starting with Windows. Windows keeps one list for each user and one for everyone on the PC, which only an
//! administrator may change. DeckHand belongs to one user, so it is only ever in theirs.
//!
//! Up to 0.3.0 it went into the other one if it ran as administrator just then. No update could change that, so Windows
//! went on starting the copy that was used back then, beside the installed one.

use windows_registry::{Key, CURRENT_USER, LOCAL_MACHINE};

const NAME: &str = "DeckHand";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// What was turned off in Task Manager.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub fn is_on() -> bool {
    on(CURRENT_USER) || on(LOCAL_MACHINE)
}

/// Turns it on or off for this copy.
pub fn set(to: bool) -> Result<(), String> {
    change(CURRENT_USER, LOCAL_MACHINE, &this()?, to)
}

/// Takes an old entry for everyone over into the user's own list. Only an administrator can.
pub fn tidy() {
    if let Ok(exe) = this() {
        take_over(CURRENT_USER, LOCAL_MACHINE, &exe);
    }
}

fn this() -> Result<String, String> {
    std::env::current_exe().map(|p| format!("\"{}\"", p.display())).map_err(|e| e.to_string())
}

fn listed(list: &Key) -> bool {
    list.open(RUN).and_then(|k| k.get_value(NAME)).is_ok()
}

fn on(list: &Key) -> bool {
    // Its first byte is odd if it was turned off.
    let off = list.open(APPROVED).and_then(|k| k.get_value(NAME)).is_ok_and(|v| v.first().is_some_and(|b| b & 1 != 0));
    listed(list) && !off
}

fn add(list: &Key, exe: &str) -> windows_registry::Result<()> {
    list.create(RUN)?.set_string(NAME, exe)?;
    forget(list, APPROVED)
}

fn forget(list: &Key, path: &str) -> windows_registry::Result<()> {
    // Nothing to forget, or it can't be looked at.
    if list.open(path).and_then(|k| k.get_value(NAME)).is_err() {
        return Ok(());
    }
    list.options().write().open(path)?.remove_value(NAME)
}

fn change(mine: &Key, everyones: &Key, exe: &str, to: bool) -> Result<(), String> {
    let old = forget(everyones, RUN);
    // What Task Manager noted about it starts nothing, so it may stay.
    let _ = forget(everyones, APPROVED);
    if to { add(mine, exe) } else { forget(mine, RUN).and_then(|_| forget(mine, APPROVED)) }.map_err(|e| e.message())?;
    if !to && old.is_err() {
        return Err("An older DeckHand set this for everyone on this PC. Turn on Control administrator apps, then turn this off.".into());
    }
    Ok(())
}

fn take_over(mine: &Key, everyones: &Key, exe: &str) {
    let was = on(everyones);
    if forget(everyones, RUN).is_err() {
        return;
    }
    let _ = forget(everyones, APPROVED);
    // The user's own entry stays as it is, also if it was turned off.
    if was && !listed(mine) {
        let _ = add(mine, exe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;
    use windows_registry::Type;

    /// Two empty lists in a corner of the registry of their own, gone afterwards.
    struct Corner(String, Key, Key);

    impl Corner {
        fn new(name: &str) -> Self {
            let at = format!(r"Software\DeckHand test {name} {}", std::process::id());
            let k = |n: &str| CURRENT_USER.create(format!(r"{at}\{n}")).unwrap();
            let (mine, everyones) = (k("mine"), k("everyones"));
            Corner(at, mine, everyones)
        }
    }

    impl Drop for Corner {
        fn drop(&mut self) {
            [RUN, APPROVED].iter().filter(|p| self.2.open(p).is_ok()).for_each(|p| lock(&self.2, p, false));
            let _ = CURRENT_USER.remove_tree(&self.0);
        }
    }

    const HERE: &str = r#""C:\Apps\DeckHand\DeckHand.exe""#;
    const ELSEWHERE: &str = r#""D:\Downloads\DeckHand.exe""#;

    fn exe(list: &Key) -> Option<String> {
        list.open(RUN).ok()?.get_string(NAME).ok()
    }

    fn turn_off(list: &Key) {
        let off = [3, 0, 0, 0, 9, 9, 9, 9, 9, 9, 9, 1];
        list.create(APPROVED).unwrap().set_bytes(NAME, Type::Bytes, &off).unwrap();
    }

    #[test]
    fn turns_on_and_off_for_the_user_only() {
        let c = Corner::new("switch");
        let (mine, everyones) = (&c.1, &c.2);
        assert!(!on(mine));
        change(mine, everyones, HERE, false).unwrap();
        change(mine, everyones, HERE, true).unwrap();
        assert_eq!((exe(mine).as_deref(), exe(everyones)), (Some(HERE), None));
        assert!(on(mine));
        // Turned off in Task Manager, and on again here.
        turn_off(mine);
        assert!(!on(mine) && listed(mine));
        change(mine, everyones, HERE, true).unwrap();
        assert!(on(mine));
        change(mine, everyones, HERE, false).unwrap();
        assert!(!on(mine) && !listed(mine));
    }

    #[test]
    fn an_old_entry_for_everyone_goes() {
        let c = Corner::new("old");
        let (mine, everyones) = (&c.1, &c.2);
        // Beside the user's own, which stays.
        add(everyones, ELSEWHERE).unwrap();
        add(mine, HERE).unwrap();
        take_over(mine, everyones, ELSEWHERE);
        assert_eq!((exe(mine).as_deref(), exe(everyones)), (Some(HERE), None));
        // Without one, it becomes the user's own.
        forget(mine, RUN).unwrap();
        add(everyones, ELSEWHERE).unwrap();
        take_over(mine, everyones, HERE);
        assert_eq!((exe(mine).as_deref(), exe(everyones)), (Some(HERE), None));
        // What was turned off stays off.
        for own in [true, false] {
            forget(mine, RUN).unwrap();
            add(everyones, ELSEWHERE).unwrap();
            if own {
                add(mine, HERE).unwrap();
                turn_off(mine);
            } else {
                forget(mine, APPROVED).unwrap();
                turn_off(everyones);
            }
            take_over(mine, everyones, HERE);
            assert!(!on(mine) && !listed(everyones), "{own}");
        }
        // And the switch clears it away too.
        add(everyones, ELSEWHERE).unwrap();
        change(mine, everyones, HERE, false).unwrap();
        assert!(!listed(mine) && !listed(everyones));
    }

    /// Lets nobody write to `path`, as an ordinary program finds the list for everyone, or everybody again.
    fn lock(list: &Key, path: &str, to: bool) {
        #[link(name = "advapi32")]
        extern "system" {
            fn ConvertStringSecurityDescriptorToSecurityDescriptorW(text: *const u16, revision: u32, out: *mut *mut c_void, size: *mut u32) -> i32;
            fn RegSetKeySecurity(key: *mut c_void, what: u32, to: *const c_void) -> u32;
        }
        const WRITE_DAC: u32 = 0x40000;
        const DACL: u32 = 4;
        let k = list.options().access(WRITE_DAC).open(path).unwrap();
        let text: Vec<u16> = if to { "D:P(A;;KR;;;WD)\0" } else { "D:P(A;;KA;;;WD)\0" }.encode_utf16().collect();
        let mut rules = std::ptr::null_mut();
        // What it gives is never freed. It is a few bytes.
        unsafe {
            assert_ne!(ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(), 1, &mut rules, std::ptr::null_mut()), 0);
            assert_eq!(RegSetKeySecurity(k.as_raw(), DACL, rules), 0);
        }
    }

    #[test]
    fn an_ordinary_program_says_that_it_may_not() {
        let c = Corner::new("denied");
        let (mine, everyones) = (&c.1, &c.2);
        add(everyones, ELSEWHERE).unwrap();
        everyones.create(APPROVED).unwrap().set_bytes(NAME, Type::Bytes, &[2; 12]).unwrap();
        [RUN, APPROVED].iter().for_each(|p| lock(everyones, p, true));
        add(mine, HERE).unwrap();
        assert!(change(mine, everyones, HERE, false).is_err());
        assert!(!listed(mine) && on(everyones));
        take_over(mine, everyones, HERE);
        assert!(!listed(mine), "or it would start twice");
        change(mine, everyones, HERE, true).unwrap();
        assert!(on(mine) && exe(everyones).as_deref() == Some(ELSEWHERE));
        // Once the entry is gone there is nothing to say, also if Task Manager's note about it is left.
        lock(everyones, RUN, false);
        forget(everyones, RUN).unwrap();
        lock(everyones, RUN, true);
        change(mine, everyones, HERE, false).unwrap();
        assert!(!on(mine) && !on(everyones));
    }
}
