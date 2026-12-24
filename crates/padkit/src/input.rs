//! Reads the controller through SDL3's gamepad API, the same on every
//! system: any controller SDL knows, or that controllers/mappings.txt
//! teaches it. SDL's drivers also turn off a Steam Controller's own mouse and
//! keyboard emulation while it is open.

use padkit_core::{Control, InputFrame, Touch};
use sdl3_sys::everything::*;
use std::ffi::CStr;
use std::ptr;

/// SDL buttons by layout name. SDL names the grips itself: R4 = right
/// paddle 1, L4 = left paddle 1, R5 = right paddle 2, L5 = left paddle 2.
/// Its mapping puts the left pad's click on TOUCHPAD and the right pad's
/// on MISC2.
const BUTTONS: [(Control, SDL_GamepadButton); 22] = [
    (Control::A, SDL_GAMEPAD_BUTTON_SOUTH),
    (Control::B, SDL_GAMEPAD_BUTTON_EAST),
    (Control::X, SDL_GAMEPAD_BUTTON_WEST),
    (Control::Y, SDL_GAMEPAD_BUTTON_NORTH),
    (Control::LB, SDL_GAMEPAD_BUTTON_LEFT_SHOULDER),
    (Control::RB, SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER),
    (Control::View, SDL_GAMEPAD_BUTTON_BACK),
    (Control::Menu, SDL_GAMEPAD_BUTTON_START),
    (Control::LS, SDL_GAMEPAD_BUTTON_LEFT_STICK),
    (Control::RS, SDL_GAMEPAD_BUTTON_RIGHT_STICK),
    (Control::Guide, SDL_GAMEPAD_BUTTON_GUIDE),
    (Control::Share, SDL_GAMEPAD_BUTTON_MISC1),
    (Control::R4, SDL_GAMEPAD_BUTTON_RIGHT_PADDLE1),
    (Control::L4, SDL_GAMEPAD_BUTTON_LEFT_PADDLE1),
    (Control::R5, SDL_GAMEPAD_BUTTON_RIGHT_PADDLE2),
    (Control::L5, SDL_GAMEPAD_BUTTON_LEFT_PADDLE2),
    (Control::DUp, SDL_GAMEPAD_BUTTON_DPAD_UP),
    (Control::DDown, SDL_GAMEPAD_BUTTON_DPAD_DOWN),
    (Control::DLeft, SDL_GAMEPAD_BUTTON_DPAD_LEFT),
    (Control::DRight, SDL_GAMEPAD_BUTTON_DPAD_RIGHT),
    (Control::LPadClick, SDL_GAMEPAD_BUTTON_TOUCHPAD),
    (Control::RPadClick, SDL_GAMEPAD_BUTTON_MISC2),
];

/// LX LY RX RY, then LT RT.
const AXES: [SDL_GamepadAxis; 6] = [
    SDL_GAMEPAD_AXIS_LEFTX,
    SDL_GAMEPAD_AXIS_LEFTY,
    SDL_GAMEPAD_AXIS_RIGHTX,
    SDL_GAMEPAD_AXIS_RIGHTY,
    SDL_GAMEPAD_AXIS_LEFT_TRIGGER,
    SDL_GAMEPAD_AXIS_RIGHT_TRIGGER,
];

/// SDL mappings people have added for controllers SDL doesn't know.
const MAPPINGS: &str = include_str!("../../../controllers/mappings.txt");

fn mappings() -> impl Iterator<Item = &'static str> {
    MAPPINGS.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// Where a controller's touchpad goes: 0 is padkit's left pad, 1 its right.
/// A lone touchpad (DualSense, DualShock 4) is the right one, the pointer.
fn pad_slot(touchpad: i32, count: i32) -> usize {
    if count == 1 {
        1
    } else {
        touchpad as usize
    }
}

pub enum Change {
    Connected(String),
    Disconnected,
}

pub struct Input {
    gamepad: *mut SDL_Gamepad,
    ready: bool,
    game_rumble_until: Option<std::time::Instant>,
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

fn wireless_link(vendor: u16, product: u16) -> Option<&'static str> {
    match (vendor, product) {
        (VALVE, 0x1303) => Some("Bluetooth"),
        (VALVE, 0x1304) => Some("Puck"),
        _ => None,
    }
}

fn on_cable(vendor: u16, product: u16, state: SDL_JoystickConnectionState) -> bool {
    state == SDL_JOYSTICK_CONNECTION_WIRED && wireless_link(vendor, product).is_none()
}

