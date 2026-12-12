//! The background agent: reads the controller, runs the engine, follows the
//! app in front, reloads the layout when it changes, and answers the control
//! channel.

use crate::control::{self, Reply, Request};
use crate::input::{Change, Input};
use crate::platform::{self, Backend};
use crate::state::{Live, Seen, Summary};
use crate::{describe, log};
use padkit_core::action::System;
use padkit_core::matcher::Why;
use padkit_core::{profile_for, AppInfo, Controls, Engine, InputFrame, Layout, Output, Profile};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

pub struct Agent {
    path: PathBuf,
    /// Where the log goes, for the seal; None is the terminal.
    log_file: Option<PathBuf>,
    sealed: bool,
    dry_run: bool,
    backend: Box<dyn Backend>,
    input: Input,
    layout: Option<Layout>,
    engine: Option<Engine>,
    load_error: Option<String>,
    stamp: Option<(SystemTime, u64)>,
    pinned: Option<String>,
    front: Option<AppInfo>,
    why: Why,
    recent: Vec<Seen>,
    /// The app is asking which button is which: nothing is sent until then.
    quiet_until: Option<Instant>,
    monitors: Vec<mpsc::Sender<String>>,
    watchers: Vec<mpsc::Sender<String>>,
    last_layers: Vec<String>,
    last_digital: Controls,
    last_live: Live,
    last_summary: Summary,
    events_per_second: u64,
}

