//! Volume, what's playing, and the "keep watching" shelf from VLC's history.

use crate::padsound::{HUSHED, QUIET};
use crate::shell;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use windows::Media::Control::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

fn endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok()
    }
}

#[derive(Serialize, Clone, Copy)]
pub struct Volume {
    pub level: u8,
    pub muted: bool,
}

pub fn volume() -> Option<Volume> {
    let e = endpoint()?;
    unsafe {
        Some(Volume {
            level: (e.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as u8,
            // Muted only so that an earpiece in the pad is heard alone doesn't count.
            muted: e.GetMute().ok()?.as_bool() && (!HUSHED.load(Relaxed) || QUIET.load(Relaxed)),
        })
    }
}

pub fn set_volume(level: Option<u8>, muted: Option<bool>) -> Option<Volume> {
    let e = endpoint()?;
    unsafe {
        if let Some(l) = level {
            e.SetMasterVolumeLevelScalar(l.min(100) as f32 / 100.0, std::ptr::null()).ok()?;
        }
        if let Some(m) = muted {
            if HUSHED.load(Relaxed) {
                QUIET.store(m, Relaxed);
            } else {
                e.SetMute(m, std::ptr::null()).ok()?;
            }
        }
    }
    volume()
}

#[derive(Serialize, Clone)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

fn session() -> windows::core::Result<GlobalSystemMediaTransportControlsSession> {
    GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?.GetCurrentSession()
}

pub fn now_playing() -> Option<Playing> {
    let s = session().ok()?;
    let p = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = p.Title().ok()?.to_string();
    (!title.is_empty()).then(|| Playing {
        title,
        artist: p.Artist().map(|a| a.to_string()).unwrap_or_default(),
        playing: s
            .GetPlaybackInfo()
            .and_then(|i| i.PlaybackStatus())
            .is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing),
    })
}

pub fn media_command(what: &str) -> Option<()> {
    let s = session().ok()?;
    match what {
        "next" => s.TrySkipNextAsync(),
        "prev" => s.TrySkipPreviousAsync(),
        _ => s.TryTogglePlayPauseAsync(),
    }
    .ok()?
    .get()
    .ok()
    .map(|_| ())
}

// --- films and episodes -----------------------------------------------------------------------

const VIDEO: [&str; 10] = ["mkv", "mp4", "avi", "mov", "webm", "m4v", "wmv", "ts", "flv", "mpg"];

