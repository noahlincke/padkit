//! Pictures of controllers: where each control sits, what is printed on it,
//! and the body around them. To add one, add a function and a line in
//! `MODELS`; CONTRIBUTING.md says how to look at it.

use super::theme::*;
use egui::epaint::{Mesh, PathShape, Vertex, WHITE_UV};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use padkit_core::Control::{self, *};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Round(f32),
    /// Half its width and height, and a tilt in degrees.
    Bar(f32, f32, f32),
    Cross(f32),
    Stick(f32),
    RoundPad(f32),
    SquarePad(f32, f32, f32),
}

/// A control, where its middle is, and its shape.
pub type Placement = (Control, f32, f32, Part);

pub struct Model {
    pub name: &'static str,
    /// USB vendor and product ids it is picked for; none is any other.
    ids: &'static [(u16, u16)],
    legend: Legend,
    /// Half the body, from the top middle clockwise to the bottom middle.
    half: fn(&mut Pen),
    screen: Option<Vec2>,
    /// In order: the ones behind the body first.
    pub parts: &'static [Placement],
    behind: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Legend {
    Xbox,
    Elite,
    Steam,
    PlayStation,
    Nintendo,
}

use Part::*;

/// Left and right triggers and bumpers, the way they look over the top edge.
macro_rules! top {
    ($x:expr, $y:expr, $tilt:expr) => {
        [
            (LT, -$x, $y - 18.0, Bar(19.0, 13.0, -$tilt)),
            (RT, $x, $y - 18.0, Bar(19.0, 13.0, $tilt)),
            (LB, -$x, $y, Bar(31.0, 9.0, -$tilt)),
            (RB, $x, $y, Bar(31.0, 9.0, $tilt)),
        ]
    };
}
macro_rules! parts {
    ($top:expr, $back:expr, $front:expr) => {{
        const N: usize = 4 + $back.len() + $front.len();
        const ALL: [Placement; N] = join(&[&$top, &$back, &$front]);
        &ALL
    }};
}
const fn join<const N: usize>(lists: &[&[Placement]]) -> [Placement; N] {
    let mut all = [(A, 0.0, 0.0, Round(0.0)); N];
    let (mut n, mut l) = (0, 0);
    while l < lists.len() {
        let mut i = 0;
        while i < lists[l].len() {
            all[n] = lists[l][i];
            (n, i) = (n + 1, i + 1);
        }
        l += 1;
    }
    all
}

const NONE: [Placement; 0] = [];
/// Four buttons on the back, behind the body.
const BACK_4: [Placement; 4] = [
    (L4, -76.0, 78.0, Bar(6.0, 15.0, 22.0)),
    (R4, 76.0, 78.0, Bar(6.0, 15.0, -22.0)),
    (L5, -48.0, 68.0, Bar(6.0, 13.0, 12.0)),
    (R5, 48.0, 68.0, Bar(6.0, 13.0, -12.0)),
];
#[rustfmt::skip]
const XBOX_FRONT: [Placement; 11] = [
    (LeftStick, -76.0, -28.0, Stick(21.0)), (DPad, -38.0, 24.0, Cross(21.0)), (RightStick, 38.0, 24.0, Stick(21.0)),
    (Y, 78.0, -47.0, Round(9.5)), (X, 60.0, -29.0, Round(9.5)), (B, 96.0, -29.0, Round(9.5)), (A, 78.0, -11.0, Round(9.5)),
    (View, -20.0, -29.0, Round(5.5)), (Menu, 20.0, -29.0, Round(5.5)), (Share, 0.0, -12.0, Bar(6.0, 3.5, 0.0)), (Guide, 0.0, -54.0, Round(11.0)),
];
#[rustfmt::skip]
const EIGHTBITDO_PRO: [Placement; 10] = [
    (DPad, -92.0, -30.0, Cross(21.0)), (LeftStick, -45.0, 20.0, Stick(21.0)), (RightStick, 45.0, 20.0, Stick(21.0)),
    (Y, 92.0, -48.0, Round(9.5)), (X, 74.0, -30.0, Round(9.5)), (B, 110.0, -30.0, Round(9.5)), (A, 92.0, -12.0, Round(9.5)),
    (View, -24.0, -36.0, Bar(7.0, 4.0, 0.0)), (Menu, 24.0, -36.0, Bar(7.0, 4.0, 0.0)), (Guide, 0.0, -10.0, Round(8.0)),
];
/// Two buttons beside the bumpers (L4, R4) and two on the back (L5, R5).
#[rustfmt::skip]
const ULTIMATE_2: &[Placement] = parts!(top!(82.0, -82.0, 6.0), [
    (L4, -38.0, -76.0, Bar(10.0, 7.0, 0.0)), (R4, 38.0, -76.0, Bar(10.0, 7.0, 0.0)),
    (L5, -76.0, 78.0, Bar(6.0, 15.0, 22.0)), (R5, 76.0, 78.0, Bar(6.0, 15.0, -22.0)),
], NO_SHARE_FRONT);
/// The Xbox one without Share.
#[rustfmt::skip]
const NO_SHARE_FRONT: [Placement; 10] = [
    XBOX_FRONT[0], XBOX_FRONT[1], XBOX_FRONT[2], XBOX_FRONT[3], XBOX_FRONT[4], XBOX_FRONT[5], XBOX_FRONT[6], XBOX_FRONT[7], XBOX_FRONT[8], XBOX_FRONT[10],
];

#[rustfmt::skip]
pub static MODELS: &[Model] = &[
    Model {
        name: "Steam Controller", ids: &[(0x28DE, 0x1302), (0x28DE, 0x1303), (0x28DE, 0x1304), (0x28DE, 0x1305)], legend: Legend::Steam, screen: None, behind: 8,
        half: |p| {
            p.to(0.0, -72.0).to(60.0, -73.0).curve((88.0, -77.0), (108.0, -72.0), (121.0, -50.0))
                .curve((138.0, -14.0), (152.0, 46.0), (149.0, 86.0)).curve((146.0, 115.0), (116.0, 121.0), (104.0, 100.0))
                .curve((96.0, 84.0), (92.0, 64.0), (70.0, 63.0)).to(0.0, 63.0);
        },
        parts: parts!(top!(86.0, -78.0, 6.0), [
            (L4, -139.0, 8.0, Bar(6.0, 17.0, -14.0)), (R4, 139.0, 8.0, Bar(6.0, 17.0, 14.0)),
            (L5, -149.0, 48.0, Bar(6.0, 17.0, -8.0)), (R5, 149.0, 48.0, Bar(6.0, 17.0, 8.0)),
        ], [
            (DPad, -92.0, -41.0, Cross(19.0)), (LeftStick, -46.0, -37.0, Stick(19.0)), (RightStick, 46.0, -37.0, Stick(19.0)),
            (Y, 92.0, -57.0, Round(8.5)), (X, 76.0, -41.0, Round(8.5)), (B, 108.0, -41.0, Round(8.5)), (A, 92.0, -25.0, Round(8.5)),
            (LeftPad, -55.0, 21.0, SquarePad(31.0, 30.0, 2.0)), (RightPad, 55.0, 21.0, SquarePad(31.0, 30.0, -2.0)),
            (View, -20.0, -61.0, Bar(6.0, 3.5, 0.0)), (Menu, 20.0, -61.0, Bar(6.0, 3.5, 0.0)), (Guide, 0.0, -41.0, Round(9.0)), (Share, 0.0, 21.0, Bar(9.0, 4.5, 0.0)),
        ]),
    },
    Model {
        name: "Steam Controller (2015)", ids: &[(0x28DE, 0x1102), (0x28DE, 0x1142), (0x28DE, 0x1106)], legend: Legend::Steam, screen: None, behind: 6,
        half: |p| {
            p.to(0.0, -64.0).to(34.0, -65.0).curve((58.0, -84.0), (102.0, -84.0), (122.0, -56.0))
                .curve((142.0, -26.0), (154.0, 42.0), (146.0, 84.0)).curve((140.0, 110.0), (114.0, 106.0), (104.0, 86.0))
                .curve((96.0, 70.0), (84.0, 62.0), (64.0, 62.0)).to(0.0, 62.0);
        },
        parts: parts!(top!(82.0, -82.0, 8.0), [
            (L4, -145.0, 26.0, Bar(6.0, 26.0, -11.0)), (R4, 145.0, 26.0, Bar(6.0, 26.0, 11.0)),
        ], [
            (LeftPad, -80.0, -22.0, RoundPad(39.0)), (RightPad, 80.0, -22.0, RoundPad(39.0)), (LeftStick, -36.0, 34.0, Stick(18.0)),
            (Y, 38.0, 18.0, Round(8.5)), (X, 22.0, 34.0, Round(8.5)), (B, 54.0, 34.0, Round(8.5)), (A, 38.0, 50.0, Round(8.5)),
            (View, -23.0, -34.0, Bar(6.0, 4.5, 0.0)), (Guide, 0.0, -34.0, Round(10.0)), (Menu, 23.0, -34.0, Bar(6.0, 4.5, 0.0)),
        ]),
    },
    Model {
        name: "Steam Deck", ids: &[(0x28DE, 0x1205)], legend: Legend::Steam, screen: Some(vec2(82.0, 52.0)), behind: 8,
        half: |p| {
            p.to(0.0, -62.0).to(124.0, -62.0).curve((144.0, -62.0), (156.0, -46.0), (156.0, -28.0))
                .to(156.0, 32.0).curve((156.0, 50.0), (146.0, 62.0), (126.0, 62.0)).to(0.0, 62.0);
        },
        parts: parts!([
            (LT, -122.0, -72.0, Bar(17.0, 9.0, 0.0)), (RT, 122.0, -72.0, Bar(17.0, 9.0, 0.0)),
            (LB, -122.0, -62.0, Bar(24.0, 6.0, 0.0)), (RB, 122.0, -62.0, Bar(24.0, 6.0, 0.0)),
        ], [
            (L4, -156.0, -8.0, Bar(5.0, 11.0, 0.0)), (R4, 156.0, -8.0, Bar(5.0, 11.0, 0.0)),
            (L5, -156.0, 20.0, Bar(5.0, 11.0, 0.0)), (R5, 156.0, 20.0, Bar(5.0, 11.0, 0.0)),
        ], [
            (DPad, -136.0, -34.0, Cross(13.0)), (LeftStick, -105.0, -30.0, Stick(13.0)), (RightStick, 105.0, -30.0, Stick(13.0)),
            (Y, 135.0, -46.0, Round(6.0)), (X, 124.0, -35.0, Round(6.0)), (B, 146.0, -35.0, Round(6.0)), (A, 135.0, -24.0, Round(6.0)),
            (LeftPad, -116.0, 12.0, SquarePad(20.0, 20.0, 0.0)), (RightPad, 116.0, 12.0, SquarePad(20.0, 20.0, 0.0)),
            (View, -99.0, -52.0, Bar(4.5, 3.0, 0.0)), (Menu, 99.0, -52.0, Bar(4.5, 3.0, 0.0)), (Guide, -116.0, 44.0, Bar(9.0, 4.0, 0.0)), (Share, 116.0, 44.0, Bar(9.0, 4.0, 0.0)),
        ]),
    },
    Model {
        name: "DualSense", ids: &[(0x054C, 0x0CE6)], legend: Legend::PlayStation, screen: None, behind: 4, half: sony,
        parts: parts!(top!(91.0, -76.0, 5.0), NONE, [
            (DPad, -92.0, -30.0, Cross(21.0)), (LeftStick, -45.0, 20.0, Stick(21.0)), (RightStick, 45.0, 20.0, Stick(21.0)),
            (Y, 92.0, -48.0, Round(9.5)), (X, 74.0, -30.0, Round(9.5)), (B, 110.0, -30.0, Round(9.5)), (A, 92.0, -12.0, Round(9.5)),
            (RightPad, 0.0, -42.0, SquarePad(46.0, 23.0, 0.0)), (View, -59.0, -57.0, Bar(3.0, 6.0, 10.0)), (Menu, 59.0, -57.0, Bar(3.0, 6.0, -10.0)),
            (Guide, 0.0, 12.0, Round(8.0)), (Share, 0.0, 34.0, Bar(8.0, 3.0, 0.0)),
        ]),
    },
    Model {
        name: "DualSense Edge", ids: &[(0x054C, 0x0DF2)], legend: Legend::PlayStation, screen: None, behind: 6, half: sony,
        parts: parts!(top!(91.0, -76.0, 5.0), [(L4, -72.0, 58.0, Bar(13.0, 7.0, 24.0)), (R4, 72.0, 58.0, Bar(13.0, 7.0, -24.0))], [
            (DPad, -92.0, -30.0, Cross(21.0)), (LeftStick, -45.0, 18.0, Stick(21.0)), (RightStick, 45.0, 18.0, Stick(21.0)),
            (Y, 92.0, -48.0, Round(9.5)), (X, 74.0, -30.0, Round(9.5)), (B, 110.0, -30.0, Round(9.5)), (A, 92.0, -12.0, Round(9.5)),
            (RightPad, 0.0, -42.0, SquarePad(46.0, 23.0, 0.0)), (View, -59.0, -57.0, Bar(3.0, 6.0, 10.0)), (Menu, 59.0, -57.0, Bar(3.0, 6.0, -10.0)),
            (Guide, 0.0, 10.0, Round(8.0)), (Share, 0.0, 28.0, Bar(8.0, 3.0, 0.0)), (L5, -45.0, 46.0, Bar(8.0, 3.0, 0.0)), (R5, 45.0, 46.0, Bar(8.0, 3.0, 0.0)),
        ]),
    },
    Model {
        name: "DualShock 4", ids: &[(0x054C, 0x05C4), (0x054C, 0x09CC), (0x054C, 0x0BA0)], legend: Legend::PlayStation, screen: None, behind: 4, half: sony,
        parts: parts!(top!(91.0, -76.0, 5.0), NONE, [
            (DPad, -92.0, -30.0, Cross(21.0)), (LeftStick, -45.0, 20.0, Stick(21.0)), (RightStick, 45.0, 20.0, Stick(21.0)),
            (Y, 92.0, -48.0, Round(9.5)), (X, 74.0, -30.0, Round(9.5)), (B, 110.0, -30.0, Round(9.5)), (A, 92.0, -12.0, Round(9.5)),
            (RightPad, 0.0, -40.0, SquarePad(40.0, 22.0, 0.0)), (View, -52.0, -56.0, Bar(3.0, 6.0, 0.0)), (Menu, 52.0, -56.0, Bar(3.0, 6.0, 0.0)), (Guide, 0.0, 22.0, Round(8.0)),
        ]),
    },
    Model {
        name: "Switch Pro Controller", ids: &[(0x057E, 0x2009), (0x057E, 0x2069), (0x057E, 0x2008), (0x057E, 0x200E), (0x057E, 0x2068)], legend: Legend::Nintendo, screen: None, behind: 4,
        half: |p| {
            p.to(0.0, -70.0).to(42.0, -71.0).curve((72.0, -83.0), (106.0, -79.0), (120.0, -51.0))
                .curve((136.0, -16.0), (152.0, 44.0), (147.0, 84.0)).curve((142.0, 112.0), (116.0, 115.0), (103.0, 95.0))
                .curve((90.0, 74.0), (80.0, 56.0), (54.0, 55.0)).to(0.0, 55.0);
        },
        parts: parts!(top!(80.0, -82.0, 6.0), NONE, [
            (LeftStick, -80.0, -27.0, Stick(21.0)), (DPad, -41.0, 22.0, Cross(21.0)), (RightStick, 41.0, 22.0, Stick(21.0)),
            (Y, 82.0, -46.0, Round(9.5)), (X, 64.0, -28.0, Round(9.5)), (B, 100.0, -28.0, Round(9.5)), (A, 82.0, -10.0, Round(9.5)),
            (View, -32.0, -53.0, Round(5.0)), (Menu, 32.0, -53.0, Round(5.0)), (Share, -20.0, -30.0, Bar(4.5, 4.5, 0.0)), (Guide, 20.0, -30.0, Round(6.0)),
        ]),
    },
    Model {
        name: "Xbox Elite", ids: &[(0x045E, 0x02E3), (0x045E, 0x0B00), (0x045E, 0x0B05), (0x045E, 0x0B22)], legend: Legend::Elite, screen: None, behind: 8, half: xbox,
        parts: parts!(top!(82.0, -82.0, 6.0), BACK_4, [
            (LeftStick, -76.0, -28.0, Stick(21.0)), (DPad, -38.0, 24.0, Cross(21.0)), (RightStick, 38.0, 24.0, Stick(21.0)),
            (Y, 78.0, -47.0, Round(9.5)), (X, 60.0, -29.0, Round(9.5)), (B, 96.0, -29.0, Round(9.5)), (A, 78.0, -11.0, Round(9.5)),
            (View, -20.0, -29.0, Round(5.5)), (Menu, 20.0, -29.0, Round(5.5)), (Guide, 0.0, -54.0, Round(11.0)),
        ]),
    },
    Model {
        name: "8BitDo Ultimate 2", ids: &[(0x2DC8, 0x6012)], legend: Legend::Xbox, screen: None, behind: 8, half: xbox, parts: ULTIMATE_2,
    },
    Model {
        // The Switch version: the same with Nintendo's letters.
        name: "8BitDo Ultimate 2 Bluetooth", ids: &[(0x2DC8, 0x6011)], legend: Legend::Nintendo, screen: None, behind: 8, half: xbox, parts: ULTIMATE_2,
    },
    Model {
        name: "8BitDo Ultimate 2C", ids: &[(0x2DC8, 0x301B), (0x2DC8, 0x301C), (0x2DC8, 0x301D)], legend: Legend::Xbox, screen: None, behind: 6, half: xbox,
        parts: parts!(top!(82.0, -82.0, 6.0), [(L4, -38.0, -76.0, Bar(10.0, 7.0, 0.0)), (R4, 38.0, -76.0, Bar(10.0, 7.0, 0.0))], NO_SHARE_FRONT),
    },
    Model {
        name: "8BitDo Pro 3", ids: &[(0x2DC8, 0x6009)], legend: Legend::Nintendo, screen: None, behind: 8, half: sony,
        parts: parts!(top!(91.0, -76.0, 5.0), [
            (L4, -44.0, -73.0, Bar(10.0, 7.0, 0.0)), (R4, 44.0, -73.0, Bar(10.0, 7.0, 0.0)),
            (L5, -72.0, 58.0, Bar(13.0, 7.0, 24.0)), (R5, 72.0, 58.0, Bar(13.0, 7.0, -24.0)),
        ], EIGHTBITDO_PRO),
    },
    Model {
        name: "8BitDo Pro 2", ids: &[(0x2DC8, 0x6003), (0x2DC8, 0x6006)], legend: Legend::Nintendo, screen: None, behind: 6, half: sony,
        parts: parts!(top!(91.0, -76.0, 5.0), [(L4, -72.0, 58.0, Bar(13.0, 7.0, 24.0)), (R4, 72.0, 58.0, Bar(13.0, 7.0, -24.0))], EIGHTBITDO_PRO),
    },
    Model {
        name: "HORIPad for Steam", ids: &[(0x0F0D, 0x01AB), (0x0F0D, 0x0196)], legend: Legend::Steam, screen: None, behind: 8, half: xbox,
        parts: parts!(top!(82.0, -82.0, 6.0), BACK_4, XBOX_FRONT),
    },
    Model {
        name: "Flydigi Vader or Apex", ids: &[(0x37D7, 0x2401), (0x37D7, 0x2501), (0x37D7, 0x2502), (0x04B4, 0x2412)], legend: Legend::Xbox, screen: None, behind: 8, half: xbox,
        parts: parts!(top!(82.0, -82.0, 6.0), BACK_4, NO_SHARE_FRONT),
    },
    Model {
        name: "Xbox Controller", ids: &[], legend: Legend::Xbox, screen: None, behind: 4, half: xbox,
        parts: parts!(top!(82.0, -82.0, 6.0), NONE, XBOX_FRONT),
    },
];

fn xbox(p: &mut Pen) {
    p.to(0.0, -72.0)
        .to(36.0, -72.0)
        .curve((48.0, -72.0), (52.0, -79.0), (64.0, -80.0))
        .curve((94.0, -82.0), (112.0, -70.0), (122.0, -46.0))
        .curve((137.0, -6.0), (152.0, 48.0), (149.0, 84.0))
        .curve((147.0, 113.0), (121.0, 121.0), (104.0, 102.0))
        .curve((88.0, 84.0), (78.0, 60.0), (52.0, 58.0))
        .to(0.0, 58.0);
}

fn sony(p: &mut Pen) {
    p.to(0.0, -70.0)
        .to(62.0, -70.0)
        .curve((86.0, -75.0), (106.0, -71.0), (118.0, -50.0))
        .curve((136.0, -16.0), (152.0, 46.0), (147.0, 88.0))
        .curve((144.0, 116.0), (118.0, 120.0), (107.0, 100.0))
        .curve((95.0, 76.0), (88.0, 50.0), (66.0, 47.0))
        .curve((52.0, 46.0), (50.0, 54.0), (38.0, 54.0))
        .to(0.0, 54.0);
}

/// The picture for a controller, by its USB ids.
pub fn index_of(vendor: u16, product: u16) -> usize {
    let exact = MODELS.iter().position(|m| m.ids.contains(&(vendor, product)));
    // A newer one from the same maker looks more like its siblings than like an Xbox pad.
    // 8BitDo and the rest make all shapes, so those get the Xbox one.
    let family = [0x28DE, 0x054C, 0x057E].contains(&vendor);
    let maker = || MODELS.iter().position(|m| family && m.ids.iter().any(|i| i.0 == vendor));
    exact.or_else(maker).unwrap_or(MODELS.len() - 1)
}

// ── Bodies ──────────────────────────────────────────────────────────────

pub struct Pen(Vec<Pos2>);

impl Pen {
    fn to(&mut self, x: f32, y: f32) -> &mut Pen {
        self.0.push(pos2(x, y));
        self
    }
    fn curve(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> &mut Pen {
        let p0 = *self.0.last().unwrap();
        let v = |p: (f32, f32)| vec2(p.0, p.1);
        for i in 1..=14 {
            let t = i as f32 / 14.0;
            let u = 1.0 - t;
            let p =
                p0.to_vec2() * u * u * u + v(a) * 3.0 * u * u * t + v(b) * 3.0 * u * t * t + v(c) * t * t * t;
            self.0.push(p.to_pos2());
        }
        self
    }
}

struct Body {
    outline: Vec<Pos2>,
    triangles: Vec<[u32; 3]>,
}

impl Model {
    fn body(&self) -> &'static Body {
        static BODIES: OnceLock<Vec<Body>> = OnceLock::new();
        let all = BODIES.get_or_init(|| {
            let make = |m: &Model| {
                let mut p = Pen(vec![]);
                (m.half)(&mut p);
                let mirrored: Vec<Pos2> =
                    p.0.iter().rev().filter(|q| q.x > 0.0).map(|q| pos2(-q.x, q.y)).collect();
                p.0.extend(mirrored);
                Body { triangles: triangulate(&p.0), outline: p.0 }
            };
            MODELS.iter().map(make).collect()
        });
        &all[MODELS.iter().position(|m| std::ptr::eq(m, self)).unwrap_or(0)]
    }

