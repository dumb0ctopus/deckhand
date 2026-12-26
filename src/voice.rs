//! Voice typing. Speech becomes text on this PC: the sound never leaves it, and is never kept.
//!
//! The speech library and the models are too big for the installer, so whoever wants them downloads
//! them once. A strong PC gets a model that shows the words as they are spoken; a weaker one gets a
//! small model that goes over the last few words again and again, which comes to nearly the same.

use crate::{config, dictation, host, inject};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OnlineRecognizer, OnlineRecognizerConfig, OnlineStream};
use std::fs;
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use windows::core::HSTRING;
use windows::Win32::Media::Audio::*;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, FILE_SHARE_READ};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::SystemInformation::{GetSystemDirectoryW, GlobalMemoryStatusEx, MEMORYSTATUSEX};

const RATE: usize = 16000;
/// 20 ms.
const FRAME: usize = RATE / 50;

// --- models -----------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Shows words as they come. The second can be told the language.
    Live,
    LiveMany,
    /// Reads a whole stretch of speech at once.
    Nemo,
    Moonshine,
}

pub struct Model {
    pub id: &'static str,
    name: &'static str,
    about: &'static str,
    kind: Kind,
    archive: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const FROM: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
/// Windows' own voice typing, which needs no download but listens on Microsoft's computers.
const WINDOWS: &str = "windows";

static MODELS: [Model; 4] = [
    Model {
        id: "nemotron-en",
        name: "Nemotron, English",
        about: "By NVIDIA. The most accurate, and it shows words as you say them. Wants a fairly strong PC.",
        kind: Kind::Live,
        archive: "sherpa-onnx-nemotron-speech-streaming-en-0.6b-560ms-int8-2026-04-25",
        bytes: 463945051,
        sha256: "78e2b79fcf7271553a74402a76b771b09ea40117a39566a79f52235b23db6358",
    },
    Model {
        id: "nemotron",
        name: "Nemotron, global",
        about: "By NVIDIA, for 32 languages. Shows words as you say them, in the one Windows is set to. Wants a fairly strong PC.",
        kind: Kind::LiveMany,
        archive: "sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11",
        bytes: 475271763,
        sha256: "c6bf5e0df765f9d5b43bc9e0536d4b4b3e7d40bdf5ecf13e45f134c51c05ae3a",
    },
    Model {
        id: "parakeet",
        name: "Parakeet, small",
        about: "By NVIDIA, for English. Quick on any PC, and nearly as accurate.",
        kind: Kind::Nemo,
        archive: "sherpa-onnx-nemo-parakeet_tdt_transducer_110m-en-36000-int8",
        bytes: 108035095,
        sha256: "f628312e9fdf8686374cb01a69425c41732529d540860311f16f37cbc32cfe9b",
    },
    Model {
        id: "moonshine",
        name: "Moonshine, small",
        about: "Another small one for English. Writes numbers as digits.",
        kind: Kind::Moonshine,
        archive: "sherpa-onnx-moonshine-base-en-quantized-2026-02-27",
        bytes: 111266225,
        sha256: "43232c1d13013d37317163baec3135bd771a186a4356f28c889bab453bb0e891",
    },
];

/// The library that runs them, with the checksums of the two files that are taken from it.
const ENGINE: (&str, u64, &str) = (
    "v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-lib.tar.bz2",
    8720908,
    "895a0160132486804490370626028fc97eac9c2fa3fcf6284b838ebbe4d15050",
);
const LIBRARIES: [(&str, &str); 2] = [
    ("onnxruntime.dll", "7f66f939a881baf4f46a2216496798edf4a1429878b646d12674aa62f27d8a25"),
    ("sherpa-onnx-c-api.dll", "31e8f5556639c8688dee865499f7684f40751bf4b7ffbc506bfdd5d1181991e4"),
];

/// The languages the big model writes without more training, and what it calls them.
const LANGUAGES: [&str; 32] = [
    "en-US", "en-GB", "es-US", "es-ES", "fr-FR", "fr-CA", "it-IT", "pt-BR", "pt-PT", "nl-NL", "de-DE", "tr-TR", "ru-RU",
    "ar-AR", "hi-IN", "ja-JP", "ko-KR", "vi-VN", "uk-UA", "pl-PL", "sv-SE", "cs-CZ", "nb-NO", "da-DK", "bg-BG", "fi-FI",
    "hr-HR", "sk-SK", "zh-CN", "hu-HU", "ro-RO", "et-EE",
];

/// The model's name for a Windows language: that very one, or another country's.
fn language(windows: &str) -> Option<&'static str> {
    let short = |l: &str| l.split('-').next().unwrap_or("").to_lowercase();
    let same = LANGUAGES.iter().find(|l| l.eq_ignore_ascii_case(windows));
    same.or_else(|| LANGUAGES.iter().find(|l| short(l) == short(windows))).copied()
}

