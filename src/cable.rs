//! The pad's microphone in every other app. Over Bluetooth Windows doesn't know about it, and no program can add a
//! microphone without a driver. VB-CABLE is one: what is played into it comes out as a microphone. It is left alone
//! until the setting is turned on, which `driver` does once it has added it.
//!
//! While the pad is connected it is then Windows' microphone, as a headset would be, and the one from before comes
//! back afterwards. The pad only listens while a program has that microphone open.

use crate::padsound::{Queue, BLOCK};
use crate::voice::{Gain, KIND};
use crate::{config, host, padmic};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use tauri::AppHandle;
use windows::core::{IUnknown, Interface, Result, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;

/// What all its ends are part of, whatever they were renamed to. The ones its maker sells have other names.
const DRIVER: &str = "VB-Audio Virtual Cable";
const RATE: usize = 48000;

/// Another program hears the pad's microphone now.
pub static LIVE: AtomicBool = AtomicBool::new(false);
/// DeckHand is closing.
static DONE: AtomicBool = AtomicBool::new(false);
/// Windows' microphone is the pad's now.
static TAKEN: AtomicBool = AtomicBool::new(false);

struct Cable {
    /// What is played here...
    speakers: IMMDevice,
    /// ...is heard here.
    microphone: IMMDevice,
    /// All that belongs to it.
    ends: Vec<String>,
}

/// Which of these is its ordinary end, by the name of the driver and its own. There may be one for 16 channels too.
fn ordinary(names: &[(String, String)]) -> Option<usize> {
    let ends = names.iter().enumerate().filter(|(_, n)| n.0.contains(DRIVER));
    ends.min_by_key(|(_, n)| n.1.contains("16")).map(|(i, _)| i)
}

unsafe fn id(d: &IMMDevice) -> Result<String> {
    let p = d.GetId()?;
    let s = p.to_hstring().to_string();
    CoTaskMemFree(Some(p.0 as _));
    Ok(s)
}

unsafe fn property(d: &IMMDevice, key: PROPERTYKEY) -> String {
    d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&key)).map(|v| v.to_string()).unwrap_or_default()
}

unsafe fn list(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<IMMDevice> {
    let Ok(l) = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return Vec::new() };
    (0..l.GetCount().unwrap_or(0)).filter_map(|i| l.Item(i).ok()).collect()
}

unsafe fn find(all: &IMMDeviceEnumerator) -> Option<Cable> {
    let mut ends = Vec::new();
    let mut end = |flow| {
        let here = list(all, flow);
        let name = |d, fmtid| property(d, PROPERTYKEY { fmtid: GUID::from_u128(fmtid), pid: 2 });
        let names: Vec<_> =
            here.iter().map(|d| (name(d, 0x026e516e_b814_414b_83cd_856d6fef4822), name(d, 0xa45c254e_df1c_4efd_8020_67d146a850e0))).collect();
        ends.extend(here.iter().zip(&names).filter(|(_, n)| n.0.contains(DRIVER)).filter_map(|(d, _)| id(d).ok()));
        ordinary(&names).map(|i| here[i].clone())
    };
    let (speakers, microphone) = (end(eRender)?, end(eCapture)?);
    Some(Cable { speakers, microphone, ends })
}

impl Cable {
    fn owns(&self, id: &String) -> bool {
        self.ends.contains(id)
    }

    /// Windows plays its own sound into it. Whoever listens would hear all of that, and the one who speaks nothing.
    unsafe fn has_the_sound(&self, all: &IMMDeviceEnumerator) -> bool {
        all.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| id(&d)).is_ok_and(|i| self.owns(&i))
    }
}

// --- Windows' own microphone and speakers -----------------------------------------------------

/// Windows keeps one for each: ordinary sound, music and calls.
const USES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];

