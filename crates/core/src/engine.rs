//! The layer state machine: controller state in, keys, mouse and a virtual
//! Xbox pad out.
//!
//! - A layer is engaged by its buttons. `hold` engages while held, after
//!   `delayMs`; pressing anything else meanwhile engages it at once. A
//!   `toggle` engages on press and stays until pressed again, its host layer
//!   lets go, or `cancelMs` passes with nothing on it used.
//! - A layer `in` another counts only while that one is engaged; the rest
//!   count only from the base, so Guide + R4 is the Guide layer's R4, not the
//!   Numbers layer.
//! - The newest engaged layer that maps a control decides what it does. What
//!   it leaves out falls through to the layer below and then the base, unless
//!   the layer is `exclusive`.
//! - A button holding a layer does nothing else, unless that layer, or one
//!   above it, maps it.
//! - Buttons held while the layers change stay silent until released, if the
//!   change gave them another job, so a held trigger doesn't turn into a
//!   click. Sticks carry on.
//! - A button with a `.Tap` waits to see which it is: a short press with
//!   nothing else pressed is the tap, anything longer its usual job.

use crate::action::{Act, Motion, System, Wheel};
use crate::control::{Control, Controls};
use crate::layout::{ClickToMove, Map, Profile};
use crate::tracker::{PadTracker, Step, Touch};
use crate::xbox::PadState;
use std::collections::{BTreeMap, BTreeSet};

/// How long a tap's output is held, so that games polling at 30 Hz see it.
const TAP_PULSE: f64 = 0.04;
/// A held wheel button turns again after this long, then this often.
const WHEEL_HOLD: f64 = 0.3;
const WHEEL_REPEAT: f64 = 0.07;

/// The controller's state at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputFrame {
    /// Buttons, D-pad and pad clicks. Triggers, sticks and taps come from below.
    pub buttons: Controls,
    /// LX LY RX RY from -1 (left, up) to 1 (right, down).
    pub sticks: [f64; 4],
    /// LT RT from 0 to 1.
    pub triggers: [f64; 2],
    /// Fingers on the left and right pad.
    pub touches: [Option<Touch>; 2],
    pub pad_pressure: [f32; 2],
}

impl InputFrame {
    /// How far an analog control is pushed, or None if it's a button.
    fn amount(&self, c: Control) -> Option<f64> {
        use Control::*;
        let s = &self.sticks;
        Some(match c {
            LT => self.triggers[0],
            RT => self.triggers[1],
            LLeft => (-s[0]).max(0.0),
            LRight => s[0].max(0.0),
            LUp => (-s[1]).max(0.0),
            LDown => s[1].max(0.0),
            RLeft => (-s[2]).max(0.0),
            RRight => s[2].max(0.0),
            RUp => (-s[3]).max(0.0),
            RDown => s[3].max(0.0),
            _ => return None,
        })
    }

    fn stick(&self, c: Control) -> (f64, f64) {
        if c == Control::LeftStick {
            (self.sticks[0], self.sticks[1])
        } else {
            (self.sticks[2], self.sticks[3])
        }
    }
}

/// What the engine asks the platform to do. The pad's state is read
/// separately, from `pad_state`.
#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    /// A key or mouse button goes down / up.
    Down(Act),
    Up(Act),
    /// Fired once on press.
    System(System),
    /// Pointer motion in pixels.
    Move(f64, f64),
    /// Scroll in pixels: positive dy scrolls up, positive dx left (CGEvent's sense).
    Scroll(f64, f64),
    /// Whole notches of the mouse wheel, up being positive.
    Notch(i32),
    /// Pointer placed in the front window: at the point cx, cy (fractions of
    /// its width and height) moved by dx, dy (fractions of its height, so a
    /// circle stays round).
    Place {
        cx: f64,
        cy: f64,
        dx: f64,
        dy: f64,
    },
}

#[derive(Clone, Debug)]
struct Engaged {
    layer: usize,
    via: Control,
    at: f64,
    used: bool,
}