    pub fn has(&self, c: Control) -> bool {
        self.parts.iter().any(|p| p.0 == c || c.whole() == Some(p.0))
            || stick_of(c).is_some_and(|w| self.has(w))
    }

    /// What is printed on it, short.
    pub fn glyph(&self, c: Control) -> &'static str {
        use Legend::*;
        match (self.legend, c) {
            (PlayStation, A) => "×",
            (PlayStation, B) => "○",
            (PlayStation, X) => "□",
            (PlayStation, Y) => "△",
            (PlayStation, LB) => "L1",
            (PlayStation, RB) => "R1",
            (PlayStation, LT) => "L2",
            (PlayStation, RT) => "R2",
            (PlayStation, LS) => "L3",
            (PlayStation, RS) => "R3",
            (PlayStation, Guide) => "PS",
            (PlayStation, L4) => "LB",
            (PlayStation, R4) => "RB",
            (PlayStation, L5 | R5) => "Fn",
            (Nintendo, A) => "B",
            (Nintendo, B) => "A",
            (Nintendo, X) => "Y",
            (Nintendo, Y) => "X",
            (Nintendo, LB) => "L",
            (Nintendo, RB) => "R",
            (Nintendo, LT) => "ZL",
            (Nintendo, RT) => "ZR",
            (Nintendo, View) => "−",
            (Nintendo, Menu) => "+",
            (Steam, LB) => "L1",
            (Steam, RB) => "R1",
            (Steam, LT) => "L2",
            (Steam, RT) => "R2",
            (Steam, LS) => "L3",
            (Steam, RS) => "R3",
            (Elite, R4) => "P1",
            (Elite, R5) => "P2",
            (Elite, L4) => "P3",
            (Elite, L5) => "P4",
            (_, A) => "A",
            (_, B) => "B",
            (_, X) => "X",
            (_, Y) => "Y",
            (_, LB) => "LB",
            (_, RB) => "RB",
            (_, LT) => "LT",
            (_, RT) => "RT",
            (_, LS) => "LS",
            (_, RS) => "RS",
            (_, L4) => "L4",
            (_, R4) => "R4",
            (_, L5) => "L5",
            (_, R5) => "R5",
            (_, DUp | LUp | RUp) => "↑",
            (_, DDown | LDown | RDown) => "↓",
            (_, DLeft | LLeft | RLeft) => "←",
            (_, DRight | LRight | RRight) => "→",
            _ => "",
        }
    }

