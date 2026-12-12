//! What each OS provides: event output, the virtual pad, the app in front.

use padkit_core::{AppInfo, Output, PadState, Platform};

pub trait Backend {
    fn platform(&self) -> Platform;
    /// Posts the engine's outputs (keys, mouse, scroll, ring placement, actions).
    fn perform(&mut self, outs: &[Output]);
    /// Lets go of every key and button this backend holds down.
    fn release_everything(&mut self);
    fn front_app(&mut self) -> Option<AppInfo>;
    /// Creates or removes the virtual Xbox pad.
    fn set_pad_enabled(&mut self, on: bool);
    fn pad(&mut self, state: &PadState);
    /// The game's latest rumble for the real controller: (low, high, ms).
    fn rumble(&mut self) -> Option<(u16, u16, u32)>;
    /// Whether macOS still has to grant something. The seal waits for it.
    fn permissions_pending(&self) -> bool {
        false
    }
    /// Lines for `padkit status`.
    fn status(&self) -> Vec<String>;
}

#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub mod seal;
#[cfg(target_os = "macos")]
mod wine_pad;

/// Lines for `padkit check` and an agent-less `padkit status`: grants this
/// process lacks and anything else on the machine that gets in the way.
pub fn diagnostics() -> Vec<String> {
    #[cfg(target_os = "macos")]
    return macos::diagnostics();
    #[cfg(not(target_os = "macos"))]
    return vec![];
}

pub fn new(live: bool) -> Box<dyn Backend> {
    #[cfg(windows)]
    return Box::new(windows::Windows::new(live));
    #[cfg(target_os = "macos")]
    return Box::new(macos::Mac::new(live));
}
