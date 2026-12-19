//! Reads a layout: what every control does, per app and per layer.
//! docs/layout.md describes the format. Parsing resolves everything a tick
//! would otherwise have to look up.

use crate::action::{self, Act, Motion, MouseButton, Platform};
use crate::control::{Control, Controls};
use crate::library;
use serde_json::{Map as Object, Value};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutError(pub String);

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for LayoutError {}

macro_rules! bail {
    ($($t:tt)*) => { return Err(LayoutError(format!($($t)*))) };
}

type R<T> = Result<T, LayoutError>;

// ── What a map resolves to ──────────────────────────────────────────────

/// What each control does on one layer (or at the base).
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    /// As written, in file order: the key, then its outputs (none: nothing).
    pub entries: Vec<(String, Vec<String>)>,
    /// The controls this map decides. A stick or pad is decided as a whole,
    /// so "RightStick.Up" here means nothing below moves the right stick.
    claims: Controls,
    /// Claimed by `"gamepad": true`, not by an entry.
    implied: Controls,
    press: Vec<Vec<Act>>,
    tap: Vec<Option<Vec<Act>>>,
    motion: Vec<Vec<Motion>>,
}

impl Default for Map {
    fn default() -> Map {
        Map {
            entries: vec![],
            claims: Controls::default(),
            implied: Controls::default(),
            press: vec![vec![]; Control::COUNT],
            tap: vec![None; Control::COUNT],
            motion: vec![vec![]; Control::COUNT],
        }
    }
}

impl Map {
    /// Whether this map says what `c` does, even if that is nothing.
    pub fn claims(&self, c: Control) -> bool {
        match c.whole() {
            Some(w) if w.is_mover() && c.is_stick_direction() => self.claims.has(w),
            _ => self.claims.has(c),
        }
    }
    pub fn press(&self, c: Control) -> &[Act] {
        &self.press[c as usize]
    }
    pub fn tap(&self, c: Control) -> Option<&[Act]> {
        self.tap[c as usize].as_deref()
    }
    pub fn motion(&self, c: Control) -> &[Motion] {
        &self.motion[c as usize]
    }
    /// The outputs written for a key ("A", "Guide.Tap", "LeftStick").
    pub fn written(&self, key: &str) -> Option<&[String]> {
        self.entries.iter().find(|e| e.0 == key).map(|e| e.1.as_slice())
    }

    fn parse(v: Option<&Value>, at: &str, p: Platform, notes: &mut Vec<String>) -> R<Map> {
        let mut m = Map::default();
        let mut keys = vec![];
        for (k, v) in fields(v, at)? {
            let (control, tap) = match Control::parse(k) {
                Some(c) => (c, false),
                None => match k.strip_suffix(".Tap").and_then(Control::parse).filter(|c| c.can_tap()) {
                    Some(c) => (c, true),
                    None => bail!("{at}: no control is called {k}"),
                },
            };
            // Another platform's entry is no entry here.
            let Some(texts) = outputs(v, &format!("{at}/{k}"), p)? else {
                continue;
            };
            m.entries.push((k.to_string(), texts.clone()));
            keys.push((control, tap, texts, k));
        }
        // Whole sticks first, so one direction can differ from the rest.
        keys.sort_by_key(|(c, ..)| !c.is_whole());
        for (c, tap, texts, k) in keys {
            if c.is_whole() {
                m.whole(c, &texts, &format!("{at}/{k}"), p)?;
                continue;
            }
            let mut acts: Vec<Act> = vec![];
            for t in &texts {
                for a in action::parse_chord(t, p)
                    .map_err(|part| LayoutError(format!("{at}/{k}: nothing is called {part}")))?
                {
                    let missing = match a {
                        Act::Key(key) => !key.on(p),
                        Act::System(s) => s == action::System::Keyboard && p == Platform::Linux,
                        _ => false,
                    };
                    if missing {
                        notes.push(format!("{at}/{k}: {p:?} has no {a}"));
                    } else if !acts.contains(&a) {
                        acts.push(a);
                    }
                }
            }
            if tap {
                m.tap[c as usize] = Some(acts);
            } else {
                m.press[c as usize] = acts;
                m.claim(c);
            }
        }
        Ok(m)
    }

