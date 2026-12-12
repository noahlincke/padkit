//! Outputs in people's words: "Mod+C" is ⌘C on a Mac, "Overview" is Mission
//! Control.

use padkit_core::action::{Key, MouseButton, PadAxis, PadButton, System, Wheel};
use padkit_core::layout::whole_choices;
use padkit_core::{Control, Platform};

const MAC: bool = cfg!(target_os = "macos");

/// One output of a layout, for people.
pub fn say(text: &str) -> String {
    // A modifier alone is clearer as a word than as a symbol.
    match text {
        "Shift" | "Ctrl" | "Alt" | "Super" | "Cmd" | "Mod" if MAC => {
            return match text {
                "Shift" => "Shift",
                "Ctrl" => "Control",
                "Alt" => "Option",
                _ => "Command",
            }
            .into();
        }
        _ => {}
    }
    let parts: Vec<String> = text.split('+').map(|p| part(p.trim())).collect();
    let symbols = |p: &String| p.chars().count() == 1;
    // Mac menus write ⌘⇧T; other systems Ctrl+Shift+T.
    let sep = if MAC && parts.len() > 1 && parts[..parts.len() - 1].iter().all(symbols) { "" } else { "+" };
    parts.join(sep)
}

/// Every output of a control at once.
pub fn say_all(texts: &[String]) -> String {
    texts.iter().map(|t| say(t)).collect::<Vec<_>>().join(" + ")
}

fn part(p: &str) -> String {
    if let Some(s) = System::parse(p) {
        return system(s).into();
    }
    if let Some(x) = p.strip_prefix("Xbox.") {
        let x = x
            .replace("DPad", "D-pad")
            .replace("LeftStick", "left stick")
            .replace("RightStick", "right stick");
        return format!("Xbox {}", arrows(&x.replace('.', " ")));
    }
    if MAC {
        match p {
            "Mod" | "Cmd" | "Super" | "Win" => return "⌘".into(),
            "Shift" => return "⇧".into(),
            "Alt" | "Option" => return "⌥".into(),
            "Ctrl" | "Control" => return "⌃".into(),
            _ => {}
        }
    }
    match p {
        "Mod" | "Control" => "Ctrl",
        "Cmd" | "Super" | "Win" if cfg!(windows) => "Win",
        "LeftClick" => "Left click",
        "RightClick" => "Right click",
        "MiddleClick" => "Middle click",
        "MouseBack" => "Mouse back",
        "MouseForward" => "Mouse forward",
        "Pointer" => "Move pointer",
        "Scroll" => "Scroll",
        "ScrollVertical" => "Scroll up/down",
        "Arrows" => "Arrow keys",
        "WASD" => "WASD",
        "Walk" => "Walk (click to move)",
        "Aim" => "Aim (click to move)",
        "Up" => "↑",
        "Down" => "↓",
        "Left" => "←",
        "Right" => "→",
        "Minus" => "−",
        "Equals" => "=",
        "LeftBracket" => "[",
        "RightBracket" => "]",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "Grave" => "`",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "PlayPause" => "Play/pause",
        _ => return spaced(p),
    }
    .into()
}

fn arrows(s: &str) -> String {
    s.replace(" Up", " ↑").replace(" Down", " ↓").replace(" Left", " ←").replace(" Right", " →")
}

