//! padkit: your controller on macOS, Windows and Linux from one layout file.

mod agent;
mod control;
mod describe;
mod games;
mod input;
mod paths;
mod platform;
mod state;
mod ui;

use padkit_core::edit::Document;
use padkit_core::{Layout, Platform};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

pub fn log(s: &str) {
    let secs =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let line = format!("{} {s}\n", timestamp(secs));
    match LOG.lock().ok().as_deref_mut().and_then(|f| f.as_mut()) {
        Some(f) => {
            let _ = f.write_all(line.as_bytes());
        }
        None => {
            print!("{line}");
            let _ = std::io::stdout().flush();
        }
    }
}

/// UTC, to the second; no date crate needed.
fn timestamp(secs: u64) -> String {
    let (d, s) = (secs / 86400, secs % 86400);
    // Civil from days (Howard Hinnant's algorithm).
    let z = d as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z", s / 3600, s % 3600 / 60, s % 60)
}

const USAGE: &str = "padkit: your controller on macOS, Windows and Linux, from one layout file.

  padkit                            open the app: see and change what every button does
  padkit agent [--layout FILE] [--log FILE] [--dry-run]   run the mapper in this terminal
  padkit check [--layout FILE]      read the layout for every system and list its mistakes
  padkit show [PROFILE] [--layout FILE]   what a profile, or a game padkit knows, does
  padkit apply FILE|- [--dry-run]   fold part of a layout into yours; twice is the same as once
  padkit guide                      how to set padkit up, for agents and people
  padkit new-layout [--layout FILE] create the default layout if missing
  padkit start | stop               enable or disable the mapper and login startup
  padkit devices                    the controllers padkit can see

  talking to the running agent:
  padkit status | monitor | reload | release | quit
  padkit controller-off             turn the controller off (Steam Controllers)
  padkit profile [NAME|auto]        show, pin or unpin the profile
  padkit verify                     ask the system what the agent may not do

