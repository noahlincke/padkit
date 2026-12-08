//! Input and output names, as the layout spells them.

/// The platform a layout is resolved for. The Mac applies the layout's
/// "mac" section (block overrides, Mac-only profiles) and has Mac.* actions;
/// Windows has a virtual Xbox pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else {
            Platform::Windows
        }
    }
}

/// Controller inputs, in the order presses are handled within one tick.
pub const INPUTS: &[&str] = &[
    "A", "B", "X", "Y", "LB", "RB", "View", "Menu", "LS", "RS", "Steam", "QAM", "R4", "L4", "R5", "L5", "DUp",
    "DDown", "DLeft", "DRight", "LX", "LY", "LT", "RX", "RY", "RT", "LPadX", "LPadY", "LPadClick", "LPadTap",
    "RPadX", "RPadY", "RPadClick", "RPadTap",
];

pub fn is_input(name: &str) -> bool {
    INPUTS.contains(&name)
}

pub fn input_order(name: &str) -> usize {
    INPUTS.iter().position(|n| *n == name).unwrap_or(99)
}

/// Sticks: -1 (left/up) to 1 (right/down).
pub fn is_stick(name: &str) -> bool {
    matches!(name, "LX" | "LY" | "RX" | "RY")
}

/// Triggers: 0 to 1.
pub fn is_trigger(name: &str) -> bool {
    matches!(name, "LT" | "RT")
}

/// Pad finger positions; as a mouse source they move it by finger motion.
pub fn is_pad_axis(name: &str) -> bool {
    matches!(name, "LPadX" | "LPadY" | "RPadX" | "RPadY")
}

/// "+LY" -> ("LY", 1); "A" -> ("A", 0).
pub fn split(input: &str) -> (&str, i32) {
    if let Some(r) = input.strip_prefix('+') {
        (r, 1)
    } else if let Some(r) = input.strip_prefix('-') {
        (r, -1)
    } else {
        (input, 0)
    }
}

/// Carbon kVK_* codes for Key.<name>. Windows names are kept so the same
/// rows work on both; Win is Command and Alt is Option.
pub fn mac_key_code(name: &str) -> Option<u16> {
    let upper;
    let n = if name.chars().count() == 1 {
        upper = name.to_uppercase();
        upper.as_str()
    } else {
        name
    };
    Some(match n {
        "A" => 0x00, "S" => 0x01, "D" => 0x02, "F" => 0x03, "H" => 0x04, "G" => 0x05, "Z" => 0x06, "X" => 0x07,
        "C" => 0x08, "V" => 0x09, "B" => 0x0B, "Q" => 0x0C, "W" => 0x0D, "E" => 0x0E, "R" => 0x0F, "Y" => 0x10,
        "T" => 0x11, "1" => 0x12, "2" => 0x13, "3" => 0x14, "4" => 0x15, "6" => 0x16, "5" => 0x17, "9" => 0x19,
        "7" => 0x1A, "8" => 0x1C, "0" => 0x1D, "O" => 0x1F, "U" => 0x20, "I" => 0x22, "P" => 0x23, "L" => 0x25,
        "J" => 0x26, "K" => 0x28, "N" => 0x2D, "M" => 0x2E,
        "Equals" => 0x18, "Minus" => 0x1B, "RightBracket" => 0x1E, "LeftBracket" => 0x21, "Quote" => 0x27,
        "Semicolon" => 0x29, "Backslash" => 0x2A, "Comma" => 0x2B, "Slash" => 0x2C, "Period" => 0x2F, "Grave" => 0x32,
        "Enter" => 0x24, "Tab" => 0x30, "Space" => 0x31, "Backspace" => 0x33, "Esc" => 0x35,
        "Cmd" | "Win" => 0x37, "Shift" => 0x38, "CapsLock" => 0x39, "Alt" | "Option" => 0x3A,
        "Ctrl" | "Control" => 0x3B, "RightShift" => 0x3C, "RightAlt" => 0x3D, "RightCtrl" => 0x3E, "Fn" => 0x3F,
        "Insert" | "Help" => 0x72, "Home" => 0x73, "PageUp" => 0x74, "Delete" => 0x75, "End" => 0x77,
        "PageDown" => 0x79, "Left" => 0x7B, "Right" => 0x7C, "Down" => 0x7D, "Up" => 0x7E,
        "PrintScreen" => 0x69, "Pause" => 0x71,
        _ => {
            let f: u32 = n.strip_prefix('F')?.parse().ok()?;
            const F: [u16; 20] = [
                0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F, 0x69, 0x6B, 0x71, 0x6A, 0x40,
                0x4F, 0x50, 0x5A,
            ];
            *F.get((f as usize).checked_sub(1)?)?
        }
    })
}

