//! Loads the layout JSON (the format padforge.json grew into) and resolves
//! blocks, layer sets and per-platform overrides into plain rows.

use crate::names::{self, OutputKind, Platform};
use serde_json::{Map, Value};
use std::fmt;

/// One output fed by any of its inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub target: String,
    pub inputs: Vec<String>,
}

impl Row {
    pub fn new(target: &str, inputs: &[&str]) -> Row {
        Row { target: target.into(), inputs: inputs.iter().map(|s| s.to_string()).collect() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hold,
    Toggle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Activator {
    pub input: String,
    pub mode: Mode,
    pub delay_ms: i64,
    /// The input still reaches rows while its layer is engaged.
    pub also_fire: bool,
    /// Counts only while this layer is engaged.
    pub host: Option<String>,
    /// A toggle switches itself off after this long if none of its rows fired.
    pub auto_cancel_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub kbm: Vec<Row>,
    /// The kbm rows as written, combos kept whole ("Key.Cmd+Key.Space"), for show and the panel.
    pub kbm_show: Vec<Row>,
    /// None: the layer has no pad part, so it does not exist for the virtual pad.
    pub pad: Option<Vec<Row>>,
    /// Whether the layer has a kbm part.
    pub has_kbm: bool,
    pub activators: Vec<Activator>,
    pub inherit_unmapped: bool,
}

/// Stick steering: a stick puts the pointer on a ring around the character
/// (as Steam Input's and reWASD's ARPG layouts do) and sends the move key.
/// Distances are fractions of the front window's height; `center` is a
/// fraction of its width and height.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    /// "L" or "R": walks; `move_key` is held (or tapped) while it is pushed.
    pub move_stick: Option<String>,
    pub move_key: Option<String>,
    /// 0 holds the move key while walking (PoE's Move skill); N taps it every
    /// N ms, sooner when the direction swings (Dota moves on clicks).
    pub move_repeat_ms: f64,
    pub move_radius: f64,
    /// "L" or "R": points without walking, nearer or farther with the push.
    pub aim_stick: Option<String>,
    pub aim_min: f64,
    pub aim_max: f64,
    pub center_x: f64,
    pub center_y: f64,
    /// Radial stick deadzone; None uses settings.stickDeadzone.
    pub deadzone: Option<f64>,
    /// Outputs (Key.Q, ...) that start targeting: after one, no move taps for
    /// `hold_off_ms`, or until a left click or Escape, since a move click
    /// would cancel the cast.
    pub hold_off_keys: Vec<String>,
    pub hold_off_ms: f64,
}

impl Default for Ring {
    fn default() -> Ring {
        Ring {
            move_stick: None,
            move_key: None,
            move_repeat_ms: 0.0,
            move_radius: 0.2,
            aim_stick: None,
            aim_min: 0.08,
            aim_max: 0.38,
            center_x: 0.5,
            center_y: 0.45,
            deadzone: None,
            hold_off_keys: vec![],
            hold_off_ms: 800.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub is_default: bool,
    /// Windows exe paths. On the Mac they match Wine processes by argv[0].
    pub games: Vec<String>,
    /// Mac bundle ids, or .app paths (a path matches that bundle or anything inside it).
    pub mac_apps: Vec<String>,
    pub kbm: Vec<Row>,
    pub kbm_show: Vec<Row>,
    pub pad: Vec<Row>,
    pub layers: Vec<Layer>,
    /// From the "mac" section's profiles: Mac only, matched before the shared ones.
    pub mac_only: bool,
    pub ring: Option<Ring>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TouchpadSettings {
    pub enable_taps: bool,
    pub tap_time_window_ms: f64,
    pub tap_max_motion: f64,
    pub momentum: bool,
    pub jitter_reduction: bool,
}

impl Default for TouchpadSettings {
    fn default() -> Self {
        TouchpadSettings {
            enable_taps: false,
            tap_time_window_ms: 160.0,
            tap_max_motion: 0.03,
            momentum: false,
            jitter_reduction: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardSettings {
    /// The input whose short press opens the on-screen keyboard.
    pub input: String,
    pub max_press_ms: f64,
}

/// Tunables: the top-level "settings", then (on the Mac) "mac.settings".
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Pointer pixels for a slow swipe across the whole right pad.
    pub pad_mouse_speed: f64,
    /// Extra speed for a fast swipe (pointer acceleration).
    pub pad_mouse_accel: f64,
    /// Scroll pixels for a swipe across the whole left pad.
    pub scroll_speed: f64,
    /// Content follows the finger.
    pub natural_scroll: bool,
    /// Pointer pixels per second for a stick pushed fully (a stick on Mouse.X/Y).
    pub stick_mouse_speed: f64,
    pub stick_deadzone: f64,
    pub stick_threshold: f64,
    pub trigger_threshold: f64,
    /// How fast momentum dies after the finger lifts (per second).
    pub momentum_friction: f64,
    /// Present a virtual Xbox controller fed by the pad rows.
    pub virtual_pad: bool,
    pub panel: bool,
    pub panel_delay_ms: f64,
    pub tick_hz: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            pad_mouse_speed: 1100.0,
            pad_mouse_accel: 1.2,
            scroll_speed: 900.0,
            natural_scroll: true,
            stick_mouse_speed: 1400.0,
            stick_deadzone: 0.15,
            stick_threshold: 0.5,
            trigger_threshold: 0.35,
            momentum_friction: 4.0,
            virtual_pad: true,
            panel: true,
            panel_delay_ms: 350.0,
            tick_hz: 250.0,
        }
    }
}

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

#[derive(Clone, Debug)]
pub struct Layout {
    pub platform: Platform,
    pub profiles: Vec<Profile>,
    pub touchpads: [TouchpadSettings; 2],
    pub keyboard: Option<KeyboardSettings>,
    pub settings: Settings,
    /// Rows this platform cannot produce; reported, not fatal.
    pub notes: Vec<String>,
}

fn obj(v: &Value) -> Option<&Map<String, Value>> {
    v.as_object()
}

fn pairs(v: Option<&Value>) -> Vec<(String, Value)> {
    v.and_then(obj).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
}

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        _ => vec![],
    }
}

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.as_object().and_then(|m| m.get(k))
}

fn to_object(pairs: Vec<(String, Value)>) -> Value {
    Value::Object(pairs.into_iter().collect())
}

impl Layout {
    pub fn default_profile(&self) -> &Profile {
        self.profiles.iter().find(|p| p.is_default).expect("parse guarantees one default")
    }

    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn load(path: &std::path::Path, platform: Platform) -> R<Layout> {
        let text = std::fs::read_to_string(path).map_err(|e| LayoutError(format!("cannot read {}: {e}", path.display())))?;
        Layout::parse(&text, platform)
    }

    pub fn parse(text: &str, platform: Platform) -> R<Layout> {
        let spec: Value = serde_json::from_str(text).map_err(|e| LayoutError(format!("not JSON: {e}")))?;
        if !spec.is_object() {
            bail!("the layout is not an object");
        }
        for k in ["profiles", "blocks"] {
            if get(&spec, k).is_none() {
                bail!("the layout is missing '{k}'");
            }
        }
        let mac_section = if platform == Platform::Mac { get(&spec, "mac") } else { None };

        let mut blocks = pairs(get(&spec, "blocks"));
        for (name, over) in pairs(mac_section.and_then(|m| get(m, "blocks"))) {
            if name.starts_with('_') {
                continue;
            }
            if let Some(b) = blocks.iter_mut().find(|b| b.0 == name) {
                b.1 = merge(&b.1, &over);
            } else {
                blocks.push((name, over));
            }
        }
        let r = Resolver { blocks, platform };

        let raw_profiles: Vec<Value> = get(&spec, "profiles").and_then(Value::as_array).cloned().unwrap_or_default();
        let defaults = raw_profiles.iter().filter(|p| get(p, "default").and_then(Value::as_bool) == Some(true)).count();
        if defaults != 1 {
            bail!("the layout needs exactly one profile with \"default\": true");
        }
        // The "mac" section's own profiles come first, so they win the match.
        let mac_profiles: Vec<Value> =
            mac_section.and_then(|m| get(m, "profiles")).and_then(Value::as_array).cloned().unwrap_or_default();

        let empty = Value::Object(Map::new());
        let mut profiles = vec![];
        for (index, p) in mac_profiles.iter().chain(raw_profiles.iter()).enumerate() {
            let mac_only = index < mac_profiles.len();
            let Some(name) = get(p, "name").and_then(Value::as_str).map(String::from) else {
                bail!("a profile has no name")
            };
            let is_default = get(p, "default").and_then(Value::as_bool) == Some(true);
            if mac_only && is_default {
                bail!("{name}: a mac profile can't be the default");
            }
            let pad_empty = pairs(get(p, "pad")).iter().all(|(k, _)| k.starts_with('_'));
            let mut raw_layers: Vec<Value> = vec![];
            if let Some(set) = get(p, "layerSet").and_then(Value::as_str) {
                let Some(l) = get(&spec, "layerSets").and_then(|s| get(s, set)).and_then(Value::as_array) else {
                    bail!("{name}: unknown layer set {set}")
                };
                raw_layers.extend(l.iter().cloned());
            }
            raw_layers.extend(get(p, "layers").and_then(Value::as_array).cloned().unwrap_or_default());
            let menus = get(p, "menus").and_then(Value::as_str);

            let mut layers = vec![];
            for l in &raw_layers {
                let Some(lname) = get(l, "name").and_then(Value::as_str).map(String::from) else {
                    bail!("{name}: a layer has no name")
                };
                let mut kbm_block = substitute_menus(get(l, "kbm").unwrap_or(&empty), menus);
                if let Some(extra) = get(p, "layerExtras").and_then(|e| get(e, &lname)) {
                    kbm_block = join(&kbm_block, extra);
                }
                let kbm = r.rows(&kbm_block, &format!("{name}/{lname}/kbm"))?;
                let pad = match get(l, "pad") {
                    None => None,
                    Some(_) if pad_empty => Some(vec![]),
                    Some(pb) => Some(r.rows(&substitute_menus(pb, menus), &format!("{name}/{lname}/pad"))?),
                };
                let mut acts = vec![];
                if let Some(hold) = get(l, "hold").and_then(Value::as_str) {
                    acts.push(Activator {
                        input: hold.into(),
                        mode: Mode::Hold,
                        delay_ms: get(l, "holdDelayMs")
                            .and_then(Value::as_f64)
                            .unwrap_or(if hold == "Steam" { 100.0 } else { 0.0 }) as i64,
                        also_fire: get(l, "holdAlsoFires").and_then(Value::as_bool).unwrap_or(false),
                        host: None,
                        auto_cancel_ms: 0,
                    });
                }
                for a in get(l, "activators").and_then(Value::as_array).cloned().unwrap_or_default() {
                    let Some(input) = get(&a, "input").and_then(Value::as_str) else {
                        bail!("{name}/{lname}: activator without input")
                    };
                    acts.push(Activator {
                        input: input.into(),
                        mode: if get(&a, "mode").and_then(Value::as_str) == Some("Toggle") { Mode::Toggle } else { Mode::Hold },
                        delay_ms: get(&a, "delayMs").and_then(Value::as_f64).unwrap_or(0.0) as i64,
                        also_fire: get(&a, "alsoFire").and_then(Value::as_bool).unwrap_or(false),
                        host: get(&a, "host").and_then(Value::as_str).map(String::from),
                        auto_cancel_ms: get(&a, "autoCancelMs").and_then(Value::as_f64).unwrap_or(0.0) as i64,
                    });
                }
                if acts.is_empty() {
                    bail!("{name}/{lname}: no hold input or activators");
                }
                for a in &acts {
                    if !names::is_input(&a.input) {
                        bail!("{name}/{lname}: unknown activator input {}", a.input);
                    }
                }
                layers.push(Layer {
                    kbm_show: r.entries(&kbm_block, &lname)?,
                    name: lname,
                    kbm,
                    pad,
                    has_kbm: get(l, "kbm").is_some(),
                    activators: acts,
                    inherit_unmapped: get(l, "inheritUnmapped").and_then(Value::as_bool).unwrap_or(false),
                });
            }
            let layer_names: Vec<&str> = layers.iter().map(|l| l.name.as_str()).collect();
            for l in &layers {
                for a in &l.activators {
                    if let Some(h) = &a.host {
                        if !layer_names.contains(&h.as_str()) {
                            bail!("{name}/{}: host layer {h} is not one of its layers", l.name);
                        }
                    }
                }
            }
            for (k, _) in pairs(get(p, "layerExtras")) {
                if !k.starts_with('_') && !layer_names.contains(&k.as_str()) {
                    bail!("{name}: layerExtras names unknown layer {k}");
                }
            }
            profiles.push(Profile {
                is_default,
                games: strings(get(p, "games")),
                mac_apps: strings(get(p, "macApps")),
                kbm: r.rows(get(p, "kbm").unwrap_or(&empty), &format!("{name}/kbm"))?,
                kbm_show: r.entries(get(p, "kbm").unwrap_or(&empty), &name)?,
                pad: r.rows(get(p, "pad").unwrap_or(&empty), &format!("{name}/pad"))?,
                layers,
                mac_only,
                ring: parse_ring(get(p, "ring"), &name, platform)?,
                name,
            });
        }
        let mut lower: Vec<String> = profiles.iter().map(|p| p.name.to_lowercase()).collect();
        lower.sort();
        lower.dedup();
        if lower.len() != profiles.len() {
            bail!("profile names must be unique");
        }

        let mut touchpads = [TouchpadSettings::default(), TouchpadSettings::default()];
        for (k, v) in pairs(get(&spec, "touchpads")) {
            let Ok(i) = k.parse::<usize>() else { continue };
            if i > 1 {
                continue;
            }
            let t = &mut touchpads[i];
            let b = |n: &str| get(&v, n).and_then(Value::as_bool);
            let f = |n: &str| get(&v, n).and_then(Value::as_f64);
            t.enable_taps = b("EnableTaps").unwrap_or(false);
            t.tap_time_window_ms = f("TapTimeWindowMs").unwrap_or(t.tap_time_window_ms);
            t.tap_max_motion = f("TapMaxMotion").unwrap_or(t.tap_max_motion);
            t.momentum = b("MouseMomentum").unwrap_or(false);
            t.jitter_reduction = b("MouseJitterReduction").unwrap_or(false);
        }

        let mut keyboard = None;
        if let Some(kb) = get(&spec, "keyboard") {
            if let Some(d) = get(kb, "OpenDescriptor").and_then(Value::as_str) {
                let by = [("ButtonGuide", "Steam"), ("ButtonBack", "View"), ("ButtonStart", "Menu"), ("ButtonShare", "QAM")];
                if let Some((_, input)) = by.iter().find(|(suffix, _)| d.ends_with(suffix)) {
                    keyboard = Some(KeyboardSettings {
                        input: input.to_string(),
                        max_press_ms: get(kb, "OpenPressMs").and_then(Value::as_f64).unwrap_or(300.0),
                    });
                }
            }
        }
        if let Some(mk) = mac_section.and_then(|m| get(m, "keyboard")) {
            if get(mk, "enabled").and_then(Value::as_bool) == Some(false) {
                keyboard = None;
            } else if let Some(input) =
                get(mk, "input").and_then(Value::as_str).map(String::from).or(keyboard.as_ref().map(|k| k.input.clone()))
            {
                let ms = get(mk, "maxPressMs").and_then(Value::as_f64).or(keyboard.as_ref().map(|k| k.max_press_ms)).unwrap_or(300.0);
                keyboard = Some(KeyboardSettings { input, max_press_ms: ms });
            }
        }

        let mut s = Settings::default();
        for src in [get(&spec, "settings"), mac_section.and_then(|m| get(m, "settings"))].into_iter().flatten() {
            let num = |k: &str, v: &mut f64| {
                if let Some(n) = get(src, k).and_then(Value::as_f64) {
                    *v = n
                }
            };
            num("padMouseSpeed", &mut s.pad_mouse_speed);
            num("padMouseAccel", &mut s.pad_mouse_accel);
            num("scrollSpeed", &mut s.scroll_speed);
            num("stickMouseSpeed", &mut s.stick_mouse_speed);
            num("stickDeadzone", &mut s.stick_deadzone);
            num("stickThreshold", &mut s.stick_threshold);
            num("triggerThreshold", &mut s.trigger_threshold);
            num("momentumFriction", &mut s.momentum_friction);
            num("panelDelayMs", &mut s.panel_delay_ms);
            num("tickHz", &mut s.tick_hz);
            let flag = |k: &str, v: &mut bool| {
                if let Some(b) = get(src, k).and_then(Value::as_bool) {
                    *v = b
                }
            };
            flag("naturalScroll", &mut s.natural_scroll);
            flag("panel", &mut s.panel);
            flag("virtualPad", &mut s.virtual_pad);
        }

        let mut notes = vec![];
        for p in &profiles {
            let mut unknown: Vec<String> = p
                .kbm
                .iter()
                .chain(p.layers.iter().flat_map(|l| l.kbm.iter()))
                .map(|r| r.target.clone())
                .filter(|t| {
                    let k = names::kind(t, platform);
                    // Pad targets in a kbm part: a mistake on either platform.
                    k == OutputKind::Unknown || k == OutputKind::PadTarget
                })
                .collect();
            unknown.sort();
            unknown.dedup();
            if !unknown.is_empty() {
                notes.push(format!("{}: no {:?} output for {}", p.name, platform, unknown.join(", ")));
            }
        }
        Ok(Layout { platform, profiles, touchpads, keyboard, settings: s, notes })
    }
}

fn parse_ring(j: Option<&Value>, profile: &str, platform: Platform) -> R<Option<Ring>> {
    let Some(j) = j else { return Ok(None) };
    let mut r = Ring::default();
    let num = |k: &str, v: &Value| v.as_f64().ok_or_else(|| LayoutError(format!("{profile}/ring: {k} is a number")));
    let pair = |k: &str, v: &Value| -> R<(f64, f64)> {
        match v.as_array().map(|a| a.as_slice()) {
            Some([a, b]) if a.is_number() && b.is_number() => Ok((a.as_f64().unwrap(), b.as_f64().unwrap())),
            _ => bail!("{profile}/ring: {k} is a pair of numbers"),
        }
    };
    for (k, v) in pairs(Some(j)) {
        if k.starts_with('_') {
            continue;
        }
        match k.as_str() {
            "move" | "aim" => {
                let s = v.as_str().filter(|s| *s == "L" || *s == "R");
                let Some(s) = s else { bail!("{profile}/ring: {k} is \"L\" or \"R\"") };
                if k == "move" { r.move_stick = Some(s.into()) } else { r.aim_stick = Some(s.into()) }
            }
            "moveKey" => {
                let ok = v.as_str().filter(|key| {
                    matches!(names::kind(key, platform), OutputKind::Key | OutputKind::MouseButton)
                });
                let Some(key) = ok else { bail!("{profile}/ring: moveKey must be a Key.* or Mouse.* button") };
                r.move_key = Some(key.into());
            }
            "moveRepeatMs" => {
                r.move_repeat_ms = num(&k, &v)?;
                if r.move_repeat_ms != 0.0 && r.move_repeat_ms < 30.0 {
                    bail!("{profile}/ring: moveRepeatMs is 0 (hold) or at least 30");
                }
            }
            "moveRadius" => r.move_radius = num(&k, &v)?,
            "aimRadius" => {
                (r.aim_min, r.aim_max) = pair(&k, &v)?;
                if r.aim_max < r.aim_min {
                    bail!("{profile}/ring: aimRadius is [nearest, farthest]");
                }
            }
            "center" => (r.center_x, r.center_y) = pair(&k, &v)?,
            "deadzone" => {
                let d = num(&k, &v)?;
                if !(0.0..0.9).contains(&d) {
                    bail!("{profile}/ring: deadzone is between 0 and 0.9");
                }
                r.deadzone = Some(d);
            }
            "holdOffKeys" => {
                for key in strings(Some(&v)) {
                    // Bare letters are allowed for brevity: "Q" is Key.Q.
                    let full = if key.contains('.') { key } else { format!("Key.{key}") };
                    if names::kind(&full, platform) != OutputKind::Key && names::kind(&full, platform) != OutputKind::MouseButton {
                        bail!("{profile}/ring: holdOffKeys has unknown key {full}");
                    }
                    r.hold_off_keys.push(full);
                }
            }
            "holdOffMs" => r.hold_off_ms = num(&k, &v)?,
            _ => bail!("{profile}/ring: unknown key {k}"),
        }
    }
    if r.move_stick.is_some() && r.move_stick == r.aim_stick {
        bail!("{profile}/ring: move and aim need different sticks");
    }
    Ok(Some(r))
}

/// A block with an override laid over it: keys replace keys, null deletes a
/// row (and stays, so it also drops a row a 'use' block brings in), and
/// "use" replaces the list.
pub fn merge(base: &Value, over: &Value) -> Value {
    let mut p = pairs(Some(base));
    for (k, v) in pairs(Some(over)) {
        if k.starts_with('_') {
            continue;
        }
        if let Some(e) = p.iter_mut().find(|e| e.0 == k) {
            e.1 = v;
        } else {
            p.push((k, v));
        }
    }
    to_object(p)
}

/// The extra's 'use' joins the block's, and its keys come after.
pub fn join(block: &Value, extra: &Value) -> Value {
    let mut p: Vec<(String, Value)> = vec![];
    let uses: Vec<String> = strings(get(block, "use")).into_iter().chain(strings(get(extra, "use"))).collect();
    if !uses.is_empty() {
        p.push(("use".into(), Value::Array(uses.into_iter().map(Value::String).collect())));
    }
    for src in [block, extra] {
        for (k, v) in pairs(Some(src)) {
            if k == "use" {
                continue;
            }
            p.retain(|e| e.0 != k);
            p.push((k, v));
        }
    }
    to_object(p)
}

fn substitute_menus(block: &Value, menus: Option<&str>) -> Value {
    let uses = strings(get(block, "use"));
    if !uses.iter().any(|u| u == "$menus") {
        return block.clone();
    }
    let replaced: Vec<Value> = uses
        .into_iter()
        .filter_map(|u| if u == "$menus" { menus.map(String::from) } else { Some(u) })
        .map(Value::String)
        .collect();
    to_object(pairs(Some(block)).into_iter().map(|(k, v)| if k == "use" { (k, Value::Array(replaced.clone())) } else { (k, v) }).collect())
}

/// Expands blocks and their 'use' lists into rows.
struct Resolver {
    blocks: Vec<(String, Value)>,
    platform: Platform,
}

impl Resolver {
    fn block(&self, name: &str) -> Option<&Value> {
        self.blocks.iter().rev().find(|b| b.0 == name).map(|b| &b.1)
    }

    /// Output string ("Key.Ctrl+Key.C") -> inputs, 'use' blocks first, a later key replacing an earlier one.
    fn expand(&self, block: &Value, path: &str, depth: usize) -> R<Vec<(String, Vec<String>)>> {
        if depth > 16 {
            bail!("{path}: 'use' nests too deep");
        }
        let mut merged: Vec<(String, Vec<String>)> = vec![];
        fn put(m: &mut Vec<(String, Vec<String>)>, k: String, v: Vec<String>) {
            if let Some(e) = m.iter_mut().find(|e| e.0 == k) {
                e.1 = v
            } else {
                m.push((k, v))
            }
        }
        for u in strings(get(block, "use")) {
            let Some(inner) = self.block(&u) else { bail!("unknown block '{u}' in {path}") };
            for (k, v) in self.expand(inner, &format!("{path}/{u}"), depth + 1)? {
                put(&mut merged, k, v);
            }
        }
        for (k, v) in pairs(Some(block)) {
            if k == "use" || k.starts_with('_') {
                continue;
            }
            if v.is_null() {
                merged.retain(|e| e.0 != k);
                continue;
            }
            put(&mut merged, k, strings(Some(&v)));
        }
        Ok(merged)
    }

    fn entries(&self, block: &Value, path: &str) -> R<Vec<Row>> {
        Ok(self.expand(block, path, 0)?.into_iter().map(|(t, i)| Row { target: t, inputs: i }).collect())
    }

    fn rows(&self, block: &Value, path: &str) -> R<Vec<Row>> {
        let _ = self.platform;
        let mut rows: Vec<Row> = vec![];
        for (outputs, inputs) in self.expand(block, path, 0)? {
            for raw in outputs.split('+') {
                let target = raw.trim();
                if target.is_empty() {
                    continue;
                }
                if !valid_output(target) {
                    bail!("{path}: bad output {target}");
                }
                for i in &inputs {
                    if !names::is_input(names::split(i).0) {
                        bail!("{path}: unknown input {i}");
                    }
                }
                if let Some(r) = rows.iter_mut().find(|r| r.target == target) {
                    for i in &inputs {
                        if !r.inputs.contains(i) {
                            r.inputs.push(i.clone());
                        }
                    }
                } else {
                    rows.push(Row { target: target.into(), inputs: inputs.clone() });
                }
            }
        }
        Ok(rows)
    }
}

/// (Key|Mouse|Mac).<word>, or a bare pad target name.
fn valid_output(t: &str) -> bool {
    let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    for p in ["Key.", "Mouse.", "Mac."] {
        if let Some(rest) = t.strip_prefix(p) {
            return word(rest);
        }
    }
    let mut c = t.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic()) && c.all(|x| x.is_ascii_alphanumeric())
}
