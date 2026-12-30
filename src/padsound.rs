//! The PC's sound in an earpiece that is plugged into the pad. Windows plays there only on a cable, so over
//! Bluetooth DeckHand listens to what the PC is playing, packs it with Opus and sends it to the pad itself.
//!
//! What the pad expects was worked out by others: DS5Dongle, vds, DSZ and SAxense.

use crate::padmic;
use opus_rs::{Application, Bandwidth, OpusEncoder};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{Interface, Owned, HSTRING};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_VOLUME_MUTE};

/// Samples in a second, on each side. An Opus frame of 480 says that it lasts 10 ms, but the pad takes 32/3000
/// of a second to play it. At 48000 everything would sound a semitone too low.
pub const RATE: usize = 45000;
/// Samples in an Opus frame, on each side, and the bytes they are packed into.
const FRAME: usize = 480;
const SIZE: usize = 200;
/// Samples in a report, on each side.
pub const BLOCK: usize = FRAME * 2;
/// How long the pad takes to play them, by its own clock: 64/3000 of a second and 215 millionths more. Its own
/// microphone heard 211.6 more, over three minutes. Sent without them, the reports pile up in the pad. After a good
/// minute it is full and throws a lot away, and then every hold-up is heard. The rest is to be on the safe side: it
/// leaves the pad with 12 ms less in hand after an hour.
const STEP: Duration = Duration::from_nanos(21_337_920);
/// How much the pad keeps in hand. Bluetooth stands still for 70 ms now and then, and for 90 ms twice a minute while
/// Wi-Fi is busy on 2.4 GHz, and then it plays on from this. Measured with its own microphone: at 40, as the PS5 asks
/// for, it breaks off when nothing comes for 60 ms, at 128 for 120 ms, and at 192 it still bridges that. 255 is no
/// better.
const HOLD: u8 = 192;
/// Silent reports sent ahead of the sound, to fill that. If the pad gets too many, it goes back and forth by 240 ms, a
/// crackle that doesn't end. With 8 it did as soon as Bluetooth stood still at a start. With 6 it takes 40 ms more than
/// that, and still bridges 130 ms.
const LEAD: u32 = 6;
/// When reports are so many times their length late, the pad has played all it had.
const GONE: u32 = 8;
/// How long the pad may be silent before Bluetooth is taken to stand still. It reports 500 times a second, and 999
/// of 1000 reports come within 17 ms.
const STILL: Duration = Duration::from_millis(20);
/// So long after a start the pad may not be playing yet. If Bluetooth stands still then, it begins that much later.
const BEGINS: Duration = Duration::from_millis(40);
/// Loud sound comes out of Opus with peaks beyond full strength, where the pad would cut them off. So it is packed at
/// half of it, 6 dB below.
const HALF: f32 = 0.5;
/// How loud the pad's jack is, up to 0x7f. A step is about 1 dB and 100 is meant for full strength. With the 6 dB from
/// above it is 20 dB below: a PC at 100% is not too much for an ear. The rest is done by turning the samples down.
const LOUD: u8 = 0x56;
/// An earpiece may already be in an ear: the sound starts this quiet and grows by this much a report,
/// which takes it from -50 dB to all of it in two seconds.
const FAINT: f32 = 0.003;
const GROW: f32 = 1.064;
/// Below this is silence. After so much of it nothing is sent, which spares the pad's battery.
const SILENT: f32 = 1e-4;
const ENOUGH: usize = RATE * 5;
/// How long a report waits for sound that the PC is late with. The pad plays on meanwhile from what it has in hand,
/// but that has to last for Bluetooth too.
const PATIENCE: Duration = Duration::from_millis(40);

/// Sound is on its way to the pad. Its reports then say whether the microphone is wanted, and nothing else may.
pub static LIVE: AtomicBool = AtomicBool::new(false);
/// DeckHand keeps the PC's speakers muted, so to the user the PC isn't. And someone asked it for real quiet.
pub static HUSHED: AtomicBool = AtomicBool::new(false);
pub static QUIET: AtomicBool = AtomicBool::new(false);
/// How much later it is by the PC's clock than by the pad's, in ns, since the pad came.
static LATE: AtomicI64 = AtomicI64::new(0);
/// When the pad was last heard, and the last time Bluetooth stood still: when that ended, and how long it was.
static HEARD: Mutex<(Option<Instant>, Option<Gap>)> = Mutex::new((None, None));
type Gap = (Instant, Duration);
/// How many are at it, and whether DeckHand is quitting.
static PLAYING: AtomicU32 = AtomicU32::new(0);
static DONE: AtomicBool = AtomicBool::new(false);

// --- what the pad is told ---------------------------------------------------------------------

fn seal(mut r: Vec<u8>) -> Vec<u8> {
    let at = r.len() - 4;
    let mut h = crc32fast::Hasher::new();
    h.update(&[0xa2]);
    h.update(&r[..at]);
    r[at..].copy_from_slice(&h.finalize().to_le_bytes());
    r
}

/// Two frames of sound for what is plugged in. `count` is how many frames went before.
/// There is a place for vibration after the sound. It is left out, or the pad would stop obeying the reports
/// that make it rumble.
fn sound(seq: u8, count: u8, mic: bool, frames: &[[u8; SIZE]; 2]) -> Vec<u8> {
    let mut r = vec![0u8; 547];
    r[..10].copy_from_slice(&[0x39, seq << 4, 0x91, 6, 0x7e | mic as u8, 0x51, 0x1f, 0x62, HOLD, count]);
    // 0x16 is the jack, both sides. 0x13 would be the pad's own speaker.
    r[10..12].copy_from_slice(&[0x80 | 0x40 | 0x16, SIZE as u8]);
    r[12..212].copy_from_slice(&frames[0]);
    r[212..412].copy_from_slice(&frames[1]);
    seal(r)
}

/// Sets how loud the jack is, and turns the pad's own speaker off. The lights, the triggers, the motors and the
/// microphone stay as they are.
fn jack(seq: u8, loud: u8) -> Vec<u8> {
    let mut r = vec![0u8; 78];
    r[..3].copy_from_slice(&[0x31, seq << 4, 0x10]);
    set_jack(&mut r[3..50], loud);
    seal(r)
}

/// The same on a cable, where Windows sends the sound itself. The pad may still be as quiet as it was left over
/// Bluetooth.
pub fn jack_on_usb() -> Vec<u8> {
    let mut r = vec![0u8; 48];
    r[0] = 0x02;
    set_jack(&mut r[1..], LOUD);
    r
}

fn set_jack(c: &mut [u8], loud: u8) {
    // Only these: how loud the jack is, how loud the speaker, where the sound goes, and that nothing is muted.
    c[0] = 0x10 | 0x20 | 0x80;
    c[1] = 0x02;
    c[4] = loud.min(0x7f);
}

/// No more sound. The buttons go on, and the microphone if it is wanted.
fn over(seq: u8, mic: bool) -> Vec<u8> {
    let mut r = vec![0u8; 142];
    r[..5].copy_from_slice(&[0x32, seq << 4, 0x91, 1, 2 | mic as u8]);
    seal(r)
}

// --- whether there is an earpiece -------------------------------------------------------------

/// Whether an earpiece is in to stay. While a plug slides in, the pad says yes and no several times over.
#[derive(Default)]
pub struct Plug {
    last: u8,
    since: Option<Instant>,
    on: bool,
}

impl Plug {
    /// `contacts` is byte 53 of the pad's report: bit 0 for headphones, bit 1 for a microphone with them.
    pub fn look(&mut self, contacts: u8, now: Instant) -> bool {
        let c = contacts & 3;
        if c != self.last || self.since.is_none() {
            // A microphone that comes and goes is no reason to stop.
            if !self.on || (c ^ self.last) & 1 != 0 || self.since.is_none() {
                self.since = Some(now);
            }
            self.last = c;
        }
        let steady = now - self.since.unwrap_or(now);
        if c & 1 == 0 {
            self.on &= steady < Duration::from_millis(40);
        } else {
            self.on |= steady >= Duration::from_millis(800);
        }
        self.on
    }
}

// --- the pad's clock --------------------------------------------------------------------------