impl Kind {
    fn files(self) -> &'static [&'static str] {
        match self {
            Kind::Moonshine => &["encoder_model.ort", "decoder_model_merged.ort", "tokens.txt"],
            _ => &["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"],
        }
    }
}

fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// In the folder that uninstalling DeckHand clears.
fn home() -> PathBuf {
    if std::env::var_os("DECKHAND_CONFIG").is_some() {
        return config::folder().join("voice");
    }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("dev.deckhand.app").join("voice")
}

fn has(m: &Model) -> bool {
    home().join(m.id).is_dir() && home().join("engine").is_dir()
}

/// What suits a PC with this much memory (in GB), this many processor threads and this language.
/// `quick` is for a processor with instructions made for this kind of work. Without them, a big model
/// only just keeps up on six cores.
fn suits(memory: f64, threads: usize, quick: bool, lang: &str) -> &'static str {
    let strong = memory >= 7.0 && threads >= if quick { 8 } else { 12 };
    match (lang.to_lowercase().starts_with("en"), strong) {
        (true, true) => "nemotron-en",
        (true, false) => "parakeet",
        (false, true) if language(lang).is_some() => "nemotron",
        _ => WINDOWS,
    }
}

fn recommended() -> &'static str {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let quick = is_x86_feature_detected!("avx512vnni") || is_x86_feature_detected!("avxvnni");
    suits(m.ullTotalPhys as f64 / 1073741824.0, threads, quick, &crate::words::locale())
}

fn chosen(app: &AppHandle) -> String {
    let set = host::shared(app).config.read().unwrap().voice_model.clone();
    set.filter(|id| id == WINDOWS || model(id).is_some()).unwrap_or_else(|| recommended().into())
}

#[derive(Serialize)]
struct Choice {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    /// The size of the download in MB, with the library when that is still to come.
    mb: u64,
    ready: bool,
}

/// Everything Settings and the keyboard want to know.
pub fn choices(app: &AppHandle) -> Value {
    let engine = if home().join("engine").is_dir() { 0 } else { ENGINE.1 };
    let mb = |b: u64| (b + 524288) / 1048576;
    let mut all: Vec<Choice> = MODELS
        .iter()
        .map(|m| Choice { id: m.id, name: m.name, about: m.about, mb: mb(m.bytes + engine), ready: has(m) })
        .collect();
    all.push(Choice {
        id: WINDOWS,
        name: "Windows voice typing",
        about: "Nothing to download, but what you say goes to Microsoft.",
        mb: 0,
        ready: true,
    });
    json!({ "all": all, "chosen": chosen(app), "recommended": recommended() })
}

pub fn remove(id: &str) -> Result<(), String> {
    let m = model(id).ok_or("unknown model")?;
    send(Cmd::Drop);
    let dir = home().join(m.id);
    // The worker may need a moment to let go of the files.
    for _ in 0..20 {
        if !dir.exists() || fs::remove_dir_all(&dir).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("It is still in use. Try again in a moment.".into())
}

// --- downloading ------------------------------------------------------------------------------

static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

pub fn cancel() {
    CANCEL.store(true, Relaxed);
}

/// Downloads a model, and the library if it isn't here yet. Tells the windows how far it is.
pub fn install(app: &AppHandle, id: &str) -> Result<(), String> {
    let m = model(id).ok_or("unknown model")?;
    if BUSY.swap(true, Relaxed) {
        return Err("A download is already going.".into());
    }
    CANCEL.store(false, Relaxed);
    let last = AtomicU64::new(u64::MAX);
    let tell = |part: f64| {
        let pct = (part * 100.0).clamp(0.0, 100.0) as u64;
        if last.swap(pct, Relaxed) != pct {
            let _ = app.emit("voice", json!({ "state": "download", "id": id, "pct": pct }));
        }
    };
    let done = fetch(m, &tell);
    BUSY.store(false, Relaxed);
    let _ = app.emit("voice", match &done {
        Ok(()) => json!({ "state": "ready", "id": id }),
        Err(why) => json!({ "state": if why.is_empty() { "off" } else { "error" }, "id": id, "text": why }),
    });
    done
}

fn fetch(m: &Model, tell: &dyn Fn(f64)) -> Result<(), String> {
    let home = home();
    fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let mut free = 0u64;
    let _ = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(home.as_os_str()), Some(&mut free), None, None) };
    // The archive and what comes out of it are both there for a while.
    let need = m.bytes * 5 / 2 + 60_000_000;
    if free > 0 && free < need {
        return Err(format!("This needs {:.1} GB of free space for a moment. Make some room and try again.", need as f64 / 1e9));
    }
    let engine = home.join("engine");
    if !engine.is_dir() {
        let part = home.join("engine.part");
        download(&format!("{FROM}/{}", ENGINE.0), &part, ENGINE.1, ENGINE.2, &|p| tell(p * 0.03))?;
        unpack(&part, &engine, &LIBRARIES.map(|l| l.0), &|_| {})?;
    }
    if !home.join(m.id).is_dir() {
        let part = home.join(format!("{}.part", m.id));
        download(&format!("{FROM}/asr-models/{}.tar.bz2", m.archive), &part, m.bytes, m.sha256, &|p| tell(0.03 + p * 0.77))?;
        unpack(&part, &home.join(m.id), m.kind.files(), &|p| tell(0.8 + p * 0.2))?;
    }
    tell(1.0);
    Ok(())
}

