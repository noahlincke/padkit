//! What a control can do, as the layout writes it: keys and chords
//! ("Mod+Shift+T"), clicks, system actions, the virtual Xbox pad ("Xbox.A"),
//! and the jobs a whole stick or pad can have ("Pointer", "Scroll").

use crate::control::Control;
use std::fmt;

/// The platform a layout is resolved for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Mac, Platform::Windows, Platform::Linux];

    pub fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    /// Its key in the layout.
    pub fn key(self) -> &'static str {
        match self {
            Platform::Mac => "mac",
            Platform::Windows => "windows",
            Platform::Linux => "linux",
        }
    }
}

// ── Keys ────────────────────────────────────────────────────────────────

struct KeyDef {
    name: &'static str,
    /// kVK_* (or MEDIA plus an NX_KEYTYPE_*), a virtual-key code, and a
    /// KEY_* code. NONE: the platform has no such key.
    mac: u16,
    win: u16,
    linux: u16,
}

const NONE: u16 = u16::MAX;
/// Mac keys that are sent as system events, not key codes.
const MEDIA: u16 = 0x1000;

const fn k(name: &'static str, mac: u16, win: u16, linux: u16) -> KeyDef {
    KeyDef { name, mac, win, linux }
}

#[rustfmt::skip]
const KEYS: &[KeyDef] = &[
    // Modifiers first: is_modifier counts on it.
    k("Ctrl", 0x3B, 0xA2, 29), k("Shift", 0x38, 0xA0, 42), k("Alt", 0x3A, 0xA4, 56), k("Super", 0x37, 0x5B, 125),
    k("RightCtrl", 0x3E, 0xA3, 97), k("RightShift", 0x3C, 0xA1, 54), k("RightAlt", 0x3D, 0xA5, 100),
    k("Fn", 0x3F, NONE, NONE),
    k("A", 0x00, 0x41, 30), k("B", 0x0B, 0x42, 48), k("C", 0x08, 0x43, 46), k("D", 0x02, 0x44, 32),
    k("E", 0x0E, 0x45, 18), k("F", 0x03, 0x46, 33), k("G", 0x05, 0x47, 34), k("H", 0x04, 0x48, 35),
    k("I", 0x22, 0x49, 23), k("J", 0x26, 0x4A, 36), k("K", 0x28, 0x4B, 37), k("L", 0x25, 0x4C, 38),
    k("M", 0x2E, 0x4D, 50), k("N", 0x2D, 0x4E, 49), k("O", 0x1F, 0x4F, 24), k("P", 0x23, 0x50, 25),
    k("Q", 0x0C, 0x51, 16), k("R", 0x0F, 0x52, 19), k("S", 0x01, 0x53, 31), k("T", 0x11, 0x54, 20),
    k("U", 0x20, 0x55, 22), k("V", 0x09, 0x56, 47), k("W", 0x0D, 0x57, 17), k("X", 0x07, 0x58, 45),
    k("Y", 0x10, 0x59, 21), k("Z", 0x06, 0x5A, 44),
    k("1", 0x12, 0x31, 2), k("2", 0x13, 0x32, 3), k("3", 0x14, 0x33, 4), k("4", 0x15, 0x34, 5), k("5", 0x17, 0x35, 6),
    k("6", 0x16, 0x36, 7), k("7", 0x1A, 0x37, 8), k("8", 0x1C, 0x38, 9), k("9", 0x19, 0x39, 10), k("0", 0x1D, 0x30, 11),
    k("Enter", 0x24, 0x0D, 28), k("Esc", 0x35, 0x1B, 1), k("Backspace", 0x33, 0x08, 14), k("Tab", 0x30, 0x09, 15),
    k("Space", 0x31, 0x20, 57), k("Minus", 0x1B, 0xBD, 12), k("Equals", 0x18, 0xBB, 13),
    k("LeftBracket", 0x21, 0xDB, 26), k("RightBracket", 0x1E, 0xDD, 27), k("Backslash", 0x2A, 0xDC, 43),
    k("Semicolon", 0x29, 0xBA, 39), k("Quote", 0x27, 0xDE, 40), k("Grave", 0x32, 0xC0, 41),
    k("Comma", 0x2B, 0xBC, 51), k("Period", 0x2F, 0xBE, 52), k("Slash", 0x2C, 0xBF, 53),
    k("CapsLock", 0x39, 0x14, 58),
    k("Up", 0x7E, 0x26, 103), k("Down", 0x7D, 0x28, 108), k("Left", 0x7B, 0x25, 105), k("Right", 0x7C, 0x27, 106),
    k("Insert", 0x72, 0x2D, 110), k("Delete", 0x75, 0x2E, 111), k("Home", 0x73, 0x24, 102), k("End", 0x77, 0x23, 107),
    k("PageUp", 0x74, 0x21, 104), k("PageDown", 0x79, 0x22, 109),
    k("F1", 0x7A, 0x70, 59), k("F2", 0x78, 0x71, 60), k("F3", 0x63, 0x72, 61), k("F4", 0x76, 0x73, 62),
    k("F5", 0x60, 0x74, 63), k("F6", 0x61, 0x75, 64), k("F7", 0x62, 0x76, 65), k("F8", 0x64, 0x77, 66),
    k("F9", 0x65, 0x78, 67), k("F10", 0x6D, 0x79, 68), k("F11", 0x67, 0x7A, 87), k("F12", 0x6F, 0x7B, 88),
    k("F13", 0x69, 0x7C, 183), k("F14", 0x6B, 0x7D, 184), k("F15", 0x71, 0x7E, 185), k("F16", 0x6A, 0x7F, 186),
    k("F17", 0x40, 0x80, 187), k("F18", 0x4F, 0x81, 188), k("F19", 0x50, 0x82, 189), k("F20", 0x5A, 0x83, 190),
    k("F21", NONE, 0x84, 191), k("F22", NONE, 0x85, 192), k("F23", NONE, 0x86, 193), k("F24", NONE, 0x87, 194),
    k("PrintScreen", 0x69, 0x2C, 99), k("ScrollLock", 0x6B, 0x91, 70), k("Pause", 0x71, 0x13, 119),
    k("ContextMenu", 0x6E, 0x5D, 127),
    k("Num0", 0x52, 0x60, 82), k("Num1", 0x53, 0x61, 79), k("Num2", 0x54, 0x62, 80), k("Num3", 0x55, 0x63, 81),
    k("Num4", 0x56, 0x64, 75), k("Num5", 0x57, 0x65, 76), k("Num6", 0x58, 0x66, 77), k("Num7", 0x59, 0x67, 71),
    k("Num8", 0x5B, 0x68, 72), k("Num9", 0x5C, 0x69, 73), k("NumPeriod", 0x41, 0x6E, 83),
    k("NumAdd", 0x45, 0x6B, 78), k("NumSubtract", 0x4E, 0x6D, 74), k("NumMultiply", 0x43, 0x6A, 55),
    k("NumDivide", 0x4B, 0x6F, 98),
    k("VolumeUp", MEDIA, 0xAF, 115), k("VolumeDown", MEDIA + 1, 0xAE, 114), k("VolumeMute", MEDIA + 7, 0xAD, 113),
    k("PlayPause", MEDIA + 16, 0xB3, 164), k("NextTrack", MEDIA + 17, 0xB0, 163), k("PreviousTrack", MEDIA + 18, 0xB1, 165),
    k("BrightnessUp", MEDIA + 2, NONE, 225), k("BrightnessDown", MEDIA + 3, NONE, 224),
];