    fn claim(&mut self, c: Control) {
        self.claims.insert(c);
        if c.is_stick_direction() {
            self.claims.insert(c.whole().unwrap());
        }
    }

    fn whole(&mut self, c: Control, texts: &[String], at: &str, p: Platform) -> R<()> {
        self.claims.insert(c);
        for d in c.directions().into_iter().flatten() {
            self.claims.insert(d);
        }
        for t in texts {
            let t = t.as_str();
            if let (Some((_, set)), Some(ds)) =
                (action::DIRECTION_SETS.iter().find(|s| s.0 == t), c.directions())
            {
                for (d, out) in ds.iter().zip(set) {
                    self.press[*d as usize].extend(action::parse_chord(out, p).map_err(LayoutError)?);
                }
                continue;
            }
            match Motion::parse(t) {
                Some(m) if c.is_mover() => self.motion[c as usize].push(m),
                // The D-pad can stand in for a stick.
                Some(Motion::LeftStick | Motion::RightStick) => {
                    for (d, way) in c.directions().into_iter().flatten().zip(["Up", "Down", "Left", "Right"])
                    {
                        self.press[d as usize]
                            .extend(action::parse_chord(&format!("{t}.{way}"), p).map_err(LayoutError)?);
                    }
                }
                _ => bail!("{at}: {c} can be {}, not {t}", whole_choices(c).join(", ")),
            }
        }
        Ok(())
    }
}

/// What a whole stick, pad or D-pad can be mapped to.
pub fn whole_choices(c: Control) -> Vec<&'static str> {
    let mut v = vec![];
    if c.is_mover() {
        v.extend(Motion::ALL.iter().map(|m| m.name()));
    } else {
        v.extend(["Xbox.LeftStick", "Xbox.RightStick"]);
    }
    if c.directions().is_some() {
        v.extend(action::DIRECTION_SETS.iter().map(|s| s.0));
    }
    v
}

// ── Layers, profiles, settings ──────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub note: String,
    /// Engaged while one of these is held.
    pub hold: Vec<Control>,
    /// Engaged, and let go, by a press of one of these.
    pub toggle: Vec<Control>,
    /// Counts only while this layer is engaged.
    pub within: Option<String>,
    pub delay_ms: f64,
    /// A toggle lets itself go after this long if nothing on it was used.
    pub cancel_ms: f64,
    /// Controls the layer doesn't map do nothing, instead of their usual job.
    pub exclusive: bool,
    pub map: Map,
}

impl Layer {
    pub fn activators(&self) -> impl Iterator<Item = Control> + '_ {
        self.hold.iter().chain(&self.toggle).copied()
    }

    fn parse(name: &str, v: &Value, at: &str, p: Platform, notes: &mut Vec<String>) -> R<Layer> {
        let at = format!("{at}/{name}");
        let mut l = Layer {
            name: name.into(),
            note: String::new(),
            hold: vec![],
            toggle: vec![],
            within: None,
            delay_ms: 0.0,
            cancel_ms: 0.0,
            exclusive: false,
            map: Map::default(),
        };
        for (k, v) in fields(Some(v), &at)? {
            let buttons = || -> R<Vec<Control>> {
                strings(v, &format!("{at}/{k}"))?
                    .iter()
                    .map(|s| {
                        Control::parse(s)
                            .filter(|c| !c.is_whole())
                            .ok_or(LayoutError(format!("{at}/{k}: no button is called {s}")))
                    })
                    .collect()
            };
            match k {
                "name" => {}
                "hold" => l.hold = buttons()?,
                "toggle" => l.toggle = buttons()?,
                "in" => l.within = Some(string(v, &format!("{at}/in"))?),
                "delayMs" => l.delay_ms = number(v, &at, k)?,
                "cancelMs" => l.cancel_ms = number(v, &at, k)?,
                "exclusive" => l.exclusive = boolean(v, &at, k)?,
                "map" => l.map = Map::parse(Some(v), &at, p, notes)?,
                _ => bail!("{at}: unknown setting {k}"),
            }
        }
        l.note = note(v);
        if l.hold.is_empty() && l.toggle.is_empty() {
            bail!("{at}: needs a \"hold\" or a \"toggle\" button");
        }
        Ok(l)
    }
}