#[derive(Clone, Debug)]
struct Pending {
    layer: usize,
    input: Control,
    at: f64,
}

/// Click-to-move state that lives across ticks.
#[derive(Clone, Debug)]
struct Walk {
    last_place: Option<(f64, f64)>,
    last_press: f64,
    press_dir: (f64, f64),
    press_until: Option<f64>,
    paused_until: f64,
}

impl Default for Walk {
    fn default() -> Self {
        Walk {
            last_place: None,
            last_press: f64::NEG_INFINITY,
            press_dir: (0.0, 0.0),
            press_until: None,
            paused_until: 0.0,
        }
    }
}

pub struct Engine {
    profile: Profile,
    pad: PadState,
    engaged: Vec<Engaged>,
    pending: Vec<Pending>,
    /// A button with a `.Tap` that may still turn out to be one.
    waiting: Option<(Control, f64)>,
    pulses: Vec<(Vec<Act>, f64)>,
    suppressed: Controls,
    digital: Controls,
    held: BTreeSet<Act>,
    fired: BTreeSet<System>,
    /// Wheel buttons held, and when each turns next.
    wheels: BTreeMap<Wheel, f64>,
    pads: [PadTracker; 2],
    click_feedback: [bool; 2],
    /// When each thumb last pressed a button or pushed a stick, and whether
    /// the touch on its pad is a palm.
    thumbs: [f64; 2],
    palms: [bool; 2],
    last_tick: Option<f64>,
    walk: Walk,
}