    /// What people call it.
    pub fn title(&self, c: Control) -> String {
        use Legend::*;
        let l = self.legend;
        match c {
            LT => "Left trigger".into(),
            RT => "Right trigger".into(),
            LB => "Left bumper".into(),
            RB => "Right bumper".into(),
            View => match l {
                PlayStation => "Create",
                Nintendo => "Minus",
                _ => "View",
            }
            .into(),
            Menu => match l {
                PlayStation => "Options",
                Nintendo => "Plus",
                _ => "Menu",
            }
            .into(),
            Guide => match l {
                PlayStation => "PS button",
                Nintendo => "Home",
                Steam => "Steam button",
                _ if self.name.starts_with("Xbox") => "Xbox button",
                _ => "Home",
            }
            .into(),
            Share => match l {
                PlayStation => "Mute",
                Nintendo => "Capture",
                Steam => "Quick access",
                _ => "Share",
            }
            .into(),
            LS => "Left stick, pressed".into(),
            RS => "Right stick, pressed".into(),
            DPad => "D-pad".into(),
            LeftStick => "Left stick".into(),
            RightStick => "Right stick".into(),
            LeftPad => "Left pad".into(),
            RightPad => if l == PlayStation { "Touchpad" } else { "Right pad" }.into(),
            LPadClick => "Left pad, clicked".into(),
            LPadTap => "Left pad, tapped".into(),
            RPadClick => if l == PlayStation { "Touchpad, clicked" } else { "Right pad, clicked" }.into(),
            RPadTap => if l == PlayStation { "Touchpad, tapped" } else { "Right pad, tapped" }.into(),
            c if c.whole().is_some() => format!(
                "{} {}",
                self.title(c.whole().unwrap()),
                c.name().rsplit('.').next().unwrap().to_lowercase()
            ),
            L4 | L5 => {
                if l == PlayStation && c == L5 {
                    "Left Fn button".into()
                } else {
                    format!("Left grip {}", self.glyph(c))
                }
            }
            R4 | R5 => {
                if l == PlayStation && c == R5 {
                    "Right Fn button".into()
                } else {
                    format!("Right grip {}", self.glyph(c))
                }
            }
            _ => format!("{} button", self.glyph(c)),
        }
    }
}

