//! Reads the controller through SDL3's gamepad API, the same on both
//! platforms: any controller SDL knows, or that controllers/mappings.txt
//! teaches it. For Steam Controllers, SDL's HIDAPI driver for the 2026 controller ("Triton", USB
//! dongle or Bluetooth LE) turns the controller's own mouse/keyboard
//! emulation off while open.

use padkit_core::{InputFrame, Touch};
use sdl3_sys::everything::*;
use std::ffi::CStr;
use std::ptr;

/// SDL buttons by layout name. SDL names the grips itself: R4 = right
/// paddle 1, L4 = left paddle 1, R5 = right paddle 2, L5 = left paddle 2.
/// Its mapping puts the left pad's click on TOUCHPAD and the right pad's
/// on MISC2.
const BUTTONS: [(&str, SDL_GamepadButton); 22] = [
    ("A", SDL_GAMEPAD_BUTTON_SOUTH),
    ("B", SDL_GAMEPAD_BUTTON_EAST),
    ("X", SDL_GAMEPAD_BUTTON_WEST),
    ("Y", SDL_GAMEPAD_BUTTON_NORTH),
    ("LB", SDL_GAMEPAD_BUTTON_LEFT_SHOULDER),
    ("RB", SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER),
    ("View", SDL_GAMEPAD_BUTTON_BACK),
    ("Menu", SDL_GAMEPAD_BUTTON_START),
    ("LS", SDL_GAMEPAD_BUTTON_LEFT_STICK),
    ("RS", SDL_GAMEPAD_BUTTON_RIGHT_STICK),
    ("Steam", SDL_GAMEPAD_BUTTON_GUIDE),
    ("QAM", SDL_GAMEPAD_BUTTON_MISC1),
    ("R4", SDL_GAMEPAD_BUTTON_RIGHT_PADDLE1),
    ("L4", SDL_GAMEPAD_BUTTON_LEFT_PADDLE1),
    ("R5", SDL_GAMEPAD_BUTTON_RIGHT_PADDLE2),
    ("L5", SDL_GAMEPAD_BUTTON_LEFT_PADDLE2),
    ("DUp", SDL_GAMEPAD_BUTTON_DPAD_UP),
    ("DDown", SDL_GAMEPAD_BUTTON_DPAD_DOWN),
    ("DLeft", SDL_GAMEPAD_BUTTON_DPAD_LEFT),
    ("DRight", SDL_GAMEPAD_BUTTON_DPAD_RIGHT),
    ("LPadClick", SDL_GAMEPAD_BUTTON_TOUCHPAD),
    ("RPadClick", SDL_GAMEPAD_BUTTON_MISC2),
];

const AXES: [(&str, SDL_GamepadAxis); 6] = [
    ("LX", SDL_GAMEPAD_AXIS_LEFTX),
    ("LY", SDL_GAMEPAD_AXIS_LEFTY),
    ("RX", SDL_GAMEPAD_AXIS_RIGHTX),
    ("RY", SDL_GAMEPAD_AXIS_RIGHTY),
    ("LT", SDL_GAMEPAD_AXIS_LEFT_TRIGGER),
    ("RT", SDL_GAMEPAD_AXIS_RIGHT_TRIGGER),
];

/// SDL mappings people have added for controllers SDL doesn't know.
const MAPPINGS: &str = include_str!("../../../controllers/mappings.txt");

fn mappings() -> impl Iterator<Item = &'static str> {
    MAPPINGS.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// Where a controller's touchpad goes: 0 is padkit's left pad, 1 its right.
/// A lone touchpad (DualSense, DualShock 4) is the right one, the pointer.
fn pad_slot(touchpad: i32, count: i32) -> usize {
    if count == 1 { 1 } else { touchpad as usize }
}

pub enum Change {
    Connected(String),
    Disconnected,
}

pub struct Input {
    gamepad: *mut SDL_Gamepad,
    ready: bool,
    /// Gamepad events seen; the accelerometer streams, so this keeps rising
    /// while reports reach this process.
    pub events: u64,
}