pub fn is_video(p: &Path) -> bool {
    p.extension().is_some_and(|e| VIDEO.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

#[derive(Serialize, Clone)]
pub struct Film {
    pub path: String,
    pub title: String,
    pub folder: String,
    /// Where VLC stopped, in milliseconds. 0 when it was finished or barely begun.
    pub at: u64,
    pub up_next: bool,
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Release names read badly from a sofa: "Some.Show.S01E02.1080p.WEB.x264-GRP" -> "Some Show S01E02".
fn tidy(stem: &str) -> String {
    let spaced = stem.replace(['.', '_'], " ");
    let mut words = Vec::new();
    for w in spaced.split_whitespace() {
        let l = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        let junk = ["1080p", "720p", "2160p", "480p", "4k", "web", "webrip", "web-dl", "bluray", "brrip", "bdrip", "hdrip",
            "dvdrip", "hdtv", "x264", "x265", "h264", "h265", "hevc", "aac", "amzn", "nf"];
        if !words.is_empty() && junk.contains(&l.as_str()) {
            break;
        }
        words.push(w);
    }
    words.join(" ").trim_end_matches([' ', '-', '[', '(']).to_string()
}

/// (path, resume position) pairs from VLC's settings file, newest first.
fn parse_recents(ini: &str) -> Vec<(PathBuf, u64)> {
    let section = ini.split("[RecentsMRL]").nth(1).and_then(|s| s.split("\n[").next()).unwrap_or("");
    let line = |k: &str| section.lines().find_map(|l| l.trim().strip_prefix(k)).unwrap_or("").to_string();
    let times: Vec<u64> = line("times=").split(',').map(|t| t.trim().parse().unwrap_or(0)).collect();
    line("list=")
        .split(", ")
        .enumerate()
        .filter_map(|(i, u)| {
            let p = u.trim().trim_matches('"').strip_prefix("file:///")?;
            Some((PathBuf::from(percent_decode(p).replace('/', "\\")), times.get(i).copied().unwrap_or(0)))
        })
        .collect()
}

/// Splits digits out so that episode 10 sorts after episode 9.
fn natural(s: &str) -> Vec<(u64, String)> {
    let mut v = vec![(0u64, String::new())];
    for c in s.to_lowercase().chars() {
        let last = v.last_mut().unwrap();
        if let Some(d) = c.to_digit(10) {
            if last.1.is_empty() {
                last.0 = last.0.saturating_mul(10).saturating_add(d as u64);
            } else {
                v.push((d as u64, String::new()));
            }
        } else {
            last.1.push(c);
        }
    }
    v
}

fn film(p: &Path, at: u64, up_next: bool) -> Film {
    let name = |p: Option<&std::ffi::OsStr>| p.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Film {
        path: p.to_string_lossy().into_owned(),
        title: tidy(&name(p.file_stem())),
        folder: tidy(&name(p.parent().and_then(Path::file_name))),
        at,
        up_next,
    }
}

fn videos_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|d| d.flatten().map(|e| e.path()).filter(|p| is_video(p)).collect())
        .unwrap_or_default()
}

/// Half-watched files first, each finished episode's successor after them.
pub fn shelf() -> Vec<Film> {
    let ini = std::env::var_os("APPDATA")
        .and_then(|a| std::fs::read_to_string(PathBuf::from(a).join("vlc\\vlc-qt-interface.ini")).ok())
        .unwrap_or_default();
    let recents: Vec<_> = parse_recents(&ini).into_iter().filter(|(p, _)| is_video(p) && p.is_file()).collect();
    let mut out: Vec<Film> = Vec::new();
    let mut folders: Vec<PathBuf> = Vec::new();
    for (p, at) in &recents {
        let dir = p.parent().unwrap_or(p).to_path_buf();
        let newest_here = !folders.contains(&dir);
        if newest_here {
            folders.push(dir.clone());
        }
        if *at > 0 {
            out.push(film(p, *at, false));
        } else if newest_here {
            let key = |p: &Path| natural(&p.file_name().unwrap_or_default().to_string_lossy());
            let next = videos_in(&dir).into_iter().filter(|v| key(v) > key(p)).min_by_key(|v| key(v));
            if let Some(n) = next.filter(|n| !recents.iter().any(|(r, _)| r == n)) {
                out.push(film(&n, 0, true));
            }
        }
    }
    // Then anything else lying around in Videos, newest first.
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let root = PathBuf::from(home).join("Videos");
        let mut rest = videos_in(&root);
        if let Ok(d) = std::fs::read_dir(&root) {
            rest.extend(d.flatten().filter(|e| e.path().is_dir()).flat_map(|e| videos_in(&e.path())));
        }
        rest.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
        for p in rest.into_iter().take(16) {
            if !recents.iter().any(|(r, _)| *r == p) && !out.iter().any(|f| Path::new(&f.path) == p) {
                out.push(film(&p, 0, false));
            }
        }
    }
    out.truncate(18);
    out
}

pub fn play(path: &str, at_ms: u64) -> bool {
    let p = Path::new(path);
    if !p.is_file() || !is_video(p) || path.contains('"') {
        return false;
    }
    let vlc = [r"C:\Program Files\VideoLAN\VLC\vlc.exe", r"C:\Program Files (x86)\VideoLAN\VLC\vlc.exe"]
        .into_iter()
        .find(|p| Path::new(p).is_file());
    match vlc {
        // ":start-time" applies to this file only, unlike "--start-time".
        Some(v) => shell::open(v, Some(&format!("--fullscreen \"{path}\" :start-time={}", at_ms / 1000))),
        None => shell::open(path, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_vlc_history() {
        let ini = "[General]\nx=1\n\n[RecentsMRL]\nlist=file:///D:/A%20Show/E01.mkv, https://x.y/z, file:///D:/B.mp4\ntimes=5000, 0, 70\n\n[FullScreen]\n";
        assert_eq!(
            parse_recents(ini),
            [(PathBuf::from(r"D:\A Show\E01.mkv"), 5000), (PathBuf::from(r"D:\B.mp4"), 70)]
        );
        assert!(parse_recents("").is_empty());
    }

    #[test]
    fn names_and_order() {
        assert_eq!(tidy("Some.Show.S01E02.1080p.WEB.x264-GRP"), "Some Show S01E02");
        assert_eq!(tidy("1080p"), "1080p");
        assert_eq!(percent_decode("a%20b%C3%A9%zz"), "a bé%zz");
        assert!(natural("ep 9.mkv") < natural("ep 10.mkv"));
        assert!(natural("s1e2") < natural("s1e10"));
    }
}
