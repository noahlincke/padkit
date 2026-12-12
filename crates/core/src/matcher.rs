//! Picks the profile for the app in front.

use crate::layout::{Layout, Profile};

/// The app in front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppInfo {
    pub bundle_id: Option<String>,
    pub bundle_path: Option<String>,
    pub executable_path: Option<String>,
    /// A Windows path: the exe on Windows, argv[0] of a Wine process on the
    /// Mac (C:\Program Files (x86)\Steam\...\PathOfExileSteam.exe).
    pub windows_path: Option<String>,
    pub name: Option<String>,
}

/// The first profile (in file order) whose apps or games match, else the
/// default. Whole paths win over bare file names in every profile, since
/// games share exe names (PoE1 and PoE2 are both PathOfExileSteam.exe).
/// "*" in macApps comes last: any Mac app that isn't a Wine game.
pub fn profile_for<'a>(app: Option<&AppInfo>, layout: &'a Layout) -> &'a Profile {
    let Some(app) = app else { return layout.default_profile() };
    let candidates = || layout.profiles.iter().filter(|p| !p.is_default);
    candidates()
        .find(|p| matches(app, p, false))
        .or_else(|| candidates().find(|p| matches(app, p, true)))
        .or_else(|| {
            let wine = app.windows_path.as_deref().is_some_and(is_windows_path);
            candidates().find(|p| !wine && p.mac_apps.iter().any(|a| a == "*"))
        })
        .unwrap_or_else(|| layout.default_profile())
}

pub fn matches(app: &AppInfo, p: &Profile, by_file_name: bool) -> bool {
    for entry in &p.mac_apps {
        if entry.starts_with('/') {
            let e = entry.trim_end_matches('/');
            for path in [&app.bundle_path, &app.executable_path].into_iter().flatten() {
                if path == e || path.starts_with(&format!("{e}/")) {
                    return true;
                }
            }
        } else if app.bundle_id.as_ref().is_some_and(|id| id.eq_ignore_ascii_case(entry)) {
            return true;
        }
    }
    if let Some(w) = app.windows_path.as_deref().filter(|w| is_windows_path(w)) {
        if p.games.iter().any(|g| g.eq_ignore_ascii_case(w)) {
            return true;
        }
        if by_file_name {
            let exe = windows_base(w);
            if p.games.iter().any(|g| windows_base(g).eq_ignore_ascii_case(exe)) {
                return true;
            }
        }
    }
    false
}

fn is_windows_path(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

fn windows_base(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}
