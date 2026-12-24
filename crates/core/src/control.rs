//! The controls a controller has, as the layout names them. Xbox names where
//! Xbox has the control, Steam Deck names (L4 R4 L5 R5) for grips and paddles.

use std::fmt;

macro_rules! controls {
    ($($id:ident $name:literal,)*) => {
        /// One control. The order is the order presses are handled in within a
        /// tick. The last five are whole sticks, pads and the D-pad; they never
        /// press, they only take a mapping for all their directions at once.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum Control { $($id),* }

        impl Control {
            pub const ALL: &'static [Control] = &[$(Control::$id),*];
            pub const COUNT: usize = Control::ALL.len();

            pub fn name(self) -> &'static str {
                match self { $(Control::$id => $name),* }
            }

            pub fn parse(s: &str) -> Option<Control> {
                match s { $($name => Some(Control::$id),)* _ => None }
            }
        }
    };
}

controls! {
    A "A", B "B", X "X", Y "Y", LB "LB", RB "RB", View "View", Menu "Menu", LS "LS", RS "RS",
    Guide "Guide", Share "Share", R4 "R4", L4 "L4", R5 "R5", L5 "L5",
    DUp "DPad.Up", DDown "DPad.Down", DLeft "DPad.Left", DRight "DPad.Right",
    LT "LT", RT "RT",
    LUp "LeftStick.Up", LDown "LeftStick.Down", LLeft "LeftStick.Left", LRight "LeftStick.Right",
    RUp "RightStick.Up", RDown "RightStick.Down", RLeft "RightStick.Left", RRight "RightStick.Right",
    LPadClick "LeftPad.Click", LPadTap "LeftPad.Tap", RPadClick "RightPad.Click", RPadTap "RightPad.Tap",
    DPad "DPad", LeftStick "LeftStick", RightStick "RightStick", LeftPad "LeftPad", RightPad "RightPad",
}

use Control::*;

impl Control {
    pub fn bit(self) -> u64 {
        1 << self as u8
    }

    /// The four directions of a stick or the D-pad: up, down, left, right.
    pub fn directions(self) -> Option<[Control; 4]> {
        Some(match self {
            DPad => [DUp, DDown, DLeft, DRight],
            LeftStick => [LUp, LDown, LLeft, LRight],
            RightStick => [RUp, RDown, RLeft, RRight],
            _ => return None,
        })
    }

    /// The stick, pad or D-pad a direction, click or tap belongs to.
    pub fn whole(self) -> Option<Control> {
        Some(match self {
            DUp | DDown | DLeft | DRight => DPad,
            LUp | LDown | LLeft | LRight => LeftStick,
            RUp | RDown | RLeft | RRight => RightStick,
            LPadClick | LPadTap => LeftPad,
            RPadClick | RPadTap => RightPad,
            _ => return None,
        })
    }

    pub fn is_whole(self) -> bool {
        self as u8 >= DPad as u8
    }

    /// The whole controls that move something rather than press it.
    pub fn is_mover(self) -> bool {
        matches!(self, LeftStick | RightStick | LeftPad | RightPad)
    }

    pub fn is_stick_direction(self) -> bool {
        matches!(self.whole(), Some(LeftStick | RightStick))
    }

    /// A press shorter than a hold can be told apart on these.
    pub fn can_tap(self) -> bool {
        !self.is_whole()
            && !self.is_stick_direction()
            && !matches!(self, LPadClick | LPadTap | RPadClick | RPadTap)
    }
}

impl fmt::Display for Control {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A set of controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls(pub u64);

impl Controls {
    pub fn has(self, c: Control) -> bool {
        self.0 & c.bit() != 0
    }
    pub fn insert(&mut self, c: Control) {
        self.0 |= c.bit();
    }
    pub fn remove(&mut self, c: Control) {
        self.0 &= !c.bit();
    }
    pub fn set(&mut self, c: Control, on: bool) {
        if on {
            self.insert(c)
        } else {
            self.remove(c)
        }
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    /// In this set and not in the other.
    pub fn minus(self, o: Controls) -> Controls {
        Controls(self.0 & !o.0)
    }
    pub fn and(self, o: Controls) -> Controls {
        Controls(self.0 & o.0)
    }
    pub fn iter(self) -> impl Iterator<Item = Control> {
        Control::ALL.iter().copied().filter(move |c| self.has(*c))
    }
}

impl FromIterator<Control> for Controls {
    fn from_iter<T: IntoIterator<Item = Control>>(it: T) -> Self {
        let mut s = Controls::default();
        for c in it {
            s.insert(c);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for c in Control::ALL {
            assert_eq!(Control::parse(c.name()), Some(*c));
        }
        const { assert!(Control::COUNT <= 64, "Controls is one u64") };
        assert_eq!(Control::parse("Steam"), None);
    }

    #[test]
    fn wholes_and_directions_agree() {
        for c in Control::ALL {
            for d in c.directions().into_iter().flatten() {
                assert_eq!(d.whole(), Some(*c));
            }
        }
    }
}