/// The message that turns a Steam Controller off, as Steam sends it. The 2026
/// one's messages start with report 1, the 2015 one's are a byte longer.
fn off_message(vendor: u16, product: u16) -> Option<Vec<u8>> {
    let (report, size) = match (vendor, product) {
        (VALVE, 0x1302..=0x1305) => (1, 64),
        (VALVE, 0x1102 | 0x1105 | 0x1106 | 0x1142) => (0, 65),
        _ => return None,
    };
    let mut m = vec![report, 0x9f, 4, b'o', b'f', b'f', b'!'];
    m.resize(size, 0);
    Some(m)
}

/// Every joystick SDL can see, for `padkit devices`. Starts its own SDL, so
/// it works with or without a running agent.
pub fn list_devices() -> Result<String, String> {
    let mut input = Input::new();
    input.start(None)?;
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

/// How many of the joysticks SDL lists can be opened, for the seal's test.
#[cfg(all(test, target_os = "macos"))]
pub fn list_open() -> String {
    unsafe {
        let mut n = 0;
        let ids = SDL_GetJoysticks(&mut n);
        let open = (0..n.max(0) as usize).filter(|i| !SDL_OpenJoystick(*ids.add(*i)).is_null()).count();
        format!("SDL opened {open} of {n} joysticks")
    }
}

impl Input {
    #[cfg(target_os = "macos")]
    pub fn capture_bluetooth(enabled: bool) {
        unsafe {
            SDL_SetHint(c"PADKIT_CAPTURE_BT".as_ptr(), if enabled { c"1" } else { c"0" }.as_ptr());
            SDL_ResetHint(c"PADKIT_CAPTURE_ACTIVE".as_ptr());
        }
    }

    #[cfg(target_os = "macos")]
    pub fn bluetooth_controller(&self) -> bool {
        !self.gamepad.is_null()
            && unsafe {
                SDL_GetGamepadVendor(self.gamepad) == VALVE && SDL_GetGamepadProduct(self.gamepad) == 0x1303
            }
    }

    #[cfg(target_os = "macos")]
    pub fn captured(&self) -> bool {
        self.bluetooth_controller() && unsafe { SDL_GetHintBoolean(c"PADKIT_CAPTURE_ACTIVE".as_ptr(), false) }
    }

    pub fn new() -> Input {
        Input { gamepad: ptr::null_mut(), ready: false, events: 0, game_rumble_until: None }
    }

    pub fn start(&mut self, own_pad: Option<(u16, u16)>) -> Result<(), String> {
        unsafe {
            SDL_SetHint(SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1".as_ptr());
            SDL_SetHint(SDL_HINT_JOYSTICK_HIDAPI_STEAM, c"1".as_ptr());
            // Our own virtual pad comes back as an input; never read it.
            if let Some((vendor, product)) = own_pad {
                let id = std::ffi::CString::new(format!("0x{vendor:04x}/0x{product:04x}")).unwrap();
                SDL_SetHint(SDL_HINT_GAMECONTROLLER_IGNORE_DEVICES, id.as_ptr());
            }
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
                    let replace =
                        !self.gamepad.is_null() && valve && SDL_GetGamepadVendor(self.gamepad) != VALVE;
                    if replace {
                        SDL_CloseGamepad(self.gamepad);
                        self.gamepad = ptr::null_mut();
                    }
                    if self.gamepad.is_null() {
                        let g = SDL_OpenGamepad(e.gdevice.which);
                        if !g.is_null() {
                            self.gamepad = g;
                            self.game_rumble_until = None;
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

    fn steam_pads(&self) -> bool {
        !self.gamepad.is_null()
            && unsafe {
                SDL_GetGamepadVendor(self.gamepad) == VALVE
                    && matches!(SDL_GetGamepadProduct(self.gamepad), 0x1302..=0x1305)
            }
    }

    pub fn frame(&self) -> InputFrame {
        let mut f = InputFrame::default();
        let g = self.gamepad;
        if g.is_null() {
            return f;
        }
        unsafe {
            let pads = SDL_GetNumGamepadTouchpads(g).min(2);
            for (c, b) in BUTTONS {
                if SDL_GetGamepadButton(g, b) {
                    let lone_pad = pads == 1 && b == SDL_GAMEPAD_BUTTON_TOUCHPAD;
                    f.buttons.insert(if lone_pad { Control::RPadClick } else { c });
                }
            }
            for (i, a) in AXES.into_iter().enumerate() {
                let v = SDL_GetGamepadAxis(g, a) as f64 / 32767.0;
                match i.checked_sub(4) {
                    None => f.sticks[i] = v.max(-1.0),
                    Some(t) => f.triggers[t] = v.max(0.0),
                }
            }
            for pad in 0..pads {
                let (mut down, mut x, mut y, mut p) = (false, 0f32, 0f32, 0f32);
                if SDL_GetGamepadTouchpadFinger(g, pad, 0, &mut down, &mut x, &mut y, &mut p) && down {
                    f.touches[pad_slot(pad, pads)] = Some(Touch::new(x as f64, y as f64));
                    if self.steam_pads() {
                        f.pad_pressure[pad_slot(pad, pads)] = p;
                    }
                }
            }
        }
        f
    }

    /// The game's rumble, on the controller's haptics.
    pub fn rumble(&mut self, low: u16, high: u16, ms: u32) {
        self.game_rumble_until = (low != 0 || high != 0)
            .then(|| std::time::Instant::now() + std::time::Duration::from_millis(ms.into()));
        if !self.gamepad.is_null() {
            unsafe {
                SDL_RumbleGamepad(self.gamepad, low, high, ms);
            }
        }
    }

    pub fn pulse(&self, [left, right]: [bool; 2], strength: u16, ms: u32) {
        if (left || right)
            && self.steam_pads()
            && !self.game_rumble_until.is_some_and(|end| end > std::time::Instant::now())
        {
            unsafe {
                SDL_RumbleGamepad(self.gamepad, u16::from(left) * strength, u16::from(right) * strength, ms);
            }
        }
    }

    pub fn wireless_battery(&self) -> Option<i32> {
        if self.gamepad.is_null() {
            return None;
        }
        unsafe {
            wireless_link(SDL_GetGamepadVendor(self.gamepad), SDL_GetGamepadProduct(self.gamepad))?;
            let mut percent = -1;
            let state = SDL_GetGamepadPowerInfo(self.gamepad, &mut percent);
            (state == SDL_POWERSTATE_ON_BATTERY && (0..=100).contains(&percent)).then_some(percent)
        }
    }

    /// Turns the controller off, if it is one that takes that from a computer.
    pub fn power_off(&self) -> Result<(), String> {
        let (name, vendor, product, _) = self.identity().ok_or("no controller is connected")?;
        let m = off_message(vendor, product).ok_or(format!("{name} can't be turned off from here"))?;
        unsafe {
            if on_cable(vendor, product, SDL_GetGamepadConnectionState(self.gamepad)) {
                return Err("on its cable, the controller stays on".into());
            }
            SDL_RumbleGamepad(self.gamepad, 0, 0, 0);
            if !SDL_SendGamepadEffect(self.gamepad, m.as_ptr().cast(), m.len() as i32) {
                return Err(format!("the controller didn't take it: {}", cstr(SDL_GetError())));
            }
        }
        Ok(())
    }

    /// Its name, vendor and product ids, and link and battery in words.
    pub fn identity(&self) -> Option<(String, u16, u16, String)> {
        let g = self.gamepad;
        if g.is_null() {
            return None;
        }
        unsafe {
            let vendor = SDL_GetGamepadVendor(g);
            let product = SDL_GetGamepadProduct(g);
            let link =
                wireless_link(vendor, product).unwrap_or_else(|| match SDL_GetGamepadConnectionState(g) {
                    SDL_JOYSTICK_CONNECTION_WIRED => "wired",
                    SDL_JOYSTICK_CONNECTION_WIRELESS => "wireless",
                    _ => "connected",
                });
            let mut pct: i32 = -1;
            SDL_GetGamepadPowerInfo(g, &mut pct);
            let battery = if pct >= 0 { format!(", battery {pct}%") } else { String::new() };
            Some((cstr(SDL_GetGamepadName(g)), vendor, product, format!("{link}{battery}")))
        }
    }

    pub fn describe(&self) -> String {
        match self.identity() {
            Some((name, vendor, product, link)) => {
                format!("{name} [{vendor:04x}:{product:04x}, {link}]")
            }
            None => "no controller".into(),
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
    fn a_wired_receiver_is_not_a_cabled_controller() {
        let wired = SDL_JOYSTICK_CONNECTION_WIRED;
        assert!(!on_cable(VALVE, 0x1304, wired));
        assert!(!on_cable(VALVE, 0x1303, wired));
        assert!(on_cable(VALVE, 0x1302, wired));
        assert!(on_cable(0x054c, 0x1304, wired));
    }

    #[test]
    fn only_steam_controllers_take_the_off_message() {
        for product in [0x1302, 0x1303, 0x1304, 0x1305] {
            let m = off_message(VALVE, product).unwrap();
            assert_eq!((m.len(), &m[..7]), (64, &b"\x01\x9f\x04off!"[..]));
        }
        assert_eq!(off_message(VALVE, 0x1142).unwrap().len(), 65);
        assert_eq!(off_message(VALVE, 0x1205), None, "a Steam Deck");
        assert_eq!(off_message(0x054c, 0x1303), None);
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