/// A key, by its place in KEYS.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(u8);

/// What a Mac key is sent as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacKey {
    Code(u16),
    Media(i32),
}

impl Key {
    /// Any spelling: "Cmd" and "Win" are Super, "Option" is Alt, and "Mod" is
    /// the platform's shortcut key (Cmd on the Mac, Ctrl elsewhere).
    pub fn parse(s: &str, platform: Platform) -> Option<Key> {
        let s = match s {
            "Mod" if platform == Platform::Mac => "Super",
            "Mod" | "Control" => "Ctrl",
            "Cmd" | "Win" => "Super",
            "Option" => "Alt",
            _ => s,
        };
        KEYS.iter().position(|d| d.name.eq_ignore_ascii_case(s)).map(|i| Key(i as u8))
    }

    pub fn all() -> impl Iterator<Item = Key> {
        (0..KEYS.len()).map(|i| Key(i as u8))
    }

    fn def(self) -> &'static KeyDef {
        &KEYS[self.0 as usize]
    }

    pub fn name(self) -> &'static str {
        self.def().name
    }

    pub fn is_modifier(self) -> bool {
        self.0 < 8
    }

    pub fn mac(self) -> Option<MacKey> {
        match self.def().mac {
            NONE => None,
            c if c >= MEDIA => Some(MacKey::Media((c - MEDIA) as i32)),
            c => Some(MacKey::Code(c)),
        }
    }
    pub fn windows(self) -> Option<u16> {
        Some(self.def().win).filter(|c| *c != NONE)
    }
    pub fn linux(self) -> Option<u16> {
        Some(self.def().linux).filter(|c| *c != NONE)
    }
    pub fn on(self, p: Platform) -> bool {
        match p {
            Platform::Mac => self.mac().is_some(),
            Platform::Windows => self.windows().is_some(),
            Platform::Linux => self.linux().is_some(),
        }
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

// ── The other outputs ───────────────────────────────────────────────────

macro_rules! named {
    ($(#[$doc:meta])* $ty:ident { $($id:ident $name:literal,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum $ty { $($id),* }
        impl $ty {
            pub const ALL: &'static [$ty] = &[$($ty::$id),*];
            pub fn name(self) -> &'static str {
                match self { $($ty::$id => $name),* }
            }
            pub fn parse(s: &str) -> Option<$ty> {
                match s { $($name => Some($ty::$id),)* _ => None }
            }
        }
    };
}

named! {
    MouseButton {
        Left "LeftClick", Right "RightClick", Middle "MiddleClick", Back "MouseBack", Forward "MouseForward",
    }
}

named! {
    /// One notch of the mouse wheel, and more while held.
    Wheel {
        Up "ScrollUp", Down "ScrollDown",
    }
}

named! {
    /// Things every desktop can do, each in its own way.
    System {
        Overview "Overview", ShowDesktop "ShowDesktop", AppWindows "AppWindows", Launcher "Launcher",
        Keyboard "Keyboard", Back "Back", Forward "Forward", ControllerOff "ControllerOff",
    }
}

impl System {
    /// The shortcut that does it. None: the backend has to do it itself, or
    /// (the Mac's window views) has a better way.
    pub fn keys(self, p: Platform) -> Option<&'static [&'static str]> {
        use Platform::*;
        use System::*;
        Some(match (self, p) {
            // Goes to the controller, not the computer.
            (ControllerOff, _) => return None,
            (Overview, Mac) | (ShowDesktop, Mac) | (AppWindows, Mac) => return None,
            (Overview, Windows) | (AppWindows, Windows) => &["Super", "Tab"],
            (Overview, Linux) | (AppWindows, Linux) | (Launcher, Linux) => &["Super"],
            (ShowDesktop, _) => &["Super", "D"],
            (Launcher, Mac) => &["Super", "Space"],
            (Launcher, Windows) => &["Super"],
            // The Accessibility Shortcut: with only "Accessibility Keyboard"
            // ticked under System Settings > Accessibility > Shortcut, it
            // shows and hides the on-screen keyboard directly.
            (Keyboard, Mac) => &["Alt", "Super", "F5"],
            (Keyboard, Windows) => &["Super", "Ctrl", "O"],
            (Keyboard, Linux) => return None,
            (Back, Mac) => &["Super", "LeftBracket"],
            (Forward, Mac) => &["Super", "RightBracket"],
            (Back, _) => &["Alt", "Left"],
            (Forward, _) => &["Alt", "Right"],
        })
    }
}

