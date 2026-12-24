//! The card that opens on a control: what it does, and everything it could
//! do instead.

use super::pad::Model;
use super::theme::*;
use super::words::{self, Choice};
use super::App;
use egui::{vec2, CornerRadius, CursorIcon, Key, Rect, Sense, Stroke, StrokeKind, Ui};
use padkit_core::layout::Origin;
use padkit_core::{Control, Profile};

pub struct Editing {
    pub control: Control,
    pub tap: bool,
    query: String,
    /// The next keys pressed become the action.
    recording: bool,
    /// A choice is added to the ones there, not put in their place.
    adding: bool,
    marked: usize,
    fresh: bool,
    pub anchor: Rect,
}

impl Editing {
    pub fn new(control: Control, tap: bool, anchor: Rect) -> Editing {
        Editing {
            control,
            tap,
            query: String::new(),
            recording: false,
            adding: false,
            marked: 0,
            fresh: true,
            anchor,
        }
    }
    #[cfg(test)]
    pub fn record(&mut self) {
        self.recording = true;
    }
    pub fn key(&self) -> String {
        if self.tap {
            format!("{}.Tap", self.control)
        } else {
            self.control.name().into()
        }
    }
}

enum Do {
    Nothing,
    Close,
    Bind(Option<Vec<String>>),
    Other(Editing),
    Layer(String),
    Each,
}

const WIDTH: f32 = 316.0;