/// A stick puts the pointer on a circle around the character (as Steam
/// Input's and reWASD's ARPG layouts do) and presses the move button.
/// Distances are fractions of the front window's height; `center` is a
/// fraction of its width and height.
#[derive(Clone, Debug, PartialEq)]
pub struct ClickToMove {
    /// The stick that walks, and what it presses.
    pub walk: Option<Control>,
    pub with: Option<Act>,
    /// 0 holds the button while walking (PoE's Move skill); N presses it every
    /// N ms, sooner when the direction swings (Dota moves on clicks).
    pub repeat_ms: f64,
    pub radius: f64,
    /// The stick that points without walking, nearer or farther with the push.
    pub aim: Option<Control>,
    pub aim_radius: (f64, f64),
    pub center: (f64, f64),
    /// None: settings.stickDeadzone.
    pub deadzone: Option<f64>,
    /// Keys that start targeting: after one, no move presses for `pause_ms`,
    /// or until a left click or Esc, since a move would cancel the cast.
    pub pause_after: Vec<Act>,
    pub pause_ms: f64,
}

impl ClickToMove {
    fn parse(v: &Value, at: &str, p: Platform) -> R<ClickToMove> {
        let at = &format!("{at}/clickToMove");
        let mut r = ClickToMove {
            walk: None,
            with: None,
            repeat_ms: 0.0,
            radius: 0.2,
            aim: None,
            aim_radius: (0.08, 0.38),
            center: (0.5, 0.45),
            deadzone: None,
            pause_after: vec![],
            pause_ms: 800.0,
        };
        let stick = |v: &Value, k: &str| match v.as_str().and_then(Control::parse) {
            Some(c @ (Control::LeftStick | Control::RightStick)) => Ok(Some(c)),
            _ => Err(LayoutError(format!("{at}: {k} is LeftStick or RightStick"))),
        };
        let press = |s: &str, k: &str| match action::parse_chord(s, p).as_deref() {
            Ok([a @ (Act::Key(_) | Act::Mouse(_))]) => Ok(*a),
            _ => Err(LayoutError(format!("{at}: {k} takes keys and clicks, not {s}"))),
        };
        let pair = |v: &Value, k: &str| match v
            .as_array()
            .map(|a| [a.first().and_then(Value::as_f64), a.get(1).and_then(Value::as_f64)])
        {
            Some([Some(a), Some(b)]) => Ok((a, b)),
            _ => Err(LayoutError(format!("{at}: {k} is a pair of numbers"))),
        };
        for (k, v) in fields(Some(v), at)? {
            match k {
                "walk" => r.walk = stick(v, k)?,
                "with" => r.with = Some(press(&string(v, &format!("{at}/with"))?, k)?),
                "repeatMs" => r.repeat_ms = number(v, at, k)?,
                "radius" => r.radius = number(v, at, k)?,
                "aim" => r.aim = stick(v, k)?,
                "aimRadius" => r.aim_radius = pair(v, k)?,
                "center" => r.center = pair(v, k)?,
                "deadzone" => r.deadzone = Some(number(v, at, k)?),
                "pauseAfter" => {
                    r.pause_after = strings(v, at)?.iter().map(|s| press(s, k)).collect::<R<_>>()?
                }
                "pauseMs" => r.pause_ms = number(v, at, k)?,
                _ => bail!("{at}: unknown setting {k}"),
            }
        }
        if r.repeat_ms != 0.0 && r.repeat_ms < 30.0 {
            bail!("{at}: repeatMs is 0 (hold the button) or at least 30");
        }
        if r.aim_radius.1 < r.aim_radius.0 {
            bail!("{at}: aimRadius is [nearest, farthest]");
        }
        if r.deadzone.is_some_and(|d| !(0.0..0.9).contains(&d)) {
            bail!("{at}: deadzone is between 0 and 0.9");
        }
        if r.walk.is_some() && r.walk == r.aim {
            bail!("{at}: walk and aim need different sticks");
        }
        Ok(r)
    }
}

