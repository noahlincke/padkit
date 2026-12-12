//! Where padkit keeps things on each system.

use std::path::PathBuf;

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn home() -> PathBuf {
    env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or(".".into())
}

/// ~/.config/padkit/layout.json everywhere, or $PADKIT_LAYOUT.
pub fn layout() -> PathBuf {
    env("PADKIT_LAYOUT").unwrap_or_else(|| home().join(".config").join("padkit").join("layout.json"))
}

/// The folder for sockets and other things that aren't the user's to edit.
pub fn support() -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/padkit")
    } else if cfg!(windows) {
        env("LOCALAPPDATA").unwrap_or_else(home).join("padkit")
    } else {
        env("XDG_RUNTIME_DIR").unwrap_or_else(|| home().join(".local/state")).join("padkit")
    }
}
