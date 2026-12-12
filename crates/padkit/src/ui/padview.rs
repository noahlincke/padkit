//! A profile's page: the controller, with what each control does beside it.

use super::editor::{self, Editing};
use super::pad::{self, Look, Model, Placed, MODELS};
use super::theme::*;
use super::{words, App};
use egui::{pos2, vec2, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use padkit_core::layout::Origin;
use padkit_core::{Control, Profile};
use serde_json::json;

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(profile) = app.store.layout.profile(&app.profile).cloned() else {
        return;
    };
    let live = app.store.shared.lock().unwrap().agent.as_ref().map(|a| a.1.clone()).unwrap_or_default();
    let model = &MODELS[app.model()];
    if app.finding {
        find(app, &profile, &live, model);
    }
    let layer = app.layer.as_ref().and_then(|l| profile.layers.iter().position(|x| x.name == *l));
    header(app, ui, &profile);
    ui.add_space(8.0);
    tabs(app, ui, &profile, layer, model, &live.layers);
    if let Some(i) = layer {
        layer_bar(app, ui, &profile, i, model);
    } else if !profile.note.is_empty() {
        hint(ui, &profile.note);
    }
    ui.add_space(4.0);
    picture(app, ui, &profile, layer, model, &live);
    editor::show(app, ui, &profile, layer, model);
}

/// Opens the card of whatever was just pressed, on the layer it was held on.
fn find(app: &mut App, profile: &Profile, live: &crate::state::Live, model: &Model) {
    let now: padkit_core::Controls = live.pressed.iter().copied().collect();
    let new = now.minus(app.last_pressed);
    app.last_pressed = now;
    if let Some(top) = live.layers.last().filter(|l| profile.layers.iter().any(|x| x.name == **l)) {
        app.layer = Some(top.clone());
    } else if now.is_empty() && live.layers.is_empty() && app.editing.is_none() {
        app.layer = None;
    }
    if let Some(c) = new.iter().find(|c| model.has(*c)) {
        // A stick or the D-pad mapped as one opens as one.
        let whole = c.whole().filter(|w| w.directions().is_some() && profile.map.written(c.name()).is_none());
        app.editing = Some(Editing::new(whole.unwrap_or(c), false, Rect::NOTHING));
    }
}

fn header(app: &mut App, ui: &mut Ui, profile: &Profile) {
    ui.horizontal(|ui| {
        if let Some(mut name) = app.renaming.take() {
            let edit = egui::TextEdit::singleline(&mut name)
                .font(bold(19.0))
                .desired_width(280.0)
                .margin(vec2(8.0, 3.0));
            let r = ui.add(edit);
            let done = r.lost_focus();
            if !r.has_focus() && !done {
                r.request_focus();
            }
            if done && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            } else if done {
                if name != profile.name && app.store.edit(|d| d.rename(&profile.name, &name)).is_some() {
                    app.profile = name.trim().into();
                }
            } else {
                app.renaming = Some(name);
            }
        } else {
            let r = label(ui, &profile.name, bold(19.0), TEXT)
                .interact(Sense::click())
                .on_hover_cursor(CursorIcon::Text)
                .on_hover_text("Rename");
            if r.clicked() {
                app.renaming = Some(profile.name.clone());
            }
        }
        let more = icon_button(ui, Icon::More, "More");
        egui::Popup::menu(&more).show(|ui| app.profile_menu(ui, &profile.name));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let model = app.model();
            let pick = button(ui, MODELS[model].name).on_hover_text("Which controller to show");
            egui::Popup::menu(&pick).show(|ui| {
                ui.set_min_width(190.0);
                if ui.selectable_label(app.model.is_none(), "The one connected").clicked() {
                    app.model = None;
                }
                for (i, m) in MODELS.iter().enumerate() {
                    if ui.selectable_label(app.model == Some(i), m.name).clicked() {
                        app.model = Some(i);
                    }
                }
            });
            let text = egui::RichText::new("Find by pressing").font(font(12.5)).color(if app.finding {
                SIDEBAR
            } else {
                TEXT
            });
            let b = egui::Button::new(text);
            let b = if app.finding { b.fill(ACCENT) } else { b };
            if ui
                .add(b)
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(
                    "Press a button on the controller to open it here. Meanwhile it does nothing else.",
                )
                .clicked()
            {
                app.finding = !app.finding;
            }
            if app.store.can_undo() && icon_button(ui, Icon::Undo, "Undo").clicked() {
                app.store.undo();
            }
        });
    });
    super::games::header(app, ui, profile);
}