/// One setting, for parsing and for the app's settings page.
pub struct SettingDef {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub range: (f64, f64),
    pub field: fn(&mut Settings) -> &mut f64,
}

pub struct SwitchDef {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub field: fn(&mut Settings) -> &mut bool,
}

/// Tunables: the layout's, then the profile's over them.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub pointer_speed: f64,
    pub pointer_acceleration: f64,
    pub scroll_speed: f64,
    pub stick_pointer_speed: f64,
    pub stick_deadzone: f64,
    pub stick_press: f64,
    pub trigger_press: f64,
    pub tap_ms: f64,
    pub pad_tap_ms: f64,
    pub pad_tap_motion: f64,
    pub pad_click_pressure: f64,
    pub pad_click_haptics: bool,
    pub layer_haptics: bool,
    pub scroll_haptics: bool,
    pub idle_minutes: f64,
    pub glide_friction: f64,
    pub palm_reject_ms: f64,
    pub tick_hz: f64,
    pub natural_scroll: bool,
    pub glide: bool,
    pub virtual_gamepad: bool,
    pub suggestions: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            pointer_speed: 1000.0,
            pointer_acceleration: 1.0,
            scroll_speed: 900.0,
            stick_pointer_speed: 1400.0,
            stick_deadzone: 0.15,
            stick_press: 0.5,
            trigger_press: 0.35,
            tap_ms: 250.0,
            pad_tap_ms: 160.0,
            pad_tap_motion: 0.03,
            pad_click_pressure: 0.10,
            pad_click_haptics: true,
            layer_haptics: false,
            scroll_haptics: false,
            idle_minutes: 0.0,
            glide_friction: 4.0,
            palm_reject_ms: 300.0,
            tick_hz: 250.0,
            natural_scroll: true,
            glide: true,
            virtual_gamepad: true,
            suggestions: true,
        }
    }
}

#[rustfmt::skip]
pub const SETTINGS: &[SettingDef] = &[
    SettingDef { key: "idleMinutes", label: "Power off after", help: "Minutes without input on Bluetooth or Puck; 0 leaves power to the controller", range: (0.0, 120.0), field: |s| &mut s.idle_minutes },
    SettingDef { key: "padClickPressure", label: "Pad click pressure", help: "Steam Controller pressure to click; 0 uses hardware clicks only", range: (0.0, 1.0), field: |s| &mut s.pad_click_pressure },
    SettingDef { key: "pointerSpeed", label: "Pointer speed", help: "Pixels for a slow swipe across a whole pad", range: (200.0, 4000.0), field: |s| &mut s.pointer_speed },
    SettingDef { key: "pointerAcceleration", label: "Pointer acceleration", help: "Extra speed for a fast swipe", range: (0.0, 4.0), field: |s| &mut s.pointer_acceleration },
    SettingDef { key: "stickPointerSpeed", label: "Stick pointer speed", help: "Pixels a second with the stick pushed all the way", range: (200.0, 5000.0), field: |s| &mut s.stick_pointer_speed },
    SettingDef { key: "scrollSpeed", label: "Scroll speed", help: "Pixels for a swipe across a whole pad, or a second of full stick", range: (100.0, 4000.0), field: |s| &mut s.scroll_speed },
    SettingDef { key: "stickDeadzone", label: "Stick deadzone", help: "How far a stick moves before it counts", range: (0.0, 0.5), field: |s| &mut s.stick_deadzone },
    SettingDef { key: "stickPress", label: "Stick press point", help: "How far a stick moves to press a key", range: (0.2, 0.95), field: |s| &mut s.stick_press },
    SettingDef { key: "triggerPress", label: "Trigger press point", help: "How far a trigger moves to press a key", range: (0.05, 0.95), field: |s| &mut s.trigger_press },
    SettingDef { key: "tapMs", label: "Tap time", help: "The longest press that counts as a tap, in ms", range: (100.0, 600.0), field: |s| &mut s.tap_ms },
    SettingDef { key: "padTapMs", label: "Pad tap time", help: "The longest touch that counts as a tap, in ms", range: (60.0, 400.0), field: |s| &mut s.pad_tap_ms },
    SettingDef { key: "padTapMotion", label: "Pad tap motion", help: "How far a finger may slide and still tap", range: (0.0, 0.15), field: |s| &mut s.pad_tap_motion },
    SettingDef { key: "glideFriction", label: "Glide friction", help: "How soon a flick comes to rest", range: (1.0, 15.0), field: |s| &mut s.glide_friction },
    SettingDef { key: "palmRejectMs", label: "Palm rejection", help: "How long after a thumb button or stick a pad ignores a new touch, in ms; 0 is off", range: (0.0, 1000.0), field: |s| &mut s.palm_reject_ms },
    SettingDef { key: "tickHz", label: "Reads per second", help: "Read when padkit starts", range: (60.0, 1000.0), field: |s| &mut s.tick_hz },
];

