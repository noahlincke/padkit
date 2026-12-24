//! The virtual pad's state, and its encoding as the Mac's virtual Xbox
//! Series X|S Wireless Controller over Bluetooth (045E:0B13). macOS's
//! GameController driver accepts this identity from a virtual device
//! (GCIOMatchVirtual in AppleGameControllerPersonality.kext). Windows uses
//! the state directly (ViGEm's Xbox 360 target).

use crate::action::{PadAxis, PadButton};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadState {
    /// Bit n is PadButton n.
    pub buttons: u32,
    /// LX LY RX RY from -1 to 1, Y down positive, as SDL.
    pub sticks: [f64; 4],
    /// LT RT from 0 to 1.
    pub triggers: [f64; 2],
}

impl PadState {
    pub fn has(&self, b: PadButton) -> bool {
        self.buttons & 1 << b as u32 != 0
    }
    pub fn press(&mut self, b: PadButton) {
        self.buttons |= 1 << b as u32;
    }
    /// Pushes an axis at least this far that way.
    pub fn push(&mut self, a: PadAxis, v: f64) {
        use PadAxis::*;
        let (stick, sign) = match a {
            LT => return self.triggers[0] = self.triggers[0].max(v),
            RT => return self.triggers[1] = self.triggers[1].max(v),
            LLeft => (0, -1.0),
            LRight => (0, 1.0),
            LUp => (1, -1.0),
            LDown => (1, 1.0),
            RLeft => (2, -1.0),
            RRight => (2, 1.0),
            RUp => (3, -1.0),
            RDown => (3, 1.0),
        };
        self.push_stick(stick, v * sign);
    }
    /// The farther of two things pushing one stick axis wins.
    pub fn push_stick(&mut self, i: usize, v: f64) {
        if v.abs() > self.sticks[i].abs() {
            self.sticks[i] = v;
        }
    }
}

pub const VENDOR_ID: u32 = 0x045E;
pub const PRODUCT_ID: u32 = 0x0B13;

/// The HID report descriptor, byte for byte as the controller sends it
/// (dump in xpadneo's docs/descriptors/xbxs.md).
pub const DESCRIPTOR: [u8; 283] = [
    0x05, 0x01, 0x09, 0x05, 0xA1, 0x01, 0x85, 0x01, 0x09, 0x01, 0xA1, 0x00, 0x09, 0x30, 0x09, 0x31, 0x15,
    0x00, 0x27, 0xFF, 0xFF, 0x00, 0x00, 0x95, 0x02, 0x75, 0x10, 0x81, 0x02, 0xC0, 0x09, 0x01, 0xA1, 0x00,
    0x09, 0x32, 0x09, 0x35, 0x15, 0x00, 0x27, 0xFF, 0xFF, 0x00, 0x00, 0x95, 0x02, 0x75, 0x10, 0x81, 0x02,
    0xC0, 0x05, 0x02, 0x09, 0xC5, 0x15, 0x00, 0x26, 0xFF, 0x03, 0x95, 0x01, 0x75, 0x0A, 0x81, 0x02, 0x15,
    0x00, 0x25, 0x00, 0x75, 0x06, 0x95, 0x01, 0x81, 0x03, 0x05, 0x02, 0x09, 0xC4, 0x15, 0x00, 0x26, 0xFF,
    0x03, 0x95, 0x01, 0x75, 0x0A, 0x81, 0x02, 0x15, 0x00, 0x25, 0x00, 0x75, 0x06, 0x95, 0x01, 0x81, 0x03,
    0x05, 0x01, 0x09, 0x39, 0x15, 0x01, 0x25, 0x08, 0x35, 0x00, 0x46, 0x3B, 0x01, 0x66, 0x14, 0x00, 0x75,
    0x04, 0x95, 0x01, 0x81, 0x42, 0x75, 0x04, 0x95, 0x01, 0x15, 0x00, 0x25, 0x00, 0x35, 0x00, 0x45, 0x00,
    0x65, 0x00, 0x81, 0x03, 0x05, 0x09, 0x19, 0x01, 0x29, 0x0F, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95,
    0x0F, 0x81, 0x02, 0x15, 0x00, 0x25, 0x00, 0x75, 0x01, 0x95, 0x01, 0x81, 0x03, 0x05, 0x0C, 0x0A, 0xB2,
    0x00, 0x15, 0x00, 0x25, 0x01, 0x95, 0x01, 0x75, 0x01, 0x81, 0x02, 0x15, 0x00, 0x25, 0x00, 0x75, 0x07,
    0x95, 0x01, 0x81, 0x03, 0x05, 0x0F, 0x09, 0x21, 0x85, 0x03, 0xA1, 0x02, 0x09, 0x97, 0x15, 0x00, 0x25,
    0x01, 0x75, 0x04, 0x95, 0x01, 0x91, 0x02, 0x15, 0x00, 0x25, 0x00, 0x75, 0x04, 0x95, 0x01, 0x91, 0x03,
    0x09, 0x70, 0x15, 0x00, 0x25, 0x64, 0x75, 0x08, 0x95, 0x04, 0x91, 0x02, 0x09, 0x50, 0x66, 0x01, 0x10,
    0x55, 0x0E, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x01, 0x91, 0x02, 0x09, 0xA7, 0x15, 0x00,
    0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x01, 0x91, 0x02, 0x65, 0x00, 0x55, 0x00, 0x09, 0x7C, 0x15, 0x00,
    0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x01, 0x91, 0x02, 0xC0, 0xC0,
];