/// PageUp → Page up.
fn spaced(p: &str) -> String {
    let mut out = String::new();
    for (i, c) in p.chars().enumerate() {
        let lower = out.ends_with(|c: char| c.is_lowercase());
        if i > 0 && c.is_uppercase() && lower {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn system(s: System) -> &'static str {
    match (s, Platform::current()) {
        (System::Overview, Platform::Mac) => "Mission Control",
        (System::Overview, Platform::Windows) => "Task View",
        (System::Overview, Platform::Linux) => "Overview",
        (System::ShowDesktop, _) => "Show desktop",
        (System::AppWindows, _) => "This app's windows",
        (System::Launcher, Platform::Mac) => "Spotlight",
        (System::Launcher, Platform::Windows) => "Start menu",
        (System::Launcher, Platform::Linux) => "App launcher",
        (System::Keyboard, _) => "On-screen keyboard",
        (System::Back, _) => "Go back",
        (System::Forward, _) => "Go forward",
        (System::ControllerOff, _) => "Steam Controller off",
    }
}

/// One line of the action list.
#[derive(Clone)]
pub struct Choice {
    pub text: String,
    pub label: String,
    pub group: &'static str,
}

/// Everything a control could do.
pub fn choices(c: Control) -> Vec<Choice> {
    let choice = |text: &str, group| Choice { text: text.into(), label: say(text), group };
    if c.is_whole() {
        return whole_choices(c).into_iter().map(|t| choice(t, "Whole")).collect();
    }
    let here = Platform::current();
    let mut v: Vec<Choice> = MouseButton::ALL.iter().map(|m| choice(m.name(), "Mouse")).collect();
    v.extend(Wheel::ALL.iter().map(|w| choice(w.name(), "Mouse")));
    let systems = System::ALL.iter().filter(|s| !(**s == System::Keyboard && here == Platform::Linux));
    v.extend(systems.map(|s| choice(s.name(), "Computer")));
    for (text, label) in [
        ("Mod+C", "Copy"),
        ("Mod+V", "Paste"),
        ("Mod+X", "Cut"),
        ("Mod+Z", "Undo"),
        ("Mod+Shift+Z", "Redo"),
        ("Mod+A", "Select all"),
        ("Mod+S", "Save"),
        ("Mod+F", "Find"),
        ("Mod+T", "New tab"),
        ("Mod+W", "Close tab"),
        ("Ctrl+Tab", "Next tab"),
        ("Ctrl+Shift+Tab", "Previous tab"),
        ("Mod+R", "Reload"),
    ] {
        v.push(Choice { text: text.into(), label: label.into(), group: "Shortcuts" });
    }
    v.extend(PadButton::ALL.iter().map(|b| choice(b.name(), "Xbox controller")));
    v.extend(PadAxis::ALL.iter().map(|b| choice(b.name(), "Xbox controller")));
    v.extend(Key::all().filter(|k| k.on(here)).map(|k| choice(k.name(), "Keyboard")));
    v
}

/// The choices that fit a search, best first. Anything that already reads as
/// an output ("mod+shift+t") comes first.
pub fn search(c: Control, query: &str) -> Vec<Choice> {
    let all = choices(c);
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return all;
    }
    let score = |c: &Choice| {
        let (l, t) = (c.label.to_lowercase(), c.text.to_lowercase());
        let last = t.rsplit('.').next().unwrap_or_default().to_string();
        if l == q || t == q || last == q {
            0
        } else if l.starts_with(&q) || t.starts_with(&q) {
            1
        } else if l.split([' ', '-']).any(|w| w.starts_with(&q)) {
            2
        } else if q
            .split_whitespace()
            .all(|w| l.contains(w) || t.contains(w) || c.group.to_lowercase().contains(w))
        {
            3
        } else {
            9
        }
    };
    let mut v: Vec<(i32, Choice)> = all.into_iter().map(|c| (score(&c), c)).filter(|s| s.0 < 9).collect();
    v.sort_by_key(|s| s.0);
    let mut v: Vec<Choice> = v.into_iter().map(|s| s.1).collect();
    if let Some(text) = typed(c, query) {
        if !v.iter().any(|c| c.text == text) {
            v.insert(0, Choice { label: say(&text), text, group: "As typed" });
        }
    }
    v
}

/// "ctrl + shift + t" as the layout writes it.
fn typed(c: Control, query: &str) -> Option<String> {
    if c.is_whole() || !query.contains('+') {
        return None;
    }
    let parts: Option<Vec<String>> = query
        .split('+')
        .map(|p| {
            let p = p.trim();
            let modifier =
                ["Mod", "Cmd", "Win", "Option", "Control"].into_iter().find(|m| m.eq_ignore_ascii_case(p));
            modifier
                .map(String::from)
                .or_else(|| Key::parse(p, Platform::current()).map(|k| k.name().into()))
                .or_else(|| {
                    MouseButton::ALL
                        .iter()
                        .find(|m| m.name().eq_ignore_ascii_case(p))
                        .map(|m| m.name().into())
                })
        })
        .collect();
    Some(parts?.join("+"))
}

/// What a press of real keys is called in a layout, from SDL's names.
pub fn recorded(sdl: &str, [gui, ctrl, alt, shift]: [bool; 4]) -> Option<String> {
    let key = match sdl {
        "Return" => "Enter",
        "Escape" => "Esc",
        "-" => "Minus",
        "=" => "Equals",
        "[" => "LeftBracket",
        "]" => "RightBracket",
        "\\" => "Backslash",
        ";" => "Semicolon",
        "'" => "Quote",
        "`" => "Grave",
        "," => "Comma",
        "." => "Period",
        "/" => "Slash",
        "Keypad Enter" => "Enter",
        "Keypad +" => "NumAdd",
        "Keypad -" => "NumSubtract",
        "Keypad *" => "NumMultiply",
        "Keypad /" => "NumDivide",
        "Keypad ." => "NumPeriod",
        k => k,
    };
    let key = key.strip_prefix("Keypad ").map_or(key.replace(' ', ""), |n| format!("Num{n}"));
    let key = Key::parse(&key, Platform::current()).filter(|k| !k.is_modifier())?;
    let mut parts = vec![];
    // The main shortcut key under the name every system understands.
    if if MAC { gui } else { ctrl } {
        parts.push("Mod")
    }
    if !MAC && gui {
        parts.push("Win")
    }
    if MAC && ctrl {
        parts.push("Ctrl")
    }
    if alt {
        parts.push("Alt")
    }
    if shift {
        parts.push("Shift")
    }
    parts.push(key.name());
    Some(parts.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use padkit_core::action::{Motion, DIRECTION_SETS};
    use padkit_core::layout::valid_output;

    #[test]
    fn every_choice_is_one_a_layout_takes() {
        for c in [Control::A, Control::LUp, Control::LeftStick, Control::RightPad, Control::DPad] {
            for x in choices(c) {
                assert!(valid_output(c.name(), &x.text, Platform::current()), "{c}: {}", x.text);
                assert!(!x.label.is_empty() && !x.label.contains("Xbox."), "{}", x.label);
            }
        }
        for (_, set) in DIRECTION_SETS {
            assert!(set.iter().all(|s| !say(s).is_empty()));
        }
        assert!(Motion::ALL.iter().all(|m| !say(m.name()).is_empty()));
    }

    #[test]
    fn searching() {
        let first = |q| search(Control::A, q)[0].text.clone();
        assert_eq!(first("copy"), "Mod+C");
        assert_eq!(first("esc"), "Esc");
        assert_eq!(first("f5"), "F5");
        assert_eq!(first("ctrl+shift+t"), "Ctrl+Shift+T");
        assert_eq!(first("mod + k"), "Mod+K");
        assert!(search(Control::A, "xbox a").iter().any(|c| c.text == "Xbox.A"));
        assert!(search(Control::A, "qqqq").is_empty());
        assert_eq!(search(Control::LeftStick, "wa")[0].text, "WASD");
    }

    #[test]
    fn recording_real_keys() {
        let main = if MAC { [true, false, false, true] } else { [false, true, false, true] };
        assert_eq!(recorded("T", main).as_deref(), Some("Mod+Shift+T"));
        assert_eq!(recorded("Left Shift", [false; 4]), None);
        assert_eq!(recorded("Keypad 5", [false; 4]).as_deref(), Some("Num5"));
        assert_eq!(recorded("PageUp", [false; 4]).as_deref(), Some("PageUp"));
        assert_eq!(recorded("Escape", [false; 4]).as_deref(), Some("Esc"));
    }

    #[test]
    fn words() {
        assert_eq!(say("PageUp"), "Page up");
        assert_eq!(say("Xbox.DPad.Up"), "Xbox D-pad ↑");
        assert_eq!(say("Mod+Shift+T"), if MAC { "⌘⇧T" } else { "Ctrl+Shift+T" });
        assert_eq!(say("Num5"), "Num5");
    }
}
