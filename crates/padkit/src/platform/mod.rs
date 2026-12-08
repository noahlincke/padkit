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
    /// Lines for `padkit status`.
    fn status(&self) -> Vec<String>;
}

#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
mod macos;

pub fn new(live: bool) -> Box<dyn Backend> {
    #[cfg(windows)]
    return Box::new(windows::Windows::new(live));
    #[cfg(target_os = "macos")]
    return Box::new(macos::Mac::new(live));
}
