//! Which games and apps use which profile: the Games page, and the chips on
//! a profile's own page.

use super::theme::*;
use super::{App, Page};
use crate::games::Installed;
use egui::{vec2, CornerRadius, CursorIcon, Sense, Ui};
use padkit_core::library;
use padkit_core::matcher::{known_game, Why, ANY_APP, ANY_GAME};
use padkit_core::{profile_for, AppInfo, Profile};

#[derive(Default)]
pub struct State {
    query: String,
    /// The search in a profile's "Add a game" list.
    adding: String,
    fresh: bool,
}

/// One thing that can be given a profile.
#[derive(Clone)]
struct Item {
    name: String,
    /// What layouts call it; a game nobody has here yet can have several.
    ids: Vec<String>,
    game: bool,
    recent: bool,
    /// Found on this computer, in front a while ago, or named in the layout.
    here: bool,
}

impl Item {
    fn is(&self, id: &str) -> bool {
        self.ids.iter().any(|i| i.eq_ignore_ascii_case(id))
    }
    fn info(&self) -> AppInfo {
        info(&self.ids[0], self.game)
    }
}

/// How an app named in a layout would look to the agent.
fn info(id: &str, game: bool) -> AppInfo {
    let mut a = AppInfo { category: game.then(|| "public.app-category.games".into()), ..Default::default() };
    if let Some(folder) = id.strip_prefix("steam:") {
        a.executable_path = Some(format!("/steamapps/common/{folder}/game"));
    } else if id.contains('\\') || id.to_lowercase().ends_with(".exe") {
        a.windows_path = Some(id.into());
    } else if id.starts_with('/') {
        a.executable_path = Some(id.into());
    } else {
        a.bundle_id = Some(id.into());
    }
    a
}

/// A name for people: the library's, else what the id itself says.
fn name_of(id: &str, installed: &[Installed]) -> String {
    if let Some(i) = installed.iter().find(|i| i.id.eq_ignore_ascii_case(id)) {
        return i.name.clone();
    }
    if let Some(g) = known_game(&info(id, true)) {
        return g.name.clone();
    }
    let last = id.strip_prefix("steam:").unwrap_or(id.rsplit(['/', '\\']).next().unwrap_or(id));
    last.trim_end_matches(".exe").trim_end_matches(".app").into()
}

fn items(app: &App) -> Vec<Item> {
    let s = app.store.shared.lock().unwrap();
    let installed = s.installed.clone().unwrap_or_default();
    let mut v: Vec<Item> = vec![];
    let mut add = |i: Item| {
        if !v.iter().any(|x| i.ids.iter().any(|id| x.is(id))) {
            v.push(i);
        }
    };
    for r in s.agent.iter().flat_map(|a| &a.0.recent) {
        add(Item {
            name: name_of(&r.id, &installed),
            ids: vec![r.id.clone()],
            game: r.game,
            recent: true,
            here: true,
        });
    }
    let found = |i: &Installed| Item {
        name: i.name.clone(),
        ids: vec![i.id.clone()],
        game: i.game,
        recent: false,
        here: true,
    };
    installed.iter().filter(|i| i.game).for_each(|i| add(found(i)));
    for id in
        app.store.layout.profiles.iter().flat_map(|p| &p.apps).filter(|a| *a != ANY_GAME && *a != ANY_APP)
    {
        add(Item {
            name: name_of(id, &installed),
            ids: vec![id.clone()],
            game: true,
            recent: false,
            here: true,
        });
    }
    for g in &library::get().games {
        add(Item { name: g.name.clone(), ids: g.app_names(), game: true, recent: false, here: false });
    }
    installed.iter().filter(|i| !i.game).for_each(|i| add(found(i)));
    v
}

fn fits(i: &Item, q: &str) -> bool {
    let (n, id) = (i.name.to_lowercase(), i.ids.join(" ").to_lowercase());
    q.split_whitespace().all(|w| n.contains(w) || id.contains(w))
}

/// "Balatro, Hades II", for the sidebar.
pub fn summary(app: &App, p: &Profile) -> String {
    let s = app.store.shared.lock().unwrap();
    let installed = s.installed.as_deref().unwrap_or_default();
    let names: Vec<String> = p
        .apps
        .iter()
        .map(|a| match a.as_str() {
            ANY_GAME => "Every other game".into(),
            ANY_APP => "Every other app".into(),
            a => name_of(a, installed),
        })
        .collect();
    match (names.is_empty(), p.is_default) {
        (true, true) => "Everything else".into(),
        (true, false) => "No games yet".into(),
        _ => names.join(", "),
    }
}