/// LS and RS are presses of their sticks.
pub fn stick_of(press: Control) -> Option<Control> {
    match press {
        LS => Some(LeftStick),
        RS => Some(RightStick),
        _ => None,
    }
}

/// Ear clipping; the outlines are short.
fn triangulate(p: &[Pos2]) -> Vec<[u32; 3]> {
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let mut left: Vec<u32> = (0..p.len() as u32).collect();
    let mut out = vec![];
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|i| {
            let (a, b, c) = (left[(i + n - 1) % n], left[*i], left[(i + 1) % n]);
            let (pa, pb, pc) = (p[a as usize], p[b as usize], p[c as usize]);
            cross(pa, pb, pc) > 0.0
                && !left.iter().any(|q| {
                    let s = p[*q as usize];
                    *q != a
                        && *q != b
                        && *q != c
                        && cross(pa, pb, s) >= 0.0
                        && cross(pb, pc, s) >= 0.0
                        && cross(pc, pa, s) >= 0.0
                })
        });
        // A flat corner is no ear, but taking it out changes nothing.
        let i = ear.unwrap_or_else(|| {
            (0..n)
                .min_by(|i, j| {
                    let flat = |i: usize| {
                        cross(
                            p[left[(i + n - 1) % n] as usize],
                            p[left[i] as usize],
                            p[left[(i + 1) % n] as usize],
                        )
                        .abs()
                    };
                    flat(*i).total_cmp(&flat(*j))
                })
                .unwrap()
        });
        if ear.is_some() {
            out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        }
        left.remove(i);
    }
    out.push([left[0], left[1], left[2]]);
    out
}