#[rustfmt::skip]
pub const SWITCHES: &[SwitchDef] = &[
    SwitchDef { key: "layerHaptics", label: "Layer feedback", help: "A light pulse when entering or leaving a layer", field: |s| &mut s.layer_haptics },
    SwitchDef { key: "scrollHaptics", label: "Scroll feedback", help: "Light ticks while scrolling, not during glide", field: |s| &mut s.scroll_haptics },
    SwitchDef { key: "padClickHaptics", label: "Pad click feedback", help: "A short pulse when a Steam Controller pad sends a mouse click", field: |s| &mut s.pad_click_haptics },
    SwitchDef { key: "naturalScroll", label: "Natural scrolling", help: "On a pad, content follows the finger", field: |s| &mut s.natural_scroll },
    SwitchDef { key: "glide", label: "Glide", help: "The pointer and scrolling carry on after a flick", field: |s| &mut s.glide },
    SwitchDef { key: "virtualGamepad", label: "Virtual Xbox pad", help: "Plug in a virtual controller for games", field: |s| &mut s.virtual_gamepad },
    SwitchDef { key: "suggestions", label: "Game library", help: "Use padkit's own layout for a known game you haven't set up", field: |s| &mut s.suggestions },
];

impl Settings {
    fn apply(&mut self, v: Option<&Value>, at: &str) -> R<()> {
        for (k, v) in fields(v, at)? {
            if let Some(d) = SETTINGS.iter().find(|d| d.key == k) {
                *(d.field)(self) = number(v, at, k)?.clamp(d.range.0, d.range.1);
            } else if let Some(d) = SWITCHES.iter().find(|d| d.key == k) {
                *(d.field)(self) = boolean(v, at, k)?;
            } else {
                bail!("{at}: unknown setting {k}");
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub note: String,
    pub is_default: bool,
    /// App names, as matcher.rs reads them.
    pub apps: Vec<String>,
    /// Controls the map leaves out act as the same control of an Xbox pad.
    pub gamepad: bool,
    pub map: Map,
    pub layers: Vec<Layer>,
    pub click_to_move: Option<ClickToMove>,
    pub settings: Settings,
    /// From the game library, not the layout file.
    pub suggested: bool,
}

/// Where a control's job comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Written on the layer that was asked about.
    Here,
    /// Falls through from this layer, or (None) from the base.
    Below(Option<usize>),
    /// `"gamepad": true`.
    Gamepad,
    ClickToMove,
    /// This button holds or toggles that layer.
    Layer(usize),
    Nothing,
}

impl Profile {
    /// What a key ("A", "Guide.Tap", "RightStick") does on a layer (None: the
    /// base), as text, and why.
    pub fn shown(&self, layer: Option<usize>, key: &str) -> (Vec<String>, Origin) {
        let control = Control::parse(key).or_else(|| Control::parse(key.strip_suffix(".Tap")?));
        let Some(c) = control else {
            return (vec![], Origin::Nothing);
        };
        let tap = Control::parse(key).is_none();
        // A button that opens a layer from here does only that.
        let here = layer.map(|i| self.layers[i].name.as_str());
        let opens = |l: &Layer| l.within.as_deref() == here && l.activators().any(|a| a == c);
        if !tap {
            if let Some(i) = self.layers.iter().position(opens) {
                return (vec![self.layers[i].name.clone()], Origin::Layer(i));
            }
        }
        let mut at = layer;
        loop {
            let map = at.map_or(&self.map, |i| &self.layers[i].map);
            let origin = if at == layer { Origin::Here } else { Origin::Below(at) };
            if let Some(t) = map.written(key) {
                return (t.to_vec(), origin);
            }
            let implied = map.implied.has(c) || c.whole().is_some_and(|w| map.implied.has(w));
            if !tap && map.claims(c) && !implied {
                // One direction, when the whole stick is written.
                let side = c.whole().and_then(|w| Some((w, w.directions()?.iter().position(|d| *d == c)?)));
                let text = side.map(|(w, i)| {
                    let one = |t: &String| match action::DIRECTION_SETS.iter().find(|s| s.0 == t) {
                        Some((_, set)) => set[i].to_string(),
                        None => t.clone(),
                    };
                    map.written(w.name()).unwrap_or_default().iter().map(one).collect()
                });
                return (text.unwrap_or_default(), origin);
            }
            let Some(i) = at else { break };
            if !tap && self.layers[i].activators().any(|a| a == c) {
                return (vec![self.layers[i].name.clone()], Origin::Layer(i));
            }
            if self.layers[i].exclusive {
                return (vec![], Origin::Nothing);
            }
            at = self.layers[i].within.as_ref().and_then(|w| self.layers.iter().position(|l| l.name == *w));
        }
        if !tap {
            if let Some(r) = &self.click_to_move {
                let side = c.whole().filter(|_| c.is_stick_direction()).unwrap_or(c);
                if r.walk == Some(side) {
                    return (vec!["Walk".into()], Origin::ClickToMove);
                }
                if r.aim == Some(side) {
                    return (vec!["Aim".into()], Origin::ClickToMove);
                }
            }
            if self.gamepad {
                if let Some(x) = action::passthrough(c) {
                    return (vec![x.into()], Origin::Gamepad);
                }
                // One way of a stick, and the D-pad as a whole.
                let way = |w: Control| w.directions()?.iter().position(|d| *d == c);
                if let Some((w, i)) = c.whole().and_then(|w| Some((w, way(w)?))) {
                    if let Some(x) = action::passthrough(w).filter(|_| self.map.implied.has(w)) {
                        return (
                            vec![format!("{x}.{}", ["Up", "Down", "Left", "Right"][i])],
                            Origin::Gamepad,
                        );
                    }
                }
                if c == Control::DPad
                    && c.directions().is_some_and(|d| d.iter().all(|d| self.map.implied.has(*d)))
                {
                    return (vec!["Xbox.DPad".into()], Origin::Gamepad);
                }
            }
        }
        (vec![], Origin::Nothing)
    }

    fn parse(
        v: &Value,
        shared: &Shared,
        base: &Settings,
        p: Platform,
        notes: &mut Vec<String>,
    ) -> R<Option<Profile>> {
        let Some(name) = v.get("name").and_then(Value::as_str).map(String::from) else {
            bail!("a profile has no name")
        };
        let mut out = Profile {
            note: note(v),
            is_default: false,
            apps: vec![],
            gamepad: false,
            map: Map::default(),
            layers: vec![],
            click_to_move: None,
            settings: base.clone(),
            suggested: false,
            name: name.clone(),
        };
        let mut on = None;
        let mut mine = vec![];
        for (k, v) in fields(Some(v), &name)? {
            match k {
                "name" => {}
                "default" => out.is_default = boolean(v, &name, k)?,
                "on" => on = Some(strings(v, &name)?),
                "apps" => out.apps = strings(v, &name)?,
                "gamepad" => out.gamepad = boolean(v, &name, k)?,
                "map" => out.map = Map::parse(Some(v), &name, p, &mut mine)?,
                "layers" => {
                    let Some(list) = v.as_array() else { bail!("{name}: layers is a list") };
                    for l in list {
                        let (lname, body) = match l.as_str() {
                            Some(n) => (
                                n,
                                shared
                                    .layer(n)
                                    .ok_or(LayoutError(format!("{name}: no layer is called {n}")))?,
                            ),
                            None => (
                                l.get("name")
                                    .and_then(Value::as_str)
                                    .ok_or(LayoutError(format!("{name}: a layer has no name")))?,
                                l,
                            ),
                        };
                        if out.layers.iter().any(|x| x.name == lname) {
                            bail!("{name}: two layers are called {lname}");
                        }
                        out.layers.push(Layer::parse(lname, body, &name, p, &mut mine)?);
                    }
                }
                "clickToMove" => out.click_to_move = Some(ClickToMove::parse(v, &name, p)?),
                "settings" => out.settings.apply(Some(v), &format!("{name}/settings"))?,
                _ => bail!("{name}: unknown setting {k}"),
            }
        }
        for l in &out.layers {
            if let Some(h) = &l.within {
                if !out.layers.iter().any(|x| x.name == *h) {
                    bail!("{name}/{}: is in {h}, which is not one of this profile's layers", l.name);
                }
            }
        }
        if let Some(list) = on {
            if let Some(bad) = list.iter().find(|s| !Platform::ALL.iter().any(|p| p.key() == s.as_str())) {
                bail!("{name}: \"on\" is mac, windows or linux, not {bad}");
            }
            if !list.iter().any(|s| s == p.key()) {
                return Ok(None);
            }
        }
        if out.gamepad {
            let steered: Vec<Control> =
                out.click_to_move.iter().flat_map(|r| [r.walk, r.aim]).flatten().collect();
            for c in Control::ALL {
                let Some(x) = action::passthrough(*c).filter(|_| !out.map.claims(*c) && !steered.contains(c))
                else {
                    continue;
                };
                match Motion::parse(x) {
                    Some(m) => out.map.motion[*c as usize].push(m),
                    None => out.map.press[*c as usize] = action::parse_chord(x, p).map_err(LayoutError)?,
                }
                out.map.claim(*c);
                out.map.implied.insert(*c);
            }
        }
        notes.append(&mut mine);
        Ok(Some(out))
    }
}

/// The layers profiles name: the layout's own, then the library's.
struct Shared<'a> {
    own: Option<&'a Object<String, Value>>,
}

impl<'a> Shared<'a> {
    fn layer(&self, name: &str) -> Option<&'a Value> {
        self.own.and_then(|o| o.get(name)).or_else(|| library::get().layers.get(name))
    }
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub platform: Platform,
    pub profiles: Vec<Profile>,
    pub settings: Settings,
    /// Things this platform can't do; reported, not fatal.
    pub notes: Vec<String>,
    layers: Option<Object<String, Value>>,
}

