//! The engine, driven through the layouts padkit ships: the starting layout
//! and the game library.

use padkit_core::action::{Act, PadButton, System};
use padkit_core::control::Control::{self, *};
use padkit_core::engine::Output::{Down, Move, Place, Scroll, Up};
use padkit_core::engine::{Engine, InputFrame, Output};
use padkit_core::layout::{Layout, Profile};
use padkit_core::matcher::{profile_for, AppInfo, Why};
use padkit_core::tracker::Touch;
use padkit_core::xbox::{self, PadState};
use padkit_core::{library, Platform};

const START: &str = include_str!("../../../layouts/default.json");

fn start(p: Platform) -> Layout {
    Layout::parse(START, p).unwrap()
}
fn own(p: Platform, name: &str) -> Profile {
    start(p).profile(name).unwrap().clone()
}
fn game(p: Platform, name: &str) -> Profile {
    let g = library::get().games.iter().find(|g| g.name == name).unwrap();
    start(p).suggested(&g.profile_spec()).unwrap()
}
fn one(json: &str) -> Profile {
    Layout::parse(&format!(r#"{{"profiles": [{json}]}}"#), Platform::Mac).unwrap().default_profile().clone()
}

/// Drives an engine with a held-button set and a clock.
struct Pad {
    e: Engine,
    f: InputFrame,
    now: f64,
}

impl Pad {
    fn new(p: Profile) -> Pad {
        Pad { e: Engine::new(p), f: InputFrame::default(), now: 0.0 }
    }
    fn at(&mut self, t: f64, press: &[Control], release: &[Control], axes: &[(&str, f64)]) -> Vec<Output> {
        self.now = t;
        press.iter().for_each(|c| self.f.buttons.insert(*c));
        release.iter().for_each(|c| self.f.buttons.remove(*c));
        for (k, v) in axes {
            match ["LX", "LY", "RX", "RY"].iter().position(|n| n == k) {
                Some(i) => self.f.sticks[i] = *v,
                None => self.f.triggers[(*k == "RT") as usize] = *v,
            }
        }
        self.e.tick(&self.f.clone(), t)
    }
    fn press(&mut self, t: f64, b: &[Control]) -> Vec<Output> {
        self.at(t, b, &[], &[])
    }
    fn release(&mut self, t: f64, b: &[Control]) -> Vec<Output> {
        self.at(t, &[], b, &[])
    }
    fn axes(&mut self, t: f64, a: &[(&str, f64)]) -> Vec<Output> {
        self.at(t, &[], &[], a)
    }
    fn tick(&mut self, t: f64) -> Vec<Output> {
        self.at(t, &[], &[], &[])
    }
    fn touch(&mut self, t: f64, pad: usize, touch: Option<Touch>) -> Vec<Output> {
        self.f.touches[pad] = touch;
        self.tick(t)
    }
    /// Ticks every 4 ms up to t, returning everything emitted on the way.
    fn run(&mut self, t: f64) -> Vec<Output> {
        let mut out = vec![];
        while self.now + 0.004 <= t + 1e-9 {
            out.extend(self.tick(self.now + 0.004));
        }
        out
    }
    fn layers(&self) -> Vec<&str> {
        self.e.engaged_layers()
    }
    fn xbox(&self) -> Vec<PadButton> {
        PadButton::ALL.iter().copied().filter(|b| self.e.pad_state().has(*b)).collect()
    }
}

/// Presses and actions as text: "+Super", "-Tab", "Overview".
fn keys(out: Vec<Output>) -> Vec<String> {
    out.into_iter()
        .filter_map(|o| match o {
            Down(a) => Some(format!("+{a}")),
            Up(a) => Some(format!("-{a}")),
            Output::System(s) => Some(s.name().into()),
            _ => None,
        })
        .collect()
}
fn places(out: &[Output]) -> Vec<Output> {
    out.iter().filter(|o| matches!(o, Place { .. })).cloned().collect()
}
fn act(s: &str) -> Act {
    padkit_core::action::parse_chord(s, Platform::Windows).unwrap()[0]
}
const NOTHING: [&str; 0] = [];

// ── Layouts ─────────────────────────────────────────────────────────────

#[test]
fn starting_layout_works_everywhere() {
    for p in Platform::ALL {
        let l = start(p);
        // Linux has no standard on-screen keyboard to open.
        let known = l.notes.iter().filter(|n| !n.contains("Linux has no Keyboard")).count();
        assert_eq!(known, 0, "{p:?}: {:?}", l.notes);
        // Its layers are the library's, so a fix in one isn't missed in the other.
    }
    let v: serde_json::Value = serde_json::from_str(START).unwrap();
    assert_eq!(v["layers"].as_object().unwrap(), &library::get().layers);
}

#[test]
fn platforms_differ_where_they_should() {
    let mut p = Pad::new(own(Platform::Windows, "Desktop"));
    p.press(0.0, &[Guide]);
    p.run(0.15);
    assert_eq!(keys(p.press(0.2, &[RB])), ["+Alt", "+Tab"]);
    let l = r#"{"name": "D", "default": true, "map": {"A": "Mod+C", "B": {"windows": "F1"}}}"#;
    let text = format!(r#"{{"profiles": [{l}, {{"name": "M", "on": ["mac"]}}]}}"#);
    let [mac, win] = [Platform::Mac, Platform::Windows].map(|p| Layout::parse(&text, p).unwrap());
    assert_eq!((mac.profiles.len(), win.profiles.len()), (2, 1));
    assert_eq!(mac.default_profile().map.press(A)[0].name(), "Super");
    assert_eq!(win.default_profile().map.press(A)[0].name(), "Ctrl");
    assert!(!mac.default_profile().map.claims(B) && win.default_profile().map.claims(B));
}

#[test]
fn bad_layouts_say_what_is_wrong() {
    let err = |p: &str| {
        Layout::parse(&format!(r#"{{"profiles": [{{"name": "D", "default": true, {p}}}]}}"#), Platform::Mac)
            .unwrap_err()
            .0
    };
    assert_eq!(err(r#""map": {"Nope": "A"}"#), "D: no control is called Nope");
    assert_eq!(err(r#""map": {"A": "Ctrl+Nope"}"#), "D/A: nothing is called Nope");
    assert!(err(r#""map": {"LeftStick": "A"}"#).contains("LeftStick can be Pointer"));
    assert!(err(r#""map": {"LeftPad": "WASD"}"#).contains("LeftPad can be"));
    assert_eq!(err(r#""bogus": 1"#), "D: unknown setting bogus");
    assert_eq!(err(r#""layers": ["Nope"]"#), "D: no layer is called Nope");
    assert!(err(r#""layers": [{"name": "L", "map": {}}]"#).contains("needs a \"hold\""));
    assert!(err(r#""layers": [{"name": "L", "hold": "L4", "in": "X"}]"#).contains("is in X"));
    for bad in [
        r#"{"walk": "LeftStick", "aim": "LeftStick"}"#,
        r#"{"with": "Wheel"}"#,
        r#"{"repeatMs": 5}"#,
        r#"{"aimRadius": [0.4, 0.1]}"#,
        r#"{"pauseAfter": ["Nope"]}"#,
        r#"{"bogus": 1}"#,
    ] {
        assert!(err(&format!(r#""clickToMove": {bad}"#)).starts_with("D/clickToMove"), "{bad}");
    }
    assert!(Layout::parse(r#"{"profiles": [{"name": "D"}]}"#, Platform::Mac)
        .unwrap_err()
        .0
        .contains("default"));
    assert!(
        Layout::parse(r#"{"blocks": {}, "profiles": []}"#, Platform::Mac).unwrap_err().0.contains("0.2"),
        "the old format says so"
    );
}

#[test]
fn profile_settings_lie_over_the_layouts() {
    let l = Layout::parse(
        r#"{"settings": {"pointerSpeed": 900, "tapMs": 300},
            "profiles": [{"name": "D", "default": true}, {"name": "G", "settings": {"pointerSpeed": 2000}}]}"#,
        Platform::Mac,
    )
    .unwrap();
    let g = &l.profile("G").unwrap().settings;
    assert_eq!((g.pointer_speed, g.tap_ms, l.settings.pointer_speed), (2000.0, 300.0, 900.0));
}

// ── The desktop ─────────────────────────────────────────────────────────

#[test]
fn desktop_uses_every_button_and_no_gamepad() {
    for platform in Platform::ALL {
        let d = own(platform, "Desktop");
        for c in Control::ALL.iter().filter(|c| !matches!(c, L4 | R4 | Guide | DPad | LPadClick | LPadTap)) {
            assert!(d.map.claims(*c), "{c}");
        }
        let mut p = Pad::new(d);
        p.at(0.0, &[A, DUp], &[], &[("LX", 1.0)]);
        assert_eq!(*p.e.pad_state(), PadState::default());
    }
    let mut p = Pad::new(own(Platform::Mac, "Desktop"));
    assert_eq!(keys(p.press(0.0, &[DUp])), ["+Up"]);
    assert_eq!(keys(p.release(0.1, &[DUp])), ["-Up"]);
    assert_eq!(keys(p.press(0.2, &[LB])), ["+Ctrl", "+Shift", "+Tab"]);
    assert_eq!(keys(p.release(0.3, &[LB])), ["-Tab", "-Ctrl", "-Shift"]);
    assert_eq!(keys(p.axes(0.4, &[("LT", 1.0)])), ["+LeftClick"]);
}

#[test]
fn a_stick_scrolls_the_way_it_points() {
    let mut p = Pad::new(own(Platform::Mac, "Desktop"));
    p.tick(0.0);
    let out = p.axes(0.004, &[("LY", 1.0), ("LX", 1.0)]);
    let scroll = out.iter().find_map(|o| if let Scroll(x, y) = o { Some((*x, *y)) } else { None }).unwrap();
    assert!(scroll.1 < 0.0 && scroll.0 < 0.0, "down and right, in CGEvent's sense: {scroll:?}");
}

#[test]
fn pressure_double_click_rearms_without_lifting() {
    let mut pad = Pad::new(own(Platform::Mac, "Gamepad"));
    pad.f.touches[1] = Some(Touch::new(0.5, 0.5));
    for (time, pressure, expected) in [
        (0.0, 0.04, ""),
        (0.01, 0.11, "+LeftClick"),
        (0.02, 0.08, ""),
        (0.03, 0.05, "-LeftClick"),
        (0.06, 0.12, "+LeftClick"),
        (0.08, 0.02, "-LeftClick"),
    ] {
        pad.f.pad_pressure[1] = pressure;
        assert_eq!(keys(pad.tick(time)).join(","), expected);
        assert_eq!(pad.e.click_feedback(), [false, expected == "+LeftClick"]);
    }
    assert_eq!(keys(pad.touch(0.09, 1, None)), NOTHING);
}

#[test]
fn pressure_respects_palms_and_hardware_only_mode() {
    let mut pad = Pad::new(own(Platform::Mac, "Gamepad"));
    pad.f.pad_pressure[1] = 0.5;
    pad.f.touches[1] = Some(Touch::new(0.5, 0.5));
    pad.press(0.0, &[A, RPadClick]);
    assert!(!pad.e.digital().has(RPadClick));
    assert_eq!(pad.e.click_feedback(), [false; 2]);
    let mut profile = own(Platform::Windows, "Gamepad");
    profile.settings.pad_click_pressure = 0.0;
    profile.settings.pad_click_haptics = false;
    let mut pad = Pad::new(profile);
    pad.f.pad_pressure[1] = 0.9;
    assert_eq!(keys(pad.touch(0.0, 1, Some(Touch::new(0.5, 0.5)))), NOTHING);
    assert_eq!(keys(pad.press(0.01, &[RPadClick])), ["+LeftClick"]);
    assert_eq!(pad.e.click_feedback(), [false; 2]);
}

#[test]
fn right_pad_mouse_and_tap() {
    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    p.touch(0.0, 1, Some(Touch::new(0.5, 0.5)));
    match p.touch(0.004, 1, Some(Touch::new(0.52, 0.49))).last() {
        Some(Move(dx, dy)) => assert!(*dx > 0.0 && *dy < 0.0),
        o => panic!("no move: {o:?}"),
    }
    p.touch(0.008, 1, None);
    p.run(0.9);
    p.touch(1.0, 1, Some(Touch::new(0.3, 0.3)));
    p.touch(1.05, 1, Some(Touch::new(0.301, 0.3)));
    assert_eq!(keys(p.touch(1.08, 1, None)), ["+LeftClick"], "a light tap clicks");
    assert_eq!(keys(p.run(1.2)), ["-LeftClick"]);
    p.touch(2.0, 1, Some(Touch::new(0.3, 0.3)));
    p.touch(2.4, 1, Some(Touch::new(0.3, 0.3)));
    assert_eq!(keys(p.touch(2.41, 1, None)), NOTHING, "a long touch is not a tap");
    p.f.touches[1] = Some(Touch::new(0.3, 0.3));
    p.press(3.0, &[RPadClick]);
    assert_eq!(keys(p.release(3.03, &[RPadClick])), ["-LeftClick"]);
    assert_eq!(keys(p.touch(3.05, 1, None)), NOTHING, "a real pad press is the click, not a tap");
}

#[test]
fn the_right_pad_is_a_mouse_everywhere() {
    for platform in Platform::ALL {
        let layout = start(platform);
        let games = library::get().games.iter().map(|g| layout.suggested(&g.profile_spec()).unwrap());
        for profile in layout.profiles.iter().cloned().chain(games) {
            // In every layer too, held before the finger lands.
            for hold in [None, Some(Guide), Some(L4), Some(R4)] {
                let mut p = Pad::new(profile.clone());
                p.press(0.0, &hold.into_iter().collect::<Vec<_>>());
                p.run(0.5);
                p.touch(0.6, 1, Some(Touch::new(0.5, 0.5)));
                let out = p.touch(0.604, 1, Some(Touch::new(0.52, 0.5)));
                assert!(
                    out.iter().any(|o| matches!(o, Move(x, _) if *x > 0.0)),
                    "{} {hold:?}: {out:?}",
                    profile.name
                );
            }
        }
    }
}

#[test]
fn a_thumb_resting_on_a_pad_is_not_the_mouse() {
    let moved = |out: &[Output]| out.iter().any(|o| matches!(o, Move(..)));
    let mut p = Pad::new(game(Platform::Mac, "Path of Exile 2"));
    p.press(0.0, &[A]);
    p.touch(0.1, 1, Some(Touch::new(0.5, 0.5)));
    p.release(0.2, &[A]);
    assert!(!moved(&p.touch(0.5, 1, Some(Touch::new(0.6, 0.5)))), "it landed while A was down");
    assert_eq!(keys(p.touch(0.52, 1, None)), NOTHING, "and lifting it is no tap");
    p.touch(1.0, 1, Some(Touch::new(0.5, 0.5)));
    assert!(moved(&p.touch(1.01, 1, Some(Touch::new(0.55, 0.5)))), "a touch of its own moves");
    p.press(1.02, &[Y]);
    assert!(!moved(&p.touch(1.03, 1, Some(Touch::new(0.6, 0.5)))), "pressing Y stops it");
    p.release(1.1, &[Y]);
    p.touch(1.2, 1, None);
    p.axes(2.0, &[("RX", 1.0)]);
    p.axes(2.1, &[("RX", 0.0)]);
    p.touch(2.2, 1, Some(Touch::new(0.5, 0.5)));
    assert!(!moved(&p.touch(2.21, 1, Some(Touch::new(0.55, 0.5)))), "just off the right stick");

    let mut d = Pad::new(own(Platform::Mac, "Desktop"));
    d.press(0.0, &[A]);
    d.touch(0.1, 1, Some(Touch::new(0.5, 0.5)));
    assert!(moved(&d.touch(0.11, 1, Some(Touch::new(0.55, 0.5)))), "not on the desktop");
}

#[test]
fn left_pad_scrolls_up_and_down_only() {
    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    p.touch(0.0, 0, Some(Touch::new(0.5, 0.5)));
    match p.touch(0.004, 0, Some(Touch::new(0.55, 0.55))).last() {
        Some(Scroll(dx, dy)) => assert!(*dy > 0.0 && *dx == 0.0, "natural scrolling"),
        o => panic!("no scroll: {o:?}"),
    }
}

#[test]
fn a_gamepad_profile_shows_what_it_passes_on() {
    let p = own(Platform::Mac, "Gamepad");
    let shown = |k: &str| p.shown(None, k).0.join(",");
    assert_eq!(shown("LeftStick"), "Xbox.LeftStick");
    assert_eq!(shown("LeftStick.Up"), "Xbox.LeftStick.Up");
    assert_eq!(shown("DPad"), "Xbox.DPad");
    assert_eq!(shown("DPad.Left"), "Xbox.DPad.Left");
    let grips = game(Platform::Mac, "Elden Ring");
    assert_eq!(grips.shown(None, "DPad").0, ["Xbox.DPad"]);
}

#[test]
fn wheel_buttons_turn_one_notch_then_keep_turning() {
    let mut p = Pad::new(game(Platform::Windows, "Counter-Strike 2"));
    let notches = |out: &[Output]| out.iter().filter(|o| matches!(o, Output::Notch(-1))).count();
    assert_eq!(notches(&p.press(0.0, &[RB])), 1);
    assert_eq!(notches(&p.run(0.25)), 0, "one press is one notch");
    assert!((2..9).contains(&notches(&p.run(0.7))), "held, it keeps turning");
    p.release(0.71, &[RB]);
    assert_eq!(notches(&p.run(1.5)), 0);
}

// ── The Guide layer ─────────────────────────────────────────────────────

#[test]
fn app_switcher() {
    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    assert_eq!(p.press(0.0, &[Guide]), []);
    assert_eq!(keys(p.run(0.15)), NOTHING, "holding Guide alone sends nothing");
    assert_eq!(p.layers(), ["System"]);
    assert_eq!(keys(p.press(0.2, &[RB])), ["+Super", "+Tab"], "Cmd before Tab");
    assert_eq!(p.layers(), ["System", "App switcher"]);
    assert_eq!(keys(p.release(0.25, &[RB])), ["-Tab"]);
    assert_eq!(keys(p.run(0.9)), NOTHING, "Cmd stays down; no auto-cancel after a Tab");
    assert_eq!(keys(p.press(0.95, &[RB])), ["+Tab"], "a second RB is a second Tab");
    assert_eq!(keys(p.release(1.0, &[RB])), ["-Tab"]);
    assert_eq!(keys(p.press(1.1, &[LB])), ["+Shift", "+Tab"], "LB is Shift+Tab");
    assert_eq!(keys(p.release(1.15, &[LB])), ["-Tab", "-Shift"]);
    assert_eq!(keys(p.axes(1.2, &[("LT", 1.0)])), ["+LeftClick"], "the System layer's LT still answers");
    p.axes(1.22, &[("LT", 0.0)]);
    assert_eq!(keys(p.release(1.3, &[Guide])), ["-Super"], "letting go of Guide picks; no tap");
    assert!(p.layers().is_empty());
    assert!(p.run(2.0).is_empty());
}

#[test]
fn guide_then_a_button_before_the_delay_is_a_hold() {
    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    p.press(0.0, &[Guide]);
    assert_eq!(keys(p.press(0.03, &[RB])), ["+Super", "+Tab"]);
    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    p.press(0.0, &[Guide]);
    assert_eq!(keys(p.press(0.02, &[B])), ["+Esc"]);
    p.release(0.1, &[Guide, B]);
    p.run(0.3);
    assert!(p.xbox().is_empty(), "not a tap");
}

#[test]
fn guide_and_y_turn_the_controller_off() {
    for game in ["Desktop", "Gamepad"] {
        let mut p = Pad::new(own(Platform::Mac, game));
        p.press(0.0, &[Guide]);
        p.run(0.3);
        assert_eq!(p.press(0.31, &[Y]), [Output::System(System::ControllerOff)], "{game}");
        assert!(p.run(2.0).is_empty(), "once");
    }
}

#[test]
fn a_tap_of_guide() {
    let mut p = Pad::new(own(Platform::Mac, "Desktop"));
    p.press(0.0, &[Guide]);
    assert_eq!(p.release(0.06, &[Guide]), [Output::System(System::Keyboard)]);
    assert!(p.run(0.9).is_empty(), "once");
    p.press(1.0, &[Guide]);
    p.run(1.2);
    assert_eq!(p.layers(), ["System"]);
    assert_eq!(
        p.release(1.22, &[Guide]),
        [Output::System(System::Keyboard)],
        "past the hold delay but short: still a tap"
    );
    p.press(2.0, &[Guide]);
    p.run(2.6);
    assert_eq!(p.release(2.65, &[Guide]), [], "a long hold is not");

    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    p.press(0.0, &[Guide]);
    assert!(p.xbox().is_empty());
    p.release(0.06, &[Guide]);
    assert_eq!(p.xbox(), [PadButton::Guide], "in a game it is the Xbox button");
    p.run(0.09);
    assert_eq!(p.xbox(), [PadButton::Guide], "long enough for a game to see");
    p.run(0.2);
    assert!(p.xbox().is_empty());
}

#[test]
fn system_layer() {
    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    p.press(0.0, &[Guide]);
    p.run(0.2);
    assert_eq!(keys(p.press(0.25, &[A])), ["+Enter"]);
    assert_eq!(keys(p.release(0.3, &[A])), ["-Enter"]);
    assert_eq!(
        keys(p.press(0.35, &[Menu, R4])),
        ["Overview", "Forward"],
        "Guide + R4 is forward, not Numbers"
    );
    assert_eq!(p.layers(), ["System"]);
    p.release(0.45, &[R4, Menu]);
    assert_eq!(keys(p.axes(0.5, &[("RT", 1.0)])), ["+RightClick"]);
    p.at(0.6, &[L5, LS], &[], &[("LX", 1.0)]);
    assert_eq!(*p.e.pad_state(), PadState::default(), "the gamepad is silent, mapped here or not");
}

// ── Buttons with two jobs ───────────────────────────────────────────────

#[test]
fn tap_and_hold() {
    let mut p = Pad::new(one(r#"{"name": "T", "default": true, "map": {"X": "1", "X.Tap": "2", "Y": "3"}}"#));
    assert_eq!(keys(p.press(0.0, &[X])), NOTHING, "it could be either");
    assert_eq!(keys(p.release(0.1, &[X])), ["+2"]);
    assert_eq!(keys(p.run(0.3)), ["-2"]);
    p.press(1.0, &[X]);
    assert_eq!(keys(p.run(1.3)), ["+1"], "held");
    assert_eq!(keys(p.release(1.4, &[X])), ["-1"]);
    p.press(2.0, &[X]);
    assert_eq!(keys(p.press(2.05, &[Y])), ["+1", "+3"], "another button settles it");
    assert_eq!(keys(p.release(2.1, &[X])), ["-1"]);
}

#[test]
fn held_button_stays_silent_across_layer_change() {
    let mut p = Pad::new(game(Platform::Mac, "Path of Exile"));
    assert_eq!(keys(p.axes(0.0, &[("RT", 1.0)])), ["+T"]);
    p.press(0.05, &[Guide]);
    assert_eq!(keys(p.run(0.2)), ["-T"], "T lets go; no right click from the held trigger");
    assert_eq!(keys(p.axes(0.25, &[("RT", 0.0)])), NOTHING);
    assert_eq!(keys(p.axes(0.3, &[("RT", 1.0)])), ["+RightClick"]);
}

#[test]
fn a_held_button_whose_job_stays_carries_on() {
    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    p.axes(0.0, &[("RT", 1.0)]);
    p.press(0.1, &[X]);
    p.press(0.2, &[R4]);
    assert_eq!(p.layers(), ["Numbers"]);
    assert_eq!(p.e.pad_state().triggers[1], 1.0, "still accelerating");
    assert!(p.xbox().is_empty(), "X has a new job, and waits for a new press");
    assert_eq!(keys(p.tick(0.21)), NOTHING);
    p.release(0.3, &[X]);
    assert_eq!(keys(p.press(0.4, &[X])), ["+1"]);
}

// ── Toggles ─────────────────────────────────────────────────────────────

fn toggles() -> Pad {
    Pad::new(one(r#"{"name": "T", "default": true, "map": {"RB": "R", "A": "A"},
            "layers": [
              {"name": "Host", "hold": "L4", "exclusive": true, "map": {"A": "H", "B": "J"}},
              {"name": "Sub", "toggle": "RB", "in": "Host", "cancelMs": 400, "map": {"A": "X"}}
            ]}"#))
}

#[test]
fn toggle_needs_its_host() {
    let mut p = toggles();
    assert_eq!(keys(p.press(0.0, &[RB])), ["+R"]);
    assert!(p.layers().is_empty());
}

#[test]
fn unused_toggle_cancels() {
    let mut p = toggles();
    p.press(0.0, &[L4]);
    assert_eq!(keys(p.press(0.1, &[RB])), NOTHING, "the toggle's own button is hidden");
    p.release(0.15, &[RB]);
    p.run(0.45);
    assert_eq!(p.layers(), ["Host", "Sub"]);
    p.run(0.55);
    assert_eq!(p.layers(), ["Host"], "400 ms with nothing used");
}

#[test]
fn used_toggle_stays_until_pressed_again() {
    let mut p = toggles();
    p.press(0.0, &[L4]);
    p.press(0.1, &[RB]);
    p.release(0.15, &[RB]);
    assert_eq!(keys(p.press(0.2, &[A])), ["+X"]);
    assert_eq!(keys(p.press(0.25, &[B])), ["+J"], "B falls through to the host");
    p.release(0.3, &[A, B]);
    p.run(1.0);
    assert_eq!(p.layers(), ["Host", "Sub"]);
    p.press(1.1, &[RB]);
    assert_eq!(p.layers(), ["Host"]);
    p.release(1.2, &[RB]);
    p.press(1.3, &[RB]);
    p.release(1.4, &[L4]);
    assert!(p.layers().is_empty(), "the host takes it along");
    assert_eq!(keys(p.press(1.5, &[A])), ["+A"]);
}

// ── The virtual Xbox pad ────────────────────────────────────────────────

#[test]
fn gamepad_passes_everything_through() {
    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    let axes = [("LX", -0.5), ("LY", 0.25), ("RX", 0.1), ("RT", 0.2)];
    let out = p.at(0.0, &[A, Menu, DUp, Share, L5], &[], &axes);
    assert_eq!(keys(out), NOTHING);
    assert_eq!(p.xbox(), [PadButton::A, PadButton::Menu, PadButton::Share, PadButton::DUp]);
    assert_eq!(p.e.pad_state().sticks, [-0.5, 0.25, 0.1, 0.0]);
    assert_eq!(p.e.pad_state().triggers, [0.0, 0.2], "below its press point too");
}

#[test]
fn numbers_keep_the_game_moving() {
    let mut p = Pad::new(own(Platform::Mac, "Gamepad"));
    p.press(0.0, &[R4]);
    let out = p.at(0.05, &[X, DUp, RB], &[], &[("LY", -1.0), ("LT", 1.0)]);
    assert_eq!(keys(out), ["+1", "+5", "+0"]);
    assert!(p.xbox().is_empty());
    assert_eq!((p.e.pad_state().sticks[1], p.e.pad_state().triggers[0]), (-1.0, 1.0));
    p.release(0.1, &[R4, X, DUp, RB]);
    p.press(0.15, &[X]);
    assert_eq!(p.xbox(), [PadButton::X]);
}

#[test]
fn grips_as_the_dpad() {
    let mut p = Pad::new(game(Platform::Mac, "Path of Exile 2"));
    p.axes(0.0, &[("LX", -1.0)]);
    for (t, grip, to) in [
        (0.1, L4, PadButton::DLeft),
        (0.2, R4, PadButton::DRight),
        (0.3, L5, PadButton::DUp),
        (0.4, R5, PadButton::DDown),
    ] {
        assert_eq!(keys(p.press(t, &[grip])), NOTHING, "no keyboard or mouse at all");
        assert_eq!(p.xbox(), [to], "{grip}");
        assert_eq!(p.e.pad_state().sticks[0], -1.0, "{grip}: the left stick keeps walking");
        p.release(t + 0.05, &[grip]);
    }
    p.press(0.6, &[DLeft]);
    assert_eq!(p.xbox(), [PadButton::DLeft]);
}

#[test]
fn analog_outputs_from_anything() {
    let map = r#"{"RT": "Xbox.RightStick.Up", "A": "Xbox.LT", "DPad": "Xbox.LeftStick", "LeftStick.Up": "Xbox.RT", "RightPad": "Xbox.RightStick"}"#;
    let mut p = Pad::new(one(&format!(
        r#"{{"name": "T", "default": true, "settings": {{"palmRejectMs": 0}}, "map": {map}}}"#
    )));
    p.at(0.0, &[A, DLeft], &[], &[("RT", 0.6), ("LY", -0.3)]);
    let s = p.e.pad_state();
    assert_eq!((s.sticks, s.triggers), ([-1.0, 0.0, 0.0, -0.6], [1.0, 0.3]));
    p.axes(0.1, &[("RT", 0.0)]);
    p.touch(0.2, 1, Some(Touch::new(1.0, 0.5)));
    assert_eq!(p.e.pad_state().sticks[2..], [1.0, 0.0], "a thumb at the pad's edge is a full push");
}

#[test]
fn profile_switch_lets_go() {
    let mut p = Pad::new(own(Platform::Mac, "Desktop"));
    assert_eq!(keys(p.press(0.0, &[R5])), ["+Shift"]);
    assert_eq!(keys(p.e.set_profile(own(Platform::Mac, "Gamepad"))), ["-Shift"]);
    assert_eq!(keys(p.tick(0.1)), NOTHING);
    p.e.set_profile(own(Platform::Mac, "Desktop"));
    assert_eq!(keys(p.tick(0.2)), NOTHING, "R5, still held, waits for release");
    p.release(0.3, &[R5]);
    assert_eq!(keys(p.press(0.4, &[R5])), ["+Shift"]);
}

#[test]
fn xbox_report_bytes() {
    let mut s = PadState::default();
    for b in
        [PadButton::A, PadButton::Menu, PadButton::RS, PadButton::Share, PadButton::DUp, PadButton::DRight]
    {
        s.press(b);
    }
    (s.sticks[0], s.sticks[1], s.triggers[1]) = (-1.0, 1.0, 1.0);
    let r = xbox::encode(&s);
    assert_eq!(r[0], 1);
    assert_eq!(r[1..5], [0x00, 0x00, 0xFF, 0xFF], "LX full left, LY full down");
    assert_eq!(r[5..9], [0x00, 0x80, 0x00, 0x80], "right stick centred");
    assert_eq!(r[11..13], [0xFF, 0x03], "RT 1023");
    assert_eq!(r[13..17], [2, 0x01, 0x08 | 0x40, 0x01], "hat up-right, A, Menu and RS, Share");
    let mut s = PadState::default();
    for b in [
        PadButton::B,
        PadButton::X,
        PadButton::Y,
        PadButton::LB,
        PadButton::RB,
        PadButton::View,
        PadButton::Guide,
        PadButton::LS,
    ] {
        s.press(b);
    }
    assert_eq!(xbox::encode(&s)[13..16], [0, 0x02 | 0x08 | 0x10 | 0x40 | 0x80, 0x04 | 0x10 | 0x20]);
}

#[test]
fn rumble_report() {
    assert_eq!(xbox::rumble(&[0x03, 0x03, 0, 0, 100, 50, 20, 0, 0]), Some((65535, 32767, 200)));
    assert_eq!(xbox::rumble(&[0x03, 0x00, 0, 0, 0, 0, 0, 0, 0]).map(|r| r.2), Some(0));
}

// ── Which profile ───────────────────────────────────────────────────────

#[test]
fn profiles_by_app() {
    let l = start(Platform::Mac);
    let pick = |a: AppInfo| {
        let (p, why) = profile_for(Some(&a), &l);
        (p.name, why)
    };
    let mac = |id: &str| AppInfo { bundle_id: Some(id.into()), ..Default::default() };
    let exe = |p: &str| AppInfo { windows_path: Some(p.into()), ..Default::default() };
    assert_eq!(pick(mac("com.apple.Safari")), ("Desktop".into(), Why::AnyApp));
    assert_eq!(pick(mac("com.GGG.PathOfExile")), ("Path of Exile".into(), Why::Suggested));
    assert_eq!(
        pick(exe(r"C:\Program Files (x86)\Epic Games\unknown\a.exe")),
        ("Gamepad".into(), Why::AnyGame)
    );
    let poe2 = exe(r"D:\SteamLibrary\steamapps\common\Path of Exile 2\PathOfExileSteam.exe");
    assert_eq!(pick(poe2.clone()), ("Path of Exile 2".into(), Why::Suggested));
    assert_eq!(
        pick(exe(r"D:\Games\World of Warcraft\_retail_\Wow.exe")),
        ("World of Warcraft".into(), Why::Suggested)
    );
    assert_eq!(profile_for(None, &l).1, Why::Default);

    // The layout's own word beats the library's, and the library can be off.
    let mut d = padkit_core::edit::Document::parse(START).unwrap();
    d.setting("suggestions", false.into()).unwrap();
    let off = d.checked(Platform::Mac).unwrap().0;
    assert_eq!(profile_for(Some(&poe2), &off).1, Why::AnyGame);
    d.setting("suggestions", true.into()).unwrap();
    d.assign("steam:Path of Exile 2", Some("Gamepad")).unwrap();
    let own = d.checked(Platform::Mac).unwrap().0;
    let (p, why) = profile_for(Some(&poe2), &own);
    assert_eq!((p.name.as_str(), why), ("Gamepad", Why::Named));
}

// ── Click to move ───────────────────────────────────────────────────────

#[test]
fn poe_walks_holding_the_button() {
    let mut p = Pad::new(game(Platform::Mac, "Path of Exile"));
    let out = p.axes(0.0, &[("LX", 1.0), ("LY", 0.0)]);
    assert_eq!(places(&out), [Place { cx: 0.5, cy: 0.45, dx: 0.2, dy: 0.0 }]);
    assert_eq!(keys(out), ["+MiddleClick"]);
    assert_eq!(places(&p.tick(0.004)), [], "a still stick isn't placed again");
    assert_eq!(
        places(&p.axes(0.008, &[("LX", 0.0), ("LY", -0.9)])),
        [Place { cx: 0.5, cy: 0.45, dx: 0.0, dy: -0.2 }]
    );
    let stop = p.axes(0.012, &[("LY", 0.0)]);
    assert_eq!(places(&stop), [], "at rest the trackpad keeps the pointer");
    assert_eq!(keys(stop), ["-MiddleClick"]);
}

#[test]
fn right_stick_aims_without_walking() {
    let mut p = Pad::new(game(Platform::Mac, "Path of Exile"));
    let out = p.axes(0.0, &[("RX", 0.0), ("RY", 1.0)]);
    match places(&out).first() {
        Some(Place { dx, dy, .. }) => assert!(dx.abs() < 1e-9 && (dy - 0.38).abs() < 1e-9),
        o => panic!("no place: {o:?}"),
    }
    assert_eq!(keys(out), NOTHING);
    let both = p.axes(0.004, &[("LX", -1.0), ("RY", 0.5)]);
    match places(&both).first() {
        Some(Place { dx, dy, .. }) => assert!(dx.abs() < 1e-9 && *dy < 0.38 && *dy > 0.08),
        o => panic!("no place: {o:?}"),
    }
    assert_eq!(keys(both), ["+MiddleClick"], "a held button keeps walking while aiming");
}

#[test]
fn layers_over_click_to_move() {
    let mut p = Pad::new(game(Platform::Mac, "Path of Exile"));
    assert_eq!(keys(p.press(0.0, &[X])), ["+Q"]);
    p.release(0.01, &[X]);
    p.axes(0.02, &[("LT", 1.0)]);
    assert_eq!(keys(p.press(0.03, &[X])), ["+Ctrl", "+Q"]);
    p.release(0.04, &[X]);
    assert_eq!(keys(p.press(0.05, &[A])), ["+RightClick"]);
    assert_eq!(keys(p.press(0.06, &[DLeft])), ["+1"], "flasks still answer under LT");

    let mut p = Pad::new(game(Platform::Mac, "Path of Exile"));
    p.press(0.0, &[Guide]);
    p.tick(0.2);
    assert_eq!(places(&p.axes(0.21, &[("RY", -1.0)])), [], "Guide + right stick is volume, not aim");
}

/// Right clicks sent, as (down time, up time).
fn clicks(p: &mut Pad, to: f64) -> Vec<(f64, f64)> {
    let right = act("RightClick");
    let mut v: Vec<(f64, f64)> = vec![];
    while p.now + 0.004 <= to + 1e-9 {
        let t = p.now + 0.004;
        for o in p.tick(t) {
            match o {
                Down(k) if k == right => v.push((t, f64::NAN)),
                // An up with no down here ends a click from before the window.
                Up(k) if k == right => {
                    if let Some(last) = v.last_mut() {
                        last.1 = t
                    }
                }
                _ => {}
            }
        }
    }
    v
}

#[test]
fn dota_taps_right_click() {
    let mut p = Pad::new(game(Platform::Windows, "Dota 2"));
    let first = p.axes(0.0, &[("LX", 1.0)]);
    assert_eq!(places(&first).len(), 1);
    assert_eq!(keys(first), ["+RightClick"], "a click as soon as the stick moves");
    let c = clicks(&mut p, 0.5);
    assert!(c.iter().all(|(down, up)| up - down > 0.005 && up - down < 0.03), "short clicks: {c:?}");
    assert_eq!(c.len(), 4, "every 110 ms: {c:?}");
    // The last timed click was at 0.44, so the next isn't due; a turn is.
    assert_eq!(keys(p.axes(0.5, &[("LX", 0.0), ("LY", -1.0)])), ["+RightClick"]);
    assert!(clicks(&mut p, 0.6).is_empty(), "then the timer starts over");
    p.axes(0.6, &[("LY", 0.0)]);
    assert!(clicks(&mut p, 1.0).is_empty());
    assert!(p.e.release_all().is_empty(), "nothing is left held");
}

#[test]
fn dota_pauses_after_an_ability() {
    let mut p = Pad::new(game(Platform::Windows, "Dota 2"));
    p.axes(0.0, &[("LX", 1.0)]);
    clicks(&mut p, 0.1);
    assert_eq!(keys(p.press(0.104, &[X])), ["+Q"]);
    assert_eq!(clicks(&mut p, 0.8), [], "no right click while Q targets");
    p.axes(0.804, &[("RT", 1.0)]);
    p.release(0.808, &[X]);
    assert!(!clicks(&mut p, 1.0).is_empty(), "walking resumes after the left click");
    p.axes(1.004, &[("RT", 0.0)]);
    p.press(1.008, &[Y]);
    assert!(clicks(&mut p, 1.8).is_empty());
    assert!(!clicks(&mut p, 2.2).is_empty(), "and by itself after 900 ms");
}

#[test]
fn dota_aims_without_clicking() {
    let mut p = Pad::new(game(Platform::Windows, "Dota 2"));
    p.axes(0.0, &[("LX", 1.0)]);
    clicks(&mut p, 0.05);
    p.axes(0.052, &[("RY", 1.0)]);
    assert!(clicks(&mut p, 0.6).is_empty(), "never at the aim point");
    p.axes(0.604, &[("RY", 0.0)]);
    assert!(!clicks(&mut p, 0.8).is_empty());
}

#[test]
fn dota_items_keep_walking() {
    let mut p = Pad::new(game(Platform::Windows, "Dota 2"));
    p.axes(0.0, &[("LX", -1.0)]);
    p.press(0.01, &[R4]);
    assert_eq!(p.layers(), ["Items"]);
    assert!(keys(p.press(0.02, &[A])).contains(&"+C".into()), "A is item slot 3 under R4");
    assert!(!places(&p.axes(0.03, &[("LX", 1.0)])).is_empty());
    assert_eq!(*p.e.pad_state(), PadState::default(), "Dota sees no gamepad");
}
