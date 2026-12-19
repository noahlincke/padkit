//! The app: every profile, what each control does on it, and which games use
//! it. It edits the layout file and asks the agent what is going on; the
//! agent does the mapping, with or without the app open.

mod editor;
mod games;
mod pad;
mod padview;
mod settings;
mod shell;
mod store;
mod theme;
mod words;

use editor::Editing;
use egui::{vec2, Context, CursorIcon, Rect, Sense, Stroke, Ui};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
pub use store::save;
use store::Store;
use theme::*;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Profile,
    Games,
    Settings,
}

pub struct App {
    store: Store,
    page: Page,
    /// The profile and layer on show.
    profile: String,
    layer: Option<String>,
    /// The picture on show, if not the connected controller's.
    model: Option<usize>,
    editing: Option<Editing>,
    /// Pressing a button on the controller opens its card.
    finding: bool,
    asked_quiet: Option<Instant>,
    renaming: Option<String>,
    games: games::State,
    /// Nobody has picked a profile yet: show the one in use.
    following: bool,
    last_pressed: padkit_core::Controls,
}

impl App {
    fn new(path: PathBuf) -> App {
        let store = Store::open(path);
        let profile = store.layout.default_profile().name.clone();
        App {
            store,
            page: Page::Profile,
            profile,
            layer: None,
            model: None,
            editing: None,
            finding: false,
            asked_quiet: None,
            renaming: None,
            games: Default::default(),
            following: true,
            last_pressed: Default::default(),
        }
    }

    fn open(&mut self, profile: &str) {
        self.page = Page::Profile;
        self.following = false;
        if self.profile != profile {
            self.profile = profile.into();
            self.layer = None;
        }
        self.editing = None;
        self.renaming = None;
    }

    /// The picture to draw: the one picked, else the connected controller's.
    fn model(&self) -> usize {
        let connected = self.store.shared.lock().unwrap().agent.as_ref().and_then(|a| a.0.controller.clone());
        self.model
            .unwrap_or_else(|| connected.map_or(0, |(_, vendor, product, _)| pad::index_of(vendor, product)))
    }