impl Layout {
    pub fn default_profile(&self) -> &Profile {
        self.profiles.iter().find(|p| p.is_default).expect("parse guarantees one default")
    }

    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn load(path: &std::path::Path, platform: Platform) -> R<Layout> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| LayoutError(format!("cannot read {}: {e}", path.display())))?;
        Layout::parse(&text, platform)
    }

    pub fn parse(text: &str, platform: Platform) -> R<Layout> {
        let spec: Value = serde_json::from_str(text).map_err(|e| LayoutError(format!("not JSON: {e}")))?;
        Layout::from_value(&spec, platform)
    }

    pub fn from_value(spec: &Value, platform: Platform) -> R<Layout> {
        if !spec.is_object() {
            bail!("the layout is not an object");
        }
        if spec.get("blocks").is_some() {
            bail!("this layout is from before padkit 0.2, whose format was different; docs/layout.md describes the new one");
        }
        for (k, _) in fields(Some(spec), "layout")? {
            if !matches!(k, "settings" | "layers" | "profiles") {
                bail!("unknown section {k}; a layout has settings, layers and profiles");
            }
        }
        let mut settings = Settings::default();
        settings.apply(spec.get("settings"), "settings")?;
        let layers = match spec.get("layers") {
            None => None,
            Some(Value::Object(o)) => Some(o.clone()),
            Some(_) => bail!("layers is an object of named layers"),
        };
        let shared = Shared { own: layers.as_ref() };
        // Also the ones no profile uses, so a mistake there is still found.
        for (n, l) in layers.iter().flatten().filter(|(n, _)| !is_note(n)) {
            Layer::parse(n, l, "layers", platform, &mut vec![])?;
        }
        let Some(list) = spec.get("profiles").and_then(Value::as_array) else {
            bail!("the layout has no profiles")
        };
        let mut notes = vec![];
        let mut profiles: Vec<Profile> = vec![];
        for p in list {
            let Some(p) = Profile::parse(p, &shared, &settings, platform, &mut notes)? else {
                continue;
            };
            if profiles.iter().any(|q| q.name.eq_ignore_ascii_case(&p.name)) {
                bail!("two profiles are called {}", p.name);
            }
            profiles.push(p);
        }
        if profiles.iter().filter(|p| p.is_default).count() != 1 {
            bail!("exactly one profile needs \"default\": true");
        }
        notes.sort();
        notes.dedup();
        Ok(Layout { platform, profiles, settings, notes, layers })
    }

    /// A library profile, with this layout's settings and its version of any
    /// layer they share.
    pub fn suggested(&self, spec: &Value) -> R<Profile> {
        let shared = Shared { own: self.layers.as_ref() };
        match Profile::parse(spec, &shared, &self.settings, self.platform, &mut vec![])? {
            Some(p) => Ok(Profile { suggested: true, is_default: false, ..p }),
            None => bail!("not for this platform"),
        }
    }
}