fn tabs(app: &mut App, ui: &mut Ui, profile: &Profile, layer: Option<usize>, model: &Model, held: &[String]) {
    let font_ = font(13.0);
    let full = ui.available_rect_before_wrap();
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let tab = |ui: &mut Ui, name: &str, caps: &[&str], on: bool, held: bool| {
            let g = fitted(ui, name, font_.clone(), if on { TEXT } else { MUTED }, 200.0);
            let caps_width: f32 = caps.iter().map(|c| cap_width(c) + 4.0).sum();
            let (r, resp) =
                ui.allocate_exact_size(vec2(g.size().x + 24.0 + caps_width, 34.0), Sense::click());
            if resp.hovered() && !on {
                ui.painter().rect_filled(r.shrink2(vec2(2.0, 4.0)), 6, CARD);
            }
            let w = g.size().x;
            ui.painter().galley(r.left_center() + vec2(12.0, -g.size().y / 2.0), g, TEXT);
            let mut x = r.left() + 12.0 + w + 6.0;
            for c in caps {
                keycap(
                    ui,
                    Rect::from_min_size(pos2(x, r.center().y - 8.5), vec2(cap_width(c), 17.0)),
                    c,
                    held,
                );
                x += cap_width(c) + 4.0;
            }
            if on {
                ui.painter().hline(r.x_range().shrink(8.0), r.bottom() - 1.0, Stroke::new(2.0, ACCENT));
            }
            resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
        };
        if tab(ui, "Base", &[], layer.is_none(), false) {
            (app.layer, app.editing) = (None, None);
        }
        for (i, l) in profile.layers.iter().enumerate() {
            // A layer within another opens with both: Steam + L1.
            let outer = l.within.as_ref().and_then(|w| profile.layers.iter().find(|x| x.name == *w));
            let mut caps: Vec<&str> =
                outer.into_iter().flat_map(|o| o.activators().take(1)).map(|c| cap(model, c)).collect();
            caps.extend(l.activators().map(|c| cap(model, c)));
            if tab(ui, &l.name, &caps, layer == Some(i), held.contains(&l.name)) {
                (app.layer, app.editing) = (Some(l.name.clone()), None);
            }
        }
        let plus = icon_button(ui, Icon::Plus, "Add a layer: what buttons do while another is held");
        egui::Popup::menu(&plus)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| add_layer(app, ui, profile, model));
    });
    ui.painter().hline(full.x_range(), row.response.rect.bottom(), Stroke::new(1.0, BORDER));
}

fn add_layer(app: &mut App, ui: &mut Ui, profile: &Profile, model: &Model) {
    ui.set_min_width(250.0);
    let own = app.store.doc.0.get("layers").and_then(|l| l.as_object()).into_iter().flatten();
    let mut shared: Vec<String> = own.map(|l| l.0.clone()).collect();
    shared.extend(
        padkit_core::library::get()
            .layers
            .iter()
            .map(|l| l.0.clone())
            .filter(|n| !shared.contains(n))
            .collect::<Vec<_>>(),
    );
    shared.retain(|n| !profile.layers.iter().any(|l| l.name == *n) && !padkit_core::layout::is_note(n));
    if !shared.is_empty() {
        heading(ui, "ONE YOU HAVE");
        for n in shared {
            if ui.button(&n).clicked()
                && app.store.edit(|d| d.add_layer(&profile.name, n.as_str().into())).is_some()
            {
                app.layer = Some(n);
            }
        }
        ui.add_space(4.0);
    }
    heading(ui, "A NEW ONE, WHILE HOLDING");
    let free = |c: &Control| {
        model.has(*c) && !profile.layers.iter().any(|l| l.within.is_none() && l.activators().any(|a| a == *c))
    };
    ui.horizontal_wrapped(|ui| {
        for c in HOLDABLE.iter().filter(|c| free(c)) {
            if ui.button(cap(model, *c)).clicked() {
                let name = format!("Hold {}", cap(model, *c));
                let spec = json!({"name": name, "hold": c.name(), "map": {}});
                if app.store.edit(|d| d.add_layer(&profile.name, spec)).is_some() {
                    app.layer = Some(name);
                }
            }
        }
    });
}