/// Under a profile's name: the games that use it, and a way to add one.
pub fn header(app: &mut App, ui: &mut Ui, profile: &Profile) {
    let installed = app.store.shared.lock().unwrap().installed.clone().unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for id in &profile.apps {
            let name = match id.as_str() {
                ANY_GAME => "Every other game".into(),
                ANY_APP => "Every other app".into(),
                _ => name_of(id, &installed),
            };
            if super::editor::chip(ui, &name, true) {
                app.store.edit(|d| d.assign(id, None));
            }
        }
        let add =
            button(ui, if profile.apps.is_empty() { "Choose games for this profile" } else { "Add a game" });
        if add.clicked() {
            (app.games.fresh, app.games.adding) = (true, String::new());
        }
        egui::Popup::menu(&add)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| picker(app, ui, profile));
    });
}

fn picker(app: &mut App, ui: &mut Ui, profile: &Profile) {
    ui.set_width(360.0);
    let fresh = std::mem::take(&mut app.games.fresh);
    search(ui, &mut app.games.adding, "Search your games and apps", 360.0, fresh);
    let q = app.games.adding.trim().to_lowercase();
    let mut found: Vec<Item> =
        items(app).into_iter().filter(|i| if q.is_empty() { i.here } else { fits(i, &q) }).collect();
    found.sort_by_key(|i| !i.here);
    let mut toggled: Option<(Vec<String>, bool)> = None;
    egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        if q.is_empty() {
            for (id, name) in [(ANY_GAME, "Every other game"), (ANY_APP, "Every other app")] {
                let on = profile.apps.iter().any(|a| a == id);
                if pick_row(ui, name, "", on) {
                    toggled = Some((vec![id.into()], on));
                }
            }
        }
        for i in &found {
            let on = profile.apps.iter().any(|a| i.is(a));
            let user = app.store.layout.profiles.iter().find(|p| p.name != profile.name && p.apps.iter().any(|a| i.is(a)));
            let note = match user {
                Some(p) => format!("now {}", p.name),
                None if i.recent => "recent".into(),
                None if !i.here => "not installed".into(),
                None if !i.game => "app".into(),
                None => String::new(),
            };
            if pick_row(ui, &i.name, &note, on) {
                toggled = Some((i.ids.clone(), on));
            }
        }
        // A program nothing here knows can be named by hand.
        let typed = app.games.adding.trim().to_string();
        let named = typed.to_lowercase().ends_with(".exe") || typed.starts_with("steam:") || typed.starts_with('/');
        if named && !found.iter().any(|i| i.is(&typed)) && pick_row(ui, &format!("Add {typed}"), "", false) {
            toggled = Some((vec![typed], false));
        }
        if found.is_empty() && !named {
            ui.add_space(4.0);
            hint(ui, "Not found. Start the game once and it shows up here as recent, or type the name of its .exe.");
        }
    });
    if let Some((ids, on)) = toggled {
        app.store
            .edit(|d| ids.iter().try_for_each(|id| d.assign(id, (!on).then_some(profile.name.as_str()))));
    }
}

fn pick_row(ui: &mut Ui, name: &str, note: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(6), HOVER);
    }
    let b = egui::Rect::from_center_size(r.left_center() + vec2(15.0, 0.0), vec2(15.0, 15.0));
    ui.painter().rect(
        b,
        4,
        if on { ACCENT } else { SIDEBAR },
        egui::Stroke::new(1.0, if on { ACCENT } else { BORDER_STRONG }),
        egui::StrokeKind::Inside,
    );
    if on {
        Icon::Check.paint(ui.painter(), b.center(), 10.0, SIDEBAR);
    }
    let n = fitted(ui, note, font(11.5), FAINT, 120.0);
    let g = fitted(ui, name, font(13.0), TEXT, r.width() - 48.0 - n.size().x);
    ui.painter().galley(r.left_center() + vec2(32.0, -g.size().y / 2.0), g, TEXT);
    ui.painter().galley(r.right_center() - vec2(n.size().x + 8.0, n.size().y / 2.0), n, FAINT);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

// ── The Games page ──────────────────────────────────────────────────────