// ── Reading JSON ────────────────────────────────────────────────────────

/// Keys for people and editors, not for padkit.
pub fn is_note(k: &str) -> bool {
    k == "note" || k == "$schema" || k.starts_with('_')
}

fn fields<'a>(v: Option<&'a Value>, at: &str) -> R<Vec<(&'a str, &'a Value)>> {
    match v {
        None | Some(Value::Null) => Ok(vec![]),
        Some(Value::Object(o)) => {
            Ok(o.iter().filter(|(k, _)| !is_note(k)).map(|(k, v)| (k.as_str(), v)).collect())
        }
        Some(_) => bail!("{at}: expected {{ }}"),
    }
}

/// A list, whether one line or several.
fn note(v: &Value) -> String {
    match v.get("note") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    }
}

fn string(v: &Value, at: &str) -> R<String> {
    v.as_str().map(String::from).ok_or(LayoutError(format!("{at}: expected text")))
}

fn strings(v: &Value, at: &str) -> R<Vec<String>> {
    match v {
        Value::String(s) => Ok(vec![s.clone()]),
        Value::Array(a) => a.iter().map(|x| string(x, at)).collect(),
        _ => bail!("{at}: expected text or a list"),
    }
}

fn number(v: &Value, at: &str, k: &str) -> R<f64> {
    v.as_f64().ok_or(LayoutError(format!("{at}: {k} is a number")))
}