/// Follows the pad's clock, which its playing goes by. Were the reports sent by the PC's, they would slowly pile up in
/// the pad until it throws some away, or leave it with less and less in hand.
#[derive(Default)]
pub struct Clock {
    /// When it was first looked at, what it said last, and how far it has gone, in thirds of a microsecond.
    from: Option<Instant>,
    was: u32,
    gone: u64,
    /// The soonest that a report came in this second. They only ever come late.
    since: Option<Instant>,
    best: Option<i64>,
    /// How late it is by that, evened out, how many seconds went into it, and how many in a row didn't fit.
    late: i64,
    seconds: i64,
    odd: u32,
    /// The same, but it goes on when the pad's clock starts again.
    all: i64,
}

impl Clock {
    /// `ticks` is what the pad's clock says in a report that came just now.
    pub fn look(&mut self, ticks: u32, now: Instant) {
        // By the pad's clock: if only DeckHand was busy, the reports were kept for it, and none is missing.
        let gap = Duration::from_nanos(ticks.wrapping_sub(self.was) as u64 * 1000 / 3);
        let mut h = HEARD.lock().unwrap();
        h.0 = Some(now);
        if self.from.is_some() && gap > STILL && gap < Duration::from_secs(1) {
            h.1 = Some((now, gap));
        }
        drop(h);
        self.follow(ticks, now);
        LATE.store(self.all, Relaxed);
    }

    fn follow(&mut self, ticks: u32, now: Instant) {
        let (Some(from), Some(since)) = (self.from, self.since) else {
            *self = Clock { from: Some(now), since: Some(now), was: ticks, all: self.all, ..Clock::default() };
            return;
        };
        self.gone += ticks.wrapping_sub(self.was) as u64;
        self.was = ticks;
        let late = (now - from).as_nanos() as i64 - (self.gone * 1000 / 3) as i64;
        self.best = Some(self.best.map_or(late, |b| b.min(late)));
        if now - since < Duration::from_secs(1) {
            return;
        }
        let best = self.best.take().unwrap_or(late);
        self.since = Some(now);
        if self.seconds == 0 {
            (self.late, self.seconds) = (best, 1);
        } else if (best - self.late).abs() > 5_000_000 {
            self.odd += 1;
            if self.odd == 5 {
                self.from = None;
            }
        } else {
            self.odd = 0;
            self.seconds = (self.seconds + 1).min(16);
            let step = (best - self.late) / self.seconds;
            self.late += step;
            self.all += step;
        }
    }
}

// --- from the PC to the pad -------------------------------------------------------------------

/// Sound that was heard and not sent yet. It comes in lumps and by another clock than the pad's, so a little is
/// kept spare. To keep it so, all of it is played a tiny bit faster or slower, which nobody hears: a thousandth is
/// less than two hundredths of a tone.
pub struct Queue {
    q: VecDeque<[f32; 2]>,
    /// It is being played. If not, it is gathering.
    on: bool,
    /// How far it has got from one sample to the next, and how many samples it moves on for each that it gives.
    at: f64,
    pace: f64,
    /// What is to be left when a block was taken, against sound that comes late.
    spare: usize,
    /// The least that was left lately and just before that, and how many times that was looked at.
    low: [isize; 2],
    looks: u32,
    /// When the first of what it gathers came, and when it last ran dry.
    since: Option<Instant>,
    dry: Option<Instant>,
    /// Samples since something could be heard.
    quiet: usize,
    /// How loud the PC is set, from 0 to 1.
    pub volume: f32,
}

const SPARE: usize = RATE / 100;
const BLEND: usize = 240;
/// What is too much or too little is made up for in so many samples, but never faster than this.
const CATCH_UP: f64 = 5.0 * RATE as f64;
const FASTEST: f64 = 0.003;
/// Samples on each side that one between two others is worked out from, and how finely.
const WING: usize = 16;
const FINE: usize = 256;

/// How much each of the samples around it counts, for every place between two of them: a windowed sinc.
fn weights() -> &'static [[f32; WING * 2]] {
    static W: OnceLock<Vec<[f32; WING * 2]>> = OnceLock::new();
    W.get_or_init(|| {
        (0..=FINE)
            .map(|p| {
                let w: [f64; WING * 2] = std::array::from_fn(|i| {
                    let x = i as f64 - (WING - 1) as f64 - p as f64 / FINE as f64;
                    let (a, b) = (std::f64::consts::PI * x, std::f64::consts::PI * x / WING as f64);
                    let sinc = if x.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                    // Blackman's window.
                    sinc * (0.42 + 0.5 * b.cos() + 0.08 * (2.0 * b).cos())
                });
                let all: f64 = w.iter().sum();
                w.map(|v| (v / all) as f32)
            })
            .collect()
    })
}

impl Queue {
    pub fn new() -> Self {
        Queue { q: VecDeque::new(), on: false, at: 0.0, pace: 1.0, spare: SPARE, low: [isize::MAX; 2], looks: 0, since: None, dry: None, quiet: ENOUGH, volume: 0.0 }
    }

    /// Takes in what was heard, left and right in turn. True if there was more to it than silence.
    pub fn push(&mut self, sound: &[f32], now: Instant) -> bool {
        let mut loud = false;
        for s in sound.chunks_exact(2) {
            let s = [s[0], s[1]].map(|v| if v.is_finite() { v } else { 0.0 });
            loud |= s.iter().any(|v| v.abs() > SILENT);
            self.q.push_back(s);
        }
        self.quiet = if loud { 0 } else { self.quiet.saturating_add(sound.len() / 2) };
        if !self.on && self.since.is_none() {
            if loud {
                self.since = Some(now);
                // Before the first there was silence.
                self.at = 0.0;
                (1..WING).for_each(|_| self.q.push_front([0.0; 2]));
            } else {
                self.q.clear();
            }
        }
        // Nobody takes any.
        let over = self.q.len().saturating_sub(RATE);
        self.q.drain(..over);
        loud
    }

    /// Enough for a start, or all there is of a short sound.
    fn ready(&self, now: Instant) -> bool {
        self.on || self.q.len() >= BLOCK + self.spare + WING * 2 || self.since.is_some_and(|t| now - t > Duration::from_millis(60))
    }

    /// It is being played, and there isn't enough for the next block.
    fn short(&self) -> bool {
        self.on && (self.at + (BLOCK - 1) as f64 * self.pace) as usize + WING * 2 > self.q.len()
    }

    /// The next block, or silence until there is enough for one.
    /// `behind` is how many samples should have been taken by now, but weren't: those are not too many.
    pub fn take(&mut self, out: &mut [f32; BLOCK * 2], now: Instant, behind: usize) {
        out.fill(0.0);
        let start = !self.on;
        if start {
            if !self.ready(now) {
                self.quiet = self.quiet.saturating_add(BLOCK);
                return;
            }
            // If it went on right after it ran dry, it was late: keep more. Else it had come to its end.
            let late = self.dry.is_some_and(|t| now - t < Duration::from_millis(150));
            self.spare = if late { (self.spare + SPARE / 2).min(SPARE * 4) } else { SPARE };
            (self.on, self.pace, self.low, self.looks) = (true, 1.0, [isize::MAX; 2], 0);
        }
        // Far too much after a hold-up. That would take too long to make up for.
        if self.q.len() > BLOCK + self.spare + behind + RATE / 10 {
            self.skip(behind);
        }
        let n = self.play(out);
        let k = n.min(BLEND);
        let mut fade = |i: usize, t: usize| out[i * 2..i * 2 + 2].iter_mut().for_each(|v| *v *= t as f32 / k as f32);
        if start {
            (0..k).for_each(|i| fade(i, i));
        }
        if n < BLOCK {
            (0..k).for_each(|i| fade(n - 1 - i, i));
            self.q.clear();
            (self.on, self.since, self.dry) = (false, None, Some(now));
            self.quiet = self.quiet.saturating_add(BLOCK - n);
            return;
        }
        let left = self.q.len() as isize - (WING * 2 + behind) as isize;
        self.low[0] = self.low[0].min(left);
        let more = self.low[0].min(self.low[1]) - self.spare as isize;
        let to = 1.0 + (more as f64 / CATCH_UP).clamp(-FASTEST, FASTEST);
        self.pace += (to - self.pace) / 16.0;
        // Half a second.
        self.looks += 1;
        if self.looks == 24 {
            (self.low, self.looks) = ([isize::MAX, self.low[0]], 0);
        }
    }

