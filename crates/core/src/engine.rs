//! The layer and activator state machine. One engine runs each output
//! "slot": keyboard/mouse (kbm) and the virtual Xbox pad (pad). Each slot
//! runs its own layers: only the layers that name the slot exist in it.
//!
//! - Rows map an output to inputs; any input fires it.
//! - A layer is engaged by its activators. `hold` engages while held, after
//!   `delay_ms`; pressing anything else meanwhile engages it at once. A
//!   toggle engages on press and stays until pressed again (unless
//!   `also_fire`), its host layer lets go, or `auto_cancel_ms` passes with
//!   none of its rows fired.
//! - An activator with a `host` counts only while that layer is engaged; one
//!   without counts only from the base layer, so Steam + R4 is the Steam
//!   layer's R4, not the Numbers layer.
//! - The newest engaged layer's rows replace the base rows. With
//!   `inherit_unmapped`, the layer below still answers to inputs this layer
//!   does not use.
//! - An engaged activator's input is hidden from rows unless `also_fire`.
//! - Buttons held when the layer changes stay silent until released, so a
//!   held trigger does not turn into a click. Sticks carry on.
//! - A short press of the keyboard input with nothing else pressed fires the
//!   on-screen keyboard action.
//! - A profile's ring places the pointer around the character (kbm slot).

use crate::layout::{Activator, KeyboardSettings, Layer, Layout, Mode, Profile, Ring, Row};
use crate::names::{self, OutputKind};
use crate::tracker::{PadTracker, Step, Touch};
use crate::xbox::PadState;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The controller's state at one moment, by input name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputFrame {
    /// Buttons held: A B X Y LB RB View Menu LS RS Steam QAM L4 R4 L5 R5 DUp DDown DLeft DRight LPadClick RPadClick.
    pub buttons: BTreeSet<String>,
    /// LX LY RX RY from -1 (left/up) to 1 (right/down); LT RT from 0 to 1.
    pub axes: BTreeMap<String, f64>,
    /// Fingers on the pads: 0 is the left pad, 1 the right.
    pub touches: [Option<Touch>; 2],
}

impl InputFrame {
    pub fn axis(&self, n: &str) -> f64 {
        self.axes.get(n).copied().unwrap_or(0.0)
    }
}

/// What the engine asks the platform to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    /// Key.*, Mouse.<button> or a media key goes down / up.
    Down(String),
    Up(String),
    /// An action fired once on press (Mac.*, the on-screen keyboard).
    Action(String),
    /// Pointer motion in pixels.
    Move(f64, f64),
    /// Scroll in pixels: positive dy scrolls up, positive dx left (CGEvent's sense).
    Scroll(f64, f64),
    /// Pointer placed in the front window (a ring): at the point cx, cy
    /// (fractions of its width and height) moved by dx, dy (fractions of its
    /// height, so the ring stays round).
    Place { cx: f64, cy: f64, dx: f64, dy: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Kbm,
    Pad,
}

#[derive(Clone, Debug)]
struct Engaged {
    layer: usize,
    activator: usize,
    at: f64,
    fired: bool,
    via: String,
}

#[derive(Clone, Debug)]
struct Pending {
    layer: usize,
    activator: usize,
    at: f64,
}

/// Ring state that lives across ticks.
#[derive(Clone, Debug)]
struct RingState {
    last_place: Option<(f64, f64)>,
    last_tap: f64,
    tap_dir: (f64, f64),
    tap_until: Option<f64>,
    hold_off_until: f64,
}

impl Default for RingState {
    fn default() -> Self {
        RingState { last_place: None, last_tap: f64::NEG_INFINITY, tap_dir: (0.0, 0.0), tap_until: None, hold_off_until: 0.0 }
    }
}

pub struct Engine {
    pub slot: Slot,
    layout: Layout,
    profile: Profile,
    /// The profile's layers that have this slot.
    layers: Vec<Layer>,
    pad_state: PadState,
    engaged: Vec<Engaged>,
    pending: Vec<Pending>,
    suppressed: HashSet<String>,
    prev_digital: HashSet<String>,
    prev_actions: BTreeSet<String>,
    pressed_out: BTreeSet<String>,
    pads: [PadTracker; 2],
    last_tick: Option<f64>,
    osk_press_at: Option<f64>,
    osk_other: bool,
    ring: RingState,
    /// The digital inputs seen on the last tick (for monitor).
    digital: HashSet<String>,
}

