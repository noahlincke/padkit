//! padmac's PadCore tests, ported, plus the ring's Dota mode.

use padkit_core::engine::{Engine, InputFrame, Output, Slot};
use padkit_core::layout::{Activator, Layout, Mode};
use padkit_core::matcher::{profile_for, AppInfo};
use padkit_core::names::Platform;
use padkit_core::tracker::Touch;
use padkit_core::xbox::{self, PadState};
use Output::*;

const LAYOUT: &str = include_str!("fixtures/layout.json");

fn mac() -> Layout {
    Layout::parse(LAYOUT, Platform::Mac).unwrap()
}
fn win() -> Layout {
    Layout::parse(LAYOUT, Platform::Windows).unwrap()
}

/// Drives an engine with a held-button set and a clock.
struct Pad {
    e: Engine,
    f: InputFrame,
    now: f64,
}

impl Pad {
    fn new(l: Layout, profile: Option<&str>) -> Pad {
        Pad::slot(l, profile, Slot::Kbm)
    }
    fn slot(l: Layout, profile: Option<&str>, slot: Slot) -> Pad {
        Pad { e: Engine::new(l, profile, slot), f: InputFrame::default(), now: 0.0 }
    }
    fn at(&mut self, t: f64, press: &[&str], release: &[&str], axes: &[(&str, f64)]) -> Vec<Output> {
        self.now = t;
        for p in press {
            self.f.buttons.insert(p.to_string());
        }
        for r in release {
            self.f.buttons.remove(*r);
        }
        for (k, v) in axes {
            self.f.axes.insert(k.to_string(), *v);
        }
        self.e.tick(&self.f.clone(), t)
    }
    fn press(&mut self, t: f64, b: &[&str]) -> Vec<Output> {
        self.at(t, b, &[], &[])
    }
    fn release(&mut self, t: f64, b: &[&str]) -> Vec<Output> {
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
    fn layers(&self) -> Vec<String> {
        self.e.engaged_layers()
    }
}

fn keys(out: Vec<Output>) -> Vec<Output> {
    out.into_iter().filter(|o| !matches!(o, Move(..) | Scroll(..) | Place { .. })).collect()
}
fn places(out: &[Output]) -> Vec<Output> {
    out.iter().filter(|o| matches!(o, Place { .. })).cloned().collect()
}
fn d(s: &str) -> Output {
    Down(s.into())
}
fn u(s: &str) -> Output {
    Up(s.into())
}
fn a(s: &str) -> Output {
    Action(s.into())
}

// ── Layout ──────────────────────────────────────────────────────────────

#[test]
fn layout_resolves() {
    let l = mac();
    assert_eq!(l.default_profile().name, "Desktop");
    let names: Vec<&str> = l.profiles.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Mac Desktop", "PoE1 Mac", "Desktop", "PoE1", "ARPG Pad", "Dota 2", "WoW Forever", "Gamepad", "Aion 2"]);
    let steam = l.default_profile().layers.iter().find(|l| l.name == "Steam").unwrap();
    assert_eq!(
        steam.activators,
        [Activator { input: "Steam".into(), mode: Mode::Hold, delay_ms: 100, also_fire: true, host: None, auto_cancel_ms: 0 }]
    );
    let targets: Vec<&str> = steam.kbm.iter().map(|r| r.target.as_str()).collect();
    assert!(targets.contains(&"Mac.MissionControl"));
    assert!(!targets.contains(&"Key.Win"), "the mac section drops Win");
    assert!(targets.contains(&"Mouse.X"), "use: padMouse still applies under the override");
    let wow = l.profile("WoW Forever").unwrap().layers.iter().find(|l| l.name == "Menus").unwrap();
    assert_eq!(wow.kbm.iter().find(|r| r.target == "Key.B").unwrap().inputs, ["X"]);
    let aion = l.profile("Aion 2").unwrap().layers.iter().find(|l| l.name == "Numbers").unwrap();
    assert_eq!(aion.kbm.iter().find(|r| r.target == "Mouse.Left").unwrap().inputs, ["RPadClick", "RPadTap", "RT"]);
    assert_eq!(aion.kbm.iter().find(|r| r.target == "Key.W").unwrap().inputs, ["-LY"]);
    assert_eq!(aion.pad, Some(vec![]), "an empty pad part empties its layers' pad parts too");
    assert_eq!(l.profile("WoW Forever").unwrap().mac_apps, ["/Applications/World of Warcraft/_forever_/World of Warcraft.app"]);
}

#[test]
fn windows_ignores_mac_section() {
    let l = win();
    let steam = l.default_profile().layers.iter().find(|l| l.name == "Steam").unwrap();
    assert_eq!(steam.kbm.iter().find(|r| r.target == "Key.Win").unwrap().inputs, ["Menu", "View", "QAM"]);
    let sw = l.default_profile().layers.iter().find(|l| l.name == "Switcher").unwrap();
    assert_eq!(sw.kbm.iter().find(|r| r.target == "Key.Alt").unwrap().inputs, ["Steam"]);
    assert!(l.profile("PoE1 Mac").is_none(), "Windows never sees mac profiles");
}

#[test]
fn override_null_drops_used_row() {
    let l = Layout::parse(
        r#"{"blocks": {"base": {"Key.A": "A", "Key.B": "B"}, "top": {"use": ["base"], "Key.C": "X"}},
            "mac": {"blocks": {"top": {"Key.A": null}}},
            "profiles": [{"name": "D", "default": true, "kbm": {"use": ["top"]}}]}"#,
        Platform::Mac,
    )
    .unwrap();
    let t: Vec<&str> = l.default_profile().kbm.iter().map(|r| r.target.as_str()).collect();
    assert_eq!(t, ["Key.B", "Key.C"]);
}