    /// Fills the block at the pace it has now. Gives how many samples there were.
    fn play(&mut self, out: &mut [f32; BLOCK * 2]) -> usize {
        let (w, q) = (weights(), self.q.make_contiguous());
        let (mut at, mut n) = (self.at, 0);
        for o in out.chunks_exact_mut(2) {
            let Some(s) = q.get(at as usize..at as usize + WING * 2) else { break };
            let p = at.fract() * FINE as f64;
            let (a, b, t) = (&w[p as usize], &w[p as usize + 1], p.fract() as f32);
            for ((s, a), b) in s.iter().zip(a).zip(b) {
                let g = a + (b - a) * t;
                o[0] += s[0] * g;
                o[1] += s[1] * g;
            }
            at += self.pace;
            n += 1;
        }
        self.q.drain(..(at as usize).min(self.q.len()));
        self.at = at.fract();
        n
    }

    /// Leaves out what is too old to be played, blended so that it isn't a crack.
    fn skip(&mut self, behind: usize) {
        let q = &mut self.q;
        let n = q.len().saturating_sub(BLOCK + self.spare + WING * 2 + behind);
        let k = BLEND.min(q.len() - n);
        for i in 0..k {
            let (a, b, t) = (q[i], q[n + i], (i as f32 + 0.5) / k as f32);
            q[n + i] = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        }
        q.drain(..n);
    }
}

/// Makes the reports, each at its time.
pub struct Stream {
    opus: OpusEncoder,
    queue: Arc<Mutex<Queue>>,
    /// When the next is due. None while there is nothing to play.
    due: Option<Instant>,
    /// Silent ones still to go ahead, and sent since the jack was last set up.
    lead: u32,
    sent: u32,
    seq: u8,
    count: u8,
    /// How much later the pad's clock made the reports go out so far, in ns, and should have.
    late: i64,
    pub pads_late: i64,
    /// When it started, when the pad was last heard, and when Bluetooth last stood still, the last time also as it was
    /// made up for.
    from: Option<Instant>,
    pub heard: Option<Instant>,
    pub gap: Option<Gap>,
    seen: Option<Gap>,
    /// What is too old is to be left out before the next block.
    behind: bool,
    /// How much of the sound is let through by now.
    pub gain: f32,
    frames: [[u8; SIZE]; 2],
}

impl Stream {
    pub fn new(queue: Arc<Mutex<Queue>>) -> Option<Self> {
        let mut opus = OpusEncoder::new(48000, 2, Application::RestrictedLowDelay).ok()?;
        opus.bitrate_bps = (SIZE * 800) as i32;
        opus.use_cbr = true;
        opus.complexity = 5;
        opus.set_bandwidth(Bandwidth::Fullband);
        Some(Stream { opus, queue, due: None, lead: 0, sent: 0, seq: 0, count: 0, late: 0, pads_late: 0, from: None, heard: None, gap: None, seen: None, behind: false, gain: 0.0, frames: [[0; SIZE]; 2] })
    }

    fn seq(&mut self) -> u8 {
        self.seq = (self.seq + 1) & 0x0f;
        self.seq
    }

    /// If Bluetooth stood still before the pad began to play, or for longer than it could play on, the pad is that much
    /// later from now on. Were the reports sent as before, there would be too many in it for as long as it plays, and it
    /// would play them in the wrong order. True while it stands still at a start: then nothing more may go out.
    fn held_up(&mut self, now: Instant) -> bool {
        if let Some((end, long)) = self.gap.filter(|_| self.gap != self.seen) {
            self.seen = self.gap;
            if let (Some(due), Some(from)) = (self.due, self.from) {
                let after = end.saturating_duration_since(from);
                let later = if after < long + BEGINS { long.min(after) } else { long.saturating_sub(STEP * LEAD) };
                self.due = Some(due + later);
                self.behind |= !later.is_zero();
            }
        }
        let still = self.heard.map_or(Duration::ZERO, |h| now.saturating_duration_since(h));
        // After a second it isn't Bluetooth.
        still > STILL && still < Duration::from_secs(1) && self.lead == 0 && self.from.is_none_or(|f| now < f + BEGINS + still)
    }

    /// The report to send now. Ask again at once until there is none, then after `wait`.
    pub fn next(&mut self, now: Instant, mic: bool) -> Option<Vec<u8>> {
        if self.held_up(now) {
            return None;
        }
        // So late that the pad has played all it had: start over, with what is new.
        if self.due.is_some_and(|d| now > d + STEP * GONE) {
            (self.due, self.from) = (None, None);
            self.queue.lock().unwrap().skip(0);
        }
        let mut out = [0.0; BLOCK * 2];
        {
            let queue = self.queue.clone();
            let mut q = queue.lock().unwrap();
            match self.due {
                None if !q.ready(now) => return None,
                None => {
                    (self.due, self.from, self.behind) = (Some(now), Some(now), false);
                    (self.lead, self.sent, self.late) = (LEAD, 0, self.pads_late);
                }
                Some(_) if q.quiet > ENOUGH => {
                    *q = Queue { volume: q.volume, ..Queue::new() };
                    (self.due, self.from) = (None, None);
                    return None;
                }
                Some(d) if now < d => return None,
                Some(d) if self.lead == 0 && q.short() && now < d + PATIENCE => return None,
                Some(_) => {}
            }
            // Set up before the first sound, and once more a second later in case that got lost. Not over and
            // over: it might cut a rumble short.
            if matches!(self.sent, 0 | 48) {
                self.sent += 1;
                let seq = self.seq();
                return Some(jack(seq, LOUD));
            }
            self.sent += 1;
            if self.lead > 0 {
                self.lead -= 1;
            } else {
                let behind = (self.due.map_or(Duration::ZERO, |d| now - d).as_secs_f32() * RATE as f32) as usize;
                if std::mem::take(&mut self.behind) {
                    q.skip(behind);
                }
                q.take(&mut out, now, behind);
                // A little at a time.
                let more = (self.pads_late - self.late).clamp(-20_000, 20_000);
                self.late += more;
                self.due = self.due.map(|d| d + Duration::from_nanos((STEP.as_nanos() as i64 + more) as u64));
                self.turn_to(q.volume, &mut out);
            }
        }
        for (s, f) in out.chunks_exact(FRAME * 2).zip(&mut self.frames) {
            let _ = self.opus.encode(s, FRAME, f);
        }
        let seq = self.seq();
        let r = sound(seq, self.count, mic, &self.frames);
        self.count = self.count.wrapping_add(2);
        Some(r)
    }

    /// Makes it as loud as the PC is set, quickly down but slowly up.
    fn turn_to(&mut self, volume: f32, out: &mut [f32]) {
        let from = self.gain;
        self.gain = volume.clamp(0.0, 1.0).min(from.max(FAINT) * GROW);
        let n = out.len() as f32;
        for (i, v) in out.iter_mut().enumerate() {
            *v = (*v * (from + (self.gain - from) * i as f32 / n)).clamp(-1.0, 1.0) * HALF;
        }
    }

    /// How long to wait before asking again.
    pub fn wait(&self, now: Instant) -> Duration {
        let (least, most) = (Duration::from_millis(1), Duration::from_millis(10));
        self.due.map_or(most, |d| d.saturating_duration_since(now).clamp(least, most))
    }

    pub fn playing(&self) -> bool {
        self.due.is_some()
    }

    /// The last reports: the jack is silent again, as it is when the pad is switched on. The microphone may have
    /// been closed after the last sound went out, so the pad is told that too.
    pub fn end(&mut self, mic: bool) -> [Vec<u8>; 2] {
        [jack(self.seq(), 0), over(self.seq(), mic)]
    }
}

/// Plays the PC's sound in the pad's earpiece for as long as it is kept. Every new one starts faint.
pub struct Player(Arc<AtomicBool>);

