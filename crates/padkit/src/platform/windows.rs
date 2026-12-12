//! Windows: SendInput for keys and mouse, SetCursorPos for the ring, a
//! ViGEm Xbox 360 pad for the pad rows, and the foreground window's exe
//! for profile matching.

use super::Backend;
use padkit_core::action::{Act, Key, MouseButton, PadButton};
use padkit_core::{AppInfo, Output, PadState, Platform};
use std::collections::BTreeSet;
use std::sync::mpsc;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SetCursorPos,
};

/// The virtual pad: an Xbox 360 pad's second revision, which every game knows
/// and nobody plugs in, so padkit can tell its own pad from a real one.
const OWN_PAD: vigem_client::TargetId = vigem_client::TargetId { vendor: 0x045E, product: 0x028F };

/// Wheel units per scroll pixel: one notch (120) is about 50 pixels.
const WHEEL_PER_PIXEL: f64 = 2.4;

pub fn diagnostics() -> Vec<String> {
    match super::seal::firewall_blocks_this() {
        true => vec![],
        false => {
            vec!["run scripts\\install-windows.ps1 to have Windows Firewall block padkit".into()]
        }
    }
}

/// Where Steam says it is.
pub fn steam_folder() -> Option<std::path::PathBuf> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut buf, mut n) = ([0u16; 512], 1024u32);
    let (key, value) = (wide(r"Software\Valve\Steam"), wide("SteamPath"));
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut n,
        )
    };
    let len = buf.iter().position(|c| *c == 0)?;
    (r == 0 && len > 0).then(|| String::from_utf16_lossy(&buf[..len]).into())
}

/// A dark title bar in the window's own colour.
pub fn dress_window(window: *mut sdl3_sys::everything::SDL_Window) {
    use sdl3_sys::everything::*;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    unsafe {
        let hwnd = SDL_GetPointerProperty(
            SDL_GetWindowProperties(window),
            SDL_PROP_WINDOW_WIN32_HWND_POINTER,
            std::ptr::null_mut(),
        ) as HWND;
        let (dark, colour) = (1u32, 0x000D0C0Bu32); // 0x00BBGGRR
        DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as _, (&raw const dark).cast(), 4);
        DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR as _, (&raw const colour).cast(), 4);
    }
}

pub struct Windows {
    live: bool,
    held: BTreeSet<Act>,
    rest: (f64, f64),
    wheel_rest: (f64, f64),
    pad: Option<VPad>,
    pad_error: Option<String>,
    rumble: Option<mpsc::Receiver<(u8, u8)>>,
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
        if scan & 0xE000 == 0xE000
            || matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0xA3 | 0xA5)
        {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: (scan & 0xFF) as u16,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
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

    fn press(&mut self, a: Act, down: bool) {
        match a {
            Act::Key(k) => {
                let Some(vk) = k.windows() else { return };
                self.send(&[self.key(vk, down)]);
            }
            Act::Mouse(m) => {
                let (d, u, data) = match m {
                    MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                    MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                    MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                    MouseButton::Back => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
                    MouseButton::Forward => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
                };
                self.send(&[Self::mouse(if down { d } else { u }, data, 0, 0)]);
            }
            _ => return,
        }
        if down {
            self.held.insert(a);
        } else {
            self.held.remove(&a);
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
            let mut target = vigem_client::Xbox360Wired::new(client, OWN_PAD);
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
        (PadButton::DUp, B::UP),
        (PadButton::DDown, B::DOWN),
        (PadButton::DLeft, B::LEFT),
        (PadButton::DRight, B::RIGHT),
        (PadButton::Menu, B::START),
        (PadButton::View, B::BACK),
        (PadButton::LS, B::LTHUMB),
        (PadButton::RS, B::RTHUMB),
        (PadButton::LB, B::LB),
        (PadButton::RB, B::RB),
        (PadButton::Guide, B::GUIDE),
        (PadButton::A, B::A),
        (PadButton::B, B::B),
        (PadButton::X, B::X),
        (PadButton::Y, B::Y),
    ];
    let raw = bits.iter().filter(|(b, _)| s.has(*b)).fold(0, |a, (_, bit)| a | bit);
    // XInput's Y is up-positive; the engine's (SDL's) is down-positive.
    let stick = |v: f64| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
    let trig = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    vigem_client::XGamepad {
        buttons: vigem_client::XButtons { raw },
        left_trigger: trig(s.triggers[0]),
        right_trigger: trig(s.triggers[1]),
        thumb_lx: stick(s.sticks[0]),
        thumb_ly: stick(-s.sticks[1]),
        thumb_rx: stick(s.sticks[2]),
        thumb_ry: stick(-s.sticks[3]),
    }
}

impl Backend for Windows {
    fn platform(&self) -> Platform {
        Platform::Windows
    }

    fn perform(&mut self, outs: &[Output]) {
        for o in outs {
            match o {
                Output::Down(a) => self.press(*a, true),
                Output::Up(a) => self.press(*a, false),
                // Every system action is a shortcut here, the on-screen
                // keyboard too, so nothing has to be started.
                Output::System(s) => {
                    let keys = s.keys(Platform::Windows).into_iter().flatten();
                    let keys: Vec<u16> =
                        keys.filter_map(|k| Key::parse(k, Platform::Windows)?.windows()).collect();
                    let mut all: Vec<INPUT> = keys.iter().map(|k| self.key(*k, true)).collect();
                    all.extend(keys.iter().rev().map(|k| self.key(*k, false)));
                    self.send(&all);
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
                Output::Notch(n) => self.send(&[Self::mouse(MOUSEEVENTF_WHEEL, n * 120, 0, 0)]),
                Output::Place { cx, cy, dx, dy } => self.place(*cx, *cy, *dx, *dy),
            }
        }
    }

    fn release_everything(&mut self) {
        let (modifiers, plain): (Vec<Act>, Vec<Act>) = self.held.iter().partition(|a| a.is_modifier());
        for a in plain.into_iter().chain(modifiers) {
            self.press(a, false);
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
        last.map(|(large, small)| {
            ((large as u16) * 257, (small as u16) * 257, if large == 0 && small == 0 { 0 } else { 5000 })
        })
    }

    fn own_pad(&self) -> Option<(u16, u16)> {
        Some((OWN_PAD.vendor, OWN_PAD.product))
    }

    fn needs(&self) -> Vec<String> {
        diagnostics()
    }

    fn status(&self) -> Vec<String> {
        vec![match (&self.pad, &self.pad_error) {
            (Some(_), _) => "virtual pad: Xbox 360 controller (ViGEm)".into(),
            (None, Some(e)) => format!("virtual pad: unavailable: {e}"),
            (None, None) => "virtual pad: off".into(),
        }]
    }
}
