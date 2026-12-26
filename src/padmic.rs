//! The pad's own microphone. Windows only knows about it on a cable, so over Bluetooth it is read from
//! the pad itself: a hundred small Opus packets a second, in between the reports about its buttons.
//!
//! How to ask for it was worked out by others: DS5Dongle, vds and DSZ.

use crate::voice::{Sound, RATE};
use opus_rs::OpusDecoder;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Bytes of Opus in a packet. Each is 10 ms.
pub const SIZE: usize = 71;
/// A counter, and the sound.
pub type Packet = (u8, [u8; SIZE]);

/// A pad is connected over Bluetooth.
pub static NEAR: AtomicBool = AtomicBool::new(false);
/// A pad is connected, and an earpiece is plugged into it.
pub static EARPIECE: AtomicBool = AtomicBool::new(false);
/// The microphone in use is the earpiece's, not the pad's own.
pub static HEADSET: AtomicBool = AtomicBool::new(false);
/// Voice typing listens to it, and it answers.
pub static LIVE: AtomicBool = AtomicBool::new(false);
/// The pad was asked for its sound.
pub static OPEN: AtomicBool = AtomicBool::new(false);
/// DeckHand is quitting.
static DONE: AtomicBool = AtomicBool::new(false);
/// Where its sound goes, while someone wants it: voice typing, or other apps.
static EARS: Mutex<Vec<(u32, Sender<Packet>)>> = Mutex::new(Vec::new());

/// Someone who wants its sound, for as long as this is kept.
pub struct Listener(u32, Receiver<Packet>);

impl Listener {
    pub fn new() -> Listener {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let (id, (ear, packets)) = (NEXT.fetch_add(1, Relaxed), channel());
        EARS.lock().unwrap().push((id, ear));
        Listener(id, packets)
    }

    /// None if nothing came for so long.
    pub fn next(&self, wait: Duration) -> Option<Packet> {
        self.1.recv_timeout(wait).ok()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        EARS.lock().unwrap().retain(|e| e.0 != self.0);
    }
}

/// Which microphone is heard now: 0 for the PC's, 1 for the pad's own, 2 for an earpiece's in the pad.
pub fn which() -> u8 {
    if LIVE.load(Relaxed) { 1 + HEADSET.load(Relaxed) as u8 } else { 0 }
}

pub fn wanted() -> bool {
    !DONE.load(Relaxed) && !EARS.lock().unwrap().is_empty()
}