pub fn show(app: &mut App, ui: &mut Ui) {
    label(ui, "Games", bold(19.0), TEXT);
    let known = library::get().games.len();
    hint(ui, &format!("Each game and the profile it gets. padkit comes with layouts for {known} games and uses one until you choose your own."));
    ui.add_space(6.0);
    let mut q = std::mem::take(&mut app.games.query);
    search(ui, &mut q, "Search", ui.available_width().min(420.0), false);
    let query = q.trim().to_lowercase();
    app.games.query = q;
    ui.add_space(4.0);
    let all = items(app);
    let looking = app.store.shared.lock().unwrap().installed.is_none();
    let groups: [(&str, Vec<&Item>); 4] = [
        ("RECENT", all.iter().filter(|i| i.recent && fits(i, &query)).collect()),
        (
            "ON THIS COMPUTER",
            all.iter().filter(|i| i.game && i.here && !i.recent && fits(i, &query)).collect(),
        ),
        ("PADKIT ALSO KNOWS", all.iter().filter(|i| !i.here && fits(i, &query)).collect()),
        (
            "APPS",
            all.iter().filter(|i| !i.game && !i.recent && !query.is_empty() && fits(i, &query)).collect(),
        ),
    ];
    let mut change: Option<(Item, Change)> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_max_width(760.0);
        ui.spacing_mut().item_spacing.y = 1.0;
        for (title, list) in groups {
            if list.is_empty() {
                continue;
            }
            ui.add_space(10.0);
            heading(ui, title);
            ui.add_space(4.0);
            for i in list {
                if let Some(c) = row(app, ui, i) {
                    change = Some((i.clone(), c));
                }
            }
        }
        if looking {
            hint(ui, "Looking for games…");
        }
    });
    let Some((i, c)) = change else { return };
    match c {
        Change::Open(p) => app.open(&p),
        Change::To(p) => {
            app.store.edit(|d| i.ids.iter().try_for_each(|id| d.assign(id, p.as_deref())));
        }
        Change::New => customize(app, &i),
    }
}

enum Change {
    Open(String),
    To(Option<String>),
    New,
}

/// Copies what the game gets now into a profile of its own.
fn customize(app: &mut App, i: &Item) {
    let (now, why) = profile_for(Some(&i.info()), &app.store.layout);
    let spec = match known_game(&i.info()) {
        Some(g) if why == Why::Suggested => Some(g.profile_spec()),
        _ => None,
    };
    let made = app.store.edit(|d| {
        let name = match spec {
            Some(s) => d.add(s)?,
            None => {
                let copy = d.duplicate(&now.name)?;
                if d.rename(&copy, &i.name).is_ok() {
                    i.name.clone()
                } else {
                    copy
                }
            }
        };
        i.ids.iter().try_for_each(|id| d.assign(id, Some(&name)))?;
        Ok(name)
    });
    if let Some(name) = made {
        app.open(&name);
        app.page = Page::Profile;
    }
}

fn row(app: &App, ui: &mut Ui, i: &Item) -> Option<Change> {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    if !ui.is_rect_visible(r) {
        return None;
    }
    if resp.contains_pointer() {
        ui.painter().rect_filled(r, 8, CARD);
    }
    let (p, why) = profile_for(Some(&i.info()), &app.store.layout);
    let g = fitted(ui, &i.name, font(13.5), TEXT, r.width() - 330.0);
    ui.painter().galley(r.left_center() + vec2(10.0, -g.size().y / 2.0), g, TEXT);
    let mut change = None;
    let right =
        egui::Rect::from_min_max(egui::pos2(r.right() - 310.0, r.top() + 5.0), r.max - vec2(8.0, 5.0));
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let text = match why {
                Why::Suggested => "padkit's layout".to_string(),
                _ => p.name.clone(),
            };
            let text = egui::RichText::new(text).font(font(12.5)).color(if why == Why::Named {
                TEXT
            } else {
                MUTED
            });
            let pick = ui
                .add(egui::Button::new(text).min_size(vec2(150.0, 26.0)))
                .on_hover_cursor(CursorIcon::PointingHand);
            egui::Popup::menu(&pick).show(|ui| {
                ui.set_min_width(220.0);
                let auto =
                    if known_game(&i.info()).is_some() { "Automatic: padkit's layout" } else { "Automatic" };
                if ui.selectable_label(why != Why::Named, auto).clicked() {
                    change = Some(Change::To(None));
                }
                ui.separator();
                for x in &app.store.layout.profiles {
                    if ui.selectable_label(why == Why::Named && x.name == p.name, &x.name).clicked() {
                        change = Some(Change::To(Some(x.name.clone())));
                    }
                }
                ui.separator();
                if ui.button("A new profile for it").clicked() {
                    change = Some(Change::New);
                }
            });
            let own = why == Why::Named;
            if resp.contains_pointer() && button(ui, if own { "Open" } else { "Customize" }).clicked() {
                change = Some(if own { Change::Open(p.name.clone()) } else { Change::New });
            }
        },
    );
    change
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_people() {
        assert_eq!(name_of("steam:dota 2 beta", &[]), "Dota 2");
        assert_eq!(name_of("steam:Some Game", &[]), "Some Game");
        assert_eq!(name_of(r"C:\Games\Foo Bar.exe", &[]), "Foo Bar");
        assert_eq!(name_of("/Applications/Safari.app", &[]), "Safari");
    }

    #[test]
    fn the_page_agrees_with_the_agent() {
        // An id becomes the app the agent would see, and its name again.
        for id in ["steam:Balatro", r"C:\x\y.exe", "com.example.App"] {
            assert_eq!(info(id, true).portable_name().as_deref(), Some(id));
        }
    }
}
