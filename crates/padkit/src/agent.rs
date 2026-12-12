//! The background agent: reads the controller, runs the two engines (keys
//! and mouse; the virtual pad), follows the app in front, reloads the
//! layout when it changes, and answers the control channel.

use crate::control::{self, Reply, Request};
use crate::input::{Change, Input};
use crate::platform::{self, Backend};
use crate::{describe, log};
use padkit_core::{profile_for, AppInfo, Engine, Layout, Output, Slot};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

pub struct Agent {
    path: PathBuf,
    /// Where the log goes, for the seal; None is the terminal.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    log_file: Option<PathBuf>,
    sealed: bool,
    dry_run: bool,
    backend: Box<dyn Backend>,
    input: Input,
    kbm: Option<Engine>,
    pad: Option<Engine>,
    load_error: Option<String>,
    stamp: Option<(SystemTime, u64)>,
    pinned: Option<String>,
    front: Option<AppInfo>,
    reason: String,
    monitors: Vec<mpsc::Sender<String>>,
    last_layers: Vec<String>,
    last_digital: Vec<String>,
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
            kbm: None,
            pad: None,
            load_error: None,
            stamp: None,
            pinned: None,
            front: None,
            reason: "default".into(),
            monitors: vec![],
            last_layers: vec![],
            last_digital: vec![],
            events_per_second: 0,
        }
    }

    pub fn run(mut self) -> Result<(), String> {
        log(&format!(
            "padkit agent starting (pid {}){}",
            std::process::id(),
            if self.dry_run { " [dry run: no events posted]" } else { "" }
        ));
        let requests = control::serve().map_err(|e| format!("control channel: {e} (is another agent running?)"))?;
        let msg = self.reload();
        log(&msg);
        // Before the controller opens, unless macOS still has to ask for its
        // permissions, whose dialogs a sealed process may not get.
        self.seal()?;
        self.input.start()?;
        self.input.pump();

        let hz = self.kbm.as_ref().map(|e| e.layout().settings.tick_hz).unwrap_or(250.0).clamp(60.0, 1000.0);
        let period = Duration::from_secs_f64(1.0 / hz);
        let start = Instant::now();
        let mut next = Instant::now();
        let mut next_file = Instant::now() + Duration::from_secs(1);
        let mut next_front = Instant::now();
        let mut events_at = (Instant::now(), 0u64);

        loop {
            let now_i = Instant::now();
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
            if now_i >= next_file {
                next_file = now_i + Duration::from_secs(1);
                if stamp(&self.path) != self.stamp {
                    log("layout changed");
                    let msg = self.reload();
                    log(&msg);
                    self.broadcast(&msg);
                }
                let (t, n) = events_at;
                self.events_per_second = ((self.input.events - n) as f64 / now_i.duration_since(t).as_secs_f64()) as u64;
                events_at = (now_i, self.input.events);
                self.seal()?;
            }
            if now_i >= next_front {
                next_front = now_i + Duration::from_millis(100);
                let f = self.backend.front_app();
                if f != self.front {
                    self.front = f;
                    self.choose_profile();
                }
            }
            self.tick(start.elapsed().as_secs_f64());

            next += period;
            let now_i = Instant::now();
            if next > now_i {
                std::thread::sleep(next - now_i);
            } else {
                next = now_i;
            }
        }
    }

    /// Gives up the network, other programs and the home folder (macOS).
    /// padkit does not run without it.
    fn seal(&mut self) -> Result<(), String> {
        if self.sealed || self.backend.permissions_pending() {
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        {
            let log_file: Vec<&std::path::Path> = self.log_file.iter().map(|p| p.as_path()).collect();
            platform::seal::seal(&[&self.path], &log_file).map_err(|e| format!("cannot seal padkit off from the network: {e}"))?;
            log("sealed: the kernel now refuses padkit the network, other programs and your files");
        }
        self.sealed = true;
        Ok(())
    }

    fn tick(&mut self, now: f64) {
        let frame = self.input.frame();
        let Some(kbm) = self.kbm.as_mut() else { return };
        let outs = kbm.tick(&frame, now);
        self.backend.perform(&outs);
        if let Some(pad) = self.pad.as_mut() {
            pad.tick(&frame, now);
            let st = pad.pad_state().clone();
            self.backend.pad(&st);
        }
        if let Some((low, high, ms)) = self.backend.rumble() {
            self.input.rumble(low, high, ms);
        }
        if !self.monitors.is_empty() {
            self.monitor(&outs);
        }
    }

    fn monitor(&mut self, outs: &[Output]) {
        let Some(kbm) = self.kbm.as_ref() else { return };
        let mut lines = vec![];
        let mut d: Vec<String> = kbm.digital().iter().cloned().collect();
        d.sort();
        for p in d.iter().filter(|x| !self.last_digital.contains(x)) {
            lines.push(format!("press {p}"));
        }
        for r in self.last_digital.iter().filter(|x| !d.contains(x)) {
            lines.push(format!("release {r}"));
        }
        let layers = kbm.engaged_layers();
        if layers != self.last_layers {
            lines.push(format!("layers: {}", if layers.is_empty() { "(base)".into() } else { layers.join(" > ") }));
        }
        for o in outs {
            match o {
                Output::Down(t) => lines.push(format!("  -> {t} down")),
                Output::Up(t) => lines.push(format!("  -> {t} up")),
                Output::Action(a) => lines.push(format!("  -> {a}")),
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

    fn release_all(&mut self) {
        let mut outs = vec![];
        if let Some(e) = self.kbm.as_mut() {
            outs = e.release_all();
        }
        if let Some(p) = self.pad.as_mut() {
            p.release_all();
        }
        self.backend.perform(&outs);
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
                let names: Vec<String> = l.profiles.iter().map(|p| p.name.clone()).collect();
                let notes = l.notes.clone();
                let pad_on = l.settings.virtual_pad;
                match self.kbm.as_mut() {
                    Some(e) => {
                        let outs = e.set_layout(l.clone());
                        self.backend.perform(&outs);
                    }
                    None => self.kbm = Some(Engine::new(l.clone(), None, Slot::Kbm)),
                }
                match self.pad.as_mut() {
                    Some(p) => {
                        p.set_layout(l);
                    }
                    None => self.pad = Some(Engine::new(l, None, Slot::Pad)),
                }
                self.load_error = None;
                if !self.dry_run {
                    self.backend.set_pad_enabled(pad_on);
                }
                self.choose_profile();
                let mut msg = format!("loaded {}: {}", self.path.display(), names.join(", "));
                for n in notes {
                    msg += &format!("\nnote: {n}");
                }
                msg
            }
            Err(e) => {
                self.load_error = Some(e.0.clone());
                format!(
                    "error in {}: {}{}",
                    self.path.display(),
                    e.0,
                    if self.kbm.is_some() { " (still running the previous layout)" } else { "" }
                )
            }
        }
    }

    fn choose_profile(&mut self) {
        let Some(kbm) = self.kbm.as_mut() else { return };
        let layout = kbm.layout().clone();
        let (name, reason) = match self.pinned.as_ref().and_then(|p| layout.profile(p)) {
            Some(p) => (p.name.clone(), "pinned".to_string()),
            None => (
                profile_for(self.front.as_ref(), &layout).name.clone(),
                self.front.as_ref().and_then(|f| f.name.clone()).map(|n| format!("auto: {n} in front")).unwrap_or("auto".into()),
            ),
        };
        self.reason = reason;
        if name == kbm.profile().name {
            return;
        }
        let outs = kbm.set_profile(&name);
        self.backend.perform(&outs);
        if let Some(p) = self.pad.as_mut() {
            p.set_profile(&name);
        }
        let line = format!("profile -> {name} ({})", self.reason);
        log(&line);
        self.broadcast(&line);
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
            "show" => match self.kbm.as_ref() {
                None => reply(format!("no layout loaded: {}", self.load_error.clone().unwrap_or_default())),
                Some(e) => {
                    let l = e.layout();
                    match arg.as_deref().map(|a| l.profile(a)) {
                        Some(None) => reply(format!("no profile '{}'", arg.unwrap_or_default())),
                        Some(Some(p)) => reply(describe::profile(p, l)),
                        None => reply(describe::profile(e.profile(), l)),
                    }
                }
            },
            "profile" => {
                let Some(kbm) = self.kbm.as_ref() else { return { reply("no layout loaded".into()); false } };
                match arg {
                    None => {}
                    Some(a) if a.eq_ignore_ascii_case("auto") => self.pinned = None,
                    Some(a) => match kbm.layout().profile(&a) {
                        Some(p) => self.pinned = Some(p.name.clone()),
                        None => {
                            let names: Vec<String> = kbm.layout().profiles.iter().map(|p| p.name.clone()).collect();
                            reply(format!("no profile '{a}'; profiles: {}", names.join(", ")));
                            return false;
                        }
                    },
                }
                self.choose_profile();
                let name = self.kbm.as_ref().map(|e| e.profile().name.clone()).unwrap_or_default();
                reply(format!("profile: {name} ({})", self.reason));
            }
            "reload" | "apply" => {
                let m = self.reload();
                reply(m);
            }
            "monitor" => {
                let (tx, rx) = mpsc::channel();
                self.monitors.push(tx);
                let profile = self.kbm.as_ref().map(|e| e.profile().name.clone()).unwrap_or("-".into());
                let _ = req.reply.send(Reply::Stream(
                    format!("monitoring {}; profile {profile}; Ctrl-C to stop", self.input.describe()),
                    rx,
                ));
            }
            "release" => {
                self.release_all();
                reply("released every key, button and layer".into());
            }
            "ping" => reply("pong".into()),
            "quit" => {
                reply("stopping".into());
                return true;
            }
            _ => reply(format!("unknown command '{}'; try status, show [profile], profile <name|auto>, reload, monitor, release, quit", req.line)),
        }
        false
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
        if let Some(e) = &self.kbm {
            s.push(format!("profile: {} ({})", e.profile().name, self.reason));
            let l = e.engaged_layers();
            s.push(format!("layers held: {}", if l.is_empty() { "none".into() } else { l.join(" > ") }));
            if e.profile().ring.is_some() {
                s.push("ring: on for this profile".into());
            }
            for n in &e.layout().notes {
                s.push(format!("note: {n}"));
            }
        }
        if let Some(f) = &self.front {
            s.push(format!(
                "front app: {} [{}]",
                f.name.clone().unwrap_or("?".into()),
                f.bundle_id.clone().or(f.windows_path.clone()).or(f.executable_path.clone()).unwrap_or("?".into())
            ));
        }
        s.extend(self.backend.status());
        s.join("\n")
    }
}