/// Before quitting: a pad left listening would go on sending, and other programs take that for buttons.
pub fn close() {
    DONE.store(true, Relaxed);
    for _ in 0..40 {
        if !OPEN.load(Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn heard(p: Packet) {
    for (_, ear) in &*EARS.lock().unwrap() {
        let _ = ear.send(p);
    }
}

/// Passes on what the pad hears until `stop`. False if it doesn't answer, or no longer does.
pub fn record(stop: &AtomicBool, send: &Sound) -> bool {
    // One at a time: the last one, still stopping, would say that the next isn't heard.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let r = pass_on(stop, send, Listener::new());
    LIVE.store(false, Relaxed);
    r
}

fn pass_on(stop: &AtomicBool, send: &Sound, ear: Listener) -> bool {
    let Some(mut d) = Decoder::new(RATE) else { return false };
    let mut last = Instant::now();
    while !stop.load(Relaxed) {
        match ear.next(Duration::from_millis(50)) {
            Some(p) => {
                last = Instant::now();
                LIVE.store(true, Relaxed);
                if send.send(Ok(d.hear(p))).is_err() {
                    return true;
                }
            }
            None if last.elapsed() < Duration::from_millis(1200) => {}
            None => return false,
        }
    }
    true
}

pub struct Decoder {
    opus: OpusDecoder,
    last: Option<u8>,
    /// Samples in a packet.
    step: usize,
}

impl Decoder {
    /// For so many samples a second.
    pub fn new(rate: usize) -> Option<Self> {
        Some(Decoder { opus: OpusDecoder::new(rate as i32, 1).ok()?, last: None, step: rate / 100 })
    }

    pub fn hear(&mut self, (n, data): Packet) -> Vec<f32> {
        // A few that were lost on the way are filled in, so that words keep their length.
        let lost = self.last.map_or(0, |l| n.wrapping_sub(l).wrapping_sub(1));
        self.last = Some(n);
        let mut all = Vec::with_capacity(self.step);
        for data in (0..if lost > 8 { 0 } else { lost }).map(|_| &[][..]).chain([&data[..]]) {
            let mut b = vec![0.0; self.step];
            let _ = self.opus.decode(data, self.step, &mut b);
            all.extend(b);
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opus_rs::{Application, OpusEncoder};

    const STEP: usize = RATE / 100;

    /// A steady tone, packed the way the pad does it.
    fn tone(packets: usize) -> Vec<Packet> {
        let mut e = OpusEncoder::new(48000, 2, Application::RestrictedLowDelay).unwrap();
        e.bitrate_bps = (SIZE * 800) as i32;
        e.use_cbr = true;
        (0..packets)
            .map(|p| {
                let s: Vec<f32> = (0..960).map(|i| (((p * 480 + i / 2) as f32) * 440.0 * std::f32::consts::TAU / 48000.0).sin() * 0.5).collect();
                let mut b = [0u8; SIZE];
                assert_eq!(e.encode(&s, 480, &mut b).unwrap(), SIZE);
                (p as u8, b)
            })
            .collect()
    }

    fn pitch_and_loudness(s: &[f32]) -> (f32, f32) {
        let ups = s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        (ups as f32 * RATE as f32 / s.len() as f32, (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt())
    }

    #[test]
    fn hears_what_was_packed() {
        let mut d = Decoder::new(RATE).unwrap();
        let s: Vec<f32> = tone(300).into_iter().flat_map(|p| d.hear(p)).collect();
        assert_eq!(s.len(), 3 * RATE);
        let (pitch, loud) = pitch_and_loudness(&s[RATE..]);
        assert!((pitch - 440.0).abs() < 3.0 && (loud - 0.354).abs() < 0.03, "{pitch} {loud}");
    }

    #[test]
    fn a_lost_packet_leaves_no_hole_and_rubbish_does_no_harm() {
        let mut d = Decoder::new(RATE).unwrap();
        let s: Vec<f32> = tone(300).into_iter().filter(|p| p.0 % 50 != 7).flat_map(|p| d.hear(p)).collect();
        assert_eq!(s.len(), 3 * RATE);
        // A new start isn't a loss.
        assert_eq!(d.hear((200, [0; SIZE])).len(), STEP);
        for i in 0..=255 {
            let v = d.hear((i, std::array::from_fn(|k| (k as u8).wrapping_mul(97) ^ i.wrapping_mul(31))));
            assert!(v.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn gives_up_on_a_pad_that_does_not_answer() {
        let (send, sound) = channel();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let r = s.spawn(|| record(&stop, &send));
            while !wanted() {
                std::thread::yield_now();
            }
            tone(5).into_iter().for_each(heard);
            // Quitting waits for the pad to be told, but not for ever.
            OPEN.store(true, Relaxed);
            let pad = s.spawn(|| {
                while wanted() {
                    std::thread::yield_now();
                }
                std::thread::sleep(Duration::from_millis(30));
                OPEN.store(false, Relaxed);
            });
            close();
            assert!(!OPEN.load(Relaxed));
            pad.join().unwrap();
            OPEN.store(true, Relaxed);
            let from = Instant::now();
            close();
            assert!(from.elapsed() < Duration::from_secs(2));
            OPEN.store(false, Relaxed);
            DONE.store(false, Relaxed);
            assert!(!r.join().unwrap());
        });
        assert!(!wanted() && !LIVE.load(Relaxed));
        // Two can listen at once, and one that stops doesn't take it from the other.
        let (a, b) = (Listener::new(), Listener::new());
        heard((7, [0; SIZE]));
        assert!(a.next(Duration::ZERO).is_some_and(|p| p.0 == 7) && b.next(Duration::ZERO).is_some());
        drop(a);
        heard((8, [0; SIZE]));
        assert!(wanted() && b.next(Duration::ZERO).is_some_and(|p| p.0 == 8) && b.next(Duration::ZERO).is_none());
        drop(b);
        assert!(!wanted());
        assert_eq!(sound.try_iter().map(|s| s.unwrap().len()).sum::<usize>(), 5 * STEP);
    }
}