    fn frame(&mut self, ui: &mut Ui) {
        self.store.refresh();
        if std::mem::take(&mut self.following) {
            let agent = &self.store.shared.lock().unwrap().agent;
            match agent.as_ref().map(|a| a.0.profile.clone()).filter(|p| !p.is_empty()) {
                Some(p) if self.store.layout.profile(&p).is_some() => self.profile = p,
                Some(_) => {}
                None => self.following = true,
            }
        }
        if self.store.layout.profile(&self.profile).is_none() {
            self.profile = self.store.layout.default_profile().name.clone();
            self.layer = None;
            self.editing = None;
        }
        let undo = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Z);
        if self.editing.is_none() && self.renaming.is_none() && ui.input_mut(|i| i.consume_shortcut(&undo)) {
            self.store.undo();
        }
        let side = egui::Frame::new().fill(SIDEBAR).inner_margin(egui::Margin::symmetric(10, 0));
        egui::Panel::left("sidebar")
            .exact_size(232.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(side)
            .show(ui, |ui| self.sidebar(ui));
        let main = egui::Frame::new().fill(BG).inner_margin(egui::Margin {
            left: 26,
            right: 26,
            top: 18,
            bottom: 14,
        });
        egui::CentralPanel::default().frame(main).show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().vline(r.left() - 26.0, ui.ctx().content_rect().y_range(), Stroke::new(1.0, BORDER));
            if let Some(why) = self.store.broken.clone() {
                return self.broken(ui, &why);
            }
            match self.page {
                Page::Profile => padview::show(self, ui),
                Page::Games => games::show(self, ui),
                Page::Settings => settings::show(self, ui),
            }
        });
        self.toast(ui.ctx());
        self.keep_quiet(ui.ctx());
        // A change made in an editor shows up without a click.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(if cfg!(target_os = "macos") { 44.0 } else { 16.0 });
        let agent = self.store.shared.lock().unwrap().agent.as_ref().map(|a| a.0.clone());
        self.status(ui, agent.as_ref());
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            heading(ui, "PROFILES");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let plus = icon_button(ui, Icon::Plus, "New profile");
                egui::Popup::menu(&plus).show(|ui| self.new_profile(ui));
            });
        });
        let bottom = 84.0;
        let names: Vec<(String, String)> =
            self.store.layout.profiles.iter().map(|p| (p.name.clone(), games::summary(self, p))).collect();
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - bottom)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (name, sub) in names {
                    let running = agent.as_ref().is_some_and(|a| a.profile == name && !a.suggested);
                    let on = self.page == Page::Profile && self.profile == name;
                    let r = side_row(ui, &name, Some(&sub), None, on, running);
                    if r.clicked() {
                        self.open(&name);
                    }
                    r.context_menu(|ui| self.profile_menu(ui, &name));
                }
            });
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        if side_row(ui, "Games", None, Some(Icon::Games), self.page == Page::Games, false).clicked() {
            (self.page, self.editing) = (Page::Games, None);
        }
        if side_row(ui, "Settings", None, Some(Icon::Gear), self.page == Page::Settings, false).clicked() {
            (self.page, self.editing) = (Page::Settings, None);
        }
    }

    /// The controller, or what is missing.
    fn status(&mut self, ui: &mut Ui, agent: Option<&crate::state::Summary>) {
        let (color, top, below) = match agent {
            None => (BAD, "padkit isn't running".into(), "Your controller is as it came".into()),
            Some(a) if !a.needs.is_empty() => {
                (WARN, "Needs your permission".into(), "Open Settings to see what".into())
            }
            Some(a) => match &a.controller {
                Some((_, _, _, link))
                    if a.warnings.iter().any(|warning| warning.starts_with("Controller battery low")) =>
                {
                    (WARN, "Low battery".into(), link.clone())
                }
                Some((name, _, _, link)) => (GOOD, name.clone(), link.clone()),
                None => (FAINT, "No controller".into(), "Turn it on or plug it in".into()),
            },
        };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
        ui.painter().rect(
            r,
            9,
            CARD,
            Stroke::new(1.0, if resp.hovered() { BORDER_STRONG } else { BORDER }),
            egui::StrokeKind::Inside,
        );
        ui.painter().circle_filled(r.left_center() + vec2(15.0, 0.0), 4.0, color);
        let width = r.width() - 40.0;
        let (a, b) =
            (fitted(ui, &top, bold(12.5), TEXT, width), fitted(ui, &below, font(11.5), MUTED, width));
        ui.painter().galley(r.min + vec2(28.0, 7.0), a, TEXT);
        ui.painter().galley(r.min + vec2(28.0, 24.0), b, MUTED);
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            (self.page, self.editing) = (Page::Settings, None);
        }
    }

    fn new_profile(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.0);
        heading(ui, "START WITH");
        let lib = padkit_core::library::get();
        let mut specs = vec![
            (
                "An Xbox controller",
                serde_json::json!({"name": "New profile", "gamepad": true, "map": {"RightPad": "Pointer", "RightPad.Click": "LeftClick", "RightPad.Tap": "LeftClick", "Guide.Tap": "Xbox.Guide"}, "layers": ["System", "App switcher"]}),
            ),
            (
                "Keyboard and mouse",
                serde_json::json!({"name": "New profile", "map": {
                "LeftStick": "WASD", "RightStick": "Pointer", "RightPad": "Pointer", "RightPad.Click": "LeftClick", "RightPad.Tap": "LeftClick",
                "RT": "LeftClick", "LT": "RightClick",
                "A": "Space", "B": "Esc", "X": "R", "Y": "E", "DPad": "Arrows", "LB": "Q", "RB": "F", "View": "Tab", "Menu": "Esc", "LS": "Shift", "RS": "Ctrl",
            }, "layers": ["System", "App switcher", "Numbers"]}),
            ),
            ("Nothing", serde_json::json!({"name": "New profile", "map": {}, "layers": ["System"]})),
        ];
        if let Some((_, v)) = lib.profiles.iter().find(|p| p.0 == "mmo-hotbar") {
            let mut v = v.clone();
            v["name"] = "New profile".into();
            specs.insert(2, ("Hotbars, as in an MMO", v));
        }
        for (label, spec) in specs {
            if ui.button(label).clicked() {
                if let Some(name) = self.store.edit(|d| d.add(spec)) {
                    self.open(&name);
                    self.renaming = Some(name);
                }
            }
        }
    }

    fn profile_menu(&mut self, ui: &mut Ui, name: &str) {
        ui.set_min_width(180.0);
        if ui.button("Rename").clicked() {
            self.open(name);
            self.renaming = Some(name.into());
        }
        if ui.button("Duplicate").clicked() {
            if let Some(copy) = self.store.edit(|d| d.duplicate(name)) {
                self.open(&copy);
            }
        }
        let default = self.store.layout.default_profile().name == name;
        if !default && ui.button("Delete").clicked() && self.store.edit(|d| d.delete(name)).is_some() {
            self.store.say(format!(
                "Deleted {name}. {} brings it back.",
                if cfg!(target_os = "macos") { "⌘Z" } else { "Ctrl+Z" }
            ));
        }
        if default {
            hint(ui, "The default, for everything no other profile names.");
        }
    }

    fn broken(&mut self, ui: &mut Ui, why: &str) {
        ui.add_space(40.0);
        label(ui, "The layout can't be read", bold(19.0), TEXT);
        ui.add_space(4.0);
        hint(ui, &self.store.path.display().to_string());
        ui.add_space(8.0);
        label(ui, why, font(13.0), WARN);
        ui.add_space(8.0);
        hint(
            ui,
            "Fix the file and this page goes away. padkit keeps running with the last layout that worked.",
        );
        ui.add_space(12.0);
        if button(ui, "Put it aside and start over").clicked() {
            self.store.start_over();
        }
    }

    fn toast(&mut self, ctx: &Context) {
        let Some((text, until)) = self.store.toast.clone() else {
            return;
        };
        if Instant::now() > until {
            self.store.toast = None;
            return;
        }
        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(116.0, -22.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(RAISED)
                    .stroke(Stroke::new(1.0, BORDER_STRONG))
                    .corner_radius(9)
                    .inner_margin(egui::Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.set_max_width(560.0);
                        label(ui, &text, font(13.0), TEXT);
                    });
            });
        ctx.request_repaint_after(until - Instant::now());
    }

    /// While buttons are being looked up, the agent sends nothing for them.
    fn keep_quiet(&mut self, ctx: &Context) {
        if !self.finding || !ctx.input(|i| i.focused) {
            self.asked_quiet = None;
            return;
        }
        if self.asked_quiet.is_none_or(|t| t.elapsed() > Duration::from_millis(400)) {
            self.asked_quiet = Some(Instant::now());
            std::thread::spawn(|| crate::control::ask("quiet"));
        }
        ctx.request_repaint_after(Duration::from_millis(400));
    }
}