named! {
    /// The virtual Xbox pad's buttons.
    PadButton {
        A "Xbox.A", B "Xbox.B", X "Xbox.X", Y "Xbox.Y", LB "Xbox.LB", RB "Xbox.RB", View "Xbox.View", Menu "Xbox.Menu",
        Guide "Xbox.Guide", Share "Xbox.Share", LS "Xbox.LS", RS "Xbox.RS",
        DUp "Xbox.DPad.Up", DDown "Xbox.DPad.Down", DLeft "Xbox.DPad.Left", DRight "Xbox.DPad.Right",
    }
}

named! {
    /// The virtual Xbox pad's analog ways to go.
    PadAxis {
        LT "Xbox.LT", RT "Xbox.RT",
        LUp "Xbox.LeftStick.Up", LDown "Xbox.LeftStick.Down", LLeft "Xbox.LeftStick.Left", LRight "Xbox.LeftStick.Right",
        RUp "Xbox.RightStick.Up", RDown "Xbox.RightStick.Down", RLeft "Xbox.RightStick.Left", RRight "Xbox.RightStick.Right",
    }
}

named! {
    /// The jobs a whole stick or pad can have.
    Motion {
        Pointer "Pointer", Scroll "Scroll", ScrollVertical "ScrollVertical",
        LeftStick "Xbox.LeftStick", RightStick "Xbox.RightStick",
    }
}