pub fn show(app: &mut App, ui: &mut Ui, profile: &Profile, layer: Option<usize>, model: &Model) {
    let Some(mut e) = app.editing.take() else {
        return;
    };
    let screen = ui.ctx().content_rect();
    let left = e.anchor.center().x < screen.center().x;
    let x = if left { e.anchor.right() + 10.0 } else { e.anchor.left() - WIDTH - 34.0 };
    let y = (e.anchor.top() - 40.0).clamp(screen.top() + 12.0, (screen.bottom() - 520.0).max(12.0));
    let area = egui::Area::new(egui::Id::unique("editor"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(x, y))
        .constrain(true);
    let frame = egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .corner_radius(11)
        .inner_margin(12)
        .shadow(ui.visuals().popup_shadow);
    let shown = area.show(ui.ctx(), |ui| {
        frame
            .show(ui, |ui| {
                ui.set_width(WIDTH);
                body(app, &mut e, ui, profile, layer, model)
            })
            .inner
    });
    let mut todo = shown.inner;
    if matches!(todo, Do::Nothing) {
        let outside = ui.input(|i| {
            i.pointer.primary_pressed()
                && i.pointer.interact_pos().is_some_and(|p| !shown.response.rect.contains(p))
        });
        if (outside && !e.fresh) || (!e.recording && ui.input(|i| i.key_pressed(Key::Escape))) {
            todo = Do::Close;
        }
    }
    e.fresh = false;
    let on = layer.map(|i| profile.layers[i].name.clone());
    match todo {
        Do::Nothing => app.editing = Some(e),
        Do::Close => {}
        Do::Other(other) => app.editing = Some(other),
        Do::Layer(name) => app.layer = Some(name),
        Do::Bind(v) => {
            let key = e.key();
            app.store.edit(|d| d.bind(&profile.name, on.as_deref(), &key, v.as_deref()));
        }
        Do::Each => {
            // Each direction starts as what the whole did with it.
            let now: Vec<(Control, Vec<String>)> = e
                .control
                .directions()
                .into_iter()
                .flatten()
                .map(|d| (d, profile.shown(layer, d.name()).0))
                .collect();
            app.store.edit(|d| {
                d.bind(&profile.name, on.as_deref(), e.control.name(), None)?;
                for (c, texts) in &now {
                    let fits: Vec<String> = texts
                        .iter()
                        .filter(|t| {
                            padkit_core::layout::valid_output(c.name(), t, padkit_core::Platform::current())
                        })
                        .cloned()
                        .collect();
                    d.bind(&profile.name, on.as_deref(), c.name(), Some(&fits))?;
                }
                Ok(())
            });
            let first = e.control.directions().unwrap()[0];
            app.editing = Some(Editing::new(first, false, e.anchor));
        }
    }
}

fn body(
    app: &mut App,
    e: &mut Editing,
    ui: &mut Ui,
    profile: &Profile,
    layer: Option<usize>,
    model: &Model,
) -> Do {
    let mut todo = Do::Nothing;
    let c = e.control;
    ui.horizontal(|ui| {
        label(ui, &model.title(c), bold(14.0), TEXT);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, Icon::Close, "Close (Esc)").clicked() {
                todo = Do::Close;
            }
        });
    });
    if c.can_tap() {
        let width = WIDTH / 2.0;
        let (r, _) = ui.allocate_exact_size(vec2(WIDTH, 26.0), Sense::hover());
        ui.painter().rect_filled(r, RADIUS, SIDEBAR);
        for (i, (name, tap)) in [("Press", false), ("Short tap", true)].into_iter().enumerate() {
            let r = Rect::from_min_size(r.min + vec2(width * i as f32, 0.0), vec2(width, 26.0)).shrink(2.0);
            let resp = ui
                .interact(r, ui.scope_id().with(name), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if e.tap == tap {
                ui.painter().rect_filled(r, CornerRadius::same(5), HOVER);
            }
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                name,
                font(12.0),
                if e.tap == tap { TEXT } else { MUTED },
            );
            if resp.clicked() && e.tap != tap {
                return Do::Other(Editing::new(c, tap, e.anchor));
            }
        }
    }

    let (texts, origin) = profile.shown(layer, &e.key());
    let mut outputs = texts.clone();
    match origin {
        Origin::Layer(i) => {
            let l = &profile.layers[i];
            hint(
                ui,
                &format!(
                    "Opens the {} layer{}.",
                    l.name,
                    if l.toggle.contains(&c) { " until pressed again" } else { " while held" }
                ),
            );
            if button(ui, &format!("Go to {}", l.name)).clicked() {
                return Do::Layer(l.name.clone());
            }
            return todo;
        }
        Origin::Here => {}
        Origin::Nothing if e.tap => {
            hint(ui, "A short press can do something of its own. The usual job then starts a moment later.");
        }
        Origin::Nothing => {
            hint(ui, "Does nothing here.");
        }
        Origin::Below(_) | Origin::Gamepad | Origin::ClickToMove => {
            let from = match origin {
                Origin::Below(Some(i)) => format!("from {}", profile.layers[i].name),
                Origin::Below(None) => "from Base".into(),
                Origin::Gamepad => "as on an Xbox controller".into(),
                _ => "from this profile's click to move".into(),
            };
            hint(ui, &format!("Now: {}, {from}.", words::say_all(&texts)));
            outputs.clear();
        }
    }
    if origin == Origin::Here {
        ui.horizontal_wrapped(|ui| {
            if outputs.is_empty() {
                hint(ui, "Set to do nothing.");
            }
            for (i, t) in outputs.clone().iter().enumerate() {
                if chip(ui, &words::say(t), true) {
                    outputs.remove(i);
                    todo = Do::Bind(Some(outputs.clone()));
                    return;
                }
            }
            if !outputs.is_empty()
                && !c.is_whole()
                && !e.adding
                && icon_button(ui, Icon::Plus, "Do something else at the same time").clicked()
            {
                e.adding = true;
                e.fresh = true;
            }
        });
        if !matches!(todo, Do::Nothing) {
            return todo;
        }
    }

    // ── Choosing ────────────────────────────────────────────────────────
    let mut chosen: Option<String> = None;
    if c.is_whole() {
        for choice in words::choices(c) {
            if row(ui, &choice, false, texts == [choice.text.clone()]) {
                chosen = Some(choice.text);
            }
        }
        if c.directions().is_some() {
            let each =
                Choice { text: String::new(), label: "Each direction on its own…".into(), group: "" };
            if row(ui, &each, false, false) {
                return Do::Each;
            }
        }
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let hint = if e.adding { "Also do…" } else { "Search keys and actions" };
            let was = e.query.clone();
            search(ui, &mut e.query, hint, WIDTH - 76.0, e.fresh && !e.recording);
            if was != e.query {
                e.marked = 0;
            }
            let (text, tip) = if e.recording {
                ("Press…", "Press the keys now. Click to stop.")
            } else {
                ("Record", "Press the keys instead of finding them")
            };
            let b = egui::Button::new(egui::RichText::new(text).font(font(12.5)).color(if e.recording {
                SIDEBAR
            } else {
                TEXT
            }));
            let b = if e.recording { b.fill(ACCENT) } else { b };
            if ui.add_sized([70.0, 27.0], b).on_hover_text(tip).clicked() {
                e.recording = !e.recording;
                super::listen(e.recording);
            }
        });
        if e.recording {
            if let Some(keys) = super::heard() {
                e.recording = false;
                chosen = Some(keys);
            }
        }
        let found = words::search(c, &e.query);
        let moved = ui.input(|i| i.key_pressed(Key::ArrowDown) as i32 - i.key_pressed(Key::ArrowUp) as i32);
        e.marked = (e.marked as i32 + moved).clamp(0, found.len().saturating_sub(1) as i32) as usize;
        if !e.recording && ui.input(|i| i.key_pressed(Key::Enter)) && !e.query.is_empty() {
            chosen = chosen.or(found.get(e.marked).map(|f| f.text.clone()));
        }
        egui::ScrollArea::vertical().max_height(292.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let mut group = "";
            for (i, choice) in found.iter().enumerate() {
                if e.query.is_empty() && choice.group != group {
                    group = choice.group;
                    ui.add_space(if i == 0 { 2.0 } else { 10.0 });
                    heading(ui, group);
                    ui.add_space(3.0);
                }
                let marked = !e.query.is_empty() && i == e.marked;
                if row(ui, choice, marked, texts.contains(&choice.text) && origin == Origin::Here) {
                    chosen = Some(choice.text.clone());
                }
                if marked && moved != 0 {
                    ui.scroll_to_cursor(Some(egui::Align::Center));
                }
            }
            if found.is_empty() {
                hint(ui, "Nothing is called that.");
            }
        });
    }
    if let Some(t) = chosen {
        if !e.adding {
            outputs.clear();
        }
        outputs.push(t);
        return Do::Bind(Some(outputs));
    }

    // ── The rest ────────────────────────────────────────────────────────
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        if !(origin == Origin::Here && texts.is_empty())
            && !(e.tap && origin == Origin::Nothing)
            && button(ui, "Do nothing").clicked()
        {
            todo = Do::Bind(Some(vec![]));
        }
        if origin == Origin::Here {
            let name = if e.tap { "Remove" } else { "Reset" };
            if button(ui, name)
                .on_hover_text("Take this entry out, so the button does what it would without it")
                .clicked()
            {
                todo = Do::Bind(None);
            }
        }
    });
    if let Some(i) = layer {
        let name = &profile.layers[i].name;
        let shared = app.store.doc.sharing(&profile.name, name);
        if shared > 1 {
            ui.horizontal(|ui| {
                hint(ui, &format!("{shared} profiles share this layer."));
                if button(ui, "Only change it here").clicked() {
                    app.store.edit(|d| d.own_layer(&profile.name, name));
                }
            });
        }
    }
    todo
}

