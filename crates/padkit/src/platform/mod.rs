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
    /// Whether the system still has to grant something. The seal waits for it.
    fn permissions_pending(&self) -> bool {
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

/// Asks the system to start the installed agent.
pub fn start_agent() {
    #[cfg(target_os = "macos")]
    macos::start_agent();
    #[cfg(windows)]
    let _ = std::process::Command::new("schtasks").args(["/run", "/tn", "padkit"]).output();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("systemctl").args(["--user", "start", "padkit"]).output();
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