fn slot_layers(p: &Profile, slot: Slot) -> Vec<Layer> {
    p.layers.iter().filter(|l| if slot == Slot::Kbm { l.has_kbm } else { l.pad.is_some() }).cloned().collect()
}

fn trackers(l: &Layout) -> [PadTracker; 2] {
    let f = l.settings.momentum_friction;
    [PadTracker::new(l.touchpads[0].clone(), f), PadTracker::new(l.touchpads[1].clone(), f)]
}

impl Engine {
    pub fn new(layout: Layout, profile: Option<&str>, slot: Slot) -> Engine {
        let p = profile.and_then(|n| layout.profile(n)).unwrap_or_else(|| layout.default_profile()).clone();
        Engine {
            slot,
            layers: slot_layers(&p, slot),
            profile: p,
            pads: trackers(&layout),
            layout,
            pad_state: PadState::default(),
            engaged: vec![],
            pending: vec![],
            suppressed: HashSet::new(),
            prev_digital: HashSet::new(),
            prev_actions: BTreeSet::new(),
            pressed_out: BTreeSet::new(),
            last_tick: None,
            osk_press_at: None,
            osk_other: false,
            ring: RingState::default(),
            digital: HashSet::new(),
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    pub fn pad_state(&self) -> &PadState {
        &self.pad_state
    }
    pub fn digital(&self) -> &HashSet<String> {
        &self.digital
    }
    pub fn pressed_outputs(&self) -> &BTreeSet<String> {
        &self.pressed_out
    }
    pub fn engaged_layers(&self) -> Vec<String> {
        self.engaged.iter().map(|e| self.layers[e.layer].name.clone()).collect()
    }
    /// The newest engaged layer and when it engaged.
    pub fn top_layer(&self) -> Option<(&Layer, f64)> {
        self.engaged.last().map(|e| (&self.layers[e.layer], e.at))
    }

    fn set_profile_value(&mut self, p: Profile) {
        self.layers = slot_layers(&p, self.slot);
        self.profile = p;
    }

    /// Swaps in a new layout, staying on the same profile if it still exists.
    pub fn set_layout(&mut self, l: Layout) -> Vec<Output> {
        let out = self.release_all();
        let p = l.profile(&self.profile.name).unwrap_or_else(|| l.default_profile()).clone();
        self.pads = trackers(&l);
        self.layout = l;
        self.set_profile_value(p);
        out
    }

    pub fn set_profile(&mut self, name: &str) -> Vec<Output> {
        let Some(p) = self.layout.profile(name).cloned() else { return vec![] };
        if p.name == self.profile.name {
            return vec![];
        }
        let out = self.release_all();
        self.set_profile_value(p);
        out
    }

    /// Lets go of everything held and forgets layers; buttons still held stay
    /// silent until released.
    pub fn release_all(&mut self) -> Vec<Output> {
        let held = std::mem::take(&mut self.pressed_out);
        let mut out: Vec<Output> = held.iter().filter(|o| !names::is_modifier(o)).map(|o| Output::Up(o.clone())).collect();
        out.extend(held.iter().filter(|o| names::is_modifier(o)).map(|o| Output::Up(o.clone())));
        self.pad_state = PadState::default();
        self.engaged.clear();
        self.pending.clear();
        self.suppressed = self.prev_digital.clone();
        self.prev_actions.clear();
        self.osk_press_at = None;
        self.ring = RingState::default();
        for p in &mut self.pads {
            p.reset();
        }
        out
    }

    fn rows_of<'a>(&'a self, l: &'a Layer) -> &'a [Row] {
        match self.slot {
            Slot::Kbm => &l.kbm,
            Slot::Pad => l.pad.as_deref().unwrap_or(&[]),
        }
    }

    fn base_rows(&self) -> &[Row] {
        match self.slot {
            Slot::Kbm => &self.profile.kbm,
            Slot::Pad => &self.profile.pad,
        }
    }

    fn keyboard(&self) -> Option<KeyboardSettings> {
        if self.slot == Slot::Kbm {
            self.layout.keyboard.clone()
        } else {
            None
        }
    }

    fn activator(&self, layer: usize, index: usize) -> &Activator {
        &self.layers[layer].activators[index]
    }

    pub fn tick(&mut self, frame: &InputFrame, now: f64) -> Vec<Output> {
        let dt = (now - self.last_tick.unwrap_or(now)).clamp(0.0, 0.05);
        self.last_tick = Some(now);
        let s = self.layout.settings.clone();
        let platform = self.layout.platform;

        let left = self.pads[0].update(frame.touches[0], frame.buttons.contains("LPadClick"), now, dt);
        let right = self.pads[1].update(frame.touches[1], frame.buttons.contains("RPadClick"), now, dt);

        let mut d: HashSet<String> = frame.buttons.iter().filter(|b| names::is_input(b)).cloned().collect();
        for (name, &v) in &frame.axes {
            if names::is_trigger(name) {
                let on = if self.prev_digital.contains(name) { s.trigger_threshold * 0.7 } else { s.trigger_threshold };
                if v >= on {
                    d.insert(name.clone());
                }
            } else if names::is_stick(name) {
                for (key, value) in [(format!("+{name}"), v), (format!("-{name}"), -v), (name.clone(), v.abs())] {
                    let on = if self.prev_digital.contains(&key) { s.stick_threshold * 0.8 } else { s.stick_threshold };
                    if value >= on {
                        d.insert(key);
                    }
                }
            }
        }
        if left.tap {
            d.insert("LPadTap".into());
        }
        if right.tap {
            d.insert("RPadTap".into());
        }
        self.digital = d.clone();

        let sorted = |set: Vec<String>| {
            let mut v = set;
            v.sort_by(|a, b| {
                (names::input_order(names::split(a).0), a.as_str()).cmp(&(names::input_order(names::split(b).0), b.as_str()))
            });
            v
        };
        let pressed = sorted(d.difference(&self.prev_digital).cloned().collect());
        let released = sorted(self.prev_digital.difference(&d).cloned().collect());
        let mut out = vec![];
        let layers_before: Vec<usize> = self.engaged.iter().map(|e| e.layer).collect();

        for r in &released {
            let pend = self.pending.clone();
            self.pending = pend.into_iter().filter(|p| self.activator(p.layer, p.activator).input != *r).collect();
            for e in self.engaged.clone() {
                if e.via == *r && self.activator(e.layer, e.activator).mode == Mode::Hold {
                    self.disengage(e.layer);
                }
            }
            if let (Some(kb), Some(t)) = (self.keyboard(), self.osk_press_at) {
                if *r == kb.input {
                    if !self.osk_other && (now - t) * 1000.0 <= kb.max_press_ms {
                        out.push(Output::Action(names::KEYBOARD_ACTION.into()));
                    }
                    self.osk_press_at = None;
                }
            }
        }
        for p in &pressed {
            if let Some(kb) = self.keyboard() {
                if *p == kb.input {
                    self.osk_press_at = Some(now);
                    self.osk_other = false;
                } else if self.osk_press_at.is_some() {
                    self.osk_other = true;
                }
            }
            // Something else pressed while a hold waits: it is a hold, not a tap.
            if self.pending.iter().any(|q| self.activator(q.layer, q.activator).input != *p) {
                for q in std::mem::take(&mut self.pending) {
                    let via = self.activator(q.layer, q.activator).input.clone();
                    self.engage(q.layer, q.activator, now, via);
                }
            }
            self.press(p, now);
        }
        for q in self.pending.clone() {
            let a = self.activator(q.layer, q.activator).clone();
            if (now - q.at) * 1000.0 >= a.delay_ms as f64 {
                self.engage(q.layer, q.activator, now, a.input.clone());
                self.pending.retain(|x| !(x.layer == q.layer && x.activator == q.activator));
            }
        }
        for e in self.engaged.clone() {
            let a = self.activator(e.layer, e.activator);
            if a.mode == Mode::Toggle && a.auto_cancel_ms > 0 && !e.fired && (now - e.at) * 1000.0 >= a.auto_cancel_ms as f64 {
                self.disengage(e.layer);
            }
        }

        // Inputs that let a layer through to rows.
        let mut also_fire = HashSet::new();
        let mut masked: HashSet<String> = self.pending.iter().map(|q| self.activator(q.layer, q.activator).input.clone()).collect();
        for e in &self.engaged {
            if self.activator(e.layer, e.activator).also_fire {
                also_fire.insert(e.via.clone());
            } else {
                masked.insert(e.via.clone());
            }
        }
        masked.retain(|m| !also_fire.contains(m));
        if self.engaged.iter().map(|e| e.layer).collect::<Vec<_>>() != layers_before {
            for i in self.prev_digital.intersection(&d) {
                if !names::is_stick(names::split(i).0) && !also_fire.contains(i) {
                    self.suppressed.insert(i.clone());
                }
            }
        }
        self.suppressed.retain(|x| d.contains(x));
        let live: HashSet<String> = d.iter().filter(|x| !masked.contains(*x) && !self.suppressed.contains(*x)).cloned().collect();

        // Rows.
        let mut desired = BTreeSet::new();
        let mut actions = BTreeSet::new();
        let mut pad = PadState::default();
        let mut mv = (0.0, 0.0);
        let mut scroll = (0.0, 0.0);
        let steps: [Step; 2] = [left, right];
        for (row, layer_index) in self.effective_rows() {
            match names::kind(&row.target, platform) {
                OutputKind::Key | OutputKind::Media | OutputKind::MouseButton | OutputKind::Action => {
                    if !row.inputs.iter().any(|i| live.contains(i)) {
                        continue;
                    }
                    if row.target.starts_with("Mac.") {
                        actions.insert(row.target.clone());
                    } else {
                        desired.insert(row.target.clone());
                    }
                    self.mark_fired(layer_index);
                }
                OutputKind::MouseAxis => {
                    let axis = &row.target[6..];
                    for input in &row.inputs {
                        let (name, sign) = names::split(input);
                        let mut v = 0.0;
                        // A finger drags the content; a stick points where to go.
                        let mut drags = s.natural_scroll;
                        if names::is_pad_axis(name) {
                            let step = steps[if name.starts_with('L') { 0 } else { 1 }];
                            let raw = if name.ends_with('X') { step.dx } else { step.dy };
                            v = if axis == "X" || axis == "Y" {
                                raw * s.pad_mouse_speed * (1.0 + s.pad_mouse_accel * (step.speed / 2.0).min(1.5))
                            } else {
                                raw * s.scroll_speed
                            };
                        } else if names::is_stick(name) || names::is_trigger(name) {
                            let mut a = frame.axis(name);
                            if sign != 0 {
                                a = if sign > 0 { a.max(0.0) } else { a.min(0.0) };
                            }
                            if a.abs() <= s.stick_deadzone {
                                continue;
                            }
                            let mag = (a.abs() - s.stick_deadzone) / (1.0 - s.stick_deadzone);
                            let rate = if axis == "X" || axis == "Y" { s.stick_mouse_speed } else { s.scroll_speed };
                            v = a.signum() * mag * mag * rate * dt;
                            drags = false;
                        }
                        let v_scroll = if drags { v } else { -v };
                        match axis {
                            "X" => mv.0 += v,
                            "Y" => mv.1 += v,
                            "Scroll" => scroll.1 += v_scroll,
                            _ => scroll.0 += v_scroll,
                        }
                    }
                }
                OutputKind::PadTarget => {
                    if names::is_analog_target(&row.target) {
                        let mut best: f64 = 0.0;
                        for input in &row.inputs {
                            let (name, sign) = names::split(input);
                            let v = if names::is_stick(name) || names::is_trigger(name) {
                                if masked.contains(name) || self.suppressed.contains(name) {
                                    continue;
                                }
                                let v = frame.axis(name);
                                if sign != 0 { (sign as f64 * v).max(0.0) } else { v }
                            } else if live.contains(input) {
                                1.0
                            } else {
                                0.0
                            };
                            if v.abs() > best.abs() {
                                best = v;
                            }
                        }
                        if best != 0.0 {
                            pad.axes.insert(row.target.clone(), best);
                        }
                    } else if row.inputs.iter().any(|i| live.contains(i)) {
                        pad.buttons.insert(row.target.clone());
                        self.mark_fired(layer_index);
                    }
                }
                OutputKind::Unknown => {}
            }
        }

        let mut place = None;
        if self.slot == Slot::Kbm {
            if let Some(ring) = self.profile.ring.clone() {
                place = self.steer(&ring, frame, now, &mut desired);
            }
        }

        self.pad_state = pad;
        for a in actions.difference(&self.prev_actions) {
            out.push(Output::Action(a.clone()));
        }
        self.prev_actions = actions;

        let ups: Vec<String> = self.pressed_out.difference(&desired).cloned().collect();
        let downs: Vec<String> = desired.difference(&self.pressed_out).cloned().collect();
        out.extend(ups.iter().filter(|o| !names::is_modifier(o)).map(|o| Output::Up(o.clone())));
        out.extend(ups.iter().filter(|o| names::is_modifier(o)).map(|o| Output::Up(o.clone())));
        out.extend(downs.iter().filter(|o| names::is_modifier(o)).map(|o| Output::Down(o.clone())));
        out.extend(downs.iter().filter(|o| !names::is_modifier(o)).map(|o| Output::Down(o.clone())));
        self.pressed_out = desired;

        if mv != (0.0, 0.0) {
            out.push(Output::Move(mv.0, mv.1));
        }
        if scroll != (0.0, 0.0) {
            out.push(Output::Scroll(scroll.0, scroll.1));
        }
        if let Some(p) = place {
            out.push(p);
        }
        self.prev_digital = d;
        out
    }

    fn mark_fired(&mut self, layer: Option<usize>) {
        if let Some(li) = layer {
            if let Some(e) = self.engaged.iter_mut().find(|e| e.layer == li) {
                e.fired = true;
            }
        }
    }

    // ── Ring ────────────────────────────────────────────────────────────

    /// The aim stick points (nearer or farther with the push); else the move
    /// stick points at a fixed distance and holds or taps the move key. A
    /// stick that an engaged layer maps (Steam's volume on the right stick)
    /// is left to the layer. Nothing is placed while both sticks rest, so the
    /// trackpad keeps the pointer.
    fn steer(&mut self, ring: &Ring, frame: &InputFrame, now: f64, desired: &mut BTreeSet<String>) -> Option<Output> {
        // Targeting: a key in holdOffKeys going down starts a hold-off; a
        // left click or Escape ends it (the cast was confirmed or dropped).
        for o in desired.difference(&self.pressed_out) {
            if ring.hold_off_keys.contains(o) {
                self.ring.hold_off_until = now + ring.hold_off_ms / 1000.0;
            }
        }
        if desired.difference(&self.pressed_out).any(|o| o == "Mouse.Left" || o == "Key.Esc") {
            self.ring.hold_off_until = 0.0;
        }
        let holding_off = now < self.ring.hold_off_until;

        let layer_inputs: HashSet<String> = self
            .effective_rows()
            .into_iter()
            .filter(|(_, li)| li.is_some())
            .flat_map(|(r, _)| r.inputs.into_iter().map(|i| names::split(&i).0.to_string()))
            .collect();
        let dz = ring.deadzone.unwrap_or(self.layout.settings.stick_deadzone);
        let stick = |side: &Option<String>| -> Option<(f64, f64, f64)> {
            let side = side.as_ref()?;
            let (xn, yn) = (format!("{side}X"), format!("{side}Y"));
            if layer_inputs.contains(&xn) || layer_inputs.contains(&yn) {
                return None;
            }
            let (x, y) = (frame.axis(&xn), frame.axis(&yn));
            let m = x.hypot(y);
            if m <= dz {
                return None;
            }
            Some((x / m, y / m, ((m - dz) / (1.0 - dz)).min(1.0)))
        };
        let walk = stick(&ring.move_stick);
        let aim = stick(&ring.aim_stick);

        if let (Some(key), Some(w)) = (&ring.move_key, walk) {
            if ring.move_repeat_ms <= 0.0 {
                // Held, as PoE's Move skill wants; let go while targeting.
                if !holding_off {
                    desired.insert(key.clone());
                }
            } else {
                // Tapped: a click re-issues the move order. Never while
                // aiming (it would go to the aim point) or targeting.
                if let Some(until) = self.ring.tap_until {
                    if now < until {
                        desired.insert(key.clone());
                    } else {
                        self.ring.tap_until = None;
                    }
                }
                if self.ring.tap_until.is_none() && aim.is_none() && !holding_off {
                    let since = (now - self.ring.last_tap) * 1000.0;
                    let cos = (w.0 * self.ring.tap_dir.0 + w.1 * self.ring.tap_dir.1).clamp(-1.0, 1.0);
                    let turned = since >= 40.0 && cos.acos().to_degrees() > 20.0;
                    if since >= ring.move_repeat_ms || turned {
                        self.ring.tap_until = Some(now + 0.012);
                        self.ring.last_tap = now;
                        self.ring.tap_dir = (w.0, w.1);
                        desired.insert(key.clone());
                    }
                }
            }
        } else if let (Some(key), Some(until)) = (&ring.move_key, self.ring.tap_until) {
            // The stick let go mid-tap: finish the click.
            if now < until {
                desired.insert(key.clone());
            } else {
                self.ring.tap_until = None;
            }
        }

        let to = if let Some(a) = aim {
            let r = ring.aim_min + (ring.aim_max - ring.aim_min) * a.2;
            (a.0 * r, a.1 * r)
        } else if let Some(w) = walk {
            (w.0 * ring.move_radius, w.1 * ring.move_radius)
        } else {
            self.ring.last_place = None;
            return None;
        };
        if let Some(l) = self.ring.last_place {
            if (l.0 - to.0).abs() < 0.002 && (l.1 - to.1).abs() < 0.002 {
                return None;
            }
        }
        self.ring.last_place = Some(to);
        Some(Output::Place { cx: ring.center_x, cy: ring.center_y, dx: to.0, dy: to.1 })
    }

    // ── Layers ──────────────────────────────────────────────────────────

    fn press(&mut self, input: &str, now: f64) {
        for li in 0..self.layers.len() {
            for ai in 0..self.layers[li].activators.len() {
                let a = self.layers[li].activators[ai].clone();
                if a.input != input {
                    continue;
                }
                if let Some(ei) = self.engaged.iter().position(|e| e.layer == li) {
                    if a.mode != Mode::Toggle {
                        continue;
                    }
                    if a.also_fire {
                        // Pressed again while engaged: it goes to the rows (another Tab).
                        self.engaged[ei].at = now;
                        return;
                    }
                    self.disengage(li);
                    return;
                }
                let eligible = match &a.host {
                    Some(h) => self.engaged.iter().any(|e| self.layers[e.layer].name == *h),
                    None => self.engaged.is_empty(),
                };
                if !eligible {
                    continue;
                }
                if a.mode == Mode::Hold && a.delay_ms > 0 {
                    self.pending.push(Pending { layer: li, activator: ai, at: now });
                } else {
                    self.engage(li, ai, now, input.to_string());
                }
                return;
            }
        }
    }

    fn engage(&mut self, layer: usize, activator: usize, now: f64, via: String) {
        if self.engaged.iter().any(|e| e.layer == layer) {
            return;
        }
        self.engaged.push(Engaged { layer, activator, at: now, fired: false, via });
    }

    /// Lets a layer go, with every layer hosted by it.
    fn disengage(&mut self, layer: usize) {
        if !self.engaged.iter().any(|e| e.layer == layer) {
            return;
        }
        self.engaged.retain(|e| e.layer != layer);
        let name = self.layers[layer].name.clone();
        for e in self.engaged.clone() {
            if self.activator(e.layer, e.activator).host.as_deref() == Some(name.as_str()) {
                self.disengage(e.layer);
            }
        }
        let pend = std::mem::take(&mut self.pending);
        self.pending = pend.into_iter().filter(|p| self.activator(p.layer, p.activator).host.as_deref() != Some(name.as_str())).collect();
    }

    /// The rows that answer now, each with the layer it came from (None: base).
    pub fn effective_rows(&self) -> Vec<(Row, Option<usize>)> {
        let mut result = vec![];
        let mut claimed: HashSet<String> = HashSet::new();
        let mut i = self.engaged.len() as isize - 1;
        loop {
            let (rows, li) = if i >= 0 {
                let l = self.engaged[i as usize].layer;
                (self.rows_of(&self.layers[l]), Some(l))
            } else {
                (self.base_rows(), None)
            };
            for row in rows {
                let inputs: Vec<String> = row.inputs.iter().filter(|x| !claimed.contains(*x)).cloned().collect();
                if !inputs.is_empty() {
                    result.push((Row { target: row.target.clone(), inputs }, li));
                }
            }
            if i < 0 || !self.layers[self.engaged[i as usize].layer].inherit_unmapped {
                break;
            }
            claimed.extend(rows.iter().flat_map(|r| r.inputs.iter().cloned()));
            i -= 1;
        }
        result
    }
}