fn boolean(v: &Value, at: &str, k: &str) -> R<bool> {
    v.as_bool().ok_or(LayoutError(format!("{at}: {k} is true or false")))
}

/// A control's outputs: "A", ["Ctrl+C", "Xbox.A"], null or "None" for
/// nothing, or {"mac": ..., "other": ...}. None: nothing said for this
/// platform.
fn outputs(v: &Value, at: &str, p: Platform) -> R<Option<Vec<String>>> {
    if let Value::Object(o) = v {
        if let Some((k, _)) =
            o.iter().find(|(k, _)| *k != "other" && !Platform::ALL.iter().any(|p| p.key() == *k))
        {
            bail!("{at}: {k} is not mac, windows, linux or other");
        }
        return match o.get(p.key()).or_else(|| o.get("other")) {
            Some(v) if !v.is_object() => outputs(v, at, p),
            Some(_) => bail!("{at}: expected text or a list"),
            None => Ok(None),
        };
    }
    if v.is_null() {
        return Ok(Some(vec![]));
    }
    Ok(Some(strings(v, at)?.into_iter().filter(|s| s != "None").collect()))
}

/// For the app: whether a string is an output a key could take.
pub fn valid_output(key: &str, text: &str, p: Platform) -> bool {
    match Control::parse(key) {
        Some(c) if c.is_whole() => whole_choices(c).contains(&text),
        _ => action::parse_chord(text, p).is_ok(),
    }
}

impl ClickToMove {
    /// The clicks and keys that mean "never mind" while targeting.
    pub fn ends_pause(a: Act) -> bool {
        a == Act::Mouse(MouseButton::Left) || matches!(a, Act::Key(k) if k.name() == "Esc")
    }
}