/// One output of a press. A chord is several.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Act {
    Key(Key),
    Mouse(MouseButton),
    Wheel(Wheel),
    System(System),
    Pad(PadButton),
    Axis(PadAxis),
}

impl Act {
    pub fn name(self) -> &'static str {
        match self {
            Act::Key(k) => k.name(),
            Act::Mouse(m) => m.name(),
            Act::Wheel(w) => w.name(),
            Act::System(s) => s.name(),
            Act::Pad(b) => b.name(),
            Act::Axis(a) => a.name(),
        }
    }

    fn parse(s: &str, p: Platform) -> Option<Act> {
        Key::parse(s, p)
            .map(Act::Key)
            .or_else(|| MouseButton::parse(s).map(Act::Mouse))
            .or_else(|| Wheel::parse(s).map(Act::Wheel))
            .or_else(|| System::parse(s).map(Act::System))
            .or_else(|| PadButton::parse(s).map(Act::Pad))
            .or_else(|| PadAxis::parse(s).map(Act::Axis))
    }

    pub fn is_modifier(self) -> bool {
        matches!(self, Act::Key(k) if k.is_modifier())
    }

    pub fn is_gamepad(self) -> bool {
        matches!(self, Act::Pad(_) | Act::Axis(_))
    }
}

impl fmt::Display for Act {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Jobs for all four directions at once: up, down, left, right.
pub const DIRECTION_SETS: &[(&str, [&str; 4])] = &[
    ("Arrows", ["Up", "Down", "Left", "Right"]),
    ("WASD", ["W", "S", "A", "D"]),
    ("Xbox.DPad", ["Xbox.DPad.Up", "Xbox.DPad.Down", "Xbox.DPad.Left", "Xbox.DPad.Right"]),
];

/// A chord: "Mod+Shift+T", "LeftClick", "Xbox.A". Err names the part that
/// isn't anything. A key this platform lacks is fine; it does nothing here.
pub fn parse_chord(text: &str, p: Platform) -> Result<Vec<Act>, String> {
    let mut acts = vec![];
    for part in text.split('+').map(str::trim) {
        let a = Act::parse(part, p).ok_or_else(|| part.to_string())?;
        if !acts.contains(&a) {
            acts.push(a);
        }
    }
    Ok(acts)
}

/// What an Xbox pad would do with this control, for `"gamepad": true`.
pub fn passthrough(c: Control) -> Option<&'static str> {
    use Control::*;
    Some(match c {
        A => "Xbox.A",
        B => "Xbox.B",
        X => "Xbox.X",
        Y => "Xbox.Y",
        LB => "Xbox.LB",
        RB => "Xbox.RB",
        View => "Xbox.View",
        Menu => "Xbox.Menu",
        LS => "Xbox.LS",
        RS => "Xbox.RS",
        Guide => "Xbox.Guide",
        Share => "Xbox.Share",
        LT => "Xbox.LT",
        RT => "Xbox.RT",
        DUp => "Xbox.DPad.Up",
        DDown => "Xbox.DPad.Down",
        DLeft => "Xbox.DPad.Left",
        DRight => "Xbox.DPad.Right",
        LeftStick => "Xbox.LeftStick",
        RightStick => "Xbox.RightStick",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_round_trip() {
        let mut names: Vec<String> = KEYS.iter().map(|k| k.name.to_lowercase()).collect();
        names.extend(MouseButton::ALL.iter().map(|x| x.name().to_lowercase()));
        names.extend(Wheel::ALL.iter().map(|x| x.name().to_lowercase()));
        names.extend(System::ALL.iter().map(|x| x.name().to_lowercase()));
        names.extend(PadButton::ALL.iter().map(|x| x.name().to_lowercase()));
        names.extend(PadAxis::ALL.iter().map(|x| x.name().to_lowercase()));
        names.extend(Motion::ALL.iter().map(|x| x.name().to_lowercase()));
        names.extend(DIRECTION_SETS.iter().map(|x| x.0.to_lowercase()));
        names.extend(["mod", "cmd", "win", "option", "control", "none"].map(String::from));
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(n, names.len());
        for k in Key::all() {
            assert_eq!(Key::parse(k.name(), Platform::Linux), Some(k));
        }
        assert!(KEYS.len() < 256);
    }

    #[test]
    fn codes_by_platform() {
        let key = |s| Key::parse(s, Platform::Mac).unwrap();
        assert_eq!(key("q").mac(), Some(MacKey::Code(0x0C)));
        assert_eq!(key("F11").windows(), Some(0x7A));
        assert_eq!(key("VolumeUp").mac(), Some(MacKey::Media(0)));
        assert_eq!(key("F24").mac(), None);
        assert_eq!(key("Super").linux(), Some(125));
        assert!(key("Cmd").is_modifier() && !key("A").is_modifier());
        assert!(KEYS[8].name == "A");
    }

    #[test]
    fn chords() {
        let names = |t, p| parse_chord(t, p).map(|v| v.iter().map(|a| a.name()).collect::<Vec<_>>());
        assert_eq!(names("Mod+Shift+T", Platform::Mac), Ok(vec!["Super", "Shift", "T"]));
        assert_eq!(names("Mod+C", Platform::Windows), Ok(vec!["Ctrl", "C"]));
        assert_eq!(names("Xbox.A", Platform::Linux), Ok(vec!["Xbox.A"]));
        assert_eq!(names("Mod+Nope", Platform::Mac), Err("Nope".into()));
    }

    #[test]
    fn shortcuts_exist() {
        for s in System::ALL {
            for p in Platform::ALL {
                for k in s.keys(p).into_iter().flatten() {
                    assert!(Key::parse(k, p).unwrap().on(p), "{s:?} on {p:?}: {k}");
                }
            }
        }
        for c in Control::ALL {
            if let Some(x) = passthrough(*c) {
                assert!(Motion::parse(x).is_some() || parse_chord(x, Platform::Mac).is_ok());
            }
        }
    }
}