/// An output with a cross to take it away. True when that was clicked.
pub fn chip(ui: &mut Ui, text: &str, removable: bool) -> bool {
    let g = fitted(ui, text, font(12.5), TEXT, 220.0);
    let cross = if removable { 18.0 } else { 0.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 18.0 + cross, 25.0), Sense::click());
    ui.painter().rect(r, RADIUS, RAISED, Stroke::new(1.0, BORDER_STRONG), StrokeKind::Inside);
    ui.painter().galley(r.left_center() + vec2(9.0, -g.size().y / 2.0), g, TEXT);
    if !removable {
        return false;
    }
    Icon::Close.paint(
        ui.painter(),
        r.right_center() - vec2(13.0, 0.0),
        10.0,
        if resp.hovered() { TEXT } else { FAINT },
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn row(ui: &mut Ui, c: &Choice, marked: bool, now: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    if marked || resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(6), if marked { ACCENT_DIM } else { HOVER });
    }
    ui.painter().text(
        r.left_center() + vec2(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        &c.label,
        font(13.0),
        TEXT,
    );
    if now {
        Icon::Check.paint(ui.painter(), r.right_center() - vec2(14.0, 0.0), 13.0, ACCENT);
    } else if c.group == "Shortcuts" {
        ui.painter().text(
            r.right_center() - vec2(8.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            words::say(&c.text),
            font(12.0),
            FAINT,
        );
    } else if marked || resp.hovered() {
        ui.painter().text(
            r.right_center() - vec2(8.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            c.group,
            font(11.5),
            FAINT,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
