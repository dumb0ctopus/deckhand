//! DualSense over USB or Bluetooth: input parsing and output (rumble, lightbar, triggers).

use serde::Serialize;

pub const SONY: u16 = 0x054c;
pub const DUALSENSE: [u16; 2] = [0x0ce6, 0x0df2];

/// Order matters: the index is the bit in `PadState::buttons`.
pub const BUTTONS: [&str; 19] = [
    "cross", "circle", "square", "triangle", "up", "down", "left", "right", "l1", "r1", "l2", "r2",
    "l3", "r3", "create", "options", "pad", "mute", "ps",
];
pub mod btn {
    pub const CROSS: u32 = 1 << 0;
    pub const CIRCLE: u32 = 1 << 1;
    pub const SQUARE: u32 = 1 << 2;
    pub const TRIANGLE: u32 = 1 << 3;
    pub const UP: u32 = 1 << 4;
    pub const DOWN: u32 = 1 << 5;
    pub const LEFT: u32 = 1 << 6;
    pub const RIGHT: u32 = 1 << 7;
    pub const L1: u32 = 1 << 8;
    pub const R1: u32 = 1 << 9;
    pub const L2: u32 = 1 << 10;
    pub const R2: u32 = 1 << 11;
    pub const L3: u32 = 1 << 12;
    pub const R3: u32 = 1 << 13;
    pub const CREATE: u32 = 1 << 14;
    pub const OPTIONS: u32 = 1 << 15;
    pub const PAD: u32 = 1 << 16;
    pub const MUTE: u32 = 1 << 17;
    pub const PS: u32 = 1 << 18;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Touch {
    pub id: u8,
    pub x: u16,
    pub y: u16,
}

/// One input report. L2/R2 appear only as analogue values; the engine decides when they "click".
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct PadState {
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub l2: f32,
    pub r2: f32,
    pub buttons: u32,
    /// Degrees per second: pitch, yaw, roll.
    pub gyro: [f32; 3],
    /// In g. Lying flat reads about +1 on Y.
    pub accel: [f32; 3],
    pub touch: [Option<Touch>; 2],
    /// None in Bluetooth simple mode, which doesn't carry it.
    pub battery: Option<u8>,
    pub charging: bool,
    /// What its jack touches: bit 0 for headphones, bit 1 for a microphone with them. Bit 2 says that its
    /// microphone is muted, which another program can do.
    pub contacts: u8,
    /// The microphone in use is that of an earpiece.
    pub headset: bool,
    /// What its clock says, in thirds of a microsecond. It starts again after 24 minutes.
    #[serde(skip)]
    pub clock: Option<u32>,
}

fn axis(v: u8) -> f32 {
    ((v as f32 - 128.0) / 127.0).clamp(-1.0, 1.0)
}

fn face_and_dpad(b: u8) -> u32 {
    use btn::*;
    let mut o = match b & 0x0f {
        0 => UP,
        1 => UP | RIGHT,
        2 => RIGHT,
        3 => RIGHT | DOWN,
        4 => DOWN,
        5 => DOWN | LEFT,
        6 => LEFT,
        7 => LEFT | UP,
        _ => 0,
    };
    for (mask, bit) in [(0x10, SQUARE), (0x20, CROSS), (0x40, CIRCLE), (0x80, TRIANGLE)] {
        if b & mask != 0 {
            o |= bit;
        }
    }
    o
}

fn shoulders(b: u8) -> u32 {
    use btn::*;
    [(0x01, L1), (0x02, R1), (0x10, CREATE), (0x20, OPTIONS), (0x40, L3), (0x80, R3)]
        .iter()
        .filter(|(m, _)| b & m != 0)
        .fold(0, |a, (_, bit)| a | bit)
}

fn system(b: u8) -> u32 {
    use btn::*;
    [(0x01, PS), (0x02, PAD), (0x04, MUTE)]
        .iter()
        .filter(|(m, _)| b & m != 0)
        .fold(0, |a, (_, bit)| a | bit)
}

/// What arrives from the pad.
pub enum Report {
    State(PadState),
    Sound(crate::padmic::Packet),
}

fn crc(first: u8, r: &[u8]) -> [u8; 4] {
    let mut h = crc32fast::Hasher::new();
    h.update(&[first]);
    h.update(r);
    h.finalize().to_le_bytes()
}

/// Sound from the pad's microphone, which has the same number and length as a report about its buttons.
fn sound(r: &[u8]) -> Option<crate::padmic::Packet> {
    (r.len() >= 78 && is_sound(r) && crc(0xa1, &r[..74]) == r[74..78]).then(|| (r[2], r[3..74].try_into().unwrap()))
}

fn is_sound(r: &[u8]) -> bool {
    r[0] == 0x31 && r[1] & 0x0f == 2
}

/// `bluetooth` disambiguates report 0x01, which is full on USB and simplified on Bluetooth.
pub fn parse(r: &[u8], bluetooth: bool) -> Option<PadState> {
    let d = match (r.first()?, bluetooth) {
        (0x31, true) if r.len() >= 78 && !is_sound(r) => &r[2..],
        (0x01, false) if r.len() >= 64 => &r[1..],
        (0x01, true) if r.len() >= 10 => {
            // The upper six bits of byte 7 are a counter here, not Mute and friends.
            return Some(PadState {
                lx: axis(r[1]),
                ly: axis(r[2]),
                rx: axis(r[3]),
                ry: axis(r[4]),
                l2: r[8] as f32 / 255.0,
                r2: r[9] as f32 / 255.0,
                buttons: face_and_dpad(r[5]) | shoulders(r[6]) | system(r[7] & 0x03),
                ..Default::default()
            })
        }
        _ => return None,
    };
    let i = |k: usize| i16::from_le_bytes([d[k], d[k + 1]]) as f32;
    let touch = |k: usize| {
        (d[k] & 0x80 == 0).then(|| Touch {
            id: d[k] & 0x7f,
            x: d[k + 1] as u16 | ((d[k + 2] as u16 & 0x0f) << 8),
            y: (d[k + 2] as u16 >> 4) | ((d[k + 3] as u16) << 4),
        })
    };
    let power = d[52] >> 4;
    Some(PadState {
        lx: axis(d[0]),
        ly: axis(d[1]),
        rx: axis(d[2]),
        ry: axis(d[3]),
        l2: d[4] as f32 / 255.0,
        r2: d[5] as f32 / 255.0,
        buttons: face_and_dpad(d[7]) | shoulders(d[8]) | system(d[9]),
        gyro: [i(15) / 16.384, i(17) / 16.384, i(19) / 16.384],
        accel: [i(21) / 8192.0, i(23) / 8192.0, i(25) / 8192.0],
        touch: [touch(32), touch(36)],
        battery: Some(if power == 2 { 100 } else { ((d[52] & 0x0f) * 10 + 5).min(100) }),
        charging: power == 1 || power == 2,
        contacts: d[53],
        headset: d[54] & 0x01 != 0,
        clock: Some(u32::from_le_bytes([d[27], d[28], d[29], d[30]])),
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Trigger {
    #[default]
    Off,
    /// A snap point like a mouse button.
    Click,
    /// Constant light resistance.
    Soft,
}

impl Trigger {
    fn bytes(self) -> [u8; 11] {
        let mut b = [0u8; 11];
        match self {
            Trigger::Off => b[0] = 0x05,
            Trigger::Click => {
                let zones: u16 = (1 << 2) | (1 << 4);
                b[0] = 0x25;
                b[1] = zones as u8;
                b[2] = (zones >> 8) as u8;
                b[3] = 4;
            }
            Trigger::Soft => {
                // Zones 1..=9 active, force 1 (encoded as 0) out of 8.
                let zones: u16 = 0x3fe;
                b[0] = 0x21;
                b[1] = zones as u8;
                b[2] = (zones >> 8) as u8;
            }
        }
        b
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Output {
    pub rgb: [u8; 3],
    pub player_leds: u8,
    pub mute_led: bool,
    pub left: Trigger,
    pub right: Trigger,
    pub rumble: (u8, u8),
}

fn common(o: &Output) -> [u8; 47] {
    let mut c = [0u8; 47];
    c[0] = 0x01 | 0x02 | 0x04 | 0x08;
    c[1] = 0x01 | 0x04 | 0x10;
    c[2] = o.rumble.1;
    c[3] = o.rumble.0;
    c[8] = o.mute_led as u8;
    c[10..21].copy_from_slice(&o.right.bytes());
    c[21..32].copy_from_slice(&o.left.bytes());
    c[43] = o.player_leds;
    c[44..47].copy_from_slice(&o.rgb);
    c
}

/// `first` also cancels the blue pairing animation, without which Bluetooth ignores the lightbar.
pub fn encode(o: &Output, bluetooth: bool, seq: u8, first: bool) -> Vec<u8> {
    let mut c = common(o);
    if first {
        c[38] = 0x02;
        c[41] = 0x02;
    }
    if !bluetooth {
        let mut r = vec![0u8; 48];
        r[0] = 0x02;
        r[1..48].copy_from_slice(&c);
        return r;
    }
    over_bluetooth(&c, seq)
}

fn over_bluetooth(c: &[u8; 47], seq: u8) -> Vec<u8> {
    let mut r = vec![0u8; 78];
    r[0] = 0x31;
    r[1] = seq << 4;
    r[2] = 0x10;
    r[3..50].copy_from_slice(c);
    let sum = crc(0xa2, &r[..74]);
    r[74..78].copy_from_slice(&sum);
    r
}

/// Sets the pad's microphone up: an earpiece's if one with a microphone is plugged in, else its own.
fn microphone(seq: u8) -> Vec<u8> {
    let mut c = [0u8; 47];
    // Only these: how loud, which one, and that it isn't muted. Measured with an earpiece: at 0x40 its hiss
    // is nearly as loud as the voice, which is cut off at the top, and words come out as nonsense.
    c[0] = 0x40 | 0x80;
    c[1] = 0x02;
    c[6] = 0x10;
    over_bluetooth(&c, seq)
}

/// Asks for the microphone's sound, or for no more of it. The buttons keep coming either way.
fn stream(on: bool, seq: u8) -> Vec<u8> {
    let mut r = vec![0u8; 142];
    r[..5].copy_from_slice(&[0x32, seq << 4, 0x91, 0x01, 0x02 | on as u8]);
    let sum = crc(0xa2, &r[..138]);
    r[138..142].copy_from_slice(&sum);
    r
}

/// In `contacts`: the pad is on a cable that carries more than power.
pub const ON_USB: u8 = 8;

pub struct Pad {
    dev: hidapi::HidDevice,
    pub bluetooth: bool,
    pub serial: String,
    /// For another handle to it.
    pub path: std::ffi::CString,
    seq: u8,
    first: bool,
}

impl Pad {
    /// Opens the first DualSense, preferring USB when the same pad is on both.
    pub fn open(api: &mut hidapi::HidApi) -> Option<Pad> {
        api.refresh_devices().ok()?;
        let mut found: Vec<_> = api
            .device_list()
            .filter(|d| {
                d.vendor_id() == SONY
                    && DUALSENSE.contains(&d.product_id())
                    && d.usage_page() == 1
                    && d.usage() == 5
            })
            .collect();
        let is_bt = |d: &hidapi::DeviceInfo| matches!(d.bus_type(), hidapi::BusType::Bluetooth);
        found.sort_by_key(|d| is_bt(d));
        let info = found.first()?;
        let dev = info.open_device(api).ok()?;
        let bluetooth = is_bt(info);
        // Reading the calibration report switches Bluetooth from simple to full reports.
        let mut f = [0u8; 64];
        f[0] = 0x05;
        let _ = dev.get_feature_report(&mut f);
        Some(Pad {
            dev,
            bluetooth,
            serial: info.serial_number().unwrap_or("").to_string(),
            path: info.path().to_owned(),
            seq: 0,
            first: true,
        })
    }

    /// Ok(None) means nothing arrived in time; Err means the pad is gone.
    pub fn read(&self, timeout_ms: i32) -> Result<Option<Report>, ()> {
        let mut b = [0u8; 128];
        match self.dev.read_timeout(&mut b, timeout_ms) {
            Ok(0) => Ok(None),
            Ok(n) => {
                let r = &b[..n];
                Ok(sound(r).filter(|_| self.bluetooth).map(Report::Sound).or_else(|| parse(r, self.bluetooth).map(Report::State)))
            }
            Err(_) => Err(()),
        }
    }

    /// Turns up what is plugged into it. Over Bluetooth, that comes with the sound.
    pub fn turn_up(&self) {
        if !self.bluetooth {
            let _ = self.dev.write(&crate::padsound::jack_on_usb());
        }
    }

    /// Opens or closes the pad's microphone. On a cable, Windows does that. While sound goes to the pad, that
    /// says whether the microphone is wanted.
    pub fn listen(&mut self, on: bool) {
        if on {
            let seq = self.next();
            let _ = self.dev.write(&microphone(seq));
        }
        if !crate::padsound::LIVE.load(std::sync::atomic::Ordering::Relaxed) {
            let seq = self.next();
            let _ = self.dev.write(&stream(on, seq));
        }
    }

    fn next(&mut self) -> u8 {
        self.seq = (self.seq + 1) & 0x0f;
        self.seq
    }

    pub fn write(&mut self, o: &Output) {
        let r = encode(o, self.bluetooth, self.seq, self.first);
        self.seq = (self.seq + 1) & 0x0f;
        if self.dev.write(&r).is_ok() {
            self.first = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_bluetooth_report() {
        let mut r = [0u8; 78];
        r[0] = 0x31;
        let d = &mut r[2..];
        d[0] = 255;
        d[1] = 0;
        d[2] = 128;
        d[3] = 128;
        d[5] = 255;
        d[7] = 0x20 | 1; // cross + up-right
        d[8] = 0x01 | 0x08; // L1, plus the digital R2 bit we ignore
        d[9] = 0x01; // PS
        d[17..19].copy_from_slice(&1638i16.to_le_bytes());
        d[23..25].copy_from_slice(&8192i16.to_le_bytes());
        d[27..31].copy_from_slice(&0x89ab_cdef_u32.to_le_bytes());
        d[32] = 0x05;
        d[33] = 0x34;
        d[34] = 0x21;
        d[35] = 0x10;
        d[36] = 0x80;
        d[52] = 0x06;
        let s = parse(&r, true).unwrap();
        assert_eq!((s.lx, s.ly, s.rx), (1.0, -1.0, 0.0));
        assert_eq!(s.r2, 1.0);
        assert_eq!(s.buttons, btn::CROSS | btn::UP | btn::RIGHT | btn::L1 | btn::PS);
        assert!((s.gyro[1] - 100.0).abs() < 0.1);
        assert_eq!((s.accel[1], s.clock), (1.0, Some(0x89ab_cdef)));
        assert_eq!(s.touch[0], Some(Touch { id: 5, x: 0x134, y: 0x102 }));
        assert_eq!(s.touch[1], None);
        assert_eq!(s.battery, Some(65));
        assert!(!s.charging);
    }

    #[test]
    fn parses_simple_bluetooth_report() {
        let r = [0x01, 0x80, 0x80, 0x80, 0x80, 0x48, 0x02, 0x00, 0xff, 0x00];
        let s = parse(&r, true).unwrap();
        assert_eq!(s.buttons, btn::CIRCLE | btn::R1);
        assert_eq!(s.l2, 1.0);
        assert_eq!(s.battery, None);
        let counting = [0x01, 0x80, 0x80, 0x80, 0x80, 0x08, 0x00, 0xfd, 0x00, 0x00];
        assert_eq!(parse(&counting, true).unwrap().buttons, btn::PS, "the counter is not a button");
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse(&[], true).is_none());
        assert!(parse(&[0x31, 0, 0], true).is_none());
        assert!(parse(&[0x99; 78], false).is_none());
    }

    #[test]
    fn sound_is_not_mistaken_for_buttons() {
        let mut r = [0x55u8; 78];
        r[..3].copy_from_slice(&[0x31, 0x12, 9]);
        let sum = crc(0xa1, &r[..74]);
        r[74..].copy_from_slice(&sum);
        assert_eq!(sound(&r), Some((9, [0x55; 71])));
        assert!(parse(&r, true).is_none());
        // Damaged on the way: neither.
        r[20] ^= 1;
        assert!(sound(&r).is_none() && parse(&r, true).is_none());
        r[1] = 0x11;
        assert!(sound(&r).is_none() && parse(&r, true).is_some());
    }

    #[test]
    fn asks_for_the_microphone() {
        let r = stream(true, 5);
        assert_eq!((r.len(), &r[..6]), (142, &[0x32, 0x50, 0x91, 1, 3, 0][..]));
        assert_eq!(stream(false, 0)[4], 2);
        assert_eq!(crc(0xa2, &r[..138]), r[138..]);
        let m = microphone(0);
        // It leaves the lights, the triggers and the motors as they are.
        assert_eq!((m.len(), &m[3..5], m[9], m[10], m[12]), (78, &[0xc0, 2][..], 0x10, 0, 0));
        assert!(m[13..74].iter().all(|b| *b == 0));
    }

    #[test]
    fn output_layouts() {
        let o = Output { rgb: [1, 2, 3], rumble: (9, 8), right: Trigger::Click, ..Default::default() };
        let usb = encode(&o, false, 0, false);
        assert_eq!((usb.len(), usb[0]), (48, 2));
        assert_eq!(&usb[45..48], &[1, 2, 3]);
        assert_eq!((usb[3], usb[4]), (8, 9));
        assert_eq!(usb[11], 0x25);
        assert_eq!(usb[22], 0x05);
        let bt = encode(&o, true, 3, true);
        assert_eq!((bt.len(), bt[0], bt[1], bt[2]), (78, 0x31, 0x30, 0x10));
        assert_eq!(&bt[47..50], &[1, 2, 3]);
        let mut h = crc32fast::Hasher::new();
        h.update(&[0xa2]);
        h.update(&bt[..74]);
        assert_eq!(&bt[74..], &h.finalize().to_le_bytes());
    }
}