fn download(url: &str, to: &Path, bytes: u64, sha256: &str, tell: &dyn Fn(f64)) -> Result<(), String> {
    let mut sys = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut sys)) } as usize;
    let curl = PathBuf::from(String::from_utf16_lossy(&sys[..n])).join("curl.exe");
    let size = || fs::metadata(to).map_or(0, |m| m.len());
    if size() > bytes {
        let _ = fs::remove_file(to);
    }
    if size() < bytes {
        // Windows' own downloader. It carries on where a broken download stopped.
        let mut c = std::process::Command::new(curl)
            // First, or a settings file that any program can write would steer it.
            .arg("--disable")
            .args(["--proto", "=https", "--proto-redir", "=https", "--location", "--fail", "--silent", "--retry", "4"])
            .args(["--connect-timeout", "20", "--speed-limit", "500", "--speed-time", "40", "--continue-at", "-"])
            .arg("--output")
            .arg(to)
            .arg(url)
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("Windows' downloader didn't start. {e}"))?;
        let ended = loop {
            if CANCEL.load(Relaxed) || size() > bytes {
                let _ = c.kill();
                let _ = c.wait();
                return Err(String::new());
            }
            tell(size() as f64 / bytes as f64);
            match c.try_wait() {
                Ok(Some(s)) => break s.success(),
                Ok(None) => std::thread::sleep(Duration::from_millis(200)),
                Err(e) => return Err(e.to_string()),
            }
        };
        if !ended {
            return Err("The download stopped. Check the internet connection and try again: it carries on from here.".into());
        }
    }
    if hash(to).as_deref() != Some(sha256) {
        let _ = fs::remove_file(to);
        return Err("The download was damaged. Try again.".into());
    }
    Ok(())
}

fn hash(p: &Path) -> Option<String> {
    hash_of(&fs::File::open(p).ok()?)
}

fn hash_of(mut f: &fs::File) -> Option<String> {
    let mut h = Sha256::new();
    let mut b = vec![0; 1 << 20];
    loop {
        match f.read(&mut b).ok()? {
            0 => return Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => h.update(&b[..n]),
        }
    }
}

/// Counts what has been read, to know how far along it is.
struct Counted<R>(R, Arc<AtomicU64>);
impl<R: Read> Read for Counted<R> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(b)?;
        self.1.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
}

/// Takes `files` out of the archive, by name only, and puts them in `to` once all are there.
fn unpack(archive: &Path, to: &Path, files: &[&str], tell: &dyn Fn(f64)) -> Result<(), String> {
    let say = |e: std::io::Error| format!("Couldn't unpack the download. {e}");
    let tmp = to.with_extension("new");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(say)?;
    let f = fs::File::open(archive).map_err(say)?;
    let all = f.metadata().map_err(say)?.len() as f64;
    let read = Arc::new(AtomicU64::new(0));
    let unzipped = bzip2::read::MultiBzDecoder::new(Counted(std::io::BufReader::with_capacity(1 << 20, f), read.clone()));
    let mut tar = tar::Archive::new(unzipped);
    let mut left = files.to_vec();
    for e in tar.entries().map_err(say)? {
        let mut e = e.map_err(say)?;
        let name = e.path().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        let Some(i) = left.iter().position(|f| *f == name) else { continue };
        let mut out = fs::File::create(tmp.join(left.remove(i))).map_err(say)?;
        let mut b = vec![0; 1 << 20];
        loop {
            let n = e.read(&mut b).map_err(say)?;
            if n == 0 {
                break;
            }
            std::io::Write::write_all(&mut out, &b[..n]).map_err(say)?;
            tell(read.load(Relaxed) as f64 / all);
            if CANCEL.load(Relaxed) {
                drop(out);
                let _ = fs::remove_dir_all(&tmp);
                return Err(String::new());
            }
        }
        if left.is_empty() {
            break;
        }
    }
    if !left.is_empty() {
        return Err("The download is missing a part.".into());
    }
    fs::rename(&tmp, to).map_err(say)?;
    let _ = fs::remove_file(archive);
    Ok(())
}

// --- telling speech from the rest -------------------------------------------------------------

/// Finds where someone starts and stops talking, against whatever noise there is.
struct Ear {
    /// How loud the room is, in decibels. Not a number until something is heard.
    room: f32,
    peak: f32,
    loud: u32,
    quiet: u32,
    talking: bool,
    /// What is being said, with a little from just before it began.
    said: Vec<f32>,
}