// ── Drawing ─────────────────────────────────────────────────────────────

/// How one control looks right now.
#[derive(Clone, Copy, Default)]
pub struct Look {
    pub pressed: bool,
    /// Under the pointer, or being edited.
    pub hot: bool,
    /// It does nothing here.
    pub idle: bool,
    /// How far a stick is pushed, or where a finger is (from -1 to 1).
    pub at: Option<Vec2>,
    /// How far a trigger is pulled.
    pub pull: f32,
}

pub struct Placed {
    pub center: Pos2,
    pub scale: f32,
}

impl Placed {
    /// The picture's place: the middle of `rect`, as large as fits.
    pub fn fit(rect: Rect) -> Placed {
        Placed {
            center: rect.center() + vec2(0.0, 6.0),
            scale: (rect.width() / 326.0).min(rect.height() / 240.0).min(1.5),
        }
    }
    pub fn point(&self, x: f32, y: f32) -> Pos2 {
        self.center + vec2(x, y) * self.scale
    }
}

/// Where a control can be clicked.
pub fn hit(at: &Placed, x: f32, y: f32, part: Part) -> Rect {
    let half = match part {
        Round(r) | Cross(r) | Stick(r) | RoundPad(r) => Vec2::splat(r),
        Bar(w, h, _) => vec2(w.max(8.0), h.max(8.0)),
        SquarePad(w, h, _) => vec2(w, h),
    };
    Rect::from_center_size(at.point(x, y), half * 2.0 * at.scale)
}