/// Keys that are a chord on the Mac.
pub fn mac_chord(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "BrowserBack" => Some(&["Cmd", "LeftBracket"]),
        "BrowserForward" => Some(&["Cmd", "RightBracket"]),
        "BrowserRefresh" => Some(&["Cmd", "R"]),
        _ => None,
    }
}

/// Mac media keys, sent as NX_SYSDEFINED events (NX_KEYTYPE_*).
pub fn mac_media_key(name: &str) -> Option<i32> {
    Some(match name {
        "VolumeUp" => 0,
        "VolumeDown" => 1,
        "VolumeMute" => 7,
        "MediaPlayPause" | "MediaStop" => 16,
        "MediaNext" => 17,
        "MediaPrev" => 18,
        "BrightnessUp" => 2,
        "BrightnessDown" => 3,
        _ => return None,
    })
}

/// Windows virtual-key codes for Key.<name>.
pub fn win_vk(name: &str) -> Option<u16> {
    if name.len() == 1 {
        let c = name.chars().next()?.to_ascii_uppercase();
        if c.is_ascii_alphanumeric() {
            return Some(c as u16);
        }
    }
    Some(match name {
        "Backspace" => 0x08, "Tab" => 0x09, "Enter" => 0x0D, "Shift" => 0xA0, "Ctrl" | "Control" => 0xA2,
        "Alt" | "Option" => 0xA4, "RightShift" => 0xA1, "RightCtrl" => 0xA3, "RightAlt" => 0xA5,
        "Pause" => 0x13, "CapsLock" => 0x14, "Esc" => 0x1B, "Space" => 0x20, "PageUp" => 0x21, "PageDown" => 0x22,
        "End" => 0x23, "Home" => 0x24, "Left" => 0x25, "Up" => 0x26, "Right" => 0x27, "Down" => 0x28,
        "PrintScreen" => 0x2C, "Insert" => 0x2D, "Delete" => 0x2E, "Win" | "Cmd" => 0x5B, "Apps" => 0x5D,
        "BrowserBack" => 0xA6, "BrowserForward" => 0xA7, "BrowserRefresh" => 0xA8,
        "VolumeMute" => 0xAD, "VolumeDown" => 0xAE, "VolumeUp" => 0xAF,
        "MediaNext" => 0xB0, "MediaPrev" => 0xB1, "MediaStop" => 0xB2, "MediaPlayPause" => 0xB3,
        "Semicolon" => 0xBA, "Equals" => 0xBB, "Comma" => 0xBC, "Minus" => 0xBD, "Period" => 0xBE,
        "Slash" => 0xBF, "Grave" => 0xC0, "LeftBracket" => 0xDB, "Backslash" => 0xDC, "RightBracket" => 0xDD,
        "Quote" => 0xDE,
        _ => {
            let f: u16 = name.strip_prefix('F')?.parse().ok()?;
            if !(1..=24).contains(&f) {
                return None;
            }
            0x6F + f
        }
    })
}