fn side_row(
    ui: &mut Ui,
    name: &str,
    sub: Option<&str>,
    icon: Option<Icon>,
    on: bool,
    running: bool,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(
        vec2(ui.available_width(), if sub.is_some() { 42.0 } else { 32.0 }),
        Sense::click(),
    );
    if on || resp.hovered() {
        ui.painter().rect_filled(r, 8, if on { RAISED } else { CARD });
    }
    let mut x = r.left() + 10.0;
    if let Some(i) = icon {
        i.paint(ui.painter(), egui::pos2(x + 7.0, r.center().y), 15.0, if on { TEXT } else { MUTED });
        x += 24.0;
    }
    let width = r.right() - x - if running { 26.0 } else { 10.0 };
    let top = fitted(ui, name, if on { bold(13.0) } else { font(13.0) }, TEXT, width);
    match sub {
        Some(s) => {
            let s = fitted(ui, s, font(11.5), MUTED, width);
            ui.painter().galley(egui::pos2(x, r.top() + 5.0), top, TEXT);
            ui.painter().galley(egui::pos2(x, r.top() + 22.0), s, MUTED);
        }
        None => {
            let y = r.center().y - top.size().y / 2.0;
            ui.painter().galley(egui::pos2(x, y), top, TEXT);
        }
    }
    if running {
        ui.painter().circle_filled(r.right_center() - vec2(14.0, 0.0), 3.5, GOOD);
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if running {
        resp.on_hover_text("In use right now")
    } else {
        resp
    }
}

// ── Recording keys ──────────────────────────────────────────────────────

enum Ear {
    Closed,
    Open,
    Heard(String),
}
static EAR: Mutex<Ear> = Mutex::new(Ear::Closed);

fn listen(on: bool) {
    *EAR.lock().unwrap() = if on { Ear::Open } else { Ear::Closed };
}

fn heard() -> Option<String> {
    let mut e = EAR.lock().unwrap();
    match std::mem::replace(&mut *e, Ear::Open) {
        Ear::Heard(s) => {
            *e = Ear::Closed;
            Some(s)
        }
        old => {
            *e = old;
            None
        }
    }
}

/// A key was pressed in this window.
fn record(name: &str, mods: sdl3_sys::everything::SDL_Keymod) {
    use sdl3_sys::everything::*;
    let mut e = EAR.lock().unwrap();
    if matches!(*e, Ear::Open) {
        let held =
            [SDL_KMOD_GUI, SDL_KMOD_CTRL, SDL_KMOD_ALT, SDL_KMOD_SHIFT].map(|m| mods & m != SDL_KMOD_NONE);
        if let Some(keys) = words::recorded(name, held) {
            *e = Ear::Heard(keys);
        }
    }
}

// ── Starting ────────────────────────────────────────────────────────────

fn context() -> Context {
    let ctx = Context::default();
    theme::install(&ctx);
    ctx
}

pub fn run(path: PathBuf) -> Result<(), String> {
    let ctx = context();
    let mut app = App::new(path.clone());
    let shared = app.store.shared.clone();
    let seal = move || {
        crate::platform::seal::seal(crate::platform::seal::Role::App, &[&path], &[])
            .map_err(|e| format!("cannot seal padkit off from the network: {e}"))?;
        store::follow_agent(shared.clone(), shell::wake);
        store::find_games(shared, shell::wake);
        Ok(())
    };
    shell::run(&ctx, BG, seal, |ui| app.frame(ui))
}

/// `padkit picture FILE [PAGE]`: the app as a picture, with a made-up
/// controller, for the README and for looking at a change.
pub fn picture(layout: PathBuf, file: PathBuf, page: &str) -> Result<(), String> {
    use crate::state::{Live, Seen, Summary};
    use padkit_core::Control;
    let ctx = context();
    let mut app = App::new(layout);
    let mut words = page.split(':');
    let what = words.next().unwrap_or_default();
    let mut live = Live::default();
    let mut controller =
        ("Steam Controller".to_string(), 0x28DE, 0x1303, "wireless, battery 83%".to_string());
    match what {
        "games" => app.page = Page::Games,
        "settings" => app.page = Page::Settings,
        _ => {}
    }
    for w in words {
        if let Some(p) = app.store.layout.profile(w).map(|p| p.name.clone()) {
            app.open(&p);
        } else if let Some(i) = pad::MODELS.iter().position(|m| m.name.eq_ignore_ascii_case(w)) {
            app.model = Some(i);
            controller.0 = pad::MODELS[i].name.into();
        } else if let Some(l) = w.strip_prefix('#') {
            app.layer = Some(l.into());
        } else if let Some(c) = w.strip_prefix('!').and_then(Control::parse) {
            live.pressed.push(c);
        } else if let Some(c) = Control::parse(w) {
            app.editing = Some(Editing::new(c, false, Rect::NOTHING));
        } else {
            return Err(format!("{w} is no profile, controller, #layer, control or !pressed control"));
        }
    }
    let game =
        |name: &str| crate::games::Installed { name: name.into(), id: format!("steam:{name}"), game: true };
    *app.store.shared.lock().unwrap() = store::Shared {
        installed: Some(
            ["Balatro", "Hades II", "Path of Exile 2", "Stardew Valley", "Vampire Survivors"]
                .map(game)
                .into(),
        ),
        agent: Some((
            Summary {
                controller: Some(controller),
                profile: app.profile.clone(),
                why: "the default".into(),
                sealed: true,
                recent: vec![Seen {
                    name: "Path of Exile 2".into(),
                    id: "steam:Path of Exile 2".into(),
                    game: true,
                    info: Default::default(),
                }],
                ..Default::default()
            },
            live,
        )),
    };
    shell::picture(&ctx, BG, vec2(shell::SIZE.0 as f32, shell::SIZE.1 as f32), 2.0, &file, |ui| app.frame(ui))
}

/// Says why the app can't open, where there may be no terminal to say it in.
pub fn complain(why: &str) {
    use sdl3_sys::everything::*;
    let Ok(text) = std::ffi::CString::new(why) else { return };
    unsafe {
        SDL_ShowSimpleMessageBox(
            SDL_MESSAGEBOX_ERROR,
            c"padkit can't open".as_ptr(),
            text.as_ptr(),
            std::ptr::null_mut(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput};
    use padkit_core::Control;

    /// The app without a window: frames in, clicks and keys in, a file out.
    struct Hand {
        ctx: Context,
        app: App,
        time: f64,
    }

    impl Hand {
        fn new(name: &str) -> Hand {
            let dir = std::env::temp_dir().join(format!("padkit-ui-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("layout.json");
            std::fs::write(&file, crate::STARTING_LAYOUT).unwrap();
            let mut h = Hand { ctx: context(), app: App::new(file), time: 0.0 };
            h.send(vec![]);
            h
        }
        fn send(&mut self, events: Vec<Event>) {
            for events in [events, vec![], vec![]] {
                self.time += 0.1;
                let raw = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 780.0))),
                    time: Some(self.time),
                    focused: true,
                    events,
                    ..Default::default()
                };
                self.ctx.run_ui(raw, |ui| self.app.frame(ui)).textures_delta.clear();
            }
        }
        fn click(&mut self, pos: Pos2) {
            self.send(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                self.send(vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }
        fn key(&mut self, key: Key) {
            let e = |pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            self.send(vec![e(true), e(false)]);
        }
        fn shown(&self, profile: &str, key: &str) -> String {
            let text = std::fs::read_to_string(&self.app.store.path).unwrap();
            let l = padkit_core::Layout::parse(&text, padkit_core::Platform::current()).unwrap();
            l.profile(profile).unwrap().shown(None, key).0.join(",")
        }
        fn edit(&mut self, c: Control) {
            self.app.editing = Some(Editing::new(c, false, Rect::NOTHING));
            self.send(vec![]);
        }
    }

    #[test]
    fn clicking_a_card_and_typing_changes_the_button() {
        let mut h = Hand::new("card");
        assert_eq!(h.shown("Desktop", "LT"), "LeftClick");
        // The first card on the left is the left trigger's.
        h.click(egui::pos2(350.0, 193.0));
        assert!(h.app.editing.as_ref().is_some_and(|e| e.control == Control::LT), "its editor is open");
        h.send(vec![Event::Text("f5".into())]);
        h.key(Key::Enter);
        assert_eq!(h.shown("Desktop", "LT"), "F5");
        assert!(h.app.editing.is_none());
    }

    #[test]
    fn recording_takes_the_next_keys() {
        use sdl3_sys::everything::*;
        let mut h = Hand::new("record");
        h.edit(Control::X);
        listen(true);
        h.app.editing.as_mut().unwrap().record();
        record("J", SDL_KMOD_SHIFT);
        h.send(vec![]);
        assert_eq!(h.shown("Desktop", "X"), "Shift+J");
    }

    #[test]
    fn escape_changes_nothing() {
        let mut h = Hand::new("escape");
        h.edit(Control::Y);
        h.send(vec![Event::Text("f5".into())]);
        h.key(Key::Escape);
        assert!(h.app.editing.is_none());
        assert_eq!(h.shown("Desktop", "Y"), "Space");
    }

    #[test]
    fn every_page_draws_every_controller_and_layer() {
        let mut h = Hand::new("pages");
        for page in [Page::Games, Page::Settings, Page::Profile] {
            h.app.page = page;
            h.send(vec![]);
        }
        for i in 0..pad::MODELS.len() {
            h.app.model = Some(i);
            for (c, ..) in pad::MODELS[i].parts {
                h.edit(*c);
            }
            for l in ["System", "App switcher", "Numbers", "Editing"] {
                h.app.layer = Some(l.into());
                h.edit(Control::A);
            }
            h.app.layer = None;
        }
        h.app.store.broken = Some("why".into());
        h.send(vec![]);
    }
}