#[test]
fn bad_layouts_are_errors() {
    assert!(Layout::parse(r#"{"blocks": {}, "profiles": [{"name": "D", "default": true, "kbm": {"Key.A": "Nope"}}]}"#, Platform::Mac).is_err());
    assert!(Layout::parse(r#"{"blocks": {}, "profiles": [{"name": "D"}]}"#, Platform::Mac).is_err(), "no default");
    let ring = |r: &str| {
        Layout::parse(&format!(r#"{{"blocks": {{}}, "profiles": [{{"name": "D", "default": true, "ring": {r}}}]}}"#), Platform::Windows)
    };
    assert!(ring(r#"{"move": "L", "aim": "L"}"#).is_err());
    assert!(ring(r#"{"moveKey": "Mouse.Wheel"}"#).is_err());
    assert!(ring(r#"{"moveRepeatMs": 5}"#).is_err());
    assert!(ring(r#"{"aimRadius": [0.4, 0.1]}"#).is_err());
    assert!(ring(r#"{"holdOffKeys": ["Nope"]}"#).is_err());
    assert!(ring(r#"{"bogus": 1}"#).is_err());
    assert!(ring(r#"{"move": "L", "moveKey": "Mouse.Right", "moveRepeatMs": 110, "holdOffKeys": ["Q", "Key.F1"]}"#).is_ok());
}

#[test]
fn windows_notes_mac_only_outputs() {
    // Nothing in the Windows view should be unproducible.
    assert_eq!(win().notes, Vec::<String>::new());
}

// ── Engine ──────────────────────────────────────────────────────────────

#[test]
fn cmd_tab_sequence() {
    let mut p = Pad::new(mac(), None);
    assert_eq!(p.press(0.0, &["Steam"]), []);
    assert_eq!(keys(p.run(0.15)), [], "holding Steam alone sends nothing");
    assert_eq!(p.layers(), ["Steam"]);
    assert_eq!(keys(p.press(0.2, &["RB"])), [d("Key.Cmd"), d("Key.Tab")], "Cmd before Tab");
    assert_eq!(p.layers(), ["Steam", "Switcher"]);
    assert_eq!(keys(p.release(0.25, &["RB"])), [u("Key.Tab")]);
    assert_eq!(keys(p.run(0.9)), [], "Cmd stays down; no auto-cancel after a Tab");
    assert_eq!(keys(p.press(0.95, &["RB"])), [d("Key.Tab")], "a second RB is a second Tab");
    assert_eq!(keys(p.release(1.0, &["RB"])), [u("Key.Tab")]);
    assert_eq!(keys(p.press(1.1, &["LB"])), [d("Key.Shift"), d("Key.Tab")], "LB is Shift+Tab");
    assert_eq!(keys(p.release(1.15, &["LB"])), [u("Key.Tab"), u("Key.Shift")]);
    assert_eq!(keys(p.release(1.3, &["Steam"])), [u("Key.Cmd")], "letting go of Steam picks; no keyboard");
    assert!(p.layers().is_empty());
}

#[test]
fn alt_tab_on_windows() {
    let mut p = Pad::new(win(), None);
    p.press(0.0, &["Steam"]);
    p.run(0.15);
    assert_eq!(keys(p.press(0.2, &["RB"])), [d("Key.Alt"), d("Key.Tab")]);
}

#[test]
fn fast_steam_rb_still_switches() {
    let mut p = Pad::new(mac(), None);
    p.press(0.0, &["Steam"]);
    assert_eq!(keys(p.press(0.03, &["RB"])), [d("Key.Cmd"), d("Key.Tab")]);
}

#[test]
fn steam_tap_opens_keyboard() {
    let mut p = Pad::new(mac(), None);
    p.press(0.0, &["Steam"]);
    assert_eq!(p.release(0.06, &["Steam"]), [a("Mac.Keyboard")]);
    p.press(1.0, &["Steam"]);
    p.run(1.2);
    assert_eq!(p.layers(), ["Steam"]);
    assert_eq!(p.release(1.25, &["Steam"]), [a("Mac.Keyboard")], "past the hold delay but short: still a tap");
    p.press(2.0, &["Steam"]);
    p.run(2.6);
    assert_eq!(p.release(2.65, &["Steam"]), [], "a long hold is not");
}

#[test]
fn steam_hold_is_the_steam_layer() {
    let mut p = Pad::new(mac(), None);
    p.press(0.0, &["Steam"]);
    p.run(0.2);
    assert_eq!(keys(p.press(0.25, &["A"])), [d("Key.Enter")]);
    assert_eq!(keys(p.release(0.3, &["A"])), [u("Key.Enter")]);
    assert_eq!(keys(p.press(0.35, &["Menu"])), [a("Mac.MissionControl")]);
    assert_eq!(keys(p.press(0.4, &["R4"])), [d("Key.Cmd"), d("Key.RightBracket")], "Steam+R4 is forward, not Numbers");
    assert_eq!(p.layers(), ["Steam"]);
    assert_eq!(keys(p.release(0.45, &["R4", "Menu"])), [u("Key.RightBracket"), u("Key.Cmd")]);
    assert_eq!(keys(p.release(0.5, &["Steam"])), []);
}

#[test]
fn steam_then_button_before_delay_is_a_hold() {
    let mut p = Pad::new(mac(), None);
    p.press(0.0, &["Steam"]);
    assert_eq!(keys(p.press(0.02, &["B"])), [d("Key.Esc")]);
    assert!(!p.release(0.1, &["Steam", "B"]).contains(&a("Mac.Keyboard")), "not a tap");
}

#[test]
fn desktop_leaves_triggers_and_grips_to_the_pad() {
    let l = mac();
    let mut t: Vec<&str> = l.default_profile().kbm.iter().map(|r| r.target.as_str()).collect();
    t.sort();
    assert_eq!(t, ["Mouse.Left", "Mouse.Scroll", "Mouse.X", "Mouse.Y"]);
    let mut p = Pad::new(l, None);
    assert_eq!(keys(p.at(0.0, &["L5", "R5"], &[], &[("LT", 1.0), ("RT", 1.0)])), []);
}

/// The layout people start with, and the test one, work the Mac alike.
fn with_mac_desktop() -> [Layout; 2] {
    [mac(), Layout::parse(include_str!("../../../layouts/default.json"), Platform::Mac).unwrap()]
}

#[test]
fn starting_layout_is_clean() {
    for platform in [Platform::Mac, Platform::Windows] {
        let l = Layout::parse(include_str!("../../../layouts/default.json"), platform).unwrap();
        assert_eq!(l.notes, Vec::<String>::new(), "{platform:?}");
    }
}

#[test]
fn mac_desktop_runs_the_mac() {
    for l in with_mac_desktop() {
        // Every button does something, and nothing reaches the virtual pad.
        let used: Vec<String> = l.profile("Mac Desktop").unwrap().kbm.iter().flat_map(|r| r.inputs.clone()).collect();
        for i in ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "LS", "RS", "View", "Menu", "QAM", "DUp", "DDown", "DLeft", "DRight", "L5", "R5"] {
            assert!(used.iter().any(|u| u == i), "{i}");
        }
        let mut pad = Pad::slot(l.clone(), Some("Mac Desktop"), Slot::Pad);
        pad.at(0.0, &["A", "DUp"], &[], &[("LX", 1.0)]);
        assert_eq!(*pad.e.pad_state(), PadState::default());

        let mut p = Pad::new(l, Some("Mac Desktop"));
        assert_eq!(keys(p.press(0.0, &["DUp"])), [d("Key.Up")]);
        assert_eq!(keys(p.release(0.1, &["DUp"])), [u("Key.Up")]);
        assert_eq!(keys(p.press(0.2, &["LB"])), [d("Key.Ctrl"), d("Key.Shift"), d("Key.Tab")]);
        p.release(0.3, &["LB"]);
        assert_eq!(keys(p.axes(0.4, &[("LT", 1.0)])), [d("Mouse.Left")]);
    }
}

#[test]
fn a_stick_scrolls_the_way_it_points() {
    let mut p = Pad::new(mac(), Some("Mac Desktop"));
    p.tick(0.0);
    let out = p.axes(0.004, &[("LY", 1.0), ("LX", 1.0)]);
    let scroll = out.iter().find_map(|o| if let Output::Scroll(x, y) = o { Some((*x, *y)) } else { None }).unwrap();
    assert!(scroll.1 < 0.0 && scroll.0 < 0.0, "down and right, in CGEvent's sense: {scroll:?}");
}

#[test]
fn steam_triggers_click() {
    let mut p = Pad::new(mac(), None);
    p.press(0.0, &["Steam"]);
    p.run(0.2);
    assert_eq!(keys(p.axes(0.25, &[("LT", 1.0)])), [d("Mouse.Left")]);
    assert_eq!(keys(p.axes(0.3, &[("LT", 0.0)])), [u("Mouse.Left")]);
    assert_eq!(keys(p.axes(0.35, &[("RT", 1.0)])), [d("Mouse.Right")]);
    assert_eq!(keys(p.axes(0.4, &[("RT", 0.0)])), [u("Mouse.Right")]);
}

#[test]
fn numbers_and_grips() {
    let mut p = Pad::new(mac(), Some("PoE1 Mac"));
    assert_eq!(keys(p.press(0.0, &["L5"])), [d("Key.Esc")]);
    assert_eq!(keys(p.release(0.05, &["L5"])), [u("Key.Esc")]);
    assert_eq!(keys(p.press(0.1, &["R5"])), [d("Key.Shift")]);
    p.release(0.15, &["R5"]);
    p.press(0.2, &["R4"]);
    assert_eq!(p.layers(), ["Numbers"]);
    assert_eq!(keys(p.press(0.25, &["X"])), [d("Key.1")]);
    assert_eq!(keys(p.press(0.3, &["DRight"])), [d("Key.6")]);
    assert_eq!(keys(p.press(0.35, &["Menu"])), [d("Key.Equals")]);
    assert_eq!(keys(p.axes(0.4, &[("RT", 1.0)])), [], "Numbers does not map RT and does not inherit");
    p.at(0.45, &[], &["X", "DRight", "Menu", "R4"], &[("RT", 0.0)]);
    assert_eq!(keys(p.axes(0.5, &[("RT", 1.0)])), [d("Key.T")]);
}

#[test]
fn switcher_inherits_steam_layer() {
    let mut p = Pad::new(mac(), None);
    p.press(0.0, &["Steam"]);
    p.run(0.15);
    p.press(0.2, &["RB"]);
    assert_eq!(p.layers(), ["Steam", "Switcher"]);
    assert_eq!(keys(p.axes(0.25, &[("LT", 1.0)])), [d("Mouse.Left")], "the Steam layer's LT still answers");
    assert_eq!(keys(p.press(0.3, &["Menu"])), [a("Mac.MissionControl")]);
}

#[test]
fn held_button_stays_silent_across_layer_change() {
    let mut p = Pad::new(mac(), Some("PoE1 Mac"));
    assert_eq!(keys(p.axes(0.0, &[("RT", 1.0)])), [d("Key.T")]);
    p.press(0.05, &["Steam"]);
    assert_eq!(keys(p.run(0.2)), [u("Key.T")], "T lets go; no right click from the held trigger");
    assert_eq!(keys(p.axes(0.25, &[("RT", 0.0)])), []);
    assert_eq!(keys(p.axes(0.3, &[("RT", 1.0)])), [d("Mouse.Right")]);
}

#[test]
fn right_pad_mouse_and_tap() {
    let mut p = Pad::new(mac(), None);
    p.touch(0.0, 1, Some(Touch::new(0.5, 0.5)));
    let moved = p.touch(0.004, 1, Some(Touch::new(0.52, 0.49)));
    match moved.last() {
        Some(Move(dx, dy)) => assert!(*dx > 0.0 && *dy < 0.0),
        o => panic!("no move: {o:?}"),
    }
    p.touch(0.008, 1, None);
    p.run(0.9);
    p.touch(1.0, 1, Some(Touch::new(0.3, 0.3)));
    p.touch(1.05, 1, Some(Touch::new(0.301, 0.3)));
    assert_eq!(keys(p.touch(1.08, 1, None)), [d("Mouse.Left")], "a light tap clicks");
    assert_eq!(keys(p.run(1.2)), [u("Mouse.Left")]);
    p.touch(2.0, 1, Some(Touch::new(0.3, 0.3)));
    p.touch(2.4, 1, Some(Touch::new(0.3, 0.3)));
    assert_eq!(keys(p.touch(2.41, 1, None)), [], "a long touch is not a tap");
    p.f.touches[1] = Some(Touch::new(0.3, 0.3));
    p.press(3.0, &["RPadClick"]);
    assert_eq!(keys(p.release(3.03, &["RPadClick"])), [u("Mouse.Left")]);
    assert_eq!(keys(p.touch(3.05, 1, None)), [], "a real pad press is the click, not a tap");
}

#[test]
fn left_pad_scrolls() {
    let mut p = Pad::new(mac(), None);
    p.touch(0.0, 0, Some(Touch::new(0.5, 0.5)));
    match p.touch(0.004, 0, Some(Touch::new(0.5, 0.55))).last() {
        Some(Scroll(_, dy)) => assert!(*dy > 0.0, "natural scrolling"),
        o => panic!("no scroll: {o:?}"),
    }
}

#[test]
fn profile_switch_lets_go() {
    let mut p = Pad::new(mac(), Some("WoW Forever"));
    assert_eq!(keys(p.press(0.0, &["R5"])), [d("Key.Shift")]);
    assert_eq!(p.e.set_profile("Gamepad"), [u("Key.Shift")]);
    assert_eq!(keys(p.tick(0.1)), [], "Gamepad maps no grips");
    p.e.set_profile("WoW Forever");
    assert_eq!(keys(p.tick(0.2)), [], "R5, still held, waits for release");
    p.release(0.3, &["R5"]);
    assert_eq!(keys(p.press(0.4, &["R5"])), [d("Key.Shift")]);
}

#[test]
fn arpg_grips_are_the_dpad() {
    let mut pad = Pad::slot(mac(), Some("ARPG Pad"), Slot::Pad);
    pad.axes(0.0, &[("LX", -1.0)]);
    for (t, grip, dp) in [(0.1, "L4", "DPadLeft"), (0.2, "R4", "DPadRight"), (0.3, "L5", "DPadUp"), (0.4, "R5", "DPadDown")] {
        pad.press(t, &[grip]);
        assert_eq!(pad.e.pad_state().buttons.iter().collect::<Vec<_>>(), [dp], "{grip}");
        assert_eq!(pad.e.pad_state().axis("LeftThumbAxisX"), -1.0, "{grip}: the left stick keeps walking");
        pad.release(t + 0.05, &[grip]);
    }
    assert!(pad.layers().is_empty());
    let mut kbm = Pad::new(mac(), Some("ARPG Pad"));
    assert_eq!(keys(kbm.press(0.0, &["L4", "R4", "L5", "R5", "A", "DLeft"])), [], "no keyboard or mouse at all");
}

#[test]
fn poe1_keeps_the_mouse_setup() {
    let mut p = Pad::new(win(), Some("PoE1"));
    assert_eq!(keys(p.press(0.0, &["R5"])), [d("Key.Shift")]);
    p.release(0.1, &["R5"]);
    p.press(0.2, &["R4"]);
    p.tick(0.4);
    assert_eq!(p.layers(), ["Numbers"]);
}

// ── Toggles ─────────────────────────────────────────────────────────────

fn toggle_layout() -> Layout {
    Layout::parse(
        r#"{"blocks": {},
         "profiles": [{"name": "T", "default": true,
           "kbm": {"Key.R": "RB", "Key.A": "A"},
           "layers": [
             {"name": "Host", "hold": "L4", "kbm": {"Key.H": "A", "Key.J": "B"}},
             {"name": "Sub", "activators": [{"input": "RB", "mode": "Toggle", "host": "Host", "autoCancelMs": 400}],
              "inheritUnmapped": true, "kbm": {"Key.X": "A"}}
           ]}]}"#,
        Platform::Mac,
    )
    .unwrap()
}

#[test]
fn toggle_needs_host() {
    let mut p = Pad::new(toggle_layout(), None);
    assert_eq!(keys(p.press(0.0, &["RB"])), [d("Key.R")]);
    assert!(p.layers().is_empty());
}

#[test]
fn toggle_auto_cancels_when_nothing_fires() {
    let mut p = Pad::new(toggle_layout(), None);
    p.press(0.0, &["L4"]);
    assert_eq!(keys(p.press(0.1, &["RB"])), [], "the toggle's own input is hidden");
    p.release(0.15, &["RB"]);
    assert_eq!(p.layers(), ["Host", "Sub"]);
    p.run(0.45);
    assert_eq!(p.layers(), ["Host", "Sub"]);
    p.run(0.55);
    assert_eq!(p.layers(), ["Host"], "400 ms with no row fired");
}

#[test]
fn toggle_stays_when_used_and_toggles_off() {
    let mut p = Pad::new(toggle_layout(), None);
    p.press(0.0, &["L4"]);
    p.press(0.1, &["RB"]);
    p.release(0.15, &["RB"]);
    assert_eq!(keys(p.press(0.2, &["A"])), [d("Key.X")]);
    assert_eq!(keys(p.press(0.25, &["B"])), [d("Key.J")], "inherits the host's unmapped B");
    p.release(0.3, &["A", "B"]);
    p.run(1.0);
    assert_eq!(p.layers(), ["Host", "Sub"]);
    p.press(1.1, &["RB"]);
    assert_eq!(p.layers(), ["Host"]);
}

#[test]
fn host_release_ends_toggle() {
    let mut p = Pad::new(toggle_layout(), None);
    p.press(0.0, &["L4"]);
    p.press(0.1, &["RB"]);
    p.release(0.15, &["RB"]);
    p.release(0.2, &["L4"]);
    assert!(p.layers().is_empty());
    assert_eq!(keys(p.press(0.3, &["A"])), [d("Key.A")]);
}

// ── Matching ────────────────────────────────────────────────────────────

#[test]
fn profiles_by_app() {
    let l = mac();
    let name = |a: Option<AppInfo>| profile_for(a.as_ref(), &l).name.clone();
    let wow = "/Applications/World of Warcraft/_forever_/World of Warcraft.app";
    let app = |id: Option<&str>, path: Option<&str>, exe: Option<&str>, win: Option<&str>| AppInfo {
        bundle_id: id.map(Into::into),
        bundle_path: path.map(Into::into),
        executable_path: exe.map(Into::into),
        windows_path: win.map(Into::into),
        name: None,
    };
    let wow_exe = format!("{wow}/Contents/MacOS/World of Warcraft");
    assert_eq!(name(Some(app(Some("com.blizzard.worldofwarcraft"), Some(wow), Some(&wow_exe), None))), "WoW Forever");
    assert_eq!(
        name(Some(app(Some("com.blizzard.worldofwarcraft"), Some("/Applications/World of Warcraft/_retail_/World of Warcraft.app"), None, None))),
        "Mac Desktop"
    );
    assert_eq!(name(Some(app(Some("com.apple.Safari"), None, None, None))), "Mac Desktop");
    assert_eq!(name(Some(app(None, None, None, Some(r"C:\Games\unknown.exe")))), "Desktop", "a Wine game nobody named gets the Xbox pad");
    assert_eq!(name(Some(app(None, None, None, Some(r"C:\Program Files (x86)\Steam\steamapps\common\Path of Exile 2\PathOfExileSteam.exe")))), "ARPG Pad");
    assert_eq!(name(Some(app(None, None, None, Some(r"E:\Games\FINAL FANTASY XVI\ffxvi.exe")))), "Gamepad", "by file name");
    assert_eq!(name(Some(app(None, None, None, Some(r"C:\windows\system32\explorer.exe")))), "Desktop");
    assert_eq!(name(Some(app(Some("org.lincke.winetaster.game.2694490"), None, None, None))), "ARPG Pad");
    assert_eq!(name(Some(app(Some("com.GGG.PathOfExile"), None, None, None))), "PoE1 Mac", "the mac profile wins");
    assert_eq!(name(None), "Desktop");

    let w = win();
    let wname = |p: &str| profile_for(Some(&app(None, None, None, Some(p))), &w).name.clone();
    assert_eq!(wname(r"C:\Program Files (x86)\Steam\steamapps\common\dota 2 beta\game\bin\win64\dota2.exe"), "Dota 2");
    assert_eq!(wname(r"D:\Windows_SteamLibrary\steamapps\common\Path of Exile\PathOfExileSteam.exe"), "PoE1");
    assert_eq!(wname(r"D:\Windows_SteamLibrary\steamapps\common\Path of Exile 2\PathOfExileSteam.exe"), "ARPG Pad");
}

// ── Ring ────────────────────────────────────────────────────────────────

#[test]
fn poe1_ring_walks_holding_the_move_key() {
    let mut p = Pad::new(mac(), Some("PoE1 Mac"));
    let out = p.axes(0.0, &[("LX", 1.0), ("LY", 0.0)]);
    assert!(out.contains(&d("Mouse.Middle")));
    assert_eq!(places(&out), [Place { cx: 0.5, cy: 0.45, dx: 0.2, dy: 0.0 }]);
    assert_eq!(places(&p.tick(0.004)), [], "a still stick isn't placed again");
    assert_eq!(places(&p.axes(0.008, &[("LX", 0.0), ("LY", -0.9)])), [Place { cx: 0.5, cy: 0.45, dx: 0.0, dy: -0.2 }]);
    let stop = p.axes(0.012, &[("LY", 0.0)]);
    assert_eq!(keys(stop.clone()), [u("Mouse.Middle")]);
    assert_eq!(places(&stop), [], "at rest the trackpad keeps the pointer");
}

#[test]
fn right_stick_aims_without_walking() {
    let mut p = Pad::new(mac(), Some("PoE1 Mac"));
    let out = p.axes(0.0, &[("RX", 0.0), ("RY", 1.0)]);
    assert!(!out.contains(&d("Mouse.Middle")));
    match places(&out).first() {
        Some(Place { dx, dy, .. }) => assert!(dx.abs() < 1e-9 && (dy - 0.38).abs() < 1e-9),
        o => panic!("no place: {o:?}"),
    }
    let both = p.axes(0.004, &[("LX", -1.0), ("RY", 0.5)]);
    assert!(both.contains(&d("Mouse.Middle")), "held mode keeps walking while aiming");
    match places(&both).first() {
        Some(Place { dx, dy, .. }) => assert!(dx.abs() < 1e-9 && *dy < 0.38 && *dy > 0.08),
        o => panic!("no place: {o:?}"),
    }
}

#[test]
fn lt_is_the_second_bar() {
    let mut p = Pad::new(mac(), Some("PoE1 Mac"));
    assert_eq!(keys(p.press(0.0, &["X"])), [d("Key.Q")]);
    p.release(0.01, &["X"]);
    p.axes(0.02, &[("LT", 1.0)]);
    assert_eq!(keys(p.press(0.03, &["X"])), [d("Key.Ctrl"), d("Key.Q")]);
    p.release(0.04, &["X"]);
    assert_eq!(keys(p.press(0.05, &["A"])), [d("Mouse.Right")]);
    assert_eq!(keys(p.press(0.06, &["DLeft"])), [d("Key.1")], "flasks still answer under LT");
}

#[test]
fn steam_layer_keeps_the_right_stick() {
    let mut p = Pad::new(mac(), Some("PoE1 Mac"));
    p.press(0.0, &["Steam"]);
    p.tick(0.2);
    assert_eq!(places(&p.axes(0.21, &[("RY", -1.0)])), [], "Steam + right stick is volume, not aim");
}

/// Right clicks the Dota ring sent, as (down time, up time).
fn clicks(p: &mut Pad, to: f64) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = vec![];
    while p.now + 0.004 <= to + 1e-9 {
        let t = p.now + 0.004;
        for o in p.tick(t) {
            match o {
                Down(k) if k == "Mouse.Right" => v.push((t, f64::NAN)),
                // An up with no down here ends a click from before the window.
                Up(k) if k == "Mouse.Right" => {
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
fn dota_ring_taps_right_click() {
    let mut p = Pad::new(win(), Some("Dota 2"));
    let ring = p.e.profile().ring.clone().unwrap();
    assert_eq!(ring.move_repeat_ms, 110.0);
    let first = p.axes(0.0, &[("LX", 1.0)]);
    assert!(first.contains(&d("Mouse.Right")), "a click as soon as the stick moves");
    assert_eq!(places(&first).len(), 1);
    let c = clicks(&mut p, 0.5);
    assert!(c.iter().all(|(down, up)| up - down > 0.005 && up - down < 0.03), "short clicks: {c:?}");
    // At 110 ms: 0.11, 0.22, 0.33, 0.44.
    assert_eq!(c.len(), 4, "{c:?}");
    // A sharp turn re-clicks at once (after 40 ms).
    // (the last timed click was at 0.44; 60 ms later is not due yet)
    assert!(p.axes(0.5, &[("LX", 0.0), ("LY", -1.0)]).contains(&d("Mouse.Right")), "the turn clicks on the same tick");
    assert!(clicks(&mut p, 0.6).is_empty(), "then the timer starts over");
    // Stick at rest: no more clicks, the last one finishes.
    p.axes(0.6, &[("LY", 0.0)]);
    assert_eq!(clicks(&mut p, 1.0).len(), 0);
    assert!(!p.e.pressed_outputs().contains("Mouse.Right"));
}

#[test]
fn dota_ring_holds_off_after_an_ability() {
    let mut p = Pad::new(win(), Some("Dota 2"));
    p.axes(0.0, &[("LX", 1.0)]);
    clicks(&mut p, 0.1);
    assert_eq!(keys(p.press(0.104, &["X"])), [d("Key.Q")], "X is Q");
    assert_eq!(clicks(&mut p, 0.8), [], "no right click while Q targets");
    // RT confirms the cast with a left click: walking clicks resume.
    p.axes(0.804, &[("RT", 1.0)]);
    p.release(0.808, &["X"]);
    assert!(!clicks(&mut p, 1.0).is_empty(), "walking resumes after the left click");
    // Without a confirm the hold-off lapses on its own (900 ms).
    p.axes(1.004, &[("RT", 0.0)]);
    p.press(1.008, &["Y"]);
    assert!(clicks(&mut p, 1.8).is_empty());
    assert!(!clicks(&mut p, 2.2).is_empty());
}

#[test]
fn dota_ring_aim_pauses_walking_clicks() {
    let mut p = Pad::new(win(), Some("Dota 2"));
    p.axes(0.0, &[("LX", 1.0)]);
    clicks(&mut p, 0.05);
    p.axes(0.052, &[("RY", 1.0)]);
    assert!(clicks(&mut p, 0.6).is_empty(), "aiming never clicks at the aim point");
    p.axes(0.604, &[("RY", 0.0)]);
    assert!(!clicks(&mut p, 0.8).is_empty());
}

#[test]
fn dota_grips_are_esc_and_shift_like_everywhere() {
    // A profile row for the same output replaces the grips block's row, so
    // Esc must list L5 itself (it once didn't).
    let mut p = Pad::new(win(), Some("Dota 2"));
    assert_eq!(keys(p.press(0.0, &["L5"])), [d("Key.Esc")]);
    p.release(0.05, &["L5"]);
    assert_eq!(keys(p.press(0.1, &["Menu"])), [d("Key.Esc")]);
    p.release(0.15, &["Menu"]);
    assert_eq!(keys(p.press(0.2, &["R5"])), [d("Key.Shift")]);
}

#[test]
fn dota_items_layer_keeps_walking() {
    let l = win();
    let mut kbm = Pad::new(l.clone(), Some("Dota 2"));
    let mut pad = Pad::slot(l, Some("Dota 2"), Slot::Pad);
    for p in [&mut kbm, &mut pad] {
        p.axes(0.0, &[("LX", -1.0)]);
        p.press(0.01, &["R4"]);
    }
    assert_eq!(kbm.layers(), ["Items"]);
    let item: Vec<Output> = kbm.press(0.02, &["A"]).into_iter().filter(|o| matches!(o, Down(k) if k.starts_with("Key."))).collect();
    assert_eq!(item, [d("Key.C")], "A is item slot 3 under R4");
    assert_eq!(pad.e.pad_state().axis("LeftThumbAxisX"), -1.0, "the pad keeps the stick");
    assert!(!places(&kbm.axes(0.03, &[("LX", 1.0)])).is_empty(), "the ring keeps walking under R4");
}

// ── Pad slot ────────────────────────────────────────────────────────────

#[test]
fn pad_slot_base_is_an_xbox_pad() {
    let mut p = Pad::slot(mac(), Some("WoW Forever"), Slot::Pad);
    p.at(0.0, &["A", "Menu", "DUp", "QAM"], &[], &[("LX", -0.5), ("LY", 0.25), ("RT", 0.8)]);
    let s = p.e.pad_state();
    assert_eq!(s.buttons.iter().map(String::as_str).collect::<Vec<_>>(), ["ButtonA", "ButtonShare", "ButtonStart", "DPadUp"]);
    assert_eq!(s.axis("LeftThumbAxisX"), -0.5);
    assert_eq!(s.axis("LeftThumbAxisY"), 0.25);
    assert_eq!(s.axis("RightTrigger"), 0.8);
}

#[test]
fn pad_slot_grips_and_steam() {
    let mut p = Pad::slot(mac(), Some("WoW Forever"), Slot::Pad);
    p.press(0.0, &["L5", "R5"]);
    assert!(p.e.pad_state().buttons.is_empty(), "grips are keys only");
    let mut p = Pad::slot(mac(), Some("WoW Forever"), Slot::Pad);
    p.press(0.0, &["Steam"]);
    p.run(0.15);
    assert_eq!(p.layers(), ["Steam"]);
    p.at(0.2, &["A", "RB"], &[], &[("LX", 1.0)]);
    assert_eq!(*p.e.pad_state(), PadState::default(), "silent while Steam is held");
    assert_eq!(p.layers(), ["Steam"], "the Switcher has no pad part, so it does not exist here");
}

#[test]
fn pad_slot_numbers_keep_sticks_only() {
    let mut p = Pad::slot(mac(), Some("WoW Forever"), Slot::Pad);
    p.press(0.0, &["R4"]);
    p.at(0.05, &["X", "DUp", "RB"], &[], &[("LY", -1.0), ("LT", 1.0)]);
    assert!(p.e.pad_state().buttons.is_empty());
    assert_eq!(p.e.pad_state().axis("LeftThumbAxisY"), -1.0);
    assert_eq!(p.e.pad_state().axis("LeftTrigger"), 1.0);
    p.release(0.1, &["R4", "X", "DUp", "RB"]);
    p.press(0.15, &["X"]);
    assert!(p.e.pad_state().has("ButtonX"));
}

#[test]
fn aion_has_no_pad() {
    let mut p = Pad::slot(mac(), Some("Aion 2"), Slot::Pad);
    p.at(0.0, &["A"], &[], &[("LX", 1.0)]);
    assert_eq!(*p.e.pad_state(), PadState::default());
}

#[test]
fn xbox_report_bytes() {
    let st = |b: &[&str], a: &[(&str, f64)]| PadState {
        buttons: b.iter().map(|s| s.to_string()).collect(),
        axes: a.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
    };
    let r = xbox::encode(&st(
        &["ButtonA", "ButtonStart", "RightThumbButton", "ButtonShare", "DPadUp", "DPadRight"],
        &[("LeftThumbAxisX", -1.0), ("LeftThumbAxisY", 1.0), ("RightTrigger", 1.0)],
    ));
    assert_eq!(r[0], 1);
    assert_eq!(r[1..5], [0x00, 0x00, 0xFF, 0xFF], "LX full left, LY full down");
    assert_eq!(r[5..9], [0x00, 0x80, 0x00, 0x80], "right stick centred");
    assert_eq!(r[11..13], [0xFF, 0x03], "RT 1023");
    assert_eq!(r[13], 2, "hat: up-right");
    assert_eq!(r[14], 0x01);
    assert_eq!(r[15], 0x08 | 0x40);
    assert_eq!(r[16], 0x01);
    let r = xbox::encode(&st(&["ButtonB", "ButtonX", "ButtonY", "LeftShoulder", "RightShoulder", "ButtonBack", "ButtonGuide", "LeftThumbButton"], &[]));
    assert_eq!(r[14], 0x02 | 0x08 | 0x10 | 0x40 | 0x80);
    assert_eq!(r[15], 0x04 | 0x10 | 0x20);
    assert_eq!(r[13], 0);
}

#[test]
fn rumble_report() {
    assert_eq!(xbox::rumble(&[0x03, 0x03, 0, 0, 100, 50, 20, 0, 0]), Some((65535, 32767, 200)));
    assert_eq!(xbox::rumble(&[0x03, 0x00, 0, 0, 0, 0, 0, 0, 0]).map(|r| r.2), Some(0));
}