fn stamp(p: &PathBuf) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl Agent {
    pub fn new(path: PathBuf, log_file: Option<PathBuf>, dry_run: bool) -> Agent {
        Agent {
            log_file,
            sealed: false,
            backend: platform::new(!dry_run),
            path,
            dry_run,
            input: Input::new(),
            layout: None,
            engine: None,
            load_error: None,
            stamp: None,
            pinned: None,
            front: None,
            why: Why::Default,
            recent: vec![],
            quiet_until: None,
            monitors: vec![],
            watchers: vec![],
            last_layers: vec![],
            last_digital: Controls::default(),
            last_live: Live::default(),
            last_summary: Summary::default(),
            events_per_second: 0,
        }
    }

    pub fn run(mut self) -> Result<(), String> {
        log(&format!(
            "padkit agent starting (pid {}){}",
            std::process::id(),
            if self.dry_run { " [dry run: no events posted]" } else { "" }
        ));
        let requests =
            control::serve().map_err(|e| format!("control channel: {e} (is another agent running?)"))?;
        let msg = self.reload();
        log(&msg);
        // Before the controller opens, unless the system still has to ask for
        // permissions, whose dialogs a sealed process may not get.
        self.seal()?;
        self.input.start(self.backend.own_pad())?;
        self.input.pump();

        let hz = self.layout.as_ref().map_or(250.0, |l| l.settings.tick_hz);
        let period = Duration::from_secs_f64(1.0 / hz);
        let start = Instant::now();
        let mut next = Instant::now();
        let mut next_second = Instant::now() + Duration::from_secs(1);
        let mut next_front = Instant::now();
        let mut next_live = Instant::now();
        let mut events_at = (Instant::now(), 0u64);

        loop {
            let now = Instant::now();
            match self.input.pump() {
                Some(Change::Connected(d)) => {
                    log(&format!("controller connected: {d}"));
                    self.broadcast(&format!("controller connected: {d}"));
                }
                Some(Change::Disconnected) => {
                    // Lets go of everything, so a layer held while the
                    // controller powered off can't stay stuck.
                    log("controller disconnected; releasing everything");
                    self.broadcast("controller disconnected");
                    self.release_all();
                }
                None => {}
            }
            while let Ok(req) = requests.try_recv() {
                if self.command(req) {
                    self.shutdown();
                    return Ok(());
                }
            }
            if now >= next_second {
                next_second = now + Duration::from_secs(1);
                if stamp(&self.path) != self.stamp {
                    log("layout changed");
                    let msg = self.reload();
                    log(&msg);
                    self.broadcast(&msg);
                }
                let (t, n) = events_at;
                self.events_per_second =
                    ((self.input.events - n) as f64 / now.duration_since(t).as_secs_f64()) as u64;
                events_at = (now, self.input.events);
                self.seal()?;
            }
            if now >= next_front {
                next_front = now + Duration::from_millis(100);
                let f = self.backend.front_app();
                if f != self.front {
                    self.front = f;
                    self.remember();
                    self.choose_profile();
                }
            }
            let frame = self.input.frame();
            self.tick(&frame, start.elapsed().as_secs_f64());
            // The app draws at most this often.
            if !self.watchers.is_empty() && now >= next_live {
                next_live = now + Duration::from_millis(16);
                self.tell_watchers(&frame);
            }

            next += period;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
        }
    }

    /// Gives up the network, other programs and the user's files. padkit does
    /// not run without it.
    fn seal(&mut self) -> Result<(), String> {
        if self.sealed || self.backend.permissions_pending() {
            return Ok(());
        }
        let log_file: Vec<&std::path::Path> = self.log_file.iter().map(|p| p.as_path()).collect();
        platform::seal::seal(platform::seal::Role::Agent, &[&self.path], &log_file)
            .map_err(|e| format!("cannot seal padkit off from the network: {e}"))?;
        log(platform::seal::SEALED);
        self.sealed = true;
        Ok(())
    }

    fn tick(&mut self, frame: &InputFrame, now: f64) {
        let Some(engine) = self.engine.as_mut() else {
            return;
        };
        let outs = engine.tick(frame, now);
        if self.quiet_until.is_some() {
            // The engine still follows the controller, but nobody hears it.
            if self.quiet_until.is_some_and(|t| Instant::now() >= t) {
                self.quiet_until = None;
                let _ = engine.release_all();
            }
            return;
        }
        let pad = *engine.pad_state();
        self.backend.perform(&outs);
        self.backend.pad(&pad);
        if let Some((low, high, ms)) = self.backend.rumble() {
            self.input.rumble(low, high, ms);
        }
        if !self.monitors.is_empty() {
            self.monitor(&outs);
        }
        if outs.contains(&Output::System(System::ControllerOff)) {
            self.controller_off();
        }
    }

    fn controller_off(&mut self) -> String {
        self.release_all();
        let said = if self.dry_run {
            "would turn the controller off".into()
        } else {
            self.input.power_off().map_or_else(|e| e, |()| "turning the controller off".into())
        };
        log(&said);
        said
    }

    fn monitor(&mut self, outs: &[Output]) {
        let Some(engine) = self.engine.as_ref() else {
            return;
        };
        let d = engine.digital();
        let mut lines: Vec<String> =
            d.minus(self.last_digital).iter().map(|c| format!("press {c}")).collect();
        lines.extend(self.last_digital.minus(d).iter().map(|c| format!("release {c}")));
        let layers: Vec<String> = engine.engaged_layers().into_iter().map(String::from).collect();
        if layers != self.last_layers {
            lines.push(format!(
                "layers: {}",
                if layers.is_empty() { "(base)".into() } else { layers.join(" > ") }
            ));
        }
        for o in outs {
            match o {
                Output::Down(a) => lines.push(format!("  -> {a} down")),
                Output::Up(a) => lines.push(format!("  -> {a} up")),
                Output::System(s) => lines.push(format!("  -> {}", s.name())),
                _ => {}
            }
        }
        self.last_digital = d;
        self.last_layers = layers;
        for l in lines {
            self.broadcast(&l);
        }
    }

    fn broadcast(&mut self, line: &str) {
        self.monitors.retain(|m| m.send(line.to_string()).is_ok());
    }

    fn tell_watchers(&mut self, frame: &InputFrame) {
        let (digital, layers) = match &self.engine {
            Some(e) => (e.digital(), e.engaged_layers().into_iter().map(String::from).collect()),
            None => Default::default(),
        };
        let live = Live::new(frame, digital, layers);
        let mut lines = vec![];
        if live != self.last_live {
            lines.push(serde_json::json!({ "live": live.json() }).to_string());
            self.last_live = live;
        }
        let summary = self.summary();
        if summary != self.last_summary {
            lines.push(serde_json::json!({ "state": summary.json() }).to_string());
            self.last_summary = summary;
        }
        self.watchers.retain(|w| lines.iter().all(|l| w.send(l.clone()).is_ok()));
    }

    fn release_all(&mut self) {
        if let Some(e) = self.engine.as_mut() {
            let outs = e.release_all();
            self.backend.perform(&outs);
        }
        self.backend.release_everything();
        self.backend.pad(&Default::default());
    }

    fn shutdown(&mut self) {
        log("stopping");
        self.release_all();
        self.backend.set_pad_enabled(false);
        self.input.stop();
    }

    /// Loads the layout again; on an error the running one stays.
    fn reload(&mut self) -> String {
        self.stamp = stamp(&self.path);
        match Layout::load(&self.path, self.backend.platform()) {
            Ok(l) => {
                let mut msg = format!("loaded {}: {}", self.path.display(), names(&l));
                for n in &l.notes {
                    msg += &format!("\nnote: {n}");
                }
                self.load_error = None;
                if !self.dry_run {
                    self.backend.set_pad_enabled(l.settings.virtual_gamepad);
                }
                self.layout = Some(l);
                self.choose_profile();
                msg
            }
            Err(e) => {
                let still = if self.engine.is_some() { " (still running the previous layout)" } else { "" };
                let msg = format!("error in {}: {}{still}", self.path.display(), e.0);
                self.load_error = Some(e.0);
                msg
            }
        }
    }

    fn remember(&mut self) {
        let Some(seen) = self.front.as_ref().and_then(Seen::new) else {
            return;
        };
        if seen.info.bundle_id.as_deref() == Some("org.lincke.padkit") || seen.name.starts_with("padkit") {
            return;
        }
        self.recent.retain(|s| s.id != seen.id);
        self.recent.insert(0, seen);
        self.recent.truncate(12);
    }

    fn choose_profile(&mut self) {
        let Some(layout) = self.layout.as_ref() else {
            return;
        };
        let pinned = self.pinned.as_ref().and_then(|p| layout.profile(p)).cloned();
        let (profile, why) = match pinned {
            Some(p) => (p, Why::Named),
            None => profile_for(self.front.as_ref(), layout),
        };
        self.why = why;
        let same = self.engine.as_ref().is_some_and(|e| *e.profile() == profile);
        if same {
            return;
        }
        let renamed = self.engine.as_ref().is_none_or(|e| e.profile().name != profile.name);
        let name = profile.name.clone();
        match self.engine.as_mut() {
            Some(e) => {
                let outs = e.set_profile(profile);
                self.backend.perform(&outs);
            }
            None => self.engine = Some(Engine::new(profile)),
        }
        if renamed {
            let line = format!("profile -> {name} ({})", self.reason());
            log(&line);
            self.broadcast(&line);
        }
    }

    fn reason(&self) -> String {
        if self.pinned.is_some() {
            return "pinned".into();
        }
        let app = self.front.as_ref().and_then(Seen::new).map(|s| s.name);
        match (app, self.why) {
            (None, _) | (_, Why::Default) => "the default".into(),
            (Some(a), Why::Named) => format!("for {a}"),
            (Some(a), Why::Suggested) => format!("padkit's layout for {a}"),
            (Some(a), Why::AnyGame) => format!("{a} is a game"),
            (Some(a), Why::AnyApp) => format!("{a} is in front"),
        }
    }

    fn profile(&self) -> Option<&Profile> {
        self.engine.as_ref().map(|e| e.profile())
    }

    /// Returns true to quit.
    fn command(&mut self, req: Request) -> bool {
        let (cmd, arg) = match req.line.split_once(' ') {
            Some((c, a)) => (c.to_string(), Some(a.trim().to_string())),
            None => (req.line.clone(), None),
        };
        let reply = |t: String| {
            let _ = req.reply.send(Reply::Text(t));
        };
        match cmd.as_str() {
            "status" => reply(self.status()),
            "profile" => {
                let Some(layout) = self.layout.as_ref() else {
                    return {
                        reply("no layout loaded".into());
                        false
                    };
                };
                match arg {
                    None => {}
                    Some(a) if a.eq_ignore_ascii_case("auto") => self.pinned = None,
                    Some(a) => match layout.profile(&a) {
                        Some(p) => self.pinned = Some(p.name.clone()),
                        None => {
                            reply(format!("no profile '{a}'; profiles: {}", names(layout)));
                            return false;
                        }
                    },
                }
                self.choose_profile();
                reply(format!(
                    "profile: {} ({})",
                    self.profile().map_or("-", |p| p.name.as_str()),
                    self.reason()
                ));
            }
            "reload" => {
                let m = self.reload();
                reply(m);
            }
            "monitor" => {
                let (tx, rx) = mpsc::channel();
                self.monitors.push(tx);
                let profile = self.profile().map_or("-", |p| p.name.as_str());
                let head = format!("monitoring {}; profile {profile}; Ctrl-C to stop", self.input.describe());
                let _ = req.reply.send(Reply::Stream(head, rx));
            }
            "watch" => {
                let (tx, rx) = mpsc::channel();
                // The whole state first; tell_watchers sends what changes.
                let summary = self.summary();
                let _ = tx.send(
                    serde_json::json!({ "state": summary.json(), "live": self.last_live.json() }).to_string(),
                );
                self.watchers.push(tx);
                let _ = req.reply.send(Reply::Stream(String::new(), rx));
            }
            // The app asks again every half second while it needs it.
            "quiet" => {
                if self.quiet_until.is_none() {
                    self.release_all();
                }
                self.quiet_until = Some(Instant::now() + Duration::from_secs(1));
                reply("ok".into());
            }
            "release" => {
                self.release_all();
                reply("released every key, button and layer".into());
            }
            "controller-off" => {
                let said = self.controller_off();
                reply(said);
            }
            "ping" => reply("pong".into()),
            "quit" => {
                reply("stopping".into());
                return true;
            }
            _ => reply(format!(
                "unknown command '{}'; try status, profile <name|auto>, reload, monitor, release, quit",
                req.line
            )),
        }
        false
    }

    fn summary(&self) -> Summary {
        let p = self.profile();
        Summary {
            layout: self.path.display().to_string(),
            layout_error: self.load_error.clone(),
            controller: self.input.identity(),
            profile: p.map(|p| p.name.clone()).unwrap_or_default(),
            why: self.reason(),
            pinned: self.pinned.is_some(),
            suggested: p.is_some_and(|p| p.suggested),
            sealed: self.sealed,
            needs: self.backend.needs(),
            warnings: self.backend.warnings(),
            recent: self.recent.clone(),
        }
    }

    fn status(&self) -> String {
        let mut s = vec![format!(
            "padkit agent: running (pid {}){}",
            std::process::id(),
            if self.dry_run { " [dry run]" } else { "" }
        )];
        s.push(format!("layout: {}", self.path.display()));
        if let Some(e) = &self.load_error {
            s.push(format!("layout error: {e}"));
        }
        s.push(format!("controller: {}", self.input.describe()));
        if self.input.connected() {
            s.push(format!("input: {} reports/s", self.events_per_second));
        }
        if let Some(e) = &self.engine {
            s.push(format!("profile: {} ({})", e.profile().name, self.reason()));
            let l = e.engaged_layers();
            s.push(format!("layers held: {}", if l.is_empty() { "none".into() } else { l.join(" > ") }));
        }
        for n in self.layout.iter().flat_map(|l| &l.notes) {
            s.push(format!("note: {n}"));
        }
        if let Some(f) = &self.front {
            s.push(format!(
                "front app: {} [{}]",
                f.name.clone().unwrap_or("?".into()),
                f.portable_name().unwrap_or("?".into())
            ));
        }
        s.push(platform::seal::status(self.sealed));
        s.extend(self.backend.status());
        s.extend(self.backend.needs().into_iter().map(|n| format!("needed: {n}")));
        s.extend(self.backend.warnings().into_iter().map(|w| format!("warning: {w}")));
        s.join("\n")
    }
}

fn names(l: &Layout) -> String {
    l.profiles.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// `padkit show`.
pub fn show(path: &std::path::Path, profile: Option<&str>) -> Result<String, String> {
    let l = Layout::load(path, padkit_core::Platform::current()).map_err(|e| e.0)?;
    let p = match profile {
        Some(n) => match l.profile(n) {
            Some(p) => p.clone(),
            None => {
                let game = padkit_core::library::get().games.iter().find(|g| g.name.eq_ignore_ascii_case(n));
                let game = game
                    .ok_or(format!("no profile or library game is called '{n}'; profiles: {}", names(&l)))?;
                l.suggested(&game.profile_spec()).map_err(|e| e.0)?
            }
        },
        None => l.default_profile().clone(),
    };
    Ok(describe::profile(&p))
}
