//! Adds VB-CABLE when asked to. It is VB-Audio's work and not DeckHand's, so it isn't in here: it comes from its
//! maker's own page as they made it, and their own setup puts it in. Only the very file named below is run.
//! What they ask of programs that do this: https://vb-audio.com/Services/licensing.htm

use crate::{cable, voice};
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_TIMEOUT};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Where its maker gives it away, and takes donations for it.
pub const PAGE: &str = "https://www.vb-cable.com";
const FROM: &str = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip";
const PACK: (u64, &str) = (1_324_680, "bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90");
const SETUP: (&str, &str) = ("VBCABLE_Setup_x64.exe", "734c35dfa6d98f48782a451633ceb471166ec70d60482fd89a1123d0ee3c4f41");
const CHANGED: &str = "VB-Audio has another version now. Get it from their page instead.";

/// Downloads it and runs its setup, for which Windows asks for permission. When this is done, `cable::state` says
/// whether the PC has to be restarted first.
pub fn install() -> Result<(), String> {
    // A thread of its own, as Windows wants for what asks for permission.
    let go = std::thread::spawn(|| {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let at = voice::home().with_file_name("cable");
        let r = fetch(&at).and_then(|pack| add(&pack, &at));
        let _ = fs::remove_dir_all(&at);
        r
    });
    go.join().unwrap_or_else(|_| Err("VB-CABLE wasn't added.".into()))
}

fn say(e: std::io::Error) -> String {
    format!("Couldn't unpack VB-CABLE. {e}")
}

fn fetch(at: &Path) -> Result<PathBuf, String> {
    let _ = fs::remove_dir_all(at);
    fs::create_dir_all(at).map_err(say)?;
    let pack = at.join("pack.zip");
    voice::get(FROM, &pack, PACK.0, PACK.1).map_err(|e| if e == voice::DAMAGED || e.is_empty() { CHANGED.into() } else { e })?;
    Ok(pack)
}

fn add(pack: &Path, at: &Path) -> Result<(), String> {
    let (folder, kept) = unpack(pack, at)?;
    cable::remember();
    let r = run(&folder).and_then(|()| settle());
    drop(kept);
    if r.is_ok() { cable::added() } else { cable::forget() }
    r
}

fn settle() -> Result<(), String> {
    // Most often it is there at once.
    for _ in 0..24 {
        if cable::state() != "missing" {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if cable::state() == "missing" && !stored() {
        return Err("VB-CABLE wasn't added. You can get it from their page instead.".into());
    }
    Ok(())
}

/// Takes everything out of it. For as long as the files are kept, no other program can change them.
fn unpack(pack: &Path, at: &Path) -> Result<(PathBuf, Vec<fs::File>), String> {
    let hold = |p: &Path| fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(p).map_err(say);
    let zip = hold(pack)?;
    if voice::hash_of(&zip).as_deref() != Some(PACK.1) {
        return Err(CHANGED.into());
    }
    let folder = at.join("pack");
    fs::create_dir(&folder).map_err(say)?;
    let done = std::process::Command::new(voice::tool("tar.exe"))
        .arg("-xf")
        .arg(pack)
        .arg("-C")
        .arg(&folder)
        .creation_flags(0x0800_0000)
        .status()
        .map_err(say)?;
    if !done.success() {
        return Err("Couldn't unpack VB-CABLE. You can get it from their page instead.".into());
    }
    let mut kept = Vec::new();
    for f in fs::read_dir(&folder).map_err(say)? {
        kept.push(hold(&f.map_err(say)?.path())?);
    }
    // Windows checks the driver itself, which Microsoft has signed. This is what gets the rights to add it.
    if voice::hash_of(&hold(&folder.join(SETUP.0))?).as_deref() != Some(SETUP.1) {
        return Err(CHANGED.into());
    }
    Ok((folder, kept))
}

fn run(folder: &Path) -> Result<(), String> {
    let (setup, at) = (HSTRING::from(folder.join(SETUP.0).as_os_str()), HSTRING::from(folder.as_os_str()));
    let mut how = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(setup.as_ptr()),
        // Install, and without a window.
        lpParameters: w!("-i -h"),
        lpDirectory: PCWSTR(at.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    crate::inject::claim_foreground_right();
    unsafe {
        ShellExecuteExW(&mut how).map_err(|e| {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                "Windows wasn't given permission, so nothing was added.".to_string()
            } else {
                format!("VB-CABLE's setup didn't start. {}", e.message())
            }
        })?;
        let ended = WaitForSingleObject(how.hProcess, 180_000);
        let _ = CloseHandle(how.hProcess);
        if ended == WAIT_TIMEOUT {
            return Err("VB-CABLE's setup is taking very long. Look whether Windows is asking something.".into());
        }
    }
    Ok(())
}

/// Windows has taken the driver in, even if it doesn't run yet.
fn stored() -> bool {
    let all = voice::tool("DriverStore").join("FileRepository");
    fs::read_dir(all).is_ok_and(|mut d| d.any(|f| f.is_ok_and(|f| f.file_name().to_string_lossy().to_lowercase().starts_with("vbmmecable"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let at = std::env::temp_dir().join(format!("deckhand-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(&at).unwrap();
        at
    }

    #[test]
    fn another_file_is_not_even_unpacked() {
        let at = folder("other-pack");
        fs::write(at.join("pack.zip"), b"PK something else").unwrap();
        assert_eq!(unpack(&at.join("pack.zip"), &at).err().as_deref(), Some(CHANGED));
        assert!(!at.join("pack").exists());
        fs::remove_dir_all(at).unwrap();
    }

    /// Run by hand with DECKHAND_PACK set to a copy of the file. Unpacks and checks it, and runs nothing.
    #[test]
    #[ignore]
    fn the_real_file_is_known() {
        let at = folder("real-pack");
        let pack = at.join("pack.zip");
        fs::copy(std::env::var_os("DECKHAND_PACK").unwrap(), &pack).unwrap();
        let (to, kept) = unpack(&pack, &at).unwrap();
        println!("{} files, driver stored on this PC: {}", kept.len(), stored());
        assert!(kept.len() > 20 && to.join("vbMmeCable64_win10.inf").exists());
        // Nobody can put another in its place meanwhile, and Windows can still read it.
        assert!(fs::write(to.join(SETUP.0), b"x").is_err() && fs::remove_file(to.join(SETUP.0)).is_err());
        assert!(fs::read(to.join(SETUP.0)).is_ok());
        drop(kept);
        fs::remove_dir_all(at).unwrap();
    }
}
