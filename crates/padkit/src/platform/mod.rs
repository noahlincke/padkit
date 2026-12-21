//! What each OS provides: event output, the virtual pad, the app in front,
//! and the seal that keeps padkit off the network.

use padkit_core::{AppInfo, Output, PadState, Platform};

pub trait Backend {
    fn platform(&self) -> Platform;
    /// Posts the engine's outputs. Called every tick, outputs or not.
    fn perform(&mut self, outs: &[Output]);
    /// Lets go of every key and button this backend holds down.
    fn release_everything(&mut self);
    fn front_app(&mut self) -> Option<AppInfo>;
    /// Creates or removes the virtual Xbox pad.
    fn set_pad_enabled(&mut self, on: bool);
    fn pad(&mut self, state: &PadState);
    /// The vendor and product id of the virtual pad, if it would come back as
    /// a controller to read.
    fn own_pad(&self) -> Option<(u16, u16)> {
        None
    }
    /// The game's latest rumble for the real controller: (low, high, ms).
    fn rumble(&mut self) -> Option<(u16, u16, u32)>;
    /// Request any missing permissions and report whether startup must wait.
    fn permissions_pending(&mut self) -> bool {
        false
    }
    /// What the user still has to do, in words.
    fn needs(&self) -> Vec<String> {
        vec![]
    }
    /// Things on this machine that get in the way.
    fn warnings(&self) -> Vec<String> {
        vec![]
    }
    /// Lines for `padkit status`.
    fn status(&self) -> Vec<String>;
}

#[cfg(windows)]
#[path = "seal_windows.rs"]
pub mod seal;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
#[path = "seal_linux.rs"]
pub mod seal;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
#[path = "seal_macos.rs"]
pub mod seal;
#[cfg(target_os = "macos")]
mod wine_pad;

/// Lines for `padkit check` and an agent-less `padkit status`: grants this
/// process lacks and anything else on the machine that gets in the way.
pub fn diagnostics() -> Vec<String> {
    #[cfg(target_os = "macos")]
    return macos::diagnostics();
    #[cfg(windows)]
    return windows::diagnostics();
    #[cfg(target_os = "linux")]
    return linux::diagnostics();
}

pub fn new(live: bool) -> Box<dyn Backend> {
    #[cfg(windows)]
    return Box::new(windows::Windows::new(live));
    #[cfg(target_os = "macos")]
    return Box::new(macos::Mac::new(live));
    #[cfg(target_os = "linux")]
    return Box::new(linux::Linux::new(live));
}

/// Starts the installed agent, now and at every login.
pub fn start_agent() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::start_agent();
    #[cfg(windows)]
    return run("schtasks", &[&["/change", "/tn", "padkit", "/enable"], &["/run", "/tn", "padkit"]]);
    #[cfg(target_os = "linux")]
    return run("systemctl", &[&["--user", "enable", "--now", "padkit"]]);
}

/// Starts the agent, and if nothing is set up to start it yet, sets it up
/// with the installer beside this program: how files that a package manager
/// only unpacked become an agent that starts at every login.
pub fn start_or_install() -> Result<(), String> {
    let started = start_agent();
    #[cfg(not(target_os = "macos"))]
    if started.is_err() {
        if let Some(installed) = install_here() {
            return installed;
        }
    }
    started
}

/// Runs the installer that ships beside this program, if there is one. On
/// Windows it starts padkit where it is; on Linux it copies it for this user.
#[cfg(not(target_os = "macos"))]
fn install_here() -> Option<Result<(), String>> {
    let dir = std::env::current_exe().ok()?.canonicalize().ok()?.parent()?.to_path_buf();
    #[cfg(windows)]
    let (script, mut cmd) = {
        let script = dir.join("install-windows.ps1");
        let mut cmd = std::process::Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script).arg("-InPlace");
        (script, cmd)
    };
    #[cfg(target_os = "linux")]
    let (script, mut cmd) = {
        let script = dir.join("install-linux.sh");
        let mut cmd = std::process::Command::new("bash");
        cmd.arg(&script);
        (script, cmd)
    };
    if !script.is_file() {
        return None;
    }
    println!("padkit isn't set up to start by itself yet: running {}", script.display());
    Some(match cmd.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{} failed ({s})", script.display())),
        Err(e) => Err(format!("{}: {e}", script.display())),
    })
}

/// Stops the agent for good, until `start_agent`.
pub fn stop_agent() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::stop_agent();
    #[cfg(windows)]
    return run("schtasks", &[&["/change", "/tn", "padkit", "/disable"]]);
    #[cfg(target_os = "linux")]
    return run("systemctl", &[&["--user", "disable", "--now", "padkit"]]);
}

#[cfg(not(target_os = "macos"))]
fn run(program: &str, calls: &[&[&str]]) -> Result<(), String> {
    for args in calls {
        let out = std::process::Command::new(program).args(*args).output();
        let out = out.map_err(|e| format!("{program}: {e}"))?;
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("padkit isn't installed to start by itself ({program}: {why})"));
        }
    }
    Ok(())
}

#[cfg(windows)]
pub use windows::steam_folder;

/// The window's frame, the system's way.
pub mod window {
    use sdl3_sys::everything::SDL_Window;

    #[cfg(target_os = "macos")]
    pub fn dress(window: *mut SDL_Window) {
        super::macos::dress_window(window);
    }
    #[cfg(windows)]
    pub fn dress(window: *mut SDL_Window) {
        super::windows::dress_window(window);
    }
    #[cfg(target_os = "linux")]
    pub fn dress(_: *mut SDL_Window) {}
}
