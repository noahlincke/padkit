//! Windows: SendInput for keys and mouse, SetCursorPos for the ring, a
//! ViGEm Xbox 360 pad for the pad rows, and the foreground window's exe
//! for profile matching.

use super::Backend;
use padkit_core::names::{self, Platform};
use padkit_core::{AppInfo, Output, PadState};
use std::collections::BTreeSet;
use std::sync::mpsc;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, POINT, RECT};
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SetCursorPos,
};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;

/// Wheel units per scroll pixel: one notch (120) is about 50 pixels.
const WHEEL_PER_PIXEL: f64 = 2.4;

pub struct Windows {
    live: bool,
    held: BTreeSet<String>,
    rest: (f64, f64),
    wheel_rest: (f64, f64),
    pad: Option<VPad>,
    pad_error: Option<String>,
    rumble: Option<mpsc::Receiver<(u8, u8)>>,
    warned: BTreeSet<String>,
}

struct VPad {
    target: vigem_client::Xbox360Wired<vigem_client::Client>,
    last: Option<vigem_client::XGamepad>,
}

impl Windows {
    pub fn new(live: bool) -> Windows {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            windows_sys::Win32::Media::timeBeginPeriod(1);
        }
        Windows {
            live,
            held: BTreeSet::new(),
            rest: (0.0, 0.0),
            wheel_rest: (0.0, 0.0),
            pad: None,
            pad_error: None,
            rumble: None,
            warned: BTreeSet::new(),
        }
    }

    fn send(&self, inputs: &[INPUT]) {
        if self.live && !inputs.is_empty() {
            unsafe {
                SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
            }
        }
    }

    fn key(&self, vk: u16, down: bool) -> INPUT {
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) };
        let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
        if scan & 0xE000 == 0xE000 || matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0xA3 | 0xA5) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, wScan: (scan & 0xFF) as u16, dwFlags: flags, time: 0, dwExtraInfo: 0 },
            },
        }
    }

    fn mouse(flags: u32, data: i32, dx: i32, dy: i32) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 },
            },
        }
    }

    fn button(&mut self, target: &str, down: bool) {
        if let Some(k) = target.strip_prefix("Key.") {
            match names::win_vk(k) {
                Some(vk) => self.send(&[self.key(vk, down)]),
                None => self.warn(target),
            }
        } else if let Some(m) = target.strip_prefix("Mouse.") {
            let (d, u, data) = match m {
                "Left" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                "Right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                "Middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                "Back" => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
                "Forward" => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
                _ => return self.warn(target),
            };
            self.send(&[Self::mouse(if down { d } else { u }, data, 0, 0)]);
        } else {
            self.warn(target);
        }
        if down {
            self.held.insert(target.into());
        } else {
            self.held.remove(target);
        }
    }

    fn warn(&mut self, what: &str) {
        if self.warned.insert(what.into()) {
            crate::log(&format!("no Windows output for {what}"));
        }
    }

    fn place(&self, cx: f64, cy: f64, dx: f64, dy: f64) {
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd == 0 || IsIconic(hwnd) != 0 {
                return;
            }
            let mut rc: RECT = std::mem::zeroed();
            if GetClientRect(hwnd, &mut rc) == 0 {
                return;
            }
            let mut o = POINT { x: 0, y: 0 };
            ClientToScreen(hwnd, &mut o);
            let (w, h) = ((rc.right - rc.left) as f64, (rc.bottom - rc.top) as f64);
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let x = (o.x as f64 + cx * w + dx * h).round().clamp(o.x as f64, o.x as f64 + w - 1.0);
            let y = (o.y as f64 + cy * h + dy * h).round().clamp(o.y as f64, o.y as f64 + h - 1.0);
            if self.live {
                SetCursorPos(x as i32, y as i32);
            }
        }
    }

    fn connect_pad(&mut self) {
        let attempt = || -> Result<VPad, String> {
            let client = vigem_client::Client::connect().map_err(|e| format!("ViGEmBus: {e:?}"))?;
            let mut target = vigem_client::Xbox360Wired::new(client, vigem_client::TargetId::XBOX360_WIRED);
            target.plugin().map_err(|e| format!("plugin: {e:?}"))?;
            target.wait_ready().map_err(|e| format!("wait_ready: {e:?}"))?;
            Ok(VPad { target, last: None })
        };
        match attempt() {
            Ok(mut p) => {
                // The game's rumble comes back through a notification thread.
                match p.target.request_notification() {
                    Ok(n) => {
                        let (tx, rx) = mpsc::channel();
                        n.spawn_thread(move |_, x| {
                            let _ = tx.send((x.large_motor, x.small_motor));
                        });
                        self.rumble = Some(rx);
                    }
                    Err(e) => crate::log(&format!("virtual pad: no rumble ({e:?})")),
                }
                self.pad = Some(p);
                self.pad_error = None;
                crate::log("virtual pad: Xbox 360 controller plugged in (ViGEm)");
            }
            Err(e) => {
                if self.pad_error.as_deref() != Some(e.as_str()) {
                    crate::log(&format!("virtual pad unavailable: {e}"));
                }
                self.pad_error = Some(e);
            }
        }
    }
}

