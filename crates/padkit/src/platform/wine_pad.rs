//! The virtual pad for Wine games: a Unix socket that `wine/sdl2-shim.c`,
//! loaded inside Wine in place of SDL2, connects to. Unlike the
//! IOHIDUserDevice pad it needs no entitlement, so it works with SIP on, but
//! only Wine games see it.

use padkit_core::PadState;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

/// In SDL_GameControllerButton order: bit n is button n.
const BUTTONS: [&str; 15] = [
    "ButtonA", "ButtonB", "ButtonX", "ButtonY", "ButtonBack", "ButtonGuide", "ButtonStart", "LeftThumbButton",
    "RightThumbButton", "LeftShoulder", "RightShoulder", "DPadUp", "DPadDown", "DPadLeft", "DPadRight",
];

/// "PKP1", buttons u16, zero u16, then LX LY RX RY LT RT as i16 (Y down
/// positive; a trigger rests at -32768).
fn encode(s: &PadState) -> [u8; 20] {
    let mut m = [0u8; 20];
    m[..4].copy_from_slice(b"PKP1");
    let bits = BUTTONS.iter().enumerate().filter(|(_, b)| s.has(b)).fold(0u16, |a, (i, _)| a | 1 << i);
    m[4..6].copy_from_slice(&bits.to_le_bytes());
    let stick = |n: &str| (s.axis(n).clamp(-1.0, 1.0) * 32767.0).round() as i16;
    let trigger = |n: &str| (s.axis(n).clamp(0.0, 1.0) * 65535.0 - 32768.0).round() as i16;
    let axes = [
        stick("LeftThumbAxisX"), stick("LeftThumbAxisY"), stick("RightThumbAxisX"), stick("RightThumbAxisY"),
        trigger("LeftTrigger"), trigger("RightTrigger"),
    ];
    for (i, a) in axes.iter().enumerate() {
        m[8 + i * 2..10 + i * 2].copy_from_slice(&a.to_le_bytes());
    }
    m
}

struct Client {
    stream: UnixStream,
    sent: Option<[u8; 20]>,
    inbox: Vec<u8>,
}

pub struct WinePad {
    listener: UnixListener,
    path: PathBuf,
    clients: Vec<Client>,
}

pub fn socket_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or("/tmp".into());
    PathBuf::from(home).join("Library/Application Support/padkit/wine-pad.sock")
}

impl WinePad {
    pub fn new(path: &Path) -> std::io::Result<WinePad> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        // The control channel already made sure no other agent is running.
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path)?;
        listener.set_nonblocking(true)?;
        Ok(WinePad { listener, path: path.into(), clients: vec![] })
    }

    pub fn connected(&self) -> usize {
        self.clients.len()
    }

    /// Sends the state to each Wine that hasn't seen it. Called every tick, so
    /// it never blocks: a client that stops reading is dropped and redials.
    /// Returns whether the number of clients changed.
    pub fn send(&mut self, s: &PadState) -> bool {
        let before = self.clients.len();
        let mut joined = false;
        while let Ok((stream, _)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_ok() {
                self.clients.push(Client { stream, sent: None, inbox: vec![] });
                joined = true;
            }
        }
        let m = encode(s);
        self.clients.retain_mut(|c| {
            if c.sent == Some(m) {
                return true;
            }
            c.sent = Some(m);
            matches!(c.stream.write(&m), Ok(n) if n == m.len())
        });
        joined || self.clients.len() != before
    }

    /// The latest rumble from any Wine: (low, high, ms). Also notices hangups.
    pub fn rumble(&mut self) -> Option<(u16, u16, u32)> {
        let mut last = None;
        self.clients.retain_mut(|c| {
            let mut b = [0u8; 240];
            loop {
                match c.stream.read(&mut b) {
                    Ok(0) => return false,
                    Ok(n) => c.inbox.extend_from_slice(&b[..n]),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(_) => return false,
                }
            }
            while c.inbox.len() >= 12 {
                let m: Vec<u8> = c.inbox.drain(..12).collect();
                if &m[..4] != b"PKR1" {
                    return false;
                }
                last = Some((
                    u16::from_le_bytes([m[4], m[5]]),
                    u16::from_le_bytes([m[6], m[7]]),
                    u32::from_le_bytes([m[8], m[9], m[10], m[11]]),
                ));
            }
            true
        });
        last
    }
}

impl Drop for WinePad {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(buttons: &[&str], axes: &[(&str, f64)]) -> PadState {
        PadState {
            buttons: buttons.iter().map(|b| b.to_string()).collect(),
            axes: axes.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
        }
    }

    #[test]
    fn encodes_the_dpad_and_resting_triggers() {
        let m = encode(&state(&["DPadUp", "DPadRight", "ButtonA"], &[("LeftThumbAxisX", -1.0), ("RightTrigger", 1.0)]));
        assert_eq!(&m[..4], b"PKP1");
        assert_eq!(u16::from_le_bytes([m[4], m[5]]), 1 | 1 << 11 | 1 << 14);
        let axis = |i: usize| i16::from_le_bytes([m[8 + i * 2], m[9 + i * 2]]);
        assert_eq!([axis(0), axis(1), axis(4), axis(5)], [-32767, 0, -32768, 32767]);
    }

    #[test]
    fn sends_changes_and_reads_rumble() {
        let path = std::env::temp_dir().join(format!("padkit-wine-{}.sock", std::process::id()));
        let mut pad = WinePad::new(&path).unwrap();
        let mut wine = UnixStream::connect(&path).unwrap();
        let up = state(&["DPadUp"], &[]);
        assert!(pad.send(&up), "joined");
        assert!(!pad.send(&up), "no change");
        let mut b = [0u8; 20];
        wine.read_exact(&mut b).unwrap();
        assert_eq!(b, encode(&up));
        wine.write_all(b"PKR1\x01\x00\x02\x00\x03\x00\x00\x00").unwrap();
        assert_eq!(pad.rumble(), Some((1, 2, 3)));
        wine.set_nonblocking(true).unwrap();
        assert!(wine.read(&mut b).is_err(), "an unchanged state is sent once");
        drop(wine);
        pad.rumble();
        assert_eq!(pad.connected(), 0);
        drop(pad);
        assert!(!path.exists());
    }
}