/// What Windows used before, for each of those. Kept in a file, or nobody could give it back after a crash.
#[derive(Default, Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Before {
    speakers: Vec<String>,
    microphone: Vec<String>,
    /// When DeckHand added the cable, in seconds since 1970.
    added: u64,
}

static BEFORE: Mutex<Option<Before>> = Mutex::new(None);

fn note() -> std::path::PathBuf {
    config::folder().join("cable.json")
}

fn before() -> Before {
    let read = || std::fs::read(note()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    BEFORE.lock().unwrap().get_or_insert_with(read).clone()
}

/// False if it couldn't be written down.
fn keep(b: Before) -> bool {
    let written = if b == Before::default() {
        !note().exists() || std::fs::remove_file(note()).is_ok()
    } else {
        let _ = std::fs::create_dir_all(config::folder());
        std::fs::write(note(), serde_json::to_vec(&b).unwrap_or_default()).is_ok()
    };
    *BEFORE.lock().unwrap() = Some(b);
    written
}

/// What to give back later. Where the cable is in use already, what was written down earlier still holds.
fn aside(now: Vec<String>, ours: impl Fn(&String) -> bool, earlier: &[String]) -> Vec<String> {
    now.into_iter().enumerate().map(|(i, n)| if ours(&n) { earlier.get(i).cloned().unwrap_or_default() } else { n }).collect()
}

unsafe fn in_use(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<String> {
    USES.iter().map(|r| all.GetDefaultAudioEndpoint(flow, *r).and_then(|d| id(&d)).unwrap_or_default()).collect()
}

/// As Windows' own settings do it. That way isn't written down anywhere, so it may stop working one day; people
/// can still choose for themselves then.
unsafe fn choose(id: &str, role: ERole) -> Result<()> {
    const POLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    let made: IUnknown = CoCreateInstance(&GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9), None, CLSCTX_ALL)?;
    let mut p = std::ptr::null_mut();
    made.query(&POLICY, &mut p).ok()?;
    let policy = IUnknown::from_raw(p);
    // The eleventh of its own, after the three that all of these have.
    let table = *(policy.as_raw() as *const *const *const std::ffi::c_void);
    let set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT = std::mem::transmute(*table.add(13));
    let id = HSTRING::from(id);
    set(policy.as_raw(), PCWSTR(id.as_ptr()), role).ok()
}

/// The one from before if it is still connected, or the best of the others.
unsafe fn other(all: &IMMDeviceEnumerator, c: &Cable, flow: EDataFlow, was: &str) -> Option<IMMDevice> {
    let left: Vec<IMMDevice> = list(all, flow).into_iter().filter(|d| id(d).is_ok_and(|i| !c.owns(&i))).collect();
    let same = left.iter().position(|d| id(d).is_ok_and(|i| i == was));
    // Some that Windows lists as microphones only hear what the speakers play.
    let real = || left.iter().position(|d| flow == eCapture && property(d, KIND).to_uppercase().contains("DFF21BE"));
    same.or_else(real).or((!left.is_empty()).then_some(0)).map(|i| left[i].clone())
}

/// Wherever the cable is still in use. What was chosen by hand since stays.
unsafe fn give_back(all: &IMMDeviceEnumerator, c: &Cable, flow: EDataFlow, was: &[String]) {
    for (i, _) in in_use(all, flow).iter().enumerate().filter(|(_, n)| c.owns(n)) {
        if let Some(d) = other(all, c, flow, was.get(i).map_or("", |s| s)) {
            let _ = id(&d).and_then(|d| choose(&d, USES[i]));
        }
    }
}

unsafe fn take(all: &IMMDeviceEnumerator, c: &Cable) -> Result<()> {
    let mut b = before();
    b.microphone = aside(in_use(all, eCapture), |i| c.owns(i), &b.microphone);
    if keep(b) {
        TAKEN.store(true, Relaxed);
        let ours = id(&c.microphone)?;
        for role in USES {
            choose(&ours, role)?;
        }
    }
    Ok(())
}

/// Windows' microphone for calls, or while that is the pad's, the one it would be otherwise.
pub unsafe fn microphone(all: &IMMDeviceEnumerator) -> Result<IMMDevice> {
    let now = all.GetDefaultAudioEndpoint(eCapture, eCommunications)?;
    let Some(c) = find(all).filter(|c| id(&now).is_ok_and(|i| c.owns(&i))) else { return Ok(now) };
    Ok(other(all, &c, eCapture, before().microphone.get(2).map_or("", |s| s)).unwrap_or(now))
}

/// Before the cable is added: a new device may take the place of the speakers or the microphone.
pub fn remember() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(all) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return };
        keep(Before { speakers: in_use(&all, eRender), microphone: in_use(&all, eCapture), added: 0 });
    }
}