fn rotated_box(at: &Placed, x: f32, y: f32, w: f32, h: f32, tilt: f32, round: f32) -> Vec<Pos2> {
    let r = round.min(w).min(h);
    let (s, c) = tilt.to_radians().sin_cos();
    let mut v = vec![];
    for (i, (cx, cy)) in
        [(w - r, -h + r), (w - r, h - r), (-w + r, h - r), (-w + r, -h + r)].into_iter().enumerate()
    {
        for k in 0..=6 {
            let a = (i as f32 * 90.0 - 90.0 + k as f32 * 15.0).to_radians();
            let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
            v.push(at.point(x + px * c - py * s, y + px * s + py * c));
        }
    }
    v
}

pub fn draw(p: &Painter, model: &Model, at: &Placed, look: impl Fn(Control) -> Look) {
    let mut i = 0;
    for (c, x, y, part) in model.parts.iter().take(model.behind) {
        draw_part(p, model, at, *c, *x, *y, *part, look(*c));
        i += 1;
    }
    let body = model.body();
    let mut mesh = Mesh::default();
    let (top, bottom) = (Color32::from_rgb(0x21, 0x23, 0x28), Color32::from_rgb(0x15, 0x16, 0x19));
    mesh.vertices.extend(body.outline.iter().map(|q| {
        let t = ((q.y + 85.0) / 205.0).clamp(0.0, 1.0);
        Vertex { pos: at.point(q.x, q.y), uv: WHITE_UV, color: top.lerp_to_gamma(bottom, t) }
    }));
    mesh.indices = body.triangles.iter().flatten().copied().collect();
    p.add(Shape::mesh(mesh));
    let outline: Vec<Pos2> = body.outline.iter().map(|q| at.point(q.x, q.y)).collect();
    p.add(Shape::closed_line(outline, Stroke::new(1.5, BORDER_STRONG)));
    if let Some(s) = model.screen {
        let r = Rect::from_center_size(at.center, s * 2.0 * at.scale);
        p.rect(r, CornerRadius::same(4), SIDEBAR, Stroke::new(1.0, BORDER), StrokeKind::Inside);
    }
    for (c, x, y, part) in &model.parts[i..] {
        draw_part(p, model, at, *c, *x, *y, *part, look(*c));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_part(p: &Painter, model: &Model, at: &Placed, c: Control, x: f32, y: f32, part: Part, look: Look) {
    let k = at.scale;
    let fill = if look.pressed {
        ACCENT
    } else if look.hot {
        ACCENT_DIM
    } else if look.idle {
        Color32::from_rgb(0x17, 0x18, 0x1B)
    } else {
        Color32::from_rgb(0x2C, 0x2F, 0x35)
    };
    let edge =
        Stroke::new(1.2, if look.hot || look.pressed { ACCENT } else { Color32::from_rgb(0x44, 0x48, 0x50) });
    let ink = if look.pressed {
        SIDEBAR
    } else if look.hot {
        TEXT
    } else if look.idle {
        FAINT
    } else {
        Color32::from_rgb(0xC4, 0xC7, 0xCE)
    };
    let here = at.point(x, y);
    let print = |size: f32, text: &str| {
        if !text.is_empty() && size * k > 6.0 {
            p.text(here, Align2::CENTER_CENTER, text, bold(size * k), ink);
        }
    };
    match part {
        Round(r) => {
            p.circle(here, r * k, fill, edge);
            match c {
                // Nobody's logo: a plain dot for the one in the middle.
                Guide => {
                    p.circle_filled(here, r * 0.32 * k, ink);
                }
                _ => print(r * 1.05, model.glyph(c)),
            }
        }
        Bar(w, h, tilt) => {
            let pulled = look.pull.clamp(0.0, 1.0);
            p.add(Shape::Path(PathShape::convex_polygon(rotated_box(at, x, y, w, h, tilt, 5.0), fill, edge)));
            if pulled > 0.02 && !look.pressed {
                p.add(Shape::Path(PathShape::convex_polygon(
                    rotated_box(at, x, y + h * (1.0 - pulled), w, h * pulled, tilt, 4.0),
                    ACCENT.gamma_multiply(0.7),
                    Stroke::NONE,
                )));
            }
        }
        Cross(r) => {
            let arm = r * 0.36;
            let (a, b) = (arm * k, r * k);
            let pts = [
                (-a, -b),
                (a, -b),
                (a, -a),
                (b, -a),
                (b, a),
                (a, a),
                (a, b),
                (-a, b),
                (-a, a),
                (-b, a),
                (-b, -a),
                (-a, -a),
            ];
            for (w, h) in [(a, b), (b, a)] {
                p.rect_filled(Rect::from_center_size(here, vec2(w, h) * 2.0), CornerRadius::same(2), fill);
            }
            p.add(Shape::closed_line(pts.iter().map(|(x, y)| here + vec2(*x, *y)).collect(), edge));
            if let Some(d) = look.at.filter(|d| *d != Vec2::ZERO) {
                for (on, v) in [(d.x != 0.0, vec2(d.x.signum(), 0.0)), (d.y != 0.0, vec2(0.0, d.y.signum()))]
                {
                    if on {
                        p.rect_filled(
                            Rect::from_center_size(here + v * r * 0.68 * k, Vec2::splat(arm * 1.7 * k)),
                            CornerRadius::same(2),
                            ACCENT,
                        );
                    }
                }
            }
        }
        Stick(r) => {
            p.circle(here, r * k, Color32::from_rgb(0x10, 0x11, 0x13), edge);
            let off = look.at.unwrap_or_default() * r * 0.34 * k;
            let moved = look.at.is_some_and(|v| v.length() > 0.12);
            p.circle(
                here + off,
                r * 0.68 * k,
                fill,
                Stroke::new(1.2, if moved { ACCENT } else { edge.color }),
            );
            p.circle_stroke(here + off, r * 0.42 * k, Stroke::new(1.0, BORDER_STRONG));
        }
        RoundPad(r) => {
            p.circle(
                here,
                r * k,
                if look.pressed { ACCENT_DIM } else { Color32::from_rgb(0x1A, 0x1B, 0x1F) },
                edge,
            );
            p.circle_stroke(here, r * 0.62 * k, Stroke::new(1.0, BORDER));
            finger(p, here, vec2(r, r) * 0.9 * k, look);
        }
        SquarePad(w, h, tilt) => {
            let body =
                if look.hot || look.pressed { ACCENT_DIM } else { Color32::from_rgb(0x1A, 0x1B, 0x1F) };
            p.add(Shape::Path(PathShape::convex_polygon(rotated_box(at, x, y, w, h, tilt, 6.0), body, edge)));
            finger(p, here, vec2(w, h) * 0.9 * k, look);
        }
    }
}

fn finger(p: &Painter, here: Pos2, half: Vec2, look: Look) {
    if let Some(v) = look.at {
        p.circle_filled(here + v * half, 5.0, ACCENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_holds_together() {
        for m in MODELS {
            for c in [A, B, X, Y, LB, RB, LT, RT, View, Menu, Guide, LeftStick] {
                assert!(m.has(c), "{} has no {c}", m.name);
            }
            assert!(m.parts[..m.behind].iter().all(|p| matches!(p.3, Bar(..))), "{}", m.name);
            let b = m.body();
            let area = |v: &[Pos2]| {
                (0..v.len())
                    .map(|i| (v[i], v[(i + 1) % v.len()]))
                    .map(|(a, b)| a.x * b.y - b.x * a.y)
                    .sum::<f32>()
                    / 2.0
            };
            let filled: f32 = b.triangles.iter().map(|t| area(&t.map(|i| b.outline[i as usize]))).sum();
            assert!((filled - area(&b.outline)).abs() < 1.0, "{}'s body has holes", m.name);
        }
    }

    #[test]
    fn controllers_find_their_picture() {
        let name = |v, p| MODELS[index_of(v, p)].name;
        assert_eq!(name(0x28DE, 0x1303), "Steam Controller");
        assert_eq!(name(0x054C, 0x0CE6), "DualSense");
        assert_eq!(name(0x057E, 0xFFFF), "Switch Pro Controller");
        assert_eq!(name(0x045E, 0x0B12), "Xbox Controller");
        assert_eq!(name(0x2DC8, 0x6012), "8BitDo Ultimate 2");
        assert_eq!(name(0x2DC8, 0xFFFF), "Xbox Controller");
        assert_eq!(name(0x1234, 0x5678), "Xbox Controller");
    }
}