The layout is ~/.config/padkit/layout.json unless --layout or $PADKIT_LAYOUT says otherwise.";

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut layout = paths::layout();
    let mut log_file: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut rest = vec![];
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--layout" => layout = it.next().map(PathBuf::from).unwrap_or(layout),
            "--log" => log_file = it.next().map(PathBuf::from),
            "--dry-run" => dry_run = true,
            "-h" | "--help" | "help" => {
                println!("{USAGE}");
                return;
            }
            _ => rest.push(a),
        }
    }
    let cmd = rest.first().cloned().unwrap_or("app".into());
    let arg = rest.get(1..).map(|r| r.join(" ")).filter(|s| !s.is_empty());

    let result = match cmd.as_str() {
        "agent" => {
            if let Some(f) = &log_file {
                if let Some(dir) = f.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                match std::fs::OpenOptions::new().create(true).append(true).open(f) {
                    Ok(file) => *LOG.lock().unwrap() = Some(file),
                    Err(e) => eprintln!("cannot open log {}: {e}", f.display()),
                }
            }
            agent::Agent::new(layout, log_file, dry_run).run()
        }
        "app" => open_app(layout).inspect_err(|e| ui::complain(e)),
        "start" => ensure_layout(&layout).and_then(|()| platform::start_or_install()),
        "stop" => {
            let gone = control::ask("quit").is_ok();
            platform::stop_agent().or(if gone { Ok(()) } else { Err(control::NOT_RUNNING.into()) })
        }
        "picture" => match rest.get(1) {
            Some(f) => ui::picture(layout, f.into(), &rest[2..].join(" ")),
            None => {
                Err("padkit picture FILE [games | settings | :PROFILE:CONTROLLER:#LAYER:!PRESSED:CONTROL]"
                    .into())
            }
        },
        "check" => check(&layout),
        "apply" => apply(&layout, arg.as_deref(), dry_run),
        "guide" => {
            println!("{GUIDE}");
            Ok(())
        }
        "new-layout" => new_layout(&layout),
        "show" => agent::show(&layout, arg.as_deref()).map(|s| println!("{s}")),
        "devices" => input::list_devices().map(|s| print!("{s}")),
        "status" => control::send(&cmd).map_err(|e| {
            let mut lines = vec![e, format!("layout: {}", layout.display())];
            lines.extend(platform::diagnostics());
            lines.join("\n")
        }),
        "verify" => verify(),
        "monitor" | "watch" | "reload" | "release" | "quit" | "ping" | "controller-off" => {
            control::send(&cmd)
        }
        "profile" => control::send(&match arg {
            Some(a) => format!("profile {a}"),
            None => "profile".into(),
        }),
        _ => Err(format!("unknown command '{cmd}'\n\n{USAGE}")),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// The seal, as the system itself reports it for the running agent.
fn verify() -> Result<(), String> {
    let pid = control::agent_pid()?;
    println!("What the system says padkit's agent (pid {pid}) may do:");
    let facts = platform::seal::facts(pid);
    for (what, refused) in &facts {
        println!("  {}  {what}", if *refused { "refused" } else { "ALLOWED" });
    }
    if facts.iter().all(|(_, refused)| *refused) {
        println!("Sealed: padkit cannot reach the network. PRIVACY.md has the details and the limits.");
        Ok(())
    } else {
        Err("Not sealed. 'padkit status' says why.".into())
    }
}

const GUIDE: &str =
    concat!(include_str!("../../../docs/agents.md"), "\n", include_str!("../../../docs/layout.md"));

/// Folds part of a layout into the file. Nothing is written unless the result
/// is a layout on every system, or if it already says all that.
fn apply(path: &Path, from: Option<&str>, dry_run: bool) -> Result<(), String> {
    let part = match from {
        None => return Err("padkit apply FILE, or - to read it from standard input".into()),
        Some("-") => std::io::read_to_string(std::io::stdin()),
        Some(f) => std::fs::read_to_string(f),
    };
    let part = Document::parse(&part.map_err(|e| format!("{}: {e}", from.unwrap_or_default()))?)?;
    let new = path.symlink_metadata().is_err();
    let text = if new { Ok(STARTING_LAYOUT.into()) } else { std::fs::read_to_string(path) };
    let mut doc = Document::parse(&text.map_err(|e| format!("{}: {e}", path.display()))?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let changes = doc.apply(&part.0)?;
    let mut text = String::new();
    for p in Platform::ALL {
        text = doc.checked(p).map_err(|e| format!("{e}\nnothing was changed"))?.1;
    }
    for c in &changes {
        println!("{c}");
    }
    if dry_run || (changes.is_empty() && !new) {
        println!("{}", if changes.is_empty() { "nothing to change" } else { "not saved: --dry-run" });
        return Ok(());
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)
        .and_then(|_| ui::save(path, &text))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    println!("saved {}", path.display());
    // The agent would see it within a second; this way it is in use now.
    match control::ask("reload") {
        Ok(said) if said.contains(&path.display().to_string()) => println!("{said}"),
        Ok(_) => println!("the running agent uses another layout"),
        Err(e) => println!("{e}"),
    }
    Ok(())
}

/// What a new user starts with: a desktop profile and one for games.
pub const STARTING_LAYOUT: &str = include_str!("../../../layouts/default.json");

fn ensure_layout(path: &Path) -> Result<(), String> {
    match path.try_exists() {
        Ok(true) if path.is_file() => Ok(()),
        Ok(true) => Err(format!("{} is not a file", path.display())),
        Ok(false) => new_layout(path),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn new_layout(path: &Path) -> Result<(), String> {
    let write = || {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        std::fs::File::create_new(path)?.write_all(STARTING_LAYOUT.as_bytes())
    };
    write().map_err(|e| format!("{}: {e}", path.display()))?;
    println!("wrote {}", path.display());
    Ok(())
}

fn check(path: &Path) -> Result<(), String> {
    let mut failed = false;
    for platform in Platform::ALL {
        match Layout::load(path, platform) {
            Ok(l) => {
                let names: Vec<&str> = l.profiles.iter().map(|p| p.name.as_str()).collect();
                println!("{platform:?}: {}", names.join(", "));
                for n in &l.notes {
                    println!("  note: {n}");
                }
            }
            Err(e) => {
                println!("{platform:?}: ERROR {e}");
                failed = true;
            }
        }
    }
    for d in platform::diagnostics() {
        println!("{d}");
    }
    if failed {
        Err(format!("{} has errors", path.display()))
    } else {
        Ok(())
    }
}

/// The app. Before it seals itself it makes sure there is a layout to show
/// and an agent doing the work.
fn open_app(layout: PathBuf) -> Result<(), String> {
    ensure_layout(&layout)?;
    if control::ask("ping").is_err() {
        if let Err(e) = platform::start_agent() {
            eprintln!("{e}");
            if cfg!(target_os = "macos") && e.starts_with("Move") {
                return Err(e);
            }
        }
    }
    ui::run(layout)
}

/// The app's own program on Windows, with no console to print to.
pub fn app_main() {
    if let Err(e) = open_app(paths::layout()) {
        ui::complain(&e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_start_creates_a_valid_layout_and_preserves_user_edits() {
        let dir = std::env::temp_dir().join(format!("padkit-first-start-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join(".config/padkit/layout.json");
        ensure_layout(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), STARTING_LAYOUT);
        for platform in Platform::ALL {
            Layout::load(&path, platform).unwrap();
        }
        std::fs::write(&path, "my edits").unwrap();
        ensure_layout(&path).unwrap();
        assert!(new_layout(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "my edits");
        assert!(ensure_layout(&dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