impl Player {
    /// `pad` is a handle of its own, so that neither the sound waits for the buttons nor they for it.
    /// With `note`, the PC's own speakers are quiet meanwhile, and the file says so in case DeckHand is stopped.
    pub fn start(pad: hidapi::HidDevice, note: Option<PathBuf>) -> Player {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        PLAYING.fetch_add(1, Relaxed);
        std::thread::spawn(move || {
            play(&pad, &s, note.as_deref());
            LIVE.store(false, Relaxed);
            PLAYING.fetch_sub(1, Relaxed);
        });
        Player(stop)
    }

    /// Stops it, and waits until the pad has been told and the PC's speakers are as they were.
    pub fn stop(self) {
        drop(self);
        for _ in 0..60 {
            if PLAYING.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// It gave up, because the pad took nothing any more.
    pub fn over(&self) -> bool {
        self.0.load(Relaxed)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

/// Before quitting, and after `padmic::close`: the pad's jack is turned down and the PC's speakers back on.
pub fn close() {
    DONE.store(true, Relaxed);
    for _ in 0..60 {
        if PLAYING.load(Relaxed) == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn play(pad: &hidapi::HidDevice, stop: &AtomicBool, note: Option<&Path>) {
    let queue = Arc::new(Mutex::new(Queue::new()));
    let Some(mut s) = Stream::new(queue.clone()) else { return };
    let over = || stop.load(Relaxed) || DONE.load(Relaxed);
    std::thread::scope(|t| {
        t.spawn(|| listen(&over, &queue, note));
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
        let mut failed = 0;
        while !over() {
            s.pads_late = LATE.load(Relaxed);
            (s.heard, s.gap) = *HEARD.lock().unwrap();
            let r = s.next(Instant::now(), padmic::OPEN.load(Relaxed));
            LIVE.store(s.playing(), Relaxed);
            match r {
                Some(r) if pad.write(&r).is_ok() => failed = 0,
                // The pad is gone.
                Some(_) if failed == 20 => stop.store(true, Relaxed),
                Some(_) => failed += 1,
                None => std::thread::sleep(s.wait(Instant::now())),
            }
        }
        for r in s.end(padmic::OPEN.load(Relaxed)) {
            let _ = pad.write(&r);
        }
        stop.store(true, Relaxed);
    });
}

// --- what the PC is playing -------------------------------------------------------------------

/// Listens to whatever the PC plays, from whichever speakers are chosen.
fn listen(over: &(dyn Fn() -> bool + Sync), queue: &Mutex<Queue>, note: Option<&Path>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    while !over() {
        if unsafe { tap(over, queue, note) }.is_err() {
            // There are none just now.
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

unsafe fn name(d: &IMMDevice) -> windows::core::Result<HSTRING> {
    let p = d.GetId()?;
    let s = p.to_hstring();
    CoTaskMemFree(Some(p.0 as _));
    Ok(s)
}

/// Until the speakers are changed for others, or go.
unsafe fn tap(over: &(dyn Fn() -> bool + Sync), queue: &Mutex<Queue>, note: Option<&Path>) -> windows::core::Result<()> {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let speakers = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
    let id = name(&speakers)?;
    let volume: IAudioEndpointVolume = speakers.Activate(CLSCTX_ALL, None)?;
    let c: IAudioClient = speakers.Activate(CLSCTX_ALL, None)?;
    // Windows converts whatever the speakers are set to, to two channels at the pad's own speed.
    let format = WAVEFORMATEX {
        wFormatTag: 3,
        nChannels: 2,
        nSamplesPerSec: RATE as u32,
        nAvgBytesPerSec: RATE as u32 * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
        | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)?;
    let more: Owned<HANDLE> = Owned::new(CreateEventW(None, false, false, None)?);
    c.SetEventHandle(*more)?;
    let from: IAudioCaptureClient = c.GetService()?;
    let mut hush = match note {
        Some(n) => Some(Quiet { volume: volume.clone(), programs: speakers.Activate(CLSCTX_ALL, None)?, id: id.clone(), note: n.into(), hush: Hush::default() }),
        None => None,
    };
    QUIET.store(false, Relaxed);
    GetAsyncKeyState(VK_VOLUME_MUTE.0 as i32);
    c.Start()?;
    let mut checked = Instant::now();
    while !over() {
        // Nothing comes while nothing plays.
        WaitForSingleObject(*more, 50);
        let mut loud = false;
        while from.GetNextPacketSize()? > 0 {
            let (mut data, mut n, mut how) = (std::ptr::null_mut(), 0, 0);
            from.GetBuffer(&mut data, &mut n, &mut how, None, None)?;
            let silent = how & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            let v = if silent { vec![0.0; n as usize * 2] } else { std::slice::from_raw_parts(data as *const f32, n as usize * 2).to_vec() };
            from.ReleaseBuffer(n)?;
            loud |= queue.lock().unwrap().push(&v, Instant::now());
        }
        let now = Instant::now();
        // At every turn, so that the speakers aren't heard for long when a volume key turns them on.
        let ours = match &mut hush {
            Some(h) => h.look(now, loud)?,
            None => false,
        };
        // What is heard here is as loud as the programs made it. How loud the PC is set comes after that.
        let muted = volume.GetMute()?.as_bool() && !ours || volume.GetMasterVolumeLevelScalar()? <= 0.0;
        queue.lock().unwrap().volume = if muted { 0.0 } else { 10f32.powf(volume.GetMasterVolumeLevel()?.min(0.0) / 20.0) };
        if now - checked > Duration::from_secs(1) {
            checked = now;
            if name(&all.GetDefaultAudioEndpoint(eRender, eConsole)?)? != id {
                break;
            }
        }
    }
    c.Stop()
}

// --- the PC's own speakers --------------------------------------------------------------------

/// Who keeps the PC's speakers quiet.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Who {
    #[default]
    Nobody,
    /// DeckHand, for as long as the earpiece is in.
    Us,
    /// The user. Then the earpiece is quiet too.
    Them,
    /// With this driver the earpiece would hear nothing either, so they are left on.
    Never,
}

/// When to mute the PC's speakers, so that it is as if the earpiece were plugged into the PC. Windows lets
/// others listen before it mutes, but a few old drivers mute first.
#[derive(Default)]
struct Hush {
    who: Who,
    since: Option<Instant>,
    /// When the PC's own mute key was last pressed.
    key: Option<Instant>,
    /// Sound still came after they were muted.
    works: bool,
    /// Something was heard since the programs were last looked at, and how often in a row it wasn't,
    /// although one was playing.
    heard: bool,
    lost: u32,
    asked: Option<Instant>,
}

impl Hush {
    /// Whether to look at the programs again.
    fn due(&mut self, now: Instant) -> bool {
        let due = self.asked.is_none_or(|t| now - t >= Duration::from_millis(250));
        if due {
            self.asked = Some(now);
        }
        due
    }

    /// What to change, if anything. `heard`: sound came since the last look. `playing`: whether a program
    /// makes any, if that was looked at. `key`: the mute key is pressed.
    fn look(&mut self, now: Instant, muted: bool, heard: bool, playing: Option<bool>, key: bool) -> Option<bool> {
        if key {
            self.key = Some(now);
        }
        match self.who {
            Who::Never => None,
            Who::Nobody | Who::Them if muted => {
                self.who = Who::Them;
                None
            }
            // Turned on: it is the earpiece that is meant.
            Who::Nobody | Who::Them => {
                (self.who, self.since, self.key) = (Who::Us, Some(now), None);
                Some(true)
            }
            // The volume keys unmute too, and so may a program. Only the mute key means quiet.
            Who::Us if !muted => {
                if self.key.take().is_some_and(|t| now - t < Duration::from_millis(300)) {
                    self.who = Who::Them;
                }
                Some(true)
            }
            Who::Us => {
                // What was on its way before they were muted proves nothing.
                if self.works || self.since.is_some_and(|t| now - t < Duration::from_millis(250)) {
                    return None;
                }
                self.works = heard && playing != Some(false);
                self.heard |= heard;
                if let Some(playing) = playing {
                    self.lost = if playing && !self.heard { self.lost + 1 } else { 0 };
                    self.heard = false;
                }
                if self.lost < 4 {
                    return None;
                }
                self.who = Who::Never;
                Some(false)
            }
        }
    }
}

/// Mutes speakers, and never leaves them so.
struct Quiet {
    volume: IAudioEndpointVolume,
    programs: IAudioSessionManager2,
    id: HSTRING,
    note: PathBuf,
    hush: Hush,
}

impl Quiet {
    /// Whether it is DeckHand that keeps them muted.
    unsafe fn look(&mut self, now: Instant, heard: bool) -> windows::core::Result<bool> {
        let was = self.hush.who;
        let to = if was == Who::Us && QUIET.swap(false, Relaxed) {
            self.hush.who = Who::Them;
            None
        } else {
            // Four times a second, and only until it is known that sound comes through.
            let playing = (was == Who::Us && !self.hush.works && self.hush.due(now)).then(|| self.playing());
            self.hush.look(now, self.volume.GetMute()?.as_bool(), heard, playing, GetAsyncKeyState(VK_VOLUME_MUTE.0 as i32) != 0)
        };
        let ours = self.hush.who == Who::Us;
        // Without a note, nobody could give them back after a crash.
        if ours && was != Who::Us && std::fs::write(&self.note, self.id.to_string()).is_err() {
            self.hush.who = Who::Never;
            return Ok(false);
        }
        HUSHED.store(ours, Relaxed);
        if let Some(to) = to {
            self.volume.SetMute(to, std::ptr::null())?;
        }
        if !ours && was == Who::Us {
            let _ = std::fs::remove_file(&self.note);
        }
        Ok(ours)
    }

    /// Whether another program makes a sound on these speakers.
    unsafe fn playing(&self) -> bool {
        let Ok(all) = self.programs.GetSessionEnumerator() else { return false };
        (0..all.GetCount().unwrap_or(0)).any(|i| {
            let loud = || {
                let c = all.GetSession(i)?;
                let set: ISimpleAudioVolume = c.cast()?;
                let ours = c.cast::<IAudioSessionControl2>()?.GetProcessId()? == std::process::id();
                let off = set.GetMute()?.as_bool() || set.GetMasterVolume()? < 0.01;
                windows::core::Result::Ok(!ours && !off && c.cast::<IAudioMeterInformation>()?.GetPeakValue()? > 0.001)
            };
            loud().unwrap_or(false)
        })
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        HUSHED.store(false, Relaxed);
        if self.hush.who == Who::Us && unsafe { self.volume.SetMute(false, std::ptr::null()) }.is_ok() {
            let _ = std::fs::remove_file(&self.note);
        }
    }
}

/// When DeckHand starts: unmutes speakers that an earlier run left muted because it was cut short.
pub fn give_back(note: &Path) {
    let Ok(id) = std::fs::read_to_string(note) else { return };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .and_then(|all: IMMDeviceEnumerator| all.GetDevice(&HSTRING::from(id.trim())))
            .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None))
            .and_then(|v| v.SetMute(false, std::ptr::null()));
        // If they aren't connected now, it is tried again next time.
        if r.is_ok() {
            let _ = std::fs::remove_file(note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opus_rs::OpusDecoder;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// As vds works it out, starting from its own constant instead of the 0xa2 in front.
    fn crc(r: &[u8]) -> [u8; 4] {
        let mut c = !0xeada_2d49_u32;
        for b in r {
            c ^= *b as u32;
            for _ in 0..8 {
                c = (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg());
            }
        }
        (!c).to_le_bytes()
    }

    #[test]
    fn a_report_of_sound_is_laid_out_as_the_console_does_it() {
        let mut f = [[0u8; SIZE]; 2];
        (f[0][0], f[1][0], f[1][199]) = (0xf4, 0xf4, 0xab);
        let r = sound(3, 8, true, &f);
        assert_eq!(r.len(), 547);
        // The bytes DSZ took from a PS5, with its own number and count.
        assert_eq!(r[..12], [0x39, 0x30, 0x91, 0x06, 0x7f, 0x51, 0x1f, 0x62, HOLD, 8, 0xd6, 0xc8]);
        assert_eq!((r[12], r[212], r[411]), (0xf4, 0xf4, 0xab));
        assert!(r[412..543].iter().all(|b| *b == 0), "nothing for the motors");
        assert_eq!(r[543..], crc(&r[..543]));
        assert_eq!(sound(0, 0, false, &f)[4], 0x7e, "the buttons go on, the microphone doesn't");
    }

    #[test]
    fn setting_up_the_jack_touches_nothing_else() {
        let r = jack(5, 0x60);
        assert_eq!((r.len(), &r[..3]), (78, &[0x31, 0x50, 0x10][..]));
        let c = &r[3..50];
        assert_eq!((c[0], c[1], c[4], c[5]), (0xb0, 0x02, 0x60, 0));
        assert!(c[2..4].iter().chain(&c[6..]).all(|b| *b == 0));
        assert_eq!(r[74..], crc(&r[..74]));
        assert_eq!(jack(0, 0xff)[7], 0x7f);
        // On a cable the same is said without the envelope.
        let u = jack_on_usb();
        assert_eq!((u.len(), u[0], &u[1..]), (48, 0x02, &jack(0, LOUD)[3..50]));
    }

    #[test]
    fn waits_until_the_plug_is_in_and_stops_at_once() {
        let t = Instant::now();
        let mut p = Plug::default();
        // As measured on a pad: 0, then 1, then 3, with flickers.
        let mut say = |from: u64, to: u64, c: u8| (from..to).step_by(4).map(|m| p.look(c, t + ms(m))).collect::<Vec<_>>();
        for (from, to, c) in [(0, 500, 0), (500, 620, 1), (620, 660, 0), (660, 900, 1), (900, 930, 0), (930, 1300, 3), (1300, 1320, 1), (1320, 2116, 3)] {
            assert!(say(from, to, c).iter().all(|on| !on), "at {from}");
        }
        assert_eq!(say(2120, 2124, 3), [true]);
        // Neither its microphone nor a single bad report stops it.
        assert!(say(2124, 2200, 1).iter().chain(&say(2200, 2300, 3)).all(|on| *on));
        assert!(say(2300, 2308, 0).iter().chain(&say(2308, 3000, 3)).all(|on| *on));
        // Out.
        let out = say(3000, 3100, 0);
        assert_eq!(out.iter().filter(|on| **on).count(), 10);
        assert!(!out[24]);
        // Back in: it has to settle again.
        assert!(say(3100, 3896, 3).iter().all(|on| !on));
        assert_eq!(say(3900, 3904, 3), [true]);
    }

    #[test]
    fn a_pad_that_was_plugged_all_along_has_to_settle_too() {
        let t = Instant::now();
        let mut p = Plug::default();
        assert!(!p.look(3, t) && !p.look(3, t + ms(790)) && p.look(3, t + ms(800)));
    }

    fn tone(from: usize, n: usize, loud: f32) -> Vec<f32> {
        (from..from + n).flat_map(|i| [(i as f64 * 440.0 * std::f64::consts::TAU / RATE as f64).sin() as f32 * loud; 2]).collect()
    }

    /// Plays for `secs` from a source that gives lumps of 10 ms, `fast` times as fast as it should, each held
    /// up by what `late` says. Gives the sound, how much was left each time, and how often it ran dry.
    fn run(secs: usize, fast: f64, late: impl Fn(usize) -> f64) -> (Vec<f32>, Vec<usize>, usize) {
        let t = Instant::now();
        let mut q = Queue::new();
        let (mut all, mut left, mut dry, mut lump) = (Vec::new(), Vec::new(), 0, 0);
        for b in 0..secs * RATE / BLOCK {
            let now = b as f64 * BLOCK as f64 / RATE as f64;
            while (lump + 1) as f64 * 0.01 / fast + late(lump) <= now {
                q.push(&tone(lump * 450, 450, 0.5), t + Duration::from_secs_f64(now));
                lump += 1;
            }
            let was = q.on;
            let mut out = [0.0; BLOCK * 2];
            q.take(&mut out, t + Duration::from_secs_f64(now), 0);
            dry += (was && !q.on) as usize;
            all.extend(out);
            left.push(q.q.len());
        }
        (all, left, dry)
    }

    fn steepest(s: &[f32]) -> f32 {
        s.chunks(2).map(|v| v[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    }

    /// How far the tone is from going on as it should: each sample of a sine follows from the two before it.
    fn bent(s: &[f32]) -> f32 {
        let c = 2.0 * (440.0 * std::f64::consts::TAU / RATE as f64).cos() as f32;
        s.chunks(2).map(|v| v[0]).collect::<Vec<_>>().windows(3).map(|w| (w[2] - c * w[1] + w[0]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn two_clocks_that_differ_neither_pile_up_nor_run_dry() {
        // Real ones differ by less than a tenth of this.
        std::thread::scope(|t| {
            for fast in [1.0, 1.001, 0.999] {
                t.spawn(move || {
                    let (all, left, dry) = run(200, fast, |i| (i * 7 % 13) as f64 * 0.0003);
                    assert_eq!(dry, 0, "{fast}");
                    let most = left[100..].iter().max().unwrap() * 1000 / RATE;
                    assert!(most < 35, "{fast}: {most} ms");
                    // Nothing is left out or said twice. 5 ms of it, however well blended, would make this ten times
                    // as much.
                    let b = bent(&all[RATE * 2..]);
                    assert!(b < 1e-4, "{fast}: {b}");
                });
            }
        });
    }

    #[test]
    fn sound_the_pc_is_late_with_is_waited_for() {
        // Now and then nothing comes for up to 45 ms, and then all of it.
        let t = Instant::now();
        let (mut s, q) = stream();
        s.gain = 1.0;
        let (mut sent, mut lump, mut last, mut most) = (Vec::new(), 0, 0, 0);
        for i in 0..10_000u64 {
            let now = t + ms(i);
            let held_up = i > 1500 && i % 700 < 45;
            while !held_up && (lump + 1) * 10 <= i as usize {
                q.lock().unwrap().push(&tone(lump * 450, 450, 0.5), now);
                lump += 1;
            }
            let r = all_now(&mut s, now);
            if !r.is_empty() {
                most = most.max(i - last);
                last = i;
            }
            sent.extend(r);
        }
        // The pad bridges three times as much.
        assert!(most <= 65, "{most} ms");
        let heard: Vec<f32> = hear(&sent).chunks(2).map(|v| v[0]).collect();
        let heard = &heard[RATE * 2..RATE * 9];
        let ups: Vec<usize> = (1..heard.len()).filter(|i| heard[i - 1] < 0.0 && heard[*i] >= 0.0).collect();
        assert!(ups.windows(2).all(|w| (100..=105).contains(&(w[1] - w[0]))), "{:?}", ups.windows(2).map(|w| w[1] - w[0]).filter(|n| !(100..=105).contains(n)).collect::<Vec<_>>());
    }

    #[test]
    fn a_hold_up_is_caught_up_with() {
        // For a quarter of a second nothing comes, then all of it at once.
        let (all, left, dry) = run(20, 1.0, |i| if (500..525).contains(&i) { (525 - i) as f64 * 0.01 } else { 0.0 });
        assert!((1..=2).contains(&dry), "{dry}");
        assert!(left[260..].iter().all(|l| l * 1000 / RATE < 90), "{:?}", left[260..].iter().max());
        assert!(left[400..].iter().all(|l| l * 1000 / RATE < 40), "{:?}", left[400..].iter().max());
        assert!(steepest(&all) < 0.04, "{}", steepest(&all));
    }

    #[test]
    fn nothing_piles_up_when_nobody_takes_it() {
        let mut q = Queue::new();
        for i in 0..1000 {
            q.push(&tone(i * 450, 450, 0.5), Instant::now());
        }
        assert_eq!(q.q.len(), RATE);
        q.push(&[f32::NAN, f32::INFINITY], Instant::now());
        assert_eq!(q.q[RATE - 1], [0.0, 0.0]);
    }

    fn stream() -> (Stream, Arc<Mutex<Queue>>) {
        let q = Arc::new(Mutex::new(Queue::new()));
        q.lock().unwrap().volume = 1.0;
        (Stream::new(q.clone()).unwrap(), q)
    }

    fn all_now(s: &mut Stream, now: Instant) -> Vec<Vec<u8>> {
        std::iter::from_fn(|| s.next(now, false)).collect()
    }

    /// What is heard of these reports. The jack makes up for what they are packed below full strength.
    fn hear(reports: &[Vec<u8>]) -> Vec<f32> {
        unpack(reports).iter().map(|v| v / HALF).collect()
    }

    fn unpack(reports: &[Vec<u8>]) -> Vec<f32> {
        let mut d = OpusDecoder::new(48000, 2).unwrap();
        let mut all = Vec::new();
        for r in reports.iter().filter(|r| r[0] == 0x39) {
            for f in r[12..412].chunks(SIZE) {
                assert_eq!(f[0], 0xf4, "the kind of frame a PS5 sends");
                let mut b = [0.0; FRAME * 2];
                assert_eq!(d.decode(f, FRAME, &mut b).unwrap(), FRAME);
                all.extend(b);
            }
        }
        all
    }

    fn loudness(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn starts_faint_grows_and_stops_in_silence() {
        let t = Instant::now();
        let (mut s, q) = stream();
        assert!(s.next(t, false).is_none() && !s.playing(), "nothing plays, nothing is sent");
        let mut sent = Vec::new();
        for i in 0..500u64 {
            let now = t + ms(i * 10);
            q.lock().unwrap().push(&tone(i as usize * 450, 450, 0.5), now);
            let r = all_now(&mut s, now);
            if sent.is_empty() && !r.is_empty() {
                assert_eq!((r[0][0], r.len()), (0x31, 2 + LEAD as usize));
                assert!(r[1..].iter().all(|r| r[0] == 0x39));
                assert_eq!(i, 3, "a start is made after 30 to 40 ms");
            }
            sent.extend(r);
        }
        assert!(s.playing());
        // They are numbered in turn, and the frames counted.
        assert!(sent.windows(2).all(|w| w[1][1] == w[0][1].wrapping_add(16)));
        assert!(sent.iter().filter(|r| r[0] == 0x39).enumerate().all(|(i, r)| r[9] == (i * 2) as u8));
        let heard = hear(&sent);
        let second = RATE * 2;
        let part = |from: f32, to: f32| loudness(&heard[(from * second as f32) as usize..(to * second as f32) as usize]);
        assert!(part(0.0, 0.3) < 0.005, "{}", part(0.0, 0.3));
        assert!(part(0.8, 1.0) < 0.05, "{}", part(0.8, 1.0));
        assert!((part(3.0, 4.5) - 0.354).abs() < 0.01, "{}", part(3.0, 4.5));
        let ups = heard[second * 3..second * 4].chunks(2).map(|v| v[0]).collect::<Vec<_>>().windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((439..=441).contains(&ups), "{ups}");
        // Turning the PC down is heard at once.
        q.lock().unwrap().volume = 0.0;
        // Five seconds of silence, and it rests.
        let mut after = 0;
        for i in 500..1200u64 {
            after += all_now(&mut s, t + ms(i * 10)).len();
        }
        assert!(!s.playing() && (225..260).contains(&after), "{after}");
        let [quiet, last] = s.end(false);
        assert_eq!((quiet[0], quiet[7], last.len(), &last[..6]), (0x31, 0, 142, &[0x32, quiet[1].wrapping_add(16), 0x91, 1, 2, 0][..]));
        assert_eq!(s.end(true)[1][4], 3);
        assert_eq!(last[138..], crc(&last[..138]));
    }

    #[test]
    fn keeps_the_pace_when_asked_unevenly() {
        let t = Instant::now();
        let (mut s, q) = stream();
        let (mut n, mut lump) = (0, 0);
        let mut at = 0.0;
        for i in 0..6000 {
            // Between 1 and 15 ms apart, as the buttons come.
            at += 0.001 + (i * 11 % 15) as f64 * 0.001;
            while lump as f64 * 0.01 < at {
                q.lock().unwrap().push(&tone(lump * 450, 450, 0.5), t + Duration::from_secs_f64(at));
                lump += 1;
            }
            n += all_now(&mut s, t + Duration::from_secs_f64(at)).iter().filter(|r| r[0] == 0x39).count();
        }
        let due = at * RATE as f64 / BLOCK as f64 + LEAD as f64;
        assert!((n as f64 - due).abs() < 3.0, "{n} {due}");
        // After a long hold-up it starts over rather than sending all it missed.
        let late = t + Duration::from_secs_f64(at + 0.3);
        q.lock().unwrap().push(&tone(0, 13500, 0.5), late);
        assert_eq!(all_now(&mut s, late).len(), 2 + LEAD as usize);
        // After a short one it makes up for it, so that the pad has as much in hand as before.
        q.lock().unwrap().push(&tone(0, 4500, 0.5), late);
        assert!((2..=3).contains(&all_now(&mut s, late + ms(55)).iter().filter(|r| r[0] == 0x39).count()));
    }

    #[test]
    fn nothing_is_left_out_when_sending_was_held_up() {
        // The sound comes on time, but for up to 120 ms no report can be sent.
        let t = Instant::now();
        let (mut s, q) = stream();
        s.gain = 1.0;
        let mut sent = Vec::new();
        let mut kept = 0;
        for i in 0..800u64 {
            let now = t + ms(i * 10);
            q.lock().unwrap().push(&tone(i as usize * 450, 450, 0.5), now);
            let held_up = i > 100 && i % 100 < i / 100 + 5;
            if !held_up {
                sent.extend(all_now(&mut s, now));
                kept = kept.max(q.lock().unwrap().q.len());
            }
        }
        let n = sent.iter().filter(|r| r[0] == 0x39).count() as f64;
        assert!((n - (7.96 * RATE as f64 / BLOCK as f64 + LEAD as f64)).abs() < 2.0, "{n}");
        assert!(kept * 1000 / RATE < 45, "{} ms", kept * 1000 / RATE);
        // Every turn of the tone is there, and none is broken. In the first second it still finds its pace.
        let heard: Vec<f32> = hear(&sent).chunks(2).map(|v| v[0]).collect();
        let heard = &heard[RATE * 2..RATE * 7];
        let ups: Vec<usize> = (1..heard.len()).filter(|i| heard[i - 1] < 0.0 && heard[*i] >= 0.0).collect();
        assert!(ups.windows(2).all(|w| (99..=106).contains(&(w[1] - w[0]))), "{:?}", ups.windows(2).map(|w| w[1] - w[0]).filter(|n| !(99..=106).contains(n)).collect::<Vec<_>>());
    }

    #[test]
    fn follows_the_pads_clock() {
        // It runs this much slower or faster. Its reports are late by up to 9 ms, and sometimes nothing comes for long.
        for off in [11e-6, 100e-6, -100e-6] {
            let t = Instant::now();
            let mut c = Clock::default();
            let (mut at, mut i) = (0.0, 0u64);
            let mut then = 0;
            while at < 1800.0 {
                let late = (i * 7919 % 1000) as f64 * 9e-6 + if i % 5000 < 6 { 0.06 } else { 0.0 };
                // It starts again on the way, as it does after 2^32.
                let ticks = (at * (1.0 - off) * 3e6) as u64 + 4_000_000_000;
                c.follow(ticks as u32, t + Duration::from_secs_f64(at + late));
                if then == 0 && at > 600.0 {
                    then = c.all;
                }
                at += 0.004;
                i += 1;
            }
            let per_million = (c.all - then) as f64 / 1200.0 / 1000.0;
            assert!((per_million - off * 1e6).abs() < 0.5, "{off}: {per_million}");
        }
    }

    #[test]
    fn a_pad_whose_clock_jumps_is_followed_from_there() {
        let t = Instant::now();
        let mut c = Clock::default();
        for i in 0..60_000u64 {
            let jump = if i > 30_000 { 777_777_777 } else { 0 };
            c.follow((i * 12_000 + jump) as u32, t + ms(i * 4));
        }
        assert!(c.all.abs() < 100_000, "{}", c.all);
    }

    #[test]
    fn sends_at_the_pads_pace() {
        // Far more than real ones differ by: 40 ms in 20 seconds.
        for off in [0.002, -0.002] {
            let t = Instant::now();
            let (mut s, q) = stream();
            let mut n = 0;
            for i in 0..2000u64 {
                let now = t + ms(i * 10);
                q.lock().unwrap().push(&tone(i as usize * 450, 450, 0.5), now);
                s.pads_late = 7_000_000 + (i as f64 * 1e7 * off) as i64;
                n += all_now(&mut s, now).iter().filter(|r| r[0] == 0x39).count();
            }
            let due = 19.97 * (1.0 - off) * RATE as f64 / BLOCK as f64 + LEAD as f64;
            assert!((n as f64 - due).abs() < 1.5, "{off}: {n} {due}");
        }
    }

    #[test]
    fn nothing_piles_up_in_the_pad() {
        // How long the pad takes for a report, by its own clock, as its microphone heard it.
        let plays = 64.0 / 3000.0 * (1.0 + 211.6e-6);
        for off in [0.0, 11e-6, -40e-6] {
            let t = Instant::now();
            let (mut s, q) = stream();
            let (mut n, mut marks) = (0, Vec::new());
            for i in 0..2000u64 {
                let now = t + ms(i * 10);
                q.lock().unwrap().push(&tone(i as usize * 450, 450, 0.5), now);
                s.pads_late = (i as f64 * 1e7 * off) as i64;
                n += all_now(&mut s, now).iter().filter(|r| r[0] == 0x39).count();
                if [4, 1300, 1999].contains(&i) {
                    marks.push((n, s.due.unwrap()));
                }
            }
            // How much longer the reports took than the pad does to play them, in ms.
            let more = |a: usize, b: usize| {
                let (n, t) = (marks[b].0 - marks[a].0, marks[b].1 - marks[a].1);
                (t.as_secs_f64() * (1.0 - off) / plays - n as f64) * plays * 1000.0
            };
            assert!(more(0, 1).abs() < 0.3, "{off}: {} ms", more(0, 1));
            let hour = more(1, 2) * 3600.0 / 6.99;
            assert!((0.0..25.0).contains(&hour), "{off}: {hour} ms less in hand after an hour");
        }
    }

    #[test]
    fn loud_sound_stays_below_full_strength() {
        // Drums, a bang and a buzz, pressed against the limit as loud videos are.
        let t = Instant::now();
        let (mut s, q) = stream();
        s.gain = 1.0;
        let mut x = 1u32;
        let mut noise = || {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            x as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let mut sent = Vec::new();
        for i in 0..400usize {
            let v: Vec<f32> = (i * 450..i * 450 + 450)
                .flat_map(|k| {
                    let at = k as f32 / RATE as f32;
                    let (beat, buzz) = (at % 0.5, (at * 110.0 * std::f32::consts::TAU).sin().signum() * 0.3);
                    let v = (beat * 60.0 * std::f32::consts::TAU).sin() * (-9.0 * beat).exp() * 1.5 + noise() * (-3.0 * (at % 2.0)).exp() + buzz;
                    [(v * 1.6).tanh(); 2]
                })
                .collect();
            q.lock().unwrap().push(&v, t + ms(i as u64 * 10));
            sent.extend(all_now(&mut s, t + ms(i as u64 * 10)));
        }
        let peaks: Vec<f32> = unpack(&sent).chunks(FRAME * 2).map(|f| f.iter().fold(0.0, |m: f32, v| m.max(v.abs()))).collect();
        let over = |much: f32| peaks.iter().filter(|p| **p > much).count();
        // Unpacking stops at 1. At full strength a good part of it would have been too much.
        assert!(over(0.99) == 0 && over(HALF) > peaks.len() / 20, "{} and {} of {}", over(0.99), over(HALF), peaks.len());
    }

    /// Starts a sound while Bluetooth stands still from `from` to `to`, in ms since the start. Gives the most that a
    /// made-up pad has in hand, and the least after a second, in ms. It begins to play with the sixth report.
    fn start_with(from: i64, to: i64) -> (f64, f64) {
        let t = Instant::now() + ms(1000);
        let (mut s, q) = stream();
        let at = |i: i64| t + ms((i + 500) as u64);
        let (mut air, mut began) = (VecDeque::new(), 0);
        let (mut hand, mut most, mut least, mut got, mut on) = (0.0f64, 0.0f64, f64::MAX, 0, false);
        let mut ready = i64::MAX;
        for i in -100..4000i64 {
            if i % 10 == 0 {
                q.lock().unwrap().push(&tone(0, 450, if i < 0 { 0.0 } else { 0.5 }), at(i));
            }
            let start = if ready == i64::MAX { i64::MAX / 2 } else { ready };
            // It starts at 30 ms, when there is enough sound.
            let still = (30 + from..30 + to).contains(&i);
            if !still {
                s.heard = Some(at(i));
                if i == 30 + to {
                    s.gap = Some((at(i), ms((to - from) as u64)));
                }
            }
            for r in all_now(&mut s, at(i)) {
                ready = ready.min(i);
                air.push_back(r[0] == 0x39);
            }
            // One takes 4 ms.
            if !still && i - began >= 4 {
                if let Some(sound) = air.pop_front() {
                    began = i;
                    if sound {
                        (got, hand) = (got + 1, hand + STEP.as_secs_f64() * 1000.0);
                    }
                    on |= got == 6;
                }
            }
            if on {
                hand = (hand - 1.0).max(0.0);
                most = most.max(hand);
                if i > start + 1000 {
                    least = least.min(hand);
                }
            }
        }
        (most, least)
    }

    #[test]
    fn a_start_that_is_held_up_does_not_overfill_the_pad() {
        let (most, least) = start_with(9000, 9001);
        for from in [-10, 0, 5, 20, 35, 60, 500] {
            for long in [25, 40, 60, 90, 130] {
                let (m, l) = start_with(from, from + long);
                assert!(m < most + 22.0, "{long} ms from {from} on: {m} ms in hand, not {most}");
                // What is missing after a hold-up is only what was needed to bridge it.
                assert!(l > least - long as f64 - 5.0, "{long} ms from {from} on: {l} ms left, not {least}");
            }
        }
    }

    #[test]
    fn a_short_sound_is_not_kept_back() {
        let t = Instant::now();
        let (mut s, q) = stream();
        s.gain = 1.0;
        q.lock().unwrap().push(&tone(0, 450, 0.5), t);
        assert!(all_now(&mut s, t + ms(20)).is_empty());
        let r = all_now(&mut s, t + ms(70));
        assert_eq!(r.len(), 2 + LEAD as usize);
        // It is all in the last one.
        let heard = hear(&r);
        let (before, last) = heard.split_at(heard.len() - BLOCK * 2);
        assert!(loudness(before) < 0.001 && loudness(last) > 0.1, "{} {}", loudness(before), loudness(last));
    }

    #[test]
    fn any_sound_makes_whole_frames() {
        let (mut s, q) = stream();
        s.gain = 1.0;
        let t = Instant::now();
        let mut x = 1u32;
        let mut sent = Vec::new();
        for i in 0..300u64 {
            let v: Vec<f32> = (0..900)
                .map(|k| {
                    x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                    let noise = x as f32 / u32::MAX as f32 * 2.0 - 1.0;
                    match i / 60 {
                        0 => noise,
                        1 => noise.signum() * 9.0,
                        2 => if k == 7 { 1.0 } else { 0.0 },
                        3 => [f32::NAN, f32::NEG_INFINITY, noise * 1e-30][k % 3],
                        _ => if k % 2 == 0 { noise } else { 0.0 },
                    }
                })
                .collect();
            q.lock().unwrap().push(&v, t + ms(i * 10));
            sent.extend(all_now(&mut s, t + ms(i * 10)));
        }
        let heard = hear(&sent);
        assert!(heard.len() > RATE * 5 && heard.iter().all(|v| v.is_finite()));
        // At the end only the left side had any.
        let end: Vec<f32> = heard[heard.len() - RATE / 2..].to_vec();
        let side = |k: usize| loudness(&end.iter().skip(k).step_by(2).copied().collect::<Vec<_>>());
        assert!(side(0) > 0.3 && side(1) < 0.05, "{} {}", side(0), side(1));
    }

    /// Listens for three seconds to what this PC plays, and only counts it.
    #[test]
    #[ignore]
    fn listens_to_this_pc() {
        let q = Mutex::new(Queue::new());
        let from = Instant::now();
        let over = || from.elapsed() > ms(3000);
        let mut out = [0.0; BLOCK * 2];
        let (mut blocks, mut dry, mut most) = (0, 0, 0);
        std::thread::scope(|s| {
            s.spawn(|| listen(&over, &q, None));
            let mut due = Instant::now();
            while !over() {
                due += STEP;
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                let mut q = q.lock().unwrap();
                let was = q.on;
                q.take(&mut out, Instant::now(), 0);
                blocks += q.on as usize;
                dry += (was && !q.on) as usize;
                most = most.max(q.q.len());
            }
        });
        println!("{blocks} blocks with sound of 140, ran dry {dry} times, {} ms kept at most, PC set to {}", most * 1000 / RATE, q.lock().unwrap().volume);
        assert!(q.lock().unwrap().volume >= 0.0);
    }

    /// Looks 100 times a second for so long, and does what it says. Gives how the speakers are then.
    fn hush(h: &mut Hush, t: &mut Instant, muted: &mut bool, len: u64, heard: bool, playing: bool) {
        for _ in 0..len / 10 {
            *t += ms(10);
            let playing = h.due(*t).then_some(playing);
            if let Some(m) = h.look(*t, *muted, heard, playing, false) {
                *muted = m;
            }
        }
    }

    #[test]
    fn the_speakers_stay_quiet_while_an_earpiece_is_in() {
        let (mut h, mut t, mut muted) = (Hush::default(), Instant::now(), false);
        // From the start, before anything plays.
        hush(&mut h, &mut t, &mut muted, 20, false, false);
        assert!(muted && h.who == Who::Us);
        // A short sound and then none is no reason to give up, nor is a long silence.
        hush(&mut h, &mut t, &mut muted, 200, true, true);
        hush(&mut h, &mut t, &mut muted, 60_000, false, false);
        assert!(muted && h.who == Who::Us && !h.works);
        hush(&mut h, &mut t, &mut muted, 3000, true, true);
        assert!(h.works);
        // The volume keys turn them on, over and over, and at 100% without changing anything else.
        for _ in 0..30 {
            muted = false;
            hush(&mut h, &mut t, &mut muted, 10, true, true);
            assert!(muted && h.who == Who::Us);
        }
    }

    #[test]
    fn the_mute_key_is_for_the_earpiece() {
        let (mut h, mut t, mut muted) = (Hush::default(), Instant::now(), false);
        hush(&mut h, &mut t, &mut muted, 2000, true, true);
        // It is held for a while. The speakers are on for a moment, and then it is quiet everywhere.
        muted = false;
        for _ in 0..12 {
            t += ms(10);
            muted = h.look(t, muted, true, None, true).unwrap_or(muted);
        }
        assert!(muted && h.who == Who::Them);
        hush(&mut h, &mut t, &mut muted, 5000, true, true);
        assert!(muted && h.who == Who::Them);
        // Again, and the earpiece plays.
        muted = false;
        for _ in 0..12 {
            t += ms(10);
            muted = h.look(t, muted, true, None, true).unwrap_or(muted);
        }
        assert!(muted && h.who == Who::Us);
        // A PC that was muted before stays so until it is turned on.
        let (mut h, mut muted) = (Hush::default(), true);
        hush(&mut h, &mut t, &mut muted, 5000, true, true);
        assert!(muted && h.who == Who::Them);
        muted = false;
        hush(&mut h, &mut t, &mut muted, 50, true, true);
        assert!(muted && h.who == Who::Us);
    }

    #[test]
    fn a_driver_that_mutes_the_earpiece_too_gets_its_speakers_back() {
        let (mut h, mut t, mut muted) = (Hush::default(), Instant::now(), false);
        hush(&mut h, &mut t, &mut muted, 100, true, true);
        assert!(muted);
        // A program plays, and nothing of it comes.
        hush(&mut h, &mut t, &mut muted, 900, false, true);
        assert!(muted, "not at once");
        hush(&mut h, &mut t, &mut muted, 600, false, true);
        assert!(!muted && h.who == Who::Never);
        hush(&mut h, &mut t, &mut muted, 5000, true, true);
        assert!(!muted, "for good");
    }
}
