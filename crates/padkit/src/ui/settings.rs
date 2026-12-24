//! Settings for every profile, and what state padkit is in.

use super::theme::*;
use super::App;
use egui::{vec2, Sense, Stroke, Ui};
use padkit_core::layout::{SettingDef, Settings, SETTINGS, SWITCHES};
use serde_json::json;

pub fn show(app: &mut App, ui: &mut Ui) {
    label(ui, "Settings", bold(19.0), TEXT);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_max_width(680.0);
        state(app, ui);
        let mut now = app.store.layout.settings.clone();
        // A slider shows what is being dragged; the file gets where it stops.
        let group = |ui: &mut Ui, app: &mut App, now: &mut Settings, title: &str, keys: &[&str]| {
            ui.add_space(14.0);
            heading(ui, title);
            card(ui, |ui| {
                for (n, k) in keys.iter().enumerate() {
                    if n > 0 {
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, BORDER));
                    }
                    if let Some(d) = SETTINGS.iter().find(|d| d.key == *k) {
                        slider(app, ui, d, now);
                    } else if let Some(d) = SWITCHES.iter().find(|d| d.key == *k) {
                        let mut on = *(d.field)(now);
                        line(ui, d.label, d.help, |ui| {
                            if toggle(ui, &mut on).changed() {
                                app.store.edit(|doc| doc.setting(d.key, json!(on)));
                            }
                        });
                    }
                }
            });
        };
        group(ui, app, &mut now, "POINTER AND SCROLLING", &["pointerSpeed", "pointerAcceleration", "stickPointerSpeed", "scrollSpeed", "naturalScroll", "glide", "glideFriction", "palmRejectMs"]);
        group(ui, app, &mut now, "STICKS AND TRIGGERS", &["stickDeadzone", "stickPress", "triggerPress"]);
        group(ui, app, &mut now, "TAPS AND CLICKS", &["tapMs", "padTapMs", "padTapMotion", "padClickPressure", "padClickHaptics"]);
        group(ui, app, &mut now, "STEAM CONTROLLER", &["idleMinutes", "layerHaptics", "scrollHaptics"]);
        group(ui, app, &mut now, "GAMES", &["virtualGamepad", "suggestions", "tickHz"]);
        ui.add_space(14.0);
        heading(ui, "THE LAYOUT FILE");
        card(ui, |ui| {
            ui.add_space(8.0);
            label(ui, &app.store.path.display().to_string(), font(13.0), TEXT);
            hint(ui, "One file that holds everything on these pages. Keep it with your dotfiles, or link it to wherever you do; padkit follows changes made in any editor.");
            ui.add_space(8.0);
        });
        ui.add_space(20.0);
    });
}

/// Whether padkit works, and whether it is sealed.
fn state(app: &App, ui: &mut Ui) {
    let agent = app.store.shared.lock().unwrap().agent.as_ref().map(|a| a.0.clone());
    ui.add_space(6.0);
    card(ui, |ui| {
        let mut item = |color, title: &str, text: &str| {
            ui.add_space(7.0);
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(12.0, 18.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, color);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    label(ui, title, bold(13.0), TEXT);
                    if !text.is_empty() {
                        hint(ui, text);
                    }
                });
            });
            ui.add_space(5.0);
        };
        match &agent {
            None => item(BAD, "padkit isn't running", start_hint()),
            Some(a) => {
                match &a.controller {
                    Some((name, v, p, link)) => item(
                        GOOD,
                        name,
                        &format!("{link} · {v:04x}:{p:04x} · using {} ({})", a.profile, a.why),
                    ),
                    None => item(FAINT, "No controller", "Turn it on or plug it in."),
                }
                if cfg!(windows) {
                    if a.sealed {
                        item(
                            GOOD,
                            "Windows Firewall",
                            "Block rules found for the agent. Run padkit verify to check.",
                        );
                    } else {
                        item(
                            WARN,
                            "Network block unconfirmed",
                            "Check Windows Firewall and run padkit verify.",
                        );
                    }
                } else if a.sealed {
                    item(
                        GOOD,
                        "Sealed",
                        "The system blocks network access and child processes. Run padkit verify to check.",
                    );
                } else {
                    item(
                        WARN,
                        "Waiting for permissions",
                        "Controller input starts after the agent applies its sandbox.",
                    );
                }
                for n in &a.needs {
                    item(WARN, "You still have to", n);
                }
                for w in &a.warnings {
                    item(WARN, "In the way", w);
                }
                if let Some(e) = &a.layout_error {
                    item(BAD, "The layout has a mistake", e);
                }
            }
        }
    });
}

fn start_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "Open padkit again to start it. If it stops by itself, ~/Library/Logs/padkit.log says why."
    } else if cfg!(windows) {
        "Open padkit again to start it. If it stops by itself, %LOCALAPPDATA%\\padkit\\padkit.log says why."
    } else {
        "Open padkit again to start it. If it stops by itself, \"journalctl --user -u padkit\" says why."
    }
}

fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let f = egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 2));
    f.show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

fn line(ui: &mut Ui, title: &str, help: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(50.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - 250.0);
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            label(ui, title, font(13.0), TEXT);
            hint(ui, help);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

fn slider(app: &mut App, ui: &mut Ui, d: &SettingDef, now: &mut Settings) {
    let id = ui.scope_id().with(d.key);
    let saved = *(d.field)(now);
    let mut v = ui.data(|x| x.get_temp::<f64>(id)).unwrap_or(saved);
    let usual = *(d.field)(&mut Settings::default());
    let fine = d.range.1 < 20.0;
    line(ui, d.label, d.help, |ui| {
        ui.spacing_mut().slider_width = 150.0;
        ui.spacing_mut().interact_size.x = 52.0;
        let step = if fine {
            0.01
        } else if d.key == "idleMinutes" {
            1.0
        } else {
            10.0
        };
        let r =
            ui.add(egui::Slider::new(&mut v, d.range.0..=d.range.1).step_by(step).max_decimals(if fine {
                2
            } else {
                0
            }));
        if r.dragged() || r.has_focus() {
            ui.data_mut(|x| x.insert_temp(id, v));
        } else {
            ui.data_mut(|x| x.remove::<f64>(id));
        }
        if (r.drag_stopped() || (r.changed() && !r.dragged()) || r.lost_focus()) && v != saved {
            app.store.edit(|doc| doc.setting(d.key, json!((v * 100.0).round() / 100.0)));
        }
        if (saved - usual).abs() > 1e-9 && icon_button(ui, Icon::Undo, "Back to the usual").clicked() {
            app.store.edit(|doc| doc.setting(d.key, json!(usual)));
        }
    });
}