fn xgamepad(s: &PadState) -> vigem_client::XGamepad {
    use vigem_client::XButtons as B;
    let bits = [
        ("DPadUp", B::UP), ("DPadDown", B::DOWN), ("DPadLeft", B::LEFT), ("DPadRight", B::RIGHT),
        ("ButtonStart", B::START), ("ButtonBack", B::BACK), ("LeftThumbButton", B::LTHUMB),
        ("RightThumbButton", B::RTHUMB), ("LeftShoulder", B::LB), ("RightShoulder", B::RB),
        ("ButtonGuide", B::GUIDE), ("ButtonA", B::A), ("ButtonB", B::B), ("ButtonX", B::X), ("ButtonY", B::Y),
    ];
    let mut raw = 0u16;
    for (name, bit) in bits {
        if s.has(name) {
            raw |= bit;
        }
    }
    // XInput's Y is up-positive; the engine's (SDL's) is down-positive.
    let stick = |v: f64| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
    let trig = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    vigem_client::XGamepad {
        buttons: vigem_client::XButtons { raw },
        left_trigger: trig(s.axis("LeftTrigger")),
        right_trigger: trig(s.axis("RightTrigger")),
        thumb_lx: stick(s.axis("LeftThumbAxisX")),
        thumb_ly: stick(-s.axis("LeftThumbAxisY")),
        thumb_rx: stick(s.axis("RightThumbAxisX")),
        thumb_ry: stick(-s.axis("RightThumbAxisY")),
    }
}

impl Backend for Windows {
    fn platform(&self) -> Platform {
        Platform::Windows
    }

    fn perform(&mut self, outs: &[Output]) {
        for o in outs {
            match o {
                Output::Down(t) => self.button(t, true),
                Output::Up(t) => self.button(t, false),
                Output::Action(a) => {
                    if a == names::KEYBOARD_ACTION {
                        if self.live {
                            let _ = std::process::Command::new("osk.exe").spawn();
                        }
                    } else {
                        self.warn(a);
                    }
                }
                Output::Move(dx, dy) => {
                    let x = dx + self.rest.0;
                    let y = dy + self.rest.1;
                    let (ix, iy) = (x.trunc(), y.trunc());
                    self.rest = (x - ix, y - iy);
                    if ix != 0.0 || iy != 0.0 {
                        self.send(&[Self::mouse(MOUSEEVENTF_MOVE, 0, ix as i32, iy as i32)]);
                    }
                }
                Output::Scroll(dx, dy) => {
                    // Positive dy scrolls up (wheel forward); positive dx left.
                    let v = dy * WHEEL_PER_PIXEL + self.wheel_rest.1;
                    let h = -dx * WHEEL_PER_PIXEL + self.wheel_rest.0;
                    let (iv, ih) = (v.trunc(), h.trunc());
                    self.wheel_rest = (h - ih, v - iv);
                    let mut ev = vec![];
                    if iv != 0.0 {
                        ev.push(Self::mouse(MOUSEEVENTF_WHEEL, iv as i32, 0, 0));
                    }
                    if ih != 0.0 {
                        ev.push(Self::mouse(MOUSEEVENTF_HWHEEL, ih as i32, 0, 0));
                    }
                    self.send(&ev);
                }
                Output::Place { cx, cy, dx, dy } => self.place(*cx, *cy, *dx, *dy),
            }
        }
    }

    fn release_everything(&mut self) {
        let held: Vec<String> = self.held.iter().cloned().collect();
        for t in held.iter().filter(|t| !names::is_modifier(t)).chain(held.iter().filter(|t| names::is_modifier(t))) {
            self.button(t, false);
        }
    }

    fn front_app(&mut self) -> Option<AppInfo> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd == 0 {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 {
                return None;
            }
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h == 0 {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut n = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n) != 0;
            CloseHandle(h);
            if !ok {
                return None;
            }
            let path = String::from_utf16_lossy(&buf[..n as usize]);
            let name = path.rsplit('\\').next().map(String::from);
            Some(AppInfo { windows_path: Some(path), name, ..Default::default() })
        }
    }

    fn set_pad_enabled(&mut self, on: bool) {
        if on && self.pad.is_none() && self.live {
            self.connect_pad();
        } else if !on && self.pad.is_some() {
            if let Some(mut p) = self.pad.take() {
                let _ = p.target.unplug();
            }
            self.rumble = None;
            crate::log("virtual pad unplugged");
        }
    }

    fn pad(&mut self, state: &PadState) {
        let Some(p) = self.pad.as_mut() else { return };
        let g = xgamepad(state);
        if p.last.as_ref() == Some(&g) {
            return;
        }
        if let Err(e) = p.target.update(&g) {
            crate::log(&format!("virtual pad lost: {e:?}"));
            self.pad = None;
            self.rumble = None;
            return;
        }
        p.last = Some(g);
    }

    fn rumble(&mut self) -> Option<(u16, u16, u32)> {
        let rx = self.rumble.as_ref()?;
        let mut last = None;
        while let Ok(v) = rx.try_recv() {
            last = Some(v);
        }
        // Held until the game changes it: a long duration, renewed by the next update.
        last.map(|(large, small)| ((large as u16) * 257, (small as u16) * 257, if large == 0 && small == 0 { 0 } else { 5000 }))
    }

    fn status(&self) -> Vec<String> {
        vec![match (&self.pad, &self.pad_error) {
            (Some(_), _) => "virtual pad: Xbox 360 controller (ViGEm)".into(),
            (None, Some(e)) => format!("virtual pad: unavailable: {e}"),
            (None, None) => "virtual pad: off".into(),
        }]
    }
}