pub const MOUSE_BUTTONS: &[&str] = &["Left", "Right", "Middle", "Back", "Forward"];
pub const MOUSE_AXES: &[&str] = &["X", "Y", "Scroll", "HScroll"];
/// Mac-only actions, for the "mac" section's overrides.
pub const MAC_ACTIONS: &[&str] = &["MissionControl", "ShowDesktop", "AppWindows", "Keyboard", "Spotlight"];

/// The action the engine fires for a short press of the keyboard input:
/// the on-screen keyboard (Accessibility Keyboard on the Mac, the touch
/// keyboard on Windows).
pub const KEYBOARD_ACTION: &str = "Mac.Keyboard";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    Key,
    Media,
    MouseButton,
    MouseAxis,
    Action,
    PadTarget,
    Unknown,
}

pub fn kind(output: &str, platform: Platform) -> OutputKind {
    if let Some(k) = output.strip_prefix("Key.") {
        return match platform {
            Platform::Mac => {
                if mac_key_code(k).is_some() || mac_chord(k).is_some() {
                    OutputKind::Key
                } else if mac_media_key(k).is_some() {
                    OutputKind::Media
                } else {
                    OutputKind::Unknown
                }
            }
            Platform::Windows => {
                if win_vk(k).is_some() {
                    OutputKind::Key
                } else {
                    OutputKind::Unknown
                }
            }
        };
    }
    if let Some(m) = output.strip_prefix("Mouse.") {
        if MOUSE_BUTTONS.contains(&m) {
            return OutputKind::MouseButton;
        }
        if MOUSE_AXES.contains(&m) {
            return OutputKind::MouseAxis;
        }
        return OutputKind::Unknown;
    }
    if let Some(a) = output.strip_prefix("Mac.") {
        // Windows has one of these: the on-screen keyboard.
        return match platform {
            Platform::Mac if MAC_ACTIONS.contains(&a) => OutputKind::Action,
            Platform::Windows if a == "Keyboard" => OutputKind::Action,
            _ => OutputKind::Unknown,
        };
    }
    let mut chars = output.chars();
    if chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.all(|c| c.is_ascii_alphanumeric()) {
        return OutputKind::PadTarget;
    }
    OutputKind::Unknown
}

pub const MODIFIER_KEYS: &[&str] =
    &["Cmd", "Win", "Shift", "Alt", "Option", "Ctrl", "Control", "RightShift", "RightAlt", "RightCtrl", "Fn"];

pub fn is_modifier(output: &str) -> bool {
    output.strip_prefix("Key.").is_some_and(|k| MODIFIER_KEYS.contains(&k))
}

/// Virtual Xbox pad targets that carry an analog value.
pub fn is_analog_target(t: &str) -> bool {
    matches!(
        t,
        "LeftThumbAxisX" | "LeftThumbAxisY" | "RightThumbAxisX" | "RightThumbAxisY" | "LeftTrigger" | "RightTrigger"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_by_platform() {
        assert_eq!(mac_key_code("q"), Some(0x0C));
        assert_eq!(mac_key_code("F11"), Some(0x67));
        assert_eq!(win_vk("q"), Some(0x51));
        assert_eq!(win_vk("F11"), Some(0x7A));
        assert_eq!(win_vk("F25"), None);
        assert_eq!(kind("Key.VolumeUp", Platform::Mac), OutputKind::Media);
        assert_eq!(kind("Key.VolumeUp", Platform::Windows), OutputKind::Key);
        assert_eq!(kind("Mac.MissionControl", Platform::Windows), OutputKind::Unknown);
        assert_eq!(kind("Mac.Keyboard", Platform::Windows), OutputKind::Action);
        assert_eq!(kind("ButtonA", Platform::Windows), OutputKind::PadTarget);
        assert_eq!(kind("Key.Nope", Platform::Windows), OutputKind::Unknown);
        assert!(is_modifier("Key.Ctrl"));
        assert_eq!(split("-LY"), ("LY", -1));
    }
}