impl Engine {
    pub fn new(profile: Profile) -> Engine {
        Engine {
            pads: [PadTracker::new(&profile.settings), PadTracker::new(&profile.settings)],
            click_feedback: [false; 2],
            profile,
            pad: PadState::default(),
            engaged: vec![],
            pending: vec![],
            waiting: None,
            pulses: vec![],
            suppressed: Controls::default(),
            digital: Controls::default(),
            held: BTreeSet::new(),
            fired: BTreeSet::new(),
            wheels: BTreeMap::new(),
            thumbs: [f64::NEG_INFINITY; 2],
            palms: [false; 2],
            last_tick: None,
            walk: Walk::default(),
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }
    pub fn pad_state(&self) -> &PadState {
        &self.pad
    }
    /// The controls pressed on the last tick.
    pub fn digital(&self) -> Controls {
        self.digital
    }
    pub fn click_feedback(&self) -> [bool; 2] {
        self.click_feedback
    }
    pub fn engaged_layers(&self) -> Vec<&str> {
        self.engaged.iter().map(|e| self.profile.layers[e.layer].name.as_str()).collect()
    }
    pub fn top_layer(&self) -> Option<usize> {
        self.engaged.last().map(|entry| entry.layer)
    }

    /// Swaps in a profile. The outputs let go of what the old one held.
    pub fn set_profile(&mut self, p: Profile) -> Vec<Output> {
        let out = self.release_all();
        self.pads = [PadTracker::new(&p.settings), PadTracker::new(&p.settings)];
        self.profile = p;
        out
    }

    /// Lets go of everything held and forgets layers; buttons still held stay
    /// silent until released.
    pub fn release_all(&mut self) -> Vec<Output> {
        let held = std::mem::take(&mut self.held);
        self.pad = PadState::default();
        self.engaged.clear();
        self.pending.clear();
        self.waiting = None;
        self.pulses.clear();
        self.suppressed = self.digital;
        self.fired.clear();
        self.wheels.clear();
        self.walk = Walk::default();
        for p in &mut self.pads {
            p.reset();
        }
        ups(&held.into_iter().collect::<Vec<_>>()).collect()
    }

    /// The map that decides `c`, and how far up the engaged layers it is
    /// (None: the base). `wants` is what counts as deciding.
    fn decide(
        &self,
        engaged: &[Engaged],
        c: Control,
        wants: impl Fn(&Map) -> bool,
    ) -> Option<(Option<usize>, &Map)> {
        // A button holding a layer is out of reach of what is below it.
        let floor = engaged.iter().position(|e| e.via == c);
        for (i, e) in engaged.iter().enumerate().rev() {
            if floor.is_some_and(|f| i < f) {
                return None;
            }
            let l = &self.profile.layers[e.layer];
            if wants(&l.map) {
                return Some((Some(i), &l.map));
            }
            if l.exclusive {
                return None;
            }
        }
        (floor.is_none() && wants(&self.profile.map)).then_some((None, &self.profile.map))
    }

    fn claimed(&self, c: Control) -> Option<(Option<usize>, &Map)> {
        self.decide(&self.engaged, c, |m| m.claims(c))
    }

    /// The controls pressed now: buttons, and analog ones past their press
    /// point, which lets go a little later than it presses.
    fn pressed(&self, f: &InputFrame, taps: [bool; 2]) -> Controls {
        let s = &self.profile.settings;
        let mut d = f.buttons;
        for c in Control::ALL {
            if let Some(v) = f.amount(*c) {
                let (point, slack) =
                    if c.is_stick_direction() { (s.stick_press, 0.8) } else { (s.trigger_press, 0.7) };
                d.set(*c, v >= if self.digital.has(*c) { point * slack } else { point });
            }
        }
        d.set(Control::LPadTap, taps[0]);
        d.set(Control::RPadTap, taps[1]);
        d
    }

    /// Palm rejection: a touch that starts while its thumb is on a button or
    /// stick, or just after, is ignored until it lifts, and so is the rest of
    /// a touch once that thumb presses something.
    fn reject_palms(&mut self, f: &InputFrame, now: f64) -> InputFrame {
        use Control::*;
        let mut f = *f;
        let s = &self.profile.settings;
        if s.palm_reject_ms <= 0.0 {
            return f;
        }
        let busy = |buttons: [Control; 5], x: f64, y: f64| {
            buttons.iter().any(|b| f.buttons.has(*b)) || x.hypot(y) > s.stick_deadzone
        };
        let busy = [
            busy([DUp, DDown, DLeft, DRight, LS], f.sticks[0], f.sticks[1]),
            busy([A, B, X, Y, RS], f.sticks[2], f.sticks[3]),
        ];
        for (side, busy) in busy.into_iter().enumerate() {
            if busy {
                self.thumbs[side] = now;
            }
            if f.touches[side].is_none() {
                self.palms[side] = false;
            } else if !self.palms[side] && (now - self.thumbs[side]) * 1000.0 < s.palm_reject_ms {
                self.palms[side] = true;
                // Ends the touch without a tap or a glide.
                self.pads[side].reset();
            }
            if self.palms[side] {
                f.touches[side] = None;
            }
        }
        f
    }

    pub fn tick(&mut self, frame: &InputFrame, now: f64) -> Vec<Output> {
        let mut filtered = self.reject_palms(frame, now);
        self.click_feedback = [false; 2];
        for (side, button) in [Control::LPadClick, Control::RPadClick].into_iter().enumerate() {
            let point = self.profile.settings.pad_click_pressure as f32;
            let threshold = if self.digital.has(button) { point * 0.65 } else { point };
            if self.palms[side] && self.profile.settings.palm_reject_ms > 0.0 {
                filtered.buttons.remove(button);
            } else if point > 0.0
                && filtered.touches[side].is_some()
                && filtered.pad_pressure[side] >= threshold
            {
                filtered.buttons.insert(button);
            }
        }
        let frame = &filtered;
        let dt = (now - self.last_tick.unwrap_or(now)).clamp(0.0, 0.05);
        self.last_tick = Some(now);
        let left = self.pads[0].update(frame.touches[0], frame.buttons.has(Control::LPadClick), now, dt);
        let right = self.pads[1].update(frame.touches[1], frame.buttons.has(Control::RPadClick), now, dt);

        let before = self.digital;
        let d = self.pressed(frame, [left.tap, right.tap]);
        self.digital = d;
        let engaged_before = self.engaged.clone();

        for r in before.minus(d).iter() {
            self.let_go(r, now);
        }
        for p in d.minus(before).iter() {
            self.press(p, now);
        }
        self.settle(now);
        self.silence(&engaged_before, before.and(d), frame);

        let live = {
            let mut l = d.minus(self.suppressed);
            for p in &self.pending {
                l.remove(p.input);
            }
            if let Some((c, _)) = self.waiting {
                l.remove(c);
            }
            l
        };

        // What each control presses.
        let mut wanted: BTreeSet<Act> = BTreeSet::new();
        let mut systems: BTreeSet<System> = BTreeSet::new();
        let mut wheels: BTreeSet<Wheel> = BTreeSet::new();
        let mut pad = PadState::default();
        let mut add = |a: Act, amount: f64, on: bool| match a {
            Act::Axis(x) => pad.push(x, amount),
            _ if !on => {}
            Act::Pad(b) => pad.press(b),
            Act::System(s) => {
                systems.insert(s);
            }
            Act::Wheel(w) => {
                wheels.insert(w);
            }
            Act::Key(_) | Act::Mouse(_) => {
                wanted.insert(a);
            }
        };
        let mut used = vec![];
        let mut feedback = [false; 2];
        for c in Control::ALL.iter().copied().filter(|c| !c.is_whole()) {
            let on = live.has(c);
            // A trigger can feed an analog axis before it counts as pressed.
            let amount = match frame.amount(c) {
                Some(v) if !self.suppressed.has(c) => v,
                _ => on as u8 as f64,
            };
            if amount <= 0.0 && !on {
                continue;
            }
            let Some((at, map)) = self.claimed(c) else {
                continue;
            };
            let acts = map.press(c);
            if on && !acts.is_empty() {
                used.extend(at);
                if self.profile.settings.pad_click_haptics
                    && !before.has(c)
                    && acts.iter().any(|act| matches!(act, Act::Mouse(_)) && !self.held.contains(act))
                {
                    match c {
                        Control::LPadClick | Control::LPadTap => feedback[0] = true,
                        Control::RPadClick | Control::RPadTap => feedback[1] = true,
                        _ => {}
                    }
                }
            }
            acts.iter().for_each(|a| add(*a, amount, on));
        }
        for (acts, _) in &self.pulses {
            acts.iter().for_each(|a| add(*a, 1.0, true));
        }
        for i in used {
            self.engaged[i].used = true;
        }

        // What the sticks and pads move.
        let (mv, scroll) = self.motion(frame, [left, right], dt, &mut pad);
        let place = self.profile.click_to_move.clone().and_then(|r| self.walk(&r, frame, now, &mut wanted));

        self.pad = pad;
        let mut out: Vec<Output> = systems.difference(&self.fired).map(|s| Output::System(*s)).collect();
        self.fired = systems;
        self.wheels.retain(|w, _| wheels.contains(w));
        for w in wheels {
            let next = self.wheels.get(&w).copied();
            if next.is_none_or(|t| now >= t) {
                out.push(Output::Notch(if w == Wheel::Up { 1 } else { -1 }));
                self.wheels.insert(w, now + if next.is_none() { WHEEL_HOLD } else { WHEEL_REPEAT });
            }
        }
        let up: Vec<Act> = self.held.difference(&wanted).copied().collect();
        let down: Vec<Act> = wanted.difference(&self.held).copied().collect();
        out.extend(ups(&up));
        // Modifiers go down first and up last.
        out.extend(down.iter().filter(|a| a.is_modifier()).map(|a| Output::Down(*a)));
        out.extend(down.iter().filter(|a| !a.is_modifier()).map(|a| Output::Down(*a)));
        self.held = wanted;
        self.click_feedback = feedback;
        if mv != (0.0, 0.0) {
            out.push(Output::Move(mv.0, mv.1));
        }
        if scroll != (0.0, 0.0) {
            out.push(Output::Scroll(scroll.0, scroll.1));
        }
        out.extend(place);
        out
    }

    // ── Presses and layers ──────────────────────────────────────────────

    fn let_go(&mut self, c: Control, now: f64) {
        self.pending.retain(|p| p.input != c);
        while let Some(e) =
            self.engaged.iter().find(|e| e.via == c && self.profile.layers[e.layer].hold.contains(&c))
        {
            self.disengage(e.layer);
        }
        if let Some((_, at)) = self.waiting.take_if(|w| w.0 == c) {
            if (now - at) * 1000.0 <= self.profile.settings.tap_ms {
                let acts = self
                    .decide(&self.engaged, c, |m| m.tap(c).is_some())
                    .and_then(|(_, m)| m.tap(c))
                    .map(|a| a.to_vec());
                if let Some(acts) = acts {
                    self.pulses.push((acts, now + TAP_PULSE));
                }
            }
        }
    }

    fn press(&mut self, c: Control, now: f64) {
        // Something else pressed while a hold or a tap waits: it is a hold.
        self.waiting = None;
        for p in std::mem::take(&mut self.pending) {
            if p.input == c {
                self.pending.push(p);
            } else {
                self.engage(p.layer, p.input, now);
            }
        }
        if self.decide(&self.engaged, c, |m| m.tap(c).is_some()).is_some() {
            self.waiting = Some((c, now));
        }
        let top = self.engaged.len();
        for i in 0..self.profile.layers.len() {
            let l = &self.profile.layers[i];
            if !l.activators().any(|a| a == c) {
                continue;
            }
            if self.engaged.iter().any(|e| e.layer == i) {
                // Pressed again: the toggle goes, unless the layer has a job
                // for the button (another Tab in the app switcher).
                if !l.toggle.contains(&c) {
                    continue;
                }
                if !l.map.claims(c) {
                    self.disengage(i);
                }
                return;
            }
            let eligible = match &l.within {
                Some(h) => self.engaged.iter().any(|e| self.profile.layers[e.layer].name == *h),
                None => top == 0,
            };
            if !eligible {
                continue;
            }
            if l.hold.contains(&c) && l.delay_ms > 0.0 {
                self.pending.push(Pending { layer: i, input: c, at: now });
            } else {
                self.engage(i, c, now);
            }
            return;
        }
    }

    fn engage(&mut self, layer: usize, via: Control, now: f64) {
        if !self.engaged.iter().any(|e| e.layer == layer) {
            self.engaged.push(Engaged { layer, via, at: now, used: false });
        }
    }

    /// Lets a layer go, with every layer that is in it.
    fn disengage(&mut self, layer: usize) {
        self.engaged.retain(|e| e.layer != layer);
        for i in 0..self.profile.layers.len() {
            if self.profile.layers[i].within.as_ref() == Some(&self.profile.layers[layer].name) {
                self.pending.retain(|p| p.layer != i);
                if self.engaged.iter().any(|e| e.layer == i) {
                    self.disengage(i);
                }
            }
        }
    }

    /// Delays that ran out.
    fn settle(&mut self, now: f64) {
        let due = |at: f64, ms: f64| (now - at) * 1000.0 >= ms;
        for p in self.pending.clone() {
            if due(p.at, self.profile.layers[p.layer].delay_ms) {
                self.pending.retain(|q| q.layer != p.layer);
                self.engage(p.layer, p.input, now);
            }
        }
        for e in self.engaged.clone() {
            let l = &self.profile.layers[e.layer];
            if l.toggle.contains(&e.via) && l.cancel_ms > 0.0 && !e.used && due(e.at, l.cancel_ms) {
                self.disengage(e.layer);
            }
        }
        if self.waiting.is_some_and(|(_, at)| (now - at) * 1000.0 > self.profile.settings.tap_ms) {
            self.waiting = None;
        }
        self.pulses.retain(|p| now < p.1);
    }

    /// Silences held buttons whose job the layers just changed, and lets
    /// released ones speak again.
    fn silence(&mut self, before: &[Engaged], held: Controls, frame: &InputFrame) {
        let same = before.len() == self.engaged.len()
            && before.iter().zip(&self.engaged).all(|(a, b)| a.layer == b.layer);
        if !same {
            for c in held.iter().filter(|c| !c.is_stick_direction()) {
                if self.engaged.iter().any(|e| e.via == c) {
                    continue;
                }
                let job = |engaged: &[Engaged]| {
                    self.decide(engaged, c, |m| m.claims(c))
                        .map(|(_, m)| m.press(c).to_vec())
                        .unwrap_or_default()
                };
                if job(before) != job(&self.engaged) {
                    self.suppressed.insert(c);
                }
            }
        }
        for c in self.suppressed.iter() {
            // A trigger is let go only near its rest, not at its press point.
            if !self.digital.has(c) && frame.amount(c).is_none_or(|v| v < 0.05) {
                self.suppressed.remove(c);
            }
        }
    }

    // ── Sticks and pads ─────────────────────────────────────────────────

    fn motion(
        &self,
        frame: &InputFrame,
        steps: [Step; 2],
        dt: f64,
        pad: &mut PadState,
    ) -> ((f64, f64), (f64, f64)) {
        let s = &self.profile.settings;
        let (mut mv, mut scroll) = ((0.0, 0.0), (0.0, 0.0));
        for c in [Control::LeftStick, Control::RightStick, Control::LeftPad, Control::RightPad] {
            let Some((_, map)) = self.claimed(c) else {
                continue;
            };
            for m in map.motion(c) {
                let xbox = match m {
                    Motion::LeftStick => Some(0),
                    Motion::RightStick => Some(2),
                    _ => None,
                };
                let vertical = *m == Motion::ScrollVertical;
                if matches!(c, Control::LeftStick | Control::RightStick) {
                    let (x, y) = frame.stick(c);
                    if let Some(i) = xbox {
                        pad.push_stick(i, x);
                        pad.push_stick(i + 1, y);
                        continue;
                    }
                    // Past the deadzone, slow near the middle for aiming.
                    let curve = |v: f64| {
                        let m = ((v.abs() - s.stick_deadzone) / (1.0 - s.stick_deadzone)).max(0.0);
                        v.signum() * m * m * dt
                    };
                    let (x, y) = (curve(x), curve(y));
                    if *m == Motion::Pointer {
                        mv = (mv.0 + x * s.stick_pointer_speed, mv.1 + y * s.stick_pointer_speed);
                    } else {
                        // A stick points where to go.
                        scroll.1 -= y * s.scroll_speed;
                        scroll.0 -= if vertical { 0.0 } else { x * s.scroll_speed };
                    }
                    continue;
                }
                let side = (c == Control::RightPad) as usize;
                if let Some(i) = xbox {
                    // The finger is the stick: its place on the pad is the push.
                    if let Some(t) = frame.touches[side] {
                        pad.push_stick(i, ((t.x - 0.5) * 2.4).clamp(-1.0, 1.0));
                        pad.push_stick(i + 1, ((t.y - 0.5) * 2.4).clamp(-1.0, 1.0));
                    }
                    continue;
                }
                let step = steps[side];
                if *m == Motion::Pointer {
                    let k = s.pointer_speed * (1.0 + s.pointer_acceleration * (step.speed / 2.0).min(1.5));
                    mv = (mv.0 + step.dx * k, mv.1 + step.dy * k);
                } else {
                    // A finger drags the content.
                    let k = if s.natural_scroll { s.scroll_speed } else { -s.scroll_speed };
                    scroll.1 += step.dy * k;
                    scroll.0 += if vertical { 0.0 } else { step.dx * k };
                }
            }
        }
        (mv, scroll)
    }

    /// Click to move. The aim stick points (nearer or farther with the push);
    /// else the walking stick points at a fixed distance and holds or taps
    /// its button. A stick that an engaged layer maps is left to the layer.
    /// Nothing is placed while both sticks rest, so a pad keeps the pointer.
    fn walk(
        &mut self,
        r: &ClickToMove,
        frame: &InputFrame,
        now: f64,
        wanted: &mut BTreeSet<Act>,
    ) -> Option<Output> {
        // A key that starts targeting pauses walking; a left click or Esc
        // ends that (the cast was confirmed or dropped).
        let mut new = wanted.difference(&self.held);
        if new.clone().any(|a| r.pause_after.contains(a)) {
            self.walk.paused_until = now + r.pause_ms / 1000.0;
        }
        if new.any(|a| ClickToMove::ends_pause(*a)) {
            self.walk.paused_until = 0.0;
        }
        let paused = now < self.walk.paused_until;

        let dz = r.deadzone.unwrap_or(self.profile.settings.stick_deadzone);
        let taken = |c: Control| self.engaged.iter().any(|e| self.profile.layers[e.layer].map.claims(c));
        let push = |c: Option<Control>| -> Option<(f64, f64, f64)> {
            let (x, y) = frame.stick(c.filter(|c| !taken(*c))?);
            let m = x.hypot(y);
            (m > dz).then(|| (x / m, y / m, ((m - dz) / (1.0 - dz)).min(1.0)))
        };
        let (walk, aim) = (push(r.walk), push(r.aim));

        if let (Some(with), Some(w)) = (r.with, walk) {
            if r.repeat_ms <= 0.0 {
                // Held, as PoE's Move skill wants; let go while targeting.
                if !paused {
                    wanted.insert(with);
                }
            } else {
                // Tapped: a click gives the move order again. Never while
                // aiming (it would go to the aim point) or targeting.
                if let Some(until) = self.walk.press_until {
                    if now < until {
                        wanted.insert(with);
                    } else {
                        self.walk.press_until = None;
                    }
                }
                if self.walk.press_until.is_none() && aim.is_none() && !paused {
                    let since = (now - self.walk.last_press) * 1000.0;
                    let cos = (w.0 * self.walk.press_dir.0 + w.1 * self.walk.press_dir.1).clamp(-1.0, 1.0);
                    let turned = since >= 40.0 && cos.acos().to_degrees() > 20.0;
                    if since >= r.repeat_ms || turned {
                        self.walk.press_until = Some(now + 0.012);
                        self.walk.last_press = now;
                        self.walk.press_dir = (w.0, w.1);
                        wanted.insert(with);
                    }
                }
            }
        } else if let (Some(with), Some(until)) = (r.with, self.walk.press_until) {
            // The stick let go mid-tap: finish the click.
            if now < until {
                wanted.insert(with);
            } else {
                self.walk.press_until = None;
            }
        }

        let to = if let Some(a) = aim {
            let d = r.aim_radius.0 + (r.aim_radius.1 - r.aim_radius.0) * a.2;
            (a.0 * d, a.1 * d)
        } else if let Some(w) = walk {
            (w.0 * r.radius, w.1 * r.radius)
        } else {
            self.walk.last_place = None;
            return None;
        };
        if self.walk.last_place.is_some_and(|l| (l.0 - to.0).abs() < 0.002 && (l.1 - to.1).abs() < 0.002) {
            return None;
        }
        self.walk.last_place = Some(to);
        Some(Output::Place { cx: r.center.0, cy: r.center.1, dx: to.0, dy: to.1 })
    }
}

/// Plain keys before modifiers.
fn ups(acts: &[Act]) -> impl Iterator<Item = Output> + '_ {
    let plain = acts.iter().filter(|a| !a.is_modifier());
    plain.chain(acts.iter().filter(|a| a.is_modifier())).map(|a| Output::Up(*a))
}