/// It wasn't added after all.
pub fn forget() {
    keep(Before::default());
}

/// It has been added, though it may only be there after a restart.
pub fn added() {
    keep(Before { added: clock(), ..before() });
}

fn clock() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The PC hasn't been restarted since then.
fn waits(added: u64, now: u64, up: u64) -> bool {
    added > 0 && now.saturating_sub(added) < up
}

/// What came with adding it, or was left by a run that was cut short, is put right.
unsafe fn mend(all: &IMMDeviceEnumerator, c: &Cable) {
    static SEEN: Mutex<Option<Instant>> = Mutex::new(None);
    let b = before();
    if b == Before::default() {
        return;
    }
    if !b.speakers.is_empty() {
        give_back(all, c, eRender, &b.speakers);
    }
    let free = !TAKEN.load(Relaxed);
    if free && !b.microphone.is_empty() {
        give_back(all, c, eCapture, &b.microphone);
    }
    // Windows takes its time. After that, whoever chooses it means it.
    let since = *SEEN.lock().unwrap().get_or_insert_with(Instant::now);
    if since.elapsed() > Duration::from_secs(60) {
        let left = Before { microphone: if free { Vec::new() } else { b.microphone.clone() }, ..Default::default() };
        if left != b {
            keep(left);
        }
    }
}