fn cstr(p: *const std::ffi::c_char) -> String {
    if p.is_null() {
        return "?".into();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

const VALVE: u16 = 0x28de;

/// Every joystick SDL can see, for `padkit devices`. Starts its own SDL, so
/// it works with or without a running agent.
pub fn list_devices() -> Result<String, String> {
    let mut input = Input::new();
    input.start()?;
    let mut out = String::new();
    unsafe {
        // Devices arrive as events during the first pumps.
        for _ in 0..50 {
            SDL_PumpEvents();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut n = 0;
        let ids = SDL_GetJoysticks(&mut n);
        for i in 0..n.max(0) as usize {
            let id = *ids.add(i);
            let kind = if SDL_IsGamepad(id) { "gamepad" } else { "joystick" };
            out += &format!(
                "{:04x}:{:04x}  {kind}  {}  {}\n",
                SDL_GetJoystickVendorForID(id),
                SDL_GetJoystickProductForID(id),
                cstr(SDL_GetJoystickNameForID(id)),
                cstr(SDL_GetJoystickPathForID(id)),
            );
            // What controllers/mappings.txt needs: the mapping, or the GUID to write one for.
            let mapping = SDL_GetGamepadMappingForID(id);
            if mapping.is_null() {
                let mut guid = [0 as std::ffi::c_char; 33];
                SDL_GUIDToString(SDL_GetJoystickGUIDForID(id), guid.as_mut_ptr(), guid.len() as i32);
                out += &format!("    no mapping; guid {} (see CONTRIBUTING.md)\n", cstr(guid.as_ptr()));
            } else {
                out += &format!("    {}\n", cstr(mapping));
                SDL_free(mapping.cast());
            }
        }
        if !ids.is_null() {
            SDL_free(ids.cast());
        }
        if n == 0 {
            out += "no controllers: is it on, and (Windows) is padkit allowed in HidHide?\n";
        }
    }
    input.stop();
    Ok(out)
}

impl Input {
    pub fn new() -> Input {
        Input { gamepad: ptr::null_mut(), ready: false, events: 0 }
    }

    pub fn start(&mut self) -> Result<(), String> {
        unsafe {
            SDL_SetHint(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1".as_ptr());
            SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_STEAM, c"1".as_ptr());
            // Our own virtual pad comes back as an input; never read it.
            #[cfg(windows)]
            SDL_SetHint(SDL_HINT_GAMECONTROLLER_IGNORE_DEVICES, c"0x045e/0x028e".as_ptr());
            #[cfg(target_os = "macos")]
            SDL_SetHint(SDL_HINT_GAMECONTROLLER_IGNORE_DEVICES, c"0x045e/0x0b13".as_ptr());
            if !SDL_Init(SDL_INIT_GAMEPAD) {
                return Err(format!("SDL_Init failed: {}", cstr(SDL_GetError())));
            }
            for m in mappings() {
                let line = std::ffi::CString::new(m).unwrap_or_default();
                if SDL_AddGamepadMapping(line.as_ptr()) < 0 {
                    crate::log(&format!("controllers/mappings.txt: {}: {m}", cstr(SDL_GetError())));
                }
            }
        }
        self.ready = true;
        Ok(())
    }

    pub fn stop(&mut self) {
        unsafe {
            if !self.gamepad.is_null() {
                SDL_CloseGamepad(self.gamepad);
                self.gamepad = ptr::null_mut();
            }
            if self.ready {
                SDL_Quit();
                self.ready = false;
            }
        }
    }

    pub fn connected(&self) -> bool {
        !self.gamepad.is_null()
    }

    /// Handles connects and disconnects.
    pub fn pump(&mut self) -> Option<Change> {
        let mut change = None;
        unsafe {
            let mut e: SDL_Event = std::mem::zeroed();
            while SDL_PollEvent(&mut e) {
                let t = SDL_EventType(e.r#type);
                if t == SDL_EVENT_GAMEPAD_ADDED {
                    // A Steam Controller wins over whatever pad was opened first.
                    let valve = SDL_GetGamepadVendorForID(e.gdevice.which) == VALVE;
                    let replace = !self.gamepad.is_null() && valve && SDL_GetGamepadVendor(self.gamepad) != VALVE;
                    if replace {
                        SDL_CloseGamepad(self.gamepad);
                        self.gamepad = ptr::null_mut();
                    }
                    if self.gamepad.is_null() {
                        let g = SDL_OpenGamepad(e.gdevice.which);
                        if !g.is_null() {
                            self.gamepad = g;
                            SDL_SetGamepadSensorEnabled(g, SDL_SENSOR_ACCEL, true);
                            change = Some(Change::Connected(self.describe()));
                        }
                    }
                } else if t == SDL_EVENT_GAMEPAD_REMOVED {
                    if !self.gamepad.is_null() && SDL_GetGamepadID(self.gamepad) == e.gdevice.which {
                        SDL_CloseGamepad(self.gamepad);
                        self.gamepad = ptr::null_mut();
                        change = Some(Change::Disconnected);
                    }
                } else if t.0 >= SDL_EVENT_GAMEPAD_AXIS_MOTION.0 && t.0 < SDL_EVENT_FINGER_DOWN.0 {
                    self.events += 1;
                }
            }
        }
        change
    }

    pub fn frame(&self) -> InputFrame {
        let mut f = InputFrame::default();
        let g = self.gamepad;
        if g.is_null() {
            return f;
        }
        unsafe {
            let pads = SDL_GetNumGamepadTouchpads(g).min(2);
            for (name, b) in BUTTONS {
                if SDL_GetGamepadButton(g, b) {
                    let lone_pad = pads == 1 && b == SDL_GAMEPAD_BUTTON_TOUCHPAD;
                    f.buttons.insert(if lone_pad { "RPadClick" } else { name }.into());
                }
            }
            for (name, a) in AXES {
                let v = SDL_GetGamepadAxis(g, a) as f64;
                let n = if name.ends_with('T') { (v / 32767.0).max(0.0) } else { (v / 32767.0).max(-1.0) };
                f.axes.insert(name.into(), n);
            }
            for pad in 0..pads {
                let (mut down, mut x, mut y, mut p) = (false, 0f32, 0f32, 0f32);
                if SDL_GetGamepadTouchpadFinger(g, pad, 0, &mut down, &mut x, &mut y, &mut p) && down {
                    f.touches[pad_slot(pad, pads)] = Some(Touch::new(x as f64, y as f64));
                }
            }
        }
        f
    }

    /// The game's rumble, on the controller's haptics.
    pub fn rumble(&self, low: u16, high: u16, ms: u32) {
        if !self.gamepad.is_null() {
            unsafe {
                SDL_RumbleGamepad(self.gamepad, low, high, ms);
            }
        }
    }

    pub fn describe(&self) -> String {
        let g = self.gamepad;
        if g.is_null() {
            return "no controller".into();
        }
        unsafe {
            let name = cstr(SDL_GetGamepadName(g));
            let conn = match SDL_GetGamepadConnectionState(g) {
                SDL_JOYSTICK_CONNECTION_WIRED => "wired/dongle",
                SDL_JOYSTICK_CONNECTION_WIRELESS => "wireless",
                _ => "unknown link",
            };
            let mut pct: i32 = -1;
            SDL_GetGamepadPowerInfo(g, &mut pct);
            let battery = if pct >= 0 { format!(", battery {pct}%") } else { String::new() };
            format!("{name} [{:04x}:{:04x}, {conn}{battery}]", SDL_GetGamepadVendor(g), SDL_GetGamepadProduct(g))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_touchpad_is_the_pointer() {
        assert_eq!(pad_slot(0, 1), 1, "DualSense");
        assert_eq!([pad_slot(0, 2), pad_slot(1, 2)], [0, 1], "Steam Controller");
    }

    #[test]
    fn sdl_accepts_every_added_mapping() {
        for m in mappings() {
            assert!(m.contains("platform:"), "a mapping names its platform: {m}");
            let line = std::ffi::CString::new(m).unwrap();
            assert!(unsafe { SDL_AddGamepadMapping(line.as_ptr()) } >= 0, "{m}");
        }
    }
}
