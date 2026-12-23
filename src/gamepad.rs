//! A virtual Xbox 360 pad for games, through the ViGEmBus driver when it is installed.
//!
//! Over Bluetooth, the full reports DeckHand needs (touchpad, tilt, battery) stop Windows from
//! offering the DualSense to games. Most games look for an Xbox pad anyway, so give them one.

use crate::pad::{btn, PadState};
use serde::Serialize;
use std::sync::atomic::{AtomicU16, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use vigem_client::{Client, TargetId, XButtons, XGamepad, Xbox360Wired};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Driver {
    /// Not looked for yet.
    #[default]
    Unknown,
    Missing,
    /// Games see an Xbox pad.
    Ready,
}

/// None unplugs the virtual pad; a default report leaves it plugged in and at rest.
type Wanted = Option<XGamepad>;

/// Talks to the driver on its own thread, so a stuck driver can't freeze the real pad.
#[derive(Clone)]
pub struct Gamepad {
    wanted: Arc<(Mutex<Wanted>, Condvar)>,
    state: Arc<AtomicU8>,
    rumble: Arc<AtomicU16>,
}

impl Gamepad {
    pub fn start() -> Gamepad {
        let g = Gamepad { wanted: Default::default(), state: Default::default(), rumble: Default::default() };
        let worker = g.clone();
        std::thread::spawn(move || worker.run());
        g
    }

    pub fn driver(&self) -> Driver {
        match self.state.load(Relaxed) {
            1 => Driver::Missing,
            2 => Driver::Ready,
            _ => Driver::Unknown,
        }
    }

    /// The strong and weak motor speeds the game last asked for.
    pub fn rumble(&self) -> (u8, u8) {
        let r = self.rumble.load(Relaxed);
        ((r >> 8) as u8, r as u8)
    }

    pub fn plug(&self, on: bool) {
        let mut w = self.wanted.0.lock().unwrap();
        if on != w.is_some() {
            *w = on.then(XGamepad::default);
            self.wanted.1.notify_one();
        }
    }

    /// Does nothing while unplugged.
    pub fn send(&self, s: Option<&PadState>) {
        let mut w = self.wanted.0.lock().unwrap();
        let next = s.map(report).unwrap_or_default();
        if w.is_some_and(|now| now != next) {
            *w = Some(next);
            self.wanted.1.notify_one();
        }
    }

    fn run(&self) {
        loop {
            {
                // The driver is looked for even before a pad connects, so Settings can say if it's there.
                let _ = Client::connect().map(|c| self.serve(c)).map_err(|_| self.state.store(1, Relaxed));
            }
            self.rumble.store(0, Relaxed);
            std::thread::sleep(Duration::from_secs(3));
        }
    }

    /// Runs until the driver goes away.
    fn serve(&self, client: Client) {
        self.state.store(2, Relaxed);
        loop {
            let guard = self.wanted.0.lock().unwrap();
            let guard = self.wanted.1.wait_while(guard, |w| w.is_none()).unwrap();
            drop(guard);
            if self.plugged(&client).is_err() {
                return;
            }
            self.rumble.store(0, Relaxed);
        }
    }

    /// Keeps one virtual pad plugged in for as long as it is wanted.
    fn plugged(&self, client: &Client) -> Result<(), vigem_client::Error> {
        let mut target = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
        target.plugin()?;
        target.wait_ready()?;
        let rumble = self.rumble.clone();
        target.request_notification()?.spawn_thread(move |_, n| {
            rumble.store(u16::from_be_bytes([n.large_motor, n.small_motor]), Relaxed);
        });
        // A new pad starts with its sticks off centre, and the driver drops a report of a pad at rest
        // because it believes nothing changed. Any other report first makes the resting one count.
        for _ in 0..40 {
            match target.update(&XGamepad { thumb_lx: 1, ..Default::default() }) {
                Err(vigem_client::Error::TargetNotReady) => std::thread::sleep(Duration::from_millis(50)),
                r => {
                    r?;
                    std::thread::sleep(Duration::from_millis(50));
                    break;
                }
            }
        }
        let mut shown = None;
        loop {
            let guard = self.wanted.0.lock().unwrap();
            // Wake now and then to notice a driver that was removed.
            let (guard, _) =
                self.wanted.1.wait_timeout_while(guard, Duration::from_secs(2), |w| *w == shown).unwrap();
            shown = *guard;
            drop(guard);
            match &shown {
                None => return Ok(()),
                Some(r) => match target.update(r) {
                    // Windows can take a moment to finish installing the pad the first time.
                    Err(vigem_client::Error::TargetNotReady) => {
                        shown = None;
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    r => r?,
                },
            }
        }
    }
}

fn report(s: &PadState) -> XGamepad {
    let raw = [
        (btn::CROSS, XButtons::A),
        (btn::CIRCLE, XButtons::B),
        (btn::SQUARE, XButtons::X),
        (btn::TRIANGLE, XButtons::Y),
        (btn::UP, XButtons::UP),
        (btn::DOWN, XButtons::DOWN),
        (btn::LEFT, XButtons::LEFT),
        (btn::RIGHT, XButtons::RIGHT),
        (btn::L1, XButtons::LB),
        (btn::R1, XButtons::RB),
        (btn::L3, XButtons::LTHUMB),
        (btn::R3, XButtons::RTHUMB),
        (btn::OPTIONS, XButtons::START),
        // Games put the map on either of these; an Xbox pad has one button for both.
        (btn::CREATE | btn::PAD, XButtons::BACK),
    ]
    .iter()
    .filter(|(ours, _)| s.buttons & ours != 0)
    .fold(0, |a, (_, xbox)| a | xbox);
    let axis = |v: f32| (v * 32767.0).round() as i16;
    XGamepad {
        buttons: XButtons { raw },
        left_trigger: (s.l2 * 255.0).round() as u8,
        right_trigger: (s.r2 * 255.0).round() as u8,
        thumb_lx: axis(s.lx),
        // Xbox sticks count up as positive.
        thumb_ly: axis(-s.ly),
        thumb_rx: axis(s.rx),
        thumb_ry: axis(-s.ry),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_to_an_xbox_pad() {
        let r = report(&PadState {
            lx: 1.0,
            ly: -1.0,
            ry: 0.5,
            r2: 1.0,
            buttons: btn::CROSS | btn::PAD | btn::OPTIONS | btn::MUTE | btn::R2,
            ..Default::default()
        });
        assert_eq!(r.buttons, XButtons!(A | BACK | START));
        assert_eq!((r.thumb_lx, r.thumb_ly, r.thumb_rx, r.thumb_ry), (32767, 32767, 0, -16384));
        assert_eq!((r.left_trigger, r.right_trigger), (0, 255));
        assert_eq!(report(&PadState::default()), XGamepad::default());
    }

    #[test]
    fn unplugged_ignores_reports() {
        // No worker, so nothing here reaches a real driver.
        let g = Gamepad { wanted: Default::default(), state: Default::default(), rumble: Default::default() };
        let pressed = PadState { buttons: btn::CROSS, ..Default::default() };
        let now = |g: &Gamepad| *g.wanted.0.lock().unwrap();
        g.send(Some(&pressed));
        assert_eq!(now(&g), None);
        g.plug(true);
        g.send(Some(&pressed));
        assert_eq!(now(&g).unwrap().buttons, XButtons!(A));
        g.plug(true);
        assert_eq!(now(&g).unwrap().buttons, XButtons!(A), "plugging in again keeps the state");
        g.send(None);
        assert_eq!(now(&g), Some(XGamepad::default()));
    }
}