/// Before quitting, and before `padmic::close`: Windows has its own microphone again.
pub fn close() {
    DONE.store(true, Relaxed);
    for _ in 0..300 {
        if !TAKEN.load(Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// "missing", "restart" if the PC has to be restarted first, "speakers" if Windows plays its sound into it,
/// "choose" if Windows uses another microphone, or "ready".
pub fn state() -> &'static str {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: Result<IMMDeviceEnumerator> = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL);
        match all.ok().and_then(|a| find(&a).map(|c| (c.has_the_sound(&a), in_use(&a, eCapture).iter().all(|i| c.owns(i))))) {
            None if waits(before().added, clock(), GetTickCount64() / 1000) => "restart",
            None => "missing",
            Some((true, _)) => "speakers",
            Some((_, false)) => "choose",
            Some(_) => "ready",
        }
    }
}

// --- the sound --------------------------------------------------------------------------------

/// For as long as DeckHand runs.
pub fn run(app: AppHandle) {
    let on = || !DONE.load(Relaxed) && padmic::NEAR.load(Relaxed) && host::shared(&app).config.read().unwrap().pad_mic_for_apps;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    while !DONE.load(Relaxed) {
        // If it doesn't work, Windows' microphone mustn't go back and forth all the time.
        let well = unsafe { look(&on) }.is_ok();
        std::thread::sleep(Duration::from_millis(if well { 1000 } else { 15000 }));
    }
}

unsafe fn look(on: &dyn Fn() -> bool) -> Result<()> {
    if !on() && before() == Before::default() {
        return Ok(());
    }
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let Some(c) = find(&all) else { return Ok(()) };
    mend(&all, &c);
    if !on() {
        return Ok(());
    }
    // If Windows doesn't let it be chosen, people can still choose it in the app.
    let _ = take(&all, &c);
    let r = serve(on, &all, &c);
    if TAKEN.load(Relaxed) {
        let b = before();
        give_back(&all, &c, eCapture, &b.microphone);
        keep(Before { microphone: Vec::new(), ..b });
        TAKEN.store(false, Relaxed);
    }
    r
}

/// Whether a program has this microphone open.
unsafe fn used(programs: &IAudioSessionManager2) -> Result<bool> {
    let all = programs.GetSessionEnumerator()?;
    Ok((0..all.GetCount()?).any(|i| all.GetSession(i).and_then(|c| c.GetState()).is_ok_and(|s| s == AudioSessionStateActive)))
}

/// Until it isn't wanted any more, or the cable goes.
unsafe fn serve(on: &dyn Fn() -> bool, all: &IMMDeviceEnumerator, c: &Cable) -> Result<()> {
    let programs: IAudioSessionManager2 = c.microphone.Activate(CLSCTX_ALL, None)?;
    let mut mended = Instant::now();
    while on() && c.microphone.GetState()? == DEVICE_STATE_ACTIVE {
        if used(&programs)? && !c.has_the_sound(all) {
            let r = feed(on, all, c, &programs);
            LIVE.store(false, Relaxed);
            r?;
        }
        if mended.elapsed() > Duration::from_secs(1) {
            mend(all, c);
            mended = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Ok(())
}

/// Plays the pad's microphone into the cable for as long as a program listens there.
unsafe fn feed(on: &dyn Fn() -> bool, all: &IMMDeviceEnumerator, c: &Cable, programs: &IAudioSessionManager2) -> Result<()> {
    let out: IAudioClient = c.speakers.Activate(CLSCTX_ALL, None)?;
    // Windows converts it to whatever the cable is set to.
    let format = WAVEFORMATEX {
        wFormatTag: 3,
        nChannels: 2,
        nSamplesPerSec: RATE as u32,
        nAvgBytesPerSec: RATE as u32 * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    out.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)?;
    let to: IAudioRenderClient = out.GetService()?;
    let Some(mut voice) = Voice::new() else { return Ok(()) };
    let ear = padmic::Listener::new();
    out.Start()?;
    let (mut last, mut looked) = (Instant::now(), Instant::now());
    let mut block = [0.0; BLOCK * 2];
    while on() {
        if let Some(p) = ear.next(Duration::from_millis(5)) {
            LIVE.store(true, Relaxed);
            voice.hear(p, Instant::now());
        }
        // Windows takes 10 ms at a time, and this thread may be woken late.
        while (out.GetCurrentPadding()? as usize) < BLOCK * 3 / 2 {
            voice.queue.take(&mut block, Instant::now(), 0);
            let b = to.GetBuffer(BLOCK as u32)?;
            std::ptr::copy_nonoverlapping(block.as_ptr(), b as *mut f32, block.len());
            to.ReleaseBuffer(BLOCK as u32, 0)?;
        }
        if looked.elapsed() > Duration::from_millis(250) {
            looked = Instant::now();
            if used(programs)? {
                last = looked;
            }
            // Some close it and open it again at once.
            if last.elapsed() > Duration::from_millis(1500) || c.has_the_sound(all) {
                break;
            }
        }
    }
    out.Stop()
}

/// What the pad sends, as loud as others expect a voice to be, on both sides. It comes by the pad's clock and
/// leaves by the cable's.
struct Voice {
    decoder: padmic::Decoder,
    gain: Gain,
    part: Vec<f32>,
    queue: Queue,
}

impl Voice {
    fn new() -> Option<Self> {
        Some(Voice { decoder: padmic::Decoder::new(RATE)?, gain: Gain::new(), part: Vec::new(), queue: Queue::new() })
    }

    fn hear(&mut self, p: padmic::Packet, now: Instant) {
        self.part.extend(self.decoder.hear(p));
        // The gain counts in steps of 20 ms.
        while self.part.len() >= RATE / 50 {
            let mut f: Vec<f32> = self.part.drain(..RATE / 50).collect();
            self.gain.lift(&mut f);
            let both: Vec<f32> = f.iter().flat_map(|v| [*v, *v]).collect();
            self.queue.push(&both, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opus_rs::{Application, OpusEncoder};
    use std::f32::consts::TAU;

    #[test]
    fn finds_the_ends_of_the_cable() {
        let names = |v: &[(&str, &str)]| v.iter().map(|n| (n.0.to_string(), n.1.to_string())).collect::<Vec<_>>();
        assert_eq!(ordinary(&names(&[("Some Audio", "Speakers"), ("Some Audio", "CABLE Input")])), None);
        assert_eq!(ordinary(&names(&[("Some Audio", "Speakers"), ("VB-Audio Virtual Cable", "CABLE Input")])), Some(1));
        // With a second one for many channels, in either order, and renamed or found twice.
        assert_eq!(ordinary(&names(&[("VB-Audio Virtual Cable", "CABLE In 16 Ch"), ("VB-Audio Virtual Cable", "CABLE Input")])), Some(1));
        assert_eq!(ordinary(&names(&[("2- VB-Audio Virtual Cable", "Mine"), ("2- VB-Audio Virtual Cable", "CABLE In 16 Ch")])), Some(0));
        // Others by the same maker, which someone may have set up for something else.
        assert_eq!(ordinary(&names(&[("VB-Audio Cable A", "CABLE-A Input"), ("VB-Audio Hi-Fi Cable", "Hi-Fi Cable Input")])), None);
    }

    /// A tone as faint as a voice from the pad, half a second in each, in a quiet room, packed the way it does it.
    fn voice(packets: usize) -> Vec<padmic::Packet> {
        let mut e = OpusEncoder::new(48000, 2, Application::RestrictedLowDelay).unwrap();
        e.bitrate_bps = (padmic::SIZE * 800) as i32;
        e.use_cbr = true;
        let mut x = 1u32;
        let mut noise = || {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            (x as f32 / u32::MAX as f32 - 0.5) * 0.0004
        };
        (0..packets)
            .map(|p| {
                let loud = if p % 100 < 50 { 0.01 } else { 0.0 };
                let s: Vec<f32> = (0..960).map(|i| (((p * 480 + i / 2) as f32) * 440.0 * TAU / 48000.0).sin() * loud + noise()).collect();
                let mut b = [0u8; padmic::SIZE];
                assert_eq!(e.encode(&s, 480, &mut b).unwrap(), padmic::SIZE);
                (p as u8, b)
            })
            .collect()
    }

    #[test]
    fn a_faint_voice_comes_out_loud_and_whole() {
        // One in ten comes 30 ms late, with those behind it, and the cable takes a little faster than the pad sends.
        let t = Instant::now();
        let mut v = Voice::new().unwrap();
        let mut packets = voice(1000).into_iter().enumerate().peekable();
        let (mut all, mut dry) = (Vec::new(), 0);
        for b in 0..490 {
            let now = b as f64 * 0.02 * 0.9999;
            while let Some((_, p)) = packets.next_if(|(i, _)| (*i as f64 + if i % 10 < 3 { 3.0 - (i % 10) as f64 } else { 0.0 }) * 0.01 <= now) {
                v.hear(p, t + Duration::from_secs_f64(now));
            }
            let mut out = [0.0; BLOCK * 2];
            v.queue.take(&mut out, t + Duration::from_secs_f64(now), 0);
            // Not at the start, while it finds out how unevenly they come.
            dry += (b > 100 && out[BLOCK * 2 - 2..] == [0.0, 0.0] && out[BLOCK] == 0.0) as usize;
            all.extend(out);
        }
        assert_eq!(dry, 0);
        assert!(all.chunks(2).all(|s| s[0] == s[1]));
        let one: Vec<f32> = all[RATE * 2 * 3..].chunks(2).map(|s| s[0]).collect();
        let db = |f: &[f32]| 20.0 * (f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32).sqrt().log10();
        let (said, quiet): (Vec<&[f32]>, Vec<&[f32]>) = one.chunks_exact(BLOCK).partition(|f| db(f) > -32.0);
        assert!((said.len() as f32 / quiet.len() as f32 - 1.0).abs() < 0.2, "{} {}", said.len(), quiet.len());
        assert!((-26.0..-18.0).contains(&db(&said.concat())), "{}", db(&said.concat()));
        // Nearly all of it is that very tone: no gaps, no clicks, and at the right pitch.
        let pure = |f: &[f32]| {
            let turn = |i: usize| (i as f32 * 440.0 * TAU / RATE as f32).sin_cos();
            let (s, c) = f.iter().enumerate().fold((0.0, 0.0), |(s, c), (i, x)| (s + x * turn(i).0, c + x * turn(i).1));
            (s * s + c * c) * 2.0 / f.len() as f32 / f.iter().map(|x| x * x).sum::<f32>()
        };
        let whole = said.iter().filter(|f| pure(f) > 0.98).count();
        assert!(whole * 100 >= said.len() * 90, "{whole} of {}", said.len());
    }

    #[test]
    fn what_was_there_before_is_what_comes_back() {
        let s = |l: [&str; 3]| l.map(String::from).to_vec();
        let ours = |i: &String| i == "cable";
        // One for calls, another for the rest.
        assert_eq!(aside(s(["desk", "desk", "headset"]), ours, &[]), s(["desk", "desk", "headset"]));
        // After a crash the cable is still in use, but the note from before it is kept.
        assert_eq!(aside(s(["cable", "cable", "cable"]), ours, &s(["desk", "desk", "headset"])), s(["desk", "desk", "headset"]));
        // Someone chose another since for one of them, and nothing is known about the rest.
        assert_eq!(aside(s(["new", "cable", "cable"]), ours, &[]), s(["new", "", ""]));
        // An older note, or one from a newer version, can be read.
        assert_eq!(serde_json::from_str::<Before>(r#"{"added":5,"more":1}"#).unwrap(), Before { added: 5, ..Default::default() });
    }

    #[test]
    fn a_restart_is_asked_for_until_there_was_one() {
        // Added ten minutes ago, on a PC that has been on for an hour, and then for a minute.
        assert!(waits(1_000_000, 1_000_600, 3600) && !waits(1_000_000, 1_000_600, 60));
        assert!(!waits(0, 1_000_600, 3600), "never added");
    }

    /// Run by hand. Chooses what is chosen already, so nothing changes.
    #[test]
    #[ignore]
    fn windows_lets_it_be_chosen() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            for flow in [eRender, eCapture] {
                let now = in_use(&all, flow);
                for (i, role) in now.iter().zip(USES).filter(|(i, _)| !i.is_empty()) {
                    choose(i, role).unwrap();
                }
                assert_eq!(in_use(&all, flow), now);
                println!("{} of 3 in use, {} there", now.iter().filter(|i| !i.is_empty()).count(), list(&all, flow).len());
            }
            let kinds: Vec<_> = list(&all, eCapture).iter().map(|d| property(d, KIND)).collect();
            println!("{kinds:?}");
        }
    }

    /// Run by hand. Opens no microphone: only asks Windows whether another program has one open.
    #[test]
    #[ignore]
    fn sees_who_listens_on_this_pc() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let list = all.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE).unwrap();
            for i in 0..list.GetCount().unwrap() {
                let programs: IAudioSessionManager2 = list.Item(i).unwrap().Activate(CLSCTX_ALL, None).unwrap();
                println!("microphone {i}: in use {:?}", used(&programs));
            }
        }
        println!("the cable: {}", state());
    }
}