const HOLDABLE: &[Control] = &[
    Control::L4,
    Control::R4,
    Control::L5,
    Control::R5,
    Control::LB,
    Control::RB,
    Control::LT,
    Control::RT,
    Control::LS,
    Control::RS,
    Control::View,
    Control::Menu,
    Control::Share,
    Control::Guide,
];

fn layer_bar(app: &mut App, ui: &mut Ui, profile: &Profile, i: usize, model: &Model) {
    let l = &profile.layers[i];
    ui.horizontal(|ui| {
        if !l.note.is_empty() {
            let width = ui.available_width() - 330.0;
            let g = fitted(ui, &l.note, font(12.0), MUTED, width);
            let (r, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
            ui.painter().galley(r.left_center() - vec2(0.0, g.size().y / 2.0), g, MUTED);
            resp.on_hover_text(&l.note);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let more = icon_button(ui, Icon::More, "More about this layer");
            egui::Popup::menu(&more).show(|ui| {
                ui.set_min_width(210.0);
                if app.store.doc.sharing(&profile.name, &l.name) > 1
                    && ui.button("Make a copy for this profile only").clicked()
                {
                    app.store.edit(|d| d.own_layer(&profile.name, &l.name));
                }
                if ui.button("Remove from this profile").clicked()
                    && app.store.edit(|d| d.remove_layer(&profile.name, &l.name)).is_some()
                {
                    app.layer = None;
                }
            });
            let text = if l.exclusive { "Other buttons: nothing" } else { "Other buttons: as usual" };
            let others =
                button(ui, text).on_hover_text("What the buttons this layer doesn't set do while it is open");
            if others.clicked() {
                let v = (!l.exclusive).then_some(json!(true));
                app.store.edit(|d| d.set_layer(&profile.name, &l.name, "exclusive", v));
            }
            let (field, word) = if l.hold.is_empty() { ("toggle", "Press") } else { ("hold", "Hold") };
            let names: Vec<&str> = l.activators().map(|c| cap(model, c)).collect();
            let with =
                button(ui, &format!("{word} {}", names.join(" or "))).on_hover_text("What opens this layer");
            egui::Popup::menu(&with).show(|ui| {
                ui.set_min_width(220.0);
                heading(ui, "OPEN IT WITH");
                ui.horizontal_wrapped(|ui| {
                    for c in HOLDABLE.iter().filter(|c| model.has(**c)) {
                        if ui.selectable_label(l.activators().any(|a| a == *c), cap(model, *c)).clicked() {
                            app.store
                                .edit(|d| d.set_layer(&profile.name, &l.name, field, Some(c.name().into())));
                        }
                    }
                });
                let other = if field == "hold" { "Stay open until pressed again" } else { "Only while held" };
                if ui.button(other).clicked() {
                    let first = l.activators().next().map(|c| c.name()).unwrap_or("R4");
                    let to = if field == "hold" { "toggle" } else { "hold" };
                    app.store.edit(|d| {
                        d.set_layer(&profile.name, &l.name, field, None)?;
                        d.set_layer(&profile.name, &l.name, to, Some(first.into()))
                    });
                }
            });
        });
    });
}

/// What to print in a small cap for a control.
fn cap(model: &Model, c: Control) -> &'static str {
    match (model.glyph(c), c) {
        ("", Control::Guide) => {
            if model.name.starts_with("Steam") {
                "Steam"
            } else if model.name.starts_with("Switch") {
                "Home"
            } else {
                "Xbox"
            }
        }
        ("", Control::Share) => {
            if model.name.starts_with("Steam") {
                "···"
            } else if model.name.starts_with("Dual") {
                "Mute"
            } else if model.name.starts_with("Switch") {
                "Capture"
            } else {
                "Share"
            }
        }
        ("", Control::View) => {
            if model.name.starts_with("Dual") {
                "Create"
            } else {
                "View"
            }
        }
        ("", Control::Menu) => {
            if model.name.starts_with("Dual") {
                "Options"
            } else {
                "Menu"
            }
        }
        ("", Control::DPad) => "D-pad",
        ("", Control::LeftStick | Control::RightStick) => "Stick",
        ("", Control::LeftPad | Control::RightPad) => "Pad",
        (g, _) => g,
    }
}