impl Ear {
    const LEAD: usize = FRAME * 20;
    /// A pause this long (in frames) ends a sentence.
    const PAUSE: u32 = 34;
    const LONGEST: usize = RATE * 18;

    fn new() -> Ear {
        Ear { room: f32::NAN, peak: -90.0, loud: 0, quiet: 0, talking: false, said: Vec::new() }
    }

    /// Takes one frame. Some when a stretch of speech has just ended.
    fn hear(&mut self, f: &[f32]) -> Option<Vec<f32>> {
        let db = loudness(f);
        if self.room.is_nan() {
            self.room = db.clamp(-70.0, -30.0);
        }
        // The room gets quieter at once and louder slowly, more so while someone talks over it.
        let k = if db < self.room { 0.3 } else if self.talking { 0.001 } else { 0.012 };
        self.room += (db - self.room) * k;
        self.said.extend_from_slice(f);
        if !self.talking {
            self.loud = if db > (self.room + 8.0).max(-52.0) { self.loud + 1 } else { 0 };
            if self.loud >= 3 {
                self.talking = true;
                self.quiet = 0;
                self.peak = db;
            } else {
                let extra = self.said.len().saturating_sub(Self::LEAD);
                self.said.drain(..extra);
            }
            return None;
        }
        self.peak = db.max(self.peak - 0.05);
        let hush = db < (self.room + 5.0).max(self.peak - 28.0);
        self.quiet = if hush { self.quiet + 1 } else { 0 };
        if self.quiet >= Self::PAUSE {
            self.talking = false;
            self.loud = 0;
            return Some(std::mem::take(&mut self.said));
        }
        // Nobody pauses for ever: cut at the quietest moment of the last few seconds.
        if self.said.len() >= Self::LONGEST {
            let from = self.said.len() - RATE * 5;
            let at = (from..self.said.len() - FRAME * 10)
                .step_by(FRAME)
                .min_by(|a, b| loudness(&self.said[*a..a + FRAME * 10]).total_cmp(&loudness(&self.said[*b..b + FRAME * 10])));
            let rest = self.said.split_off(at.unwrap_or(from) + FRAME * 5);
            return Some(std::mem::replace(&mut self.said, rest));
        }
        None
    }

    fn end(&mut self) -> Option<Vec<f32>> {
        std::mem::take(&mut self.talking).then(|| std::mem::take(&mut self.said))
    }
}

fn loudness(f: &[f32]) -> f32 {
    20.0 * ((f.iter().map(|x| x * x).sum::<f32>() / f.len().max(1) as f32).sqrt() + 1e-6).log10()
}

// --- the engine -------------------------------------------------------------------------------

/// The library, loaded once from its own folder. It is checked first, because that folder is one
/// that other programs can write to.
fn load_library() -> Result<(), String> {
    static LOADED: OnceLock<bool> = OnceLock::new();
    let ok = *LOADED.get_or_init(|| LIBRARIES.iter().all(|(name, sha256)| load_checked(&home().join("engine").join(name), sha256).is_some()));
    if ok { Ok(()) } else { Err("Voice typing is damaged. Remove it in Settings and download it again.".into()) }
}