/// Bits of the 15-button field (payload bytes 13-14).
const BUTTON_BITS: [(PadButton, u16); 11] = [
    (PadButton::A, 0),
    (PadButton::B, 1),
    (PadButton::X, 3),
    (PadButton::Y, 4),
    (PadButton::LB, 6),
    (PadButton::RB, 7),
    (PadButton::View, 10),
    (PadButton::Menu, 11),
    (PadButton::Guide, 12),
    (PadButton::LS, 13),
    (PadButton::RS, 14),
];

/// The D-pad as (x, y), y down.
pub fn dpad(s: &PadState) -> (i32, i32) {
    let x = s.has(PadButton::DRight) as i32 - s.has(PadButton::DLeft) as i32;
    let y = s.has(PadButton::DDown) as i32 - s.has(PadButton::DUp) as i32;
    (x, y)
}

/// Input report 1: ID, LX LY RX RY (u16, 0 = left/up), LT RT (10-bit in
/// u16), hat (1-8 clockwise from up, 0 = none), buttons (u16), share.
pub fn encode(s: &PadState) -> [u8; 17] {
    let mut r = [0u8; 17];
    r[0] = 0x01;
    for (i, v) in s.sticks.iter().enumerate() {
        let u = ((v.clamp(-1.0, 1.0) + 1.0) / 2.0 * 65535.0).round() as u16;
        r[1 + i * 2..3 + i * 2].copy_from_slice(&u.to_le_bytes());
    }
    for (i, v) in s.triggers.iter().enumerate() {
        let u = (v.clamp(0.0, 1.0) * 1023.0).round() as u16;
        r[9 + i * 2..11 + i * 2].copy_from_slice(&u.to_le_bytes());
    }
    r[13] = match dpad(s) {
        (0, -1) => 1,
        (1, -1) => 2,
        (1, 0) => 3,
        (1, 1) => 4,
        (0, 1) => 5,
        (-1, 1) => 6,
        (-1, 0) => 7,
        (-1, -1) => 8,
        _ => 0,
    };
    let mut bits = 0u16;
    for (button, bit) in BUTTON_BITS {
        if s.has(button) {
            bits |= 1 << bit;
        }
    }
    r[14..16].copy_from_slice(&bits.to_le_bytes());
    r[16] = s.has(PadButton::Share) as u8;
    r
}

/// Output report 3 (rumble): enable bits (1 weak, 2 strong, 4 right
/// trigger, 8 left trigger), magnitudes 0-100 (left trigger, right trigger,
/// strong, weak), then sustain in 10 ms. Returns SDL's low/high frequency
/// strengths and a duration.
pub fn rumble(report: &[u8]) -> Option<(u16, u16, u32)> {
    let b = if report.first() == Some(&0x03) { &report[1..] } else { report };
    if b.len() < 6 {
        return None;
    }
    let strong = if b[0] & 0x02 != 0 { b[3] as f64 } else { 0.0 };
    let weak = if b[0] & 0x01 != 0 { b[4] as f64 } else { 0.0 };
    let low = (strong.min(100.0) / 100.0 * 65535.0) as u16;
    let high = (weak.min(100.0) / 100.0 * 65535.0) as u16;
    let ms = if low == 0 && high == 0 { 0 } else { (b[5] as u32 * 10).max(100) };
    Some((low, high, ms))
}