fn cap_width(text: &str) -> f32 {
    if text.chars().count() <= 2 {
        24.0
    } else {
        text.chars().count() as f32 * 6.4 + 10.0
    }
}

// ── The controller and its labels ───────────────────────────────────────

/// One line of a card: a control (or its short tap) and a word before it.
#[derive(Clone)]
struct Line {
    control: Control,
    tap: bool,
    word: &'static str,
}

struct Card {
    control: Control,
    /// Rows; two lines in one row share it.
    rows: Vec<Vec<Line>>,
    /// Where its line goes, in the picture.
    to: Pos2,
}

const ROW: f32 = 24.0;
const CARD_WIDTH: f32 = 206.0;

fn card(profile: &Profile, layer: Option<usize>, c: Control, to: Pos2) -> Card {
    let line = |control, word| Line { control, tap: false, word };
    let mut rows = vec![vec![line(c, "")]];
    if let Some(d) = c.directions() {
        // Written as a whole it is one line; otherwise each way has its own.
        let whole = profile.shown(layer, c.name());
        let ways = d.map(|d| profile.shown(layer, d.name()));
        let odd = ways.iter().any(|w| matches!(w.1, Origin::Here)) && whole.1 != Origin::Here;
        let odd = odd || (whole.0.is_empty() && ways.iter().any(|w| !w.0.is_empty()));
        if odd {
            rows = vec![vec![line(d[0], "↑"), line(d[1], "↓")], vec![line(d[2], "←"), line(d[3], "→")]];
        }
    }
    match c {
        Control::LeftStick => rows.push(vec![line(Control::LS, "press")]),
        Control::RightStick => rows.push(vec![line(Control::RS, "press")]),
        Control::LeftPad => rows.push(vec![line(Control::LPadTap, "tap"), line(Control::LPadClick, "click")]),
        Control::RightPad => {
            rows.push(vec![line(Control::RPadTap, "tap"), line(Control::RPadClick, "click")])
        }
        _ => {}
    }
    if c.can_tap() && !profile.shown(layer, &format!("{c}.Tap")).0.is_empty() {
        rows.push(vec![Line { control: c, tap: true, word: "tap" }]);
    }
    Card { control: c, rows, to }
}