/// Loads a library if it is the one with this checksum. Nobody can change the file in between, and what
/// it needs in turn comes from Windows' own folder or is loaded already.
fn load_checked(p: &Path, sha256: &str) -> Option<HMODULE> {
    // The real place, so that a link on the way there can't be pointed elsewhere meanwhile.
    let p = fs::canonicalize(p).ok()?;
    let kept = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(&p).ok()?;
    if hash_of(&kept).as_deref() != Some(sha256) {
        return None;
    }
    let lib = unsafe { LoadLibraryExW(&HSTRING::from(p.as_os_str()), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok();
    drop(kept);
    lib
}

enum Engine {
    Live {
        r: OnlineRecognizer,
        s: OnlineStream,
        lang: Option<&'static str>,
        /// How much of its text has been passed on already. It keeps the whole talk in mind, so that a
        /// pause for thought doesn't start a new sentence.
        sent: usize,
        /// How much sound went into it.
        fed: usize,
    },
    Whole { r: OfflineRecognizer, ear: Ear, looked: Instant, took: Duration, shown: String },
}

/// What came of a bit of sound.
#[derive(Default)]
struct Heard {
    /// The words so far, when they have changed.
    so_far: Option<String>,
    /// A finished stretch.
    done: Option<String>,
}

impl Engine {
    fn load(m: &Model) -> Result<Engine, String> {
        load_library()?;
        let dir = home().join(m.id);
        let f = |i: usize| Some(dir.join(m.kind.files()[i]).to_string_lossy().into_owned());
        let broken = || format!("{} is damaged. Remove it in Settings and download it again.", m.name);
        // More doesn't make it faster, and a film should go on playing.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).div_ceil(4).min(2) as i32;
        if matches!(m.kind, Kind::Live | Kind::LiveMany) {
            let mut c = OnlineRecognizerConfig::default();
            let t = &mut c.model_config.transducer;
            (t.encoder, t.decoder, t.joiner) = (f(0), f(1), f(2));
            c.model_config.tokens = f(3);
            c.model_config.num_threads = threads;
            c.decoding_method = Some("greedy_search".into());
            c.enable_endpoint = true;
            c.rule1_min_trailing_silence = 30.0;
            c.rule2_min_trailing_silence = 0.8;
            c.rule3_min_utterance_length = 36000.0;
            let r = OnlineRecognizer::create(&c).ok_or_else(broken)?;
            let lang = (m.kind == Kind::LiveMany).then(|| language(&crate::words::locale()).unwrap_or("auto"));
            let s = Engine::stream(&r, lang);
            return Ok(Engine::Live { r, s, lang, sent: 0, fed: 0 });
        }
        let mut c = OfflineRecognizerConfig::default();
        if m.kind == Kind::Moonshine {
            (c.model_config.moonshine.encoder, c.model_config.moonshine.merged_decoder) = (f(0), f(1));
            c.model_config.tokens = f(2);
        } else {
            let t = &mut c.model_config.transducer;
            (t.encoder, t.decoder, t.joiner) = (f(0), f(1), f(2));
            c.model_config.tokens = f(3);
            c.model_config.model_type = Some("nemo_transducer".into());
        }
        c.model_config.num_threads = threads;
        c.decoding_method = Some("greedy_search".into());
        let r = OfflineRecognizer::create(&c).ok_or_else(broken)?;
        Ok(Engine::Whole { r, ear: Ear::new(), looked: Instant::now(), took: Duration::ZERO, shown: String::new() })
    }

    fn stream(r: &OnlineRecognizer, lang: Option<&str>) -> OnlineStream {
        let s = r.create_stream();
        if let Some(l) = lang {
            s.set_option("language", l);
        }
        s
    }

    fn begin(&mut self) {
        match self {
            Engine::Live { r, s, lang, sent, fed } => {
                *s = Engine::stream(r, *lang);
                (*sent, *fed) = (0, 0);
            }
            Engine::Whole { ear, shown, .. } => {
                *ear = Ear::new();
                shown.clear();
            }
        }
    }

    fn text(r: &OnlineRecognizer, s: &OnlineStream) -> String {
        r.get_result(s).map(|r| r.text.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
    }

    fn read(r: &OfflineRecognizer, said: &[f32]) -> String {
        // Less than this is a cough or a click.
        if said.len() < RATE * 45 / 100 {
            return String::new();
        }
        let s = r.create_stream();
        s.accept_waveform(RATE as i32, said);
        r.decode(&s);
        s.get_result().map(|r| r.text.trim().to_string()).unwrap_or_default()
    }

    /// `behind` when more sound is already waiting, so there is no time for a look in between.
    fn hear(&mut self, sound: &[f32], behind: bool) -> Heard {
        let mut h = Heard::default();
        match self {
            Engine::Live { r, s, lang, sent, fed } => {
                s.accept_waveform(RATE as i32, sound);
                *fed += sound.len();
                let mut moved = false;
                while r.is_ready(s) {
                    r.decode(s);
                    moved = true;
                }
                if !moved {
                    return h;
                }
                let all = Engine::text(r, s);
                let new = all.get(*sent..).unwrap_or("").trim();
                if new.is_empty() {
                    return h;
                }
                if r.is_endpoint(s) {
                    h.done = Some(new.into());
                    *sent = all.len();
                    if *fed > RATE * 90 {
                        *s = Engine::stream(r, *lang);
                        (*sent, *fed) = (0, 0);
                    }
                } else {
                    h.so_far = Some(new.into());
                }
            }
            Engine::Whole { r, ear, looked, took, shown } => {
                for f in sound.chunks_exact(FRAME) {
                    if let Some(said) = ear.hear(f) {
                        let text = Engine::read(r, &said);
                        h.done = Some(match h.done.take() {
                            Some(d) => format!("{d} {text}"),
                            None => text,
                        });
                        shown.clear();
                    }
                }
                // A slow PC looks less often, so that it never falls behind.
                let wait = Duration::from_millis(350).max(*took * 3);
                if ear.talking && !behind && looked.elapsed() > wait {
                    let at = Instant::now();
                    let now = Engine::read(r, &ear.said);
                    (*took, *looked) = (at.elapsed(), Instant::now());
                    if !now.is_empty() && now != *shown {
                        *shown = now.clone();
                        h.so_far = Some(now);
                    }
                }
            }
        }
        h
    }

    /// Whatever was still being said.
    fn end(&mut self) -> String {
        match self {
            Engine::Live { r, s, sent, .. } => {
                s.accept_waveform(RATE as i32, &vec![0.0; RATE * 7 / 10]);
                s.input_finished();
                while r.is_ready(s) {
                    r.decode(s);
                }
                Engine::text(r, s).get(*sent..).unwrap_or("").trim().to_string()
            }
            Engine::Whole { r, ear, .. } => ear.end().map(|s| Engine::read(r, &s)).unwrap_or_default(),
        }
    }
}

// --- the microphone ---------------------------------------------------------------------------

/// Listens until `stop`, on a thread of its own, so that no sound is lost while a model loads.
fn listen(stop: Arc<AtomicBool>) -> Receiver<Result<Vec<f32>, String>> {
    let (send, sound) = channel();
    std::thread::spawn(move || {
        let r = match test_sound() {
            Some(wav) => play(&wav, &stop, &send),
            None => unsafe { record(&stop, &send) },
        };
        if let Err(e) = r {
            let denied = e.code() == windows::Win32::Foundation::E_ACCESSDENIED;
            let _ = send.send(Err(if denied {
                "Windows is keeping the microphone from apps. Turn it on in Settings, under Privacy and Microphone.".into()
            } else {
                "No microphone is answering. Check that one is connected.".into()
            }));
        }
    });
    sound
}

/// A recording to use as the microphone, for testing without speaking.
fn test_sound() -> Option<PathBuf> {
    std::env::var_os("DECKHAND_SCRIPT")?;
    std::env::var_os("DECKHAND_VOICE").map(PathBuf::from)
}

type Sound = Sender<Result<Vec<f32>, String>>;

fn play(wav: &Path, stop: &AtomicBool, send: &Sound) -> windows::core::Result<()> {
    let b = fs::read(wav).unwrap_or_default();
    let all: Vec<f32> = b.get(44..).unwrap_or_default().chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    let mut all = all.chunks(FRAME * 2);
    while !stop.load(Relaxed) {
        let _ = send.send(Ok(all.next().map_or_else(|| vec![0.0; FRAME * 2], <[f32]>::to_vec)));
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}

unsafe fn record(stop: &AtomicBool, send: &Sound) -> windows::core::Result<()> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    // The microphone for calls: Windows takes the sound of the speakers and the room out of it.
    let mic = all.GetDefaultAudioEndpoint(eCapture, eCommunications)?;
    let c: IAudioClient2 = mic.Activate(CLSCTX_ALL, None)?;
    let _ = c.SetClientProperties(&AudioClientProperties {
        cbSize: size_of::<AudioClientProperties>() as u32,
        eCategory: AudioCategory_Communications,
        ..Default::default()
    });
    // One channel of 32-bit floats. Windows converts whatever the microphone gives.
    let format = WAVEFORMATEX {
        wFormatTag: 3,
        nChannels: 1,
        nSamplesPerSec: RATE as u32,
        nAvgBytesPerSec: RATE as u32 * 4,
        nBlockAlign: 4,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 10_000_000, 0, &format, None)?;
    let from: IAudioCaptureClient = c.GetService()?;
    c.Start()?;
    while !stop.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(15));
        while from.GetNextPacketSize()? > 0 {
            let (mut data, mut n, mut how) = (std::ptr::null_mut(), 0, 0);
            from.GetBuffer(&mut data, &mut n, &mut how, None, None)?;
            let silent = how & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            let v = if silent { vec![0.0; n as usize] } else { std::slice::from_raw_parts(data as *const f32, n as usize).to_vec() };
            from.ReleaseBuffer(n)?;
            if send.send(Ok(v)).is_err() {
                return Ok(());
            }
        }
    }
    c.Stop()
}

// --- listening --------------------------------------------------------------------------------

enum Cmd {
    Start(AppHandle, &'static Model),
    Stop,
    /// Someone may be about to speak.
    Warm(&'static Model),
    /// Let go of the model's files.
    Drop,
}

/// Says that the microphone is open, for the light on the pad.
pub static LISTENING: AtomicBool = AtomicBool::new(false);

fn send(c: Cmd) {
    static WORKER: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();
    let w = WORKER.get_or_init(|| {
        let (send, get) = channel();
        std::thread::spawn(move || work(get));
        Mutex::new(send)
    });
    let _ = w.lock().unwrap().send(c);
}

/// Starts or stops listening. What is said goes to the keyboard, which types it.
pub fn talk(app: &AppHandle, on: bool) {
    if !on {
        return send(Cmd::Stop);
    }
    let id = chosen(app);
    match model(&id) {
        None => {
            // Windows shows its own panel, and the same keys close it.
            inject::chord(&[0x5b, 0x48]);
        }
        Some(m) if !has(m) => {
            let _ = app.emit("voice", json!({ "state": "need", "id": id, "choices": choices(app) }));
        }
        Some(m) => send(Cmd::Start(app.clone(), m)),
    }
}

/// Loads the model ahead of time, for those who have chosen to have one.
pub fn warm(app: &AppHandle) {
    if let Some(m) = model(&chosen(app)).filter(|m| has(m)) {
        send(Cmd::Warm(m));
    }
}

fn ready(m: &'static Model, loaded: &mut Option<(&'static str, Engine)>) -> Result<(), String> {
    if loaded.as_ref().is_none_or(|l| l.0 != m.id) {
        // Never two at once: they are big.
        *loaded = None;
        *loaded = Some((m.id, Engine::load(m)?));
    }
    Ok(())
}

fn work(get: Receiver<Cmd>) {
    let mut loaded: Option<(&'static str, Engine)> = None;
    let mut next = None;
    loop {
        // The model takes a lot of memory, so it goes when it hasn't been used for a while.
        let cmd = next.take().map_or_else(|| get.recv_timeout(Duration::from_secs(180)), Ok);
        match cmd {
            Ok(Cmd::Start(app, m)) => next = session(&app, m, &mut loaded, &get),
            Ok(Cmd::Stop) => {}
            Ok(Cmd::Warm(m)) => { let _ = ready(m, &mut loaded); }
            Ok(Cmd::Drop) | Err(RecvTimeoutError::Timeout) => loaded = None,
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// One go at the microphone. Gives back a command that it was too busy for.
fn session(
    app: &AppHandle, m: &'static Model, loaded: &mut Option<(&'static str, Engine)>, get: &Receiver<Cmd>,
) -> Option<Cmd> {
    let tell = |v: Value| { let _ = app.emit("voice", v); };
    let stop = Arc::new(AtomicBool::new(false));
    let sound = listen(stop.clone());
    LISTENING.store(true, Relaxed);
    tell(json!({ "state": "listening", "level": 0 }));
    let mut later = None;
    let r = (|| -> Result<bool, String> {
        ready(m, loaded)?;
        let e = &mut loaded.as_mut().unwrap().1;
        e.begin();
        let said = |text: String| {
            let text = dictation::tidy(&text);
            if !text.is_empty() {
                tell(json!({ "state": "said", "text": text }));
            }
        };
        let mut spare: Vec<f32> = Vec::new();
        let (mut last_word, mut last_level) = (Instant::now(), Instant::now());
        // Time spent on how much sound, to notice a PC that can't keep up.
        let (mut spent, mut heard) = (Duration::ZERO, 0);
        loop {
            match get.try_recv() {
                Ok(Cmd::Start(..) | Cmd::Warm(_)) | Err(_) => {}
                Ok(Cmd::Stop) => break,
                Ok(c) => { later = Some(c); break; }
            }
            match sound.recv_timeout(Duration::from_millis(100)) {
                Ok(s) => spare.extend(s?),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let mut behind = false;
            while let Ok(s) = sound.try_recv() {
                spare.extend(s?);
                behind = spare.len() > RATE / 2;
            }
            let whole = spare.len() / FRAME * FRAME;
            let now: Vec<f32> = spare.drain(..whole).collect();
            if last_level.elapsed() > Duration::from_millis(60) && !now.is_empty() {
                last_level = Instant::now();
                tell(json!({ "state": "listening", "level": ((loudness(&now) + 58.0) / 40.0).clamp(0.0, 1.0) }));
            }
            let at = Instant::now();
            let h = e.hear(&now, behind);
            spent += at.elapsed();
            heard += now.len();
            if let Some(text) = h.so_far {
                last_word = Instant::now();
                tell(json!({ "state": "hearing", "text": dictation::tidy(&text) }));
            }
            if let Some(text) = h.done.filter(|t| !t.is_empty()) {
                last_word = Instant::now();
                said(text);
            }
            if last_word.elapsed() > Duration::from_secs(12) {
                break;
            }
        }
        // The button is let go of while the last word is still on its way.
        let end = Instant::now() + Duration::from_millis(180);
        while let Ok(Ok(s)) = sound.recv_timeout(end.saturating_duration_since(Instant::now())) {
            spare.extend(s);
        }
        stop.store(true, Relaxed);
        LISTENING.store(false, Relaxed);
        tell(json!({ "state": "ending" }));
        let whole = spare.len() / FRAME * FRAME;
        let h = e.hear(&spare[..whole], true);
        said([h.done.unwrap_or_default(), e.end()].join(" "));
        let sound = heard as f32 / RATE as f32;
        Ok(matches!(e, Engine::Live { .. }) && sound > 5.0 && spent.as_secs_f32() > sound * 0.9)
    })();
    stop.store(true, Relaxed);
    LISTENING.store(false, Relaxed);
    tell(match r {
        Ok(slow) => json!({ "state": "off", "slow": slow }),
        Err(why) => json!({ "state": "error", "text": why }),
    });
    later
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pc_gets_what_suits_it() {
        assert_eq!(suits(24.0, 12, false, "en-US"), "nemotron-en");
        assert_eq!(suits(7.8, 8, true, "en-GB"), "nemotron-en");
        assert_eq!(suits(7.8, 8, false, "en-GB"), "parakeet");
        assert_eq!(suits(3.9, 16, true, "en-US"), "parakeet");
        assert_eq!(suits(15.8, 12, false, "fr-FR"), "nemotron");
        assert_eq!(suits(3.9, 2, false, "fr-FR"), WINDOWS);
        assert_eq!(suits(32.0, 16, true, "sw-KE"), WINDOWS);
        for id in ["nemotron-en", "nemotron", "parakeet"] {
            assert!(model(id).is_some());
        }
    }

    #[test]
    fn knows_a_language_from_another_country() {
        assert_eq!(language("fr-BE"), Some("fr-FR"));
        assert_eq!(language("pt-PT"), Some("pt-PT"));
        assert_eq!(language("sw-KE"), None);
    }

    #[test]
    fn only_the_library_that_was_meant_is_loaded() {
        let dir = std::env::temp_dir().join(format!("deckhand-load-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("deckhand-test.dll");
        fs::copy(r"C:\Windows\System32\version.dll", &p).unwrap();
        let sum = hash(&p).unwrap();
        assert!(load_checked(&p, &sum.replace(|c| c != '0', "0")).is_none());
        assert!(load_checked(&dir.join("missing.dll"), &sum).is_none());
        let lib = load_checked(&p, &sum).expect("it loads");
        let _ = unsafe { windows::Win32::Foundation::FreeLibrary(lib) };
        let _ = fs::remove_dir_all(&dir);
    }

    /// Run by hand, with SHERPA_ONNX_ARCHIVE_DIR set to where the library's archive is.
    #[test]
    #[ignore]
    fn the_speech_library_finds_its_other_half() {
        let from = PathBuf::from(std::env::var_os("SHERPA_ONNX_ARCHIVE_DIR").unwrap()).join(ENGINE.0.rsplit('/').next().unwrap());
        let dir = std::env::temp_dir().join(format!("deckhand-engine-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("engine.part");
        fs::copy(from, &archive).unwrap();
        assert_eq!(hash(&archive).as_deref(), Some(ENGINE.2));
        unpack(&archive, &dir.join("engine"), &LIBRARIES.map(|l| l.0), &|_| {}).unwrap();
        for (name, sum) in LIBRARIES {
            assert!(load_checked(&dir.join("engine").join(name), sum).is_some(), "{name}");
        }
        let mut b = [0u16; 400];
        let other = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::w!("onnxruntime.dll")) }.unwrap();
        let n = unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(Some(other), &mut b) } as usize;
        let at = String::from_utf16_lossy(&b[..n]);
        assert!(at.contains("deckhand-engine-"), "{at}");
    }

    fn sound(parts: &[(f32, f32)]) -> Vec<f32> {
        let mut seed = 1u32;
        parts.iter().flat_map(|(secs, loud)| {
            (0..(secs * RATE as f32) as usize).map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed as f32 / 2147483648.0 - 1.0) * loud
            }).collect::<Vec<_>>()
        }).collect()
    }

    fn stretches(s: &[f32]) -> Vec<f32> {
        let mut e = Ear::new();
        let mut v: Vec<f32> = s.chunks_exact(FRAME).filter_map(|f| e.hear(f)).map(|s| s.len() as f32 / RATE as f32).collect();
        v.extend(e.end().map(|s| s.len() as f32 / RATE as f32));
        v
    }

    #[test]
    fn finds_speech_between_silences() {
        let v = stretches(&sound(&[(1.0, 0.001), (1.5, 0.2), (1.2, 0.001), (0.8, 0.2), (1.2, 0.001)]));
        assert_eq!(v.len(), 2, "{v:?}");
        assert!((1.5..2.9).contains(&v[0]) && (0.8..2.2).contains(&v[1]), "{v:?}");
    }

    #[test]
    fn a_steady_noise_is_not_speech() {
        // A fan that is on from the start may count once, and then never again.
        assert!(stretches(&sound(&[(20.0, 0.03)])).len() <= 1);
        let v = stretches(&sound(&[(6.0, 0.02), (1.5, 0.2), (1.5, 0.02)]));
        assert!((1.5..2.9).contains(v.last().unwrap()), "{v:?}");
    }

    #[test]
    fn a_long_talk_is_cut_and_loses_nothing() {
        let s = sound(&[(0.5, 0.001), (40.0, 0.2), (1.0, 0.001)]);
        let v = stretches(&s);
        assert!(v.len() >= 3, "{v:?}");
        assert!(v.iter().all(|s| *s <= 18.1) && v.iter().sum::<f32>() > 40.0, "{v:?}");
    }
}