fn picture(
    app: &mut App,
    ui: &mut Ui,
    profile: &Profile,
    layer: Option<usize>,
    model: &Model,
    live: &crate::state::Live,
) {
    let area = ui.available_rect_before_wrap();
    let columns = CARD_WIDTH * 2.0;
    let gap = 26.0;
    let middle = Rect::from_min_max(
        pos2(area.left() + columns / 2.0 + gap, area.top()),
        pos2(area.right() - columns / 2.0 - gap, area.bottom() - 74.0),
    );
    let at = Placed::fit(middle);

    let pos = |c: Control| model.parts.iter().find(|p| p.0 == c).map(|p| (p.1, p.2));
    let (mut left, mut right, mut under) = (vec![], vec![], vec![]);
    for (c, x, y, _) in model.parts {
        let item = card(profile, layer, *c, at.point(*x, *y));
        // The sides are for what has a side; a lone touchpad goes right.
        match c {
            Control::Guide | Control::Share => under.push(item),
            Control::RightPad => right.push(item),
            _ if *x < 0.0 => left.push(item),
            _ => right.push(item),
        }
    }
    // Top to bottom as on the controller, so the lines don't cross.
    let rank = |c: Control| pos(c).map_or(0.0, |p| p.1);
    for side in [&mut left, &mut right] {
        side.sort_by(|a, b| rank(a.control).total_cmp(&rank(b.control)));
    }
    let height = |c: &Card| c.rows.len() as f32 * ROW + 8.0;
    let column = |cards: &[Card], x: f32| -> Vec<Rect> {
        let total: f32 = cards.iter().map(height).sum();
        let room = area.height() - 8.0;
        let gap = ((room - total) / cards.len().max(1) as f32).clamp(3.0, 9.0);
        let mut y =
            area.top() + 4.0 + ((room - total - gap * (cards.len() as f32 - 1.0)) / 2.0).clamp(0.0, 18.0);
        cards
            .iter()
            .map(|c| {
                let r = Rect::from_min_size(pos2(x, y), vec2(CARD_WIDTH, height(c)));
                y += height(c) + gap;
                r
            })
            .collect()
    };
    let mut placed: Vec<(Card, Rect)> = vec![];
    let rects = column(&left, area.left());
    placed.extend(left.into_iter().zip(rects));
    let rects = column(&right, area.right() - CARD_WIDTH);
    placed.extend(right.into_iter().zip(rects));
    let wide = (middle.width() / under.len().max(1) as f32 - 10.0).min(190.0);
    let start = middle.center().x - (wide + 10.0) * under.len() as f32 / 2.0 + 5.0;
    let low = (at.point(0.0, 124.0).y + 14.0).min(area.bottom() - 66.0);
    placed.extend(under.into_iter().enumerate().map(|(i, c)| {
        let r = Rect::from_min_size(pos2(start + i as f32 * (wide + 10.0), low), vec2(wide, height(&c)));
        (c, r)
    }));

    // What the pointer is on, from the last frame's cards and the picture.
    let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|_| app.editing.is_none());
    let mut hot = app.editing.as_ref().map(|e| group(e.control));
    let mut clicked = None;
    for (c, x, y, part) in model.parts {
        let r = pad::hit(&at, *x, *y, *part);
        if pointer.is_some_and(|p| r.contains(p)) {
            hot = Some(*c);
            let resp = ui
                .interact(r, ui.scope_id().with(("part", *c as u8)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.clicked() {
                clicked = Some((*c, false, r));
            }
        }
    }
    if hot.is_none() {
        hot = pointer.and_then(|p| placed.iter().find(|(_, r)| r.contains(p)).map(|(c, _)| c.control));
    }

    for (c, r) in &placed {
        lead(ui, r, c.to, middle, false);
    }
    let pressed: padkit_core::Controls = live.pressed.iter().copied().collect();
    pad::draw(ui.painter(), model, &at, |c| {
        let axis = |i: usize| Some(vec2(live.sticks[i] as f32, live.sticks[i + 1] as f32));
        let finger =
            |i: usize| live.touches[i].map(|(x, y)| vec2(x as f32 * 2.0 - 1.0, y as f32 * 2.0 - 1.0));
        let has = |c: Control| pressed.has(c);
        let (at, pull) = match c {
            Control::LeftStick => (axis(0), 0.0),
            Control::RightStick => (axis(2), 0.0),
            Control::LeftPad => (finger(0), 0.0),
            Control::RightPad => (finger(1), 0.0),
            Control::DPad => {
                let d = |a: Control, b: Control| has(b) as i32 as f32 - has(a) as i32 as f32;
                (Some(Vec2::new(d(Control::DLeft, Control::DRight), d(Control::DUp, Control::DDown))), 0.0)
            }
            Control::LT => (None, live.triggers[0] as f32),
            Control::RT => (None, live.triggers[1] as f32),
            _ => (None, 0.0),
        };
        let down = match c {
            Control::LeftStick => has(Control::LS),
            Control::RightStick => has(Control::RS),
            Control::LeftPad => has(Control::LPadClick),
            Control::RightPad => has(Control::RPadClick),
            c => has(c),
        };
        let idle = !c.is_whole() && profile.shown(layer, c.name()).0.is_empty();
        Look { pressed: down, hot: hot == Some(c), idle, at, pull }
    });

    // Behind the body the lines only show the way; this one goes all of it.
    for (c, r) in placed.iter().filter(|p| hot == Some(p.0.control)) {
        lead(ui, r, c.to, middle, true);
    }
    for (c, r) in &placed {
        if let Some(line) = draw_card(ui, profile, layer, model, c, *r, hot == Some(c.control), &pressed) {
            clicked = Some((line.control, line.tap, *r));
        }
        // Opened from the controller or the picture: it belongs beside its card.
        if let Some(e) = app.editing.as_mut().filter(|e| group(e.control) == c.control) {
            e.anchor = *r;
        }
    }
    if let Some((c, tap, r)) = clicked {
        app.editing = Some(Editing::new(c, tap, r));
    }
    ui.allocate_rect(area, Sense::hover());
}

/// The card a control is on.
fn group(c: Control) -> Control {
    c.whole().or(super::pad::stick_of(c)).unwrap_or(c)
}

/// The line from a card to its control.
fn lead(ui: &Ui, card: &Rect, to: Pos2, middle: Rect, hot: bool) {
    let s = if hot { Stroke::new(1.5, ACCENT) } else { Stroke::new(1.0, BORDER) };
    let p = ui.painter();
    if card.center().x > middle.left() && card.center().x < middle.right() {
        if hot {
            p.line_segment([card.center_top(), to], s);
        }
        return;
    }
    let left = card.center().x < to.x;
    let y = card.top() + 4.0 + ROW / 2.0;
    let from = pos2(if left { card.right() } else { card.left() }, y);
    let elbow = pos2(from.x + if left { 16.0 } else { -16.0 }, y);
    p.line(vec![from, elbow, to], s);
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
    ui: &mut Ui,
    profile: &Profile,
    layer: Option<usize>,
    model: &Model,
    c: &Card,
    r: Rect,
    hot: bool,
    pressed: &padkit_core::Controls,
) -> Option<Line> {
    ui.painter().rect(r, 8, CARD, Stroke::new(1.0, if hot { ACCENT } else { BORDER }), StrokeKind::Inside);
    let name = cap(model, c.control);
    let wide = cap_width(name).max(24.0);
    let active =
        pressed.has(c.control) || c.control.directions().into_iter().flatten().any(|d| pressed.has(d));
    keycap(ui, Rect::from_min_size(r.min + vec2(7.0, 7.0), vec2(wide, 18.0)), name, active);
    let mut clicked = None;
    for (i, row) in c.rows.iter().enumerate() {
        // Under the cap, rows use the card's whole width.
        let x0 = r.left() + if i == 0 || !row[0].word.is_ascii() { wide + 11.0 } else { 7.0 };
        let y = r.top() + 4.0 + i as f32 * ROW;
        let width = (r.right() - 4.0 - x0) / row.len() as f32;
        for (k, line) in row.iter().enumerate() {
            let cell = Rect::from_min_size(pos2(x0 + k as f32 * width, y), vec2(width, ROW));
            let key =
                if line.tap { format!("{}.Tap", line.control) } else { line.control.name().to_string() };
            let resp = ui
                .interact(cell, ui.scope_id().with(("line", &key)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.hovered() {
                ui.painter().rect_filled(cell.shrink2(vec2(0.0, 1.0)), CornerRadius::same(5), HOVER);
            }
            let (texts, origin) = profile.shown(layer, &key);
            let (text, color) = match origin {
                Origin::Layer(i) => (profile.layers[i].name.clone(), ACCENT),
                _ if texts.is_empty() => ("–".into(), FAINT),
                Origin::Here => (words::say_all(&texts), TEXT),
                _ => (words::say_all(&texts), MUTED),
            };
            let mut x = cell.left() + 6.0;
            if !line.word.is_empty() {
                let g = fitted(
                    ui,
                    line.word,
                    font(11.5),
                    if pressed.has(line.control) { ACCENT } else { FAINT },
                    60.0,
                );
                let w = g.size().x;
                ui.painter().galley(pos2(x, cell.center().y - g.size().y / 2.0), g, FAINT);
                x += w + 6.0;
            }
            let g = fitted(ui, &text, font(12.5), color, cell.right() - x - 3.0);
            let cut = g.elided;
            ui.painter().galley(pos2(x, cell.center().y - g.size().y / 2.0), g, color);
            if resp.clicked() {
                clicked = Some(line.clone());
            }
            if cut {
                resp.on_hover_text(text);
            }
        }
    }
    clicked
}
