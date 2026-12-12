//! Picks the profile for the app in front.
//!
//! A profile names apps as:
//! - `steam:Path of Exile 2`, the game's folder in any Steam library, on any
//!   system, under Wine and Proton too
//! - `C:\Games\Wow.exe`, or just `Wow.exe`
//! - `/Applications/Some.app` or a program's path, and what is inside it
//! - `com.example.App`, a Mac bundle id
//! - `any game` and `any app`, for whatever nothing else names

use crate::layout::{Layout, Profile};
use crate::library::{self, Game};

/// The app in front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppInfo {
    pub bundle_id: Option<String>,
    pub bundle_path: Option<String>,
    pub executable_path: Option<String>,
    /// A Windows path: the exe on Windows, argv[0] of a Wine or Proton
    /// process elsewhere (C:\Program Files (x86)\Steam\...\PathOfExileSteam.exe).
    pub windows_path: Option<String>,
    pub name: Option<String>,
    /// The Mac's App Store category (public.app-category.games).
    pub category: Option<String>,
}

pub const ANY_GAME: &str = "any game";
pub const ANY_APP: &str = "any app";

/// Why a profile was picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Named,
    Suggested,
    AnyGame,
    AnyApp,
    Default,
}

fn slashed(p: &str) -> String {
    p.replace('\\', "/").to_lowercase()
}

impl AppInfo {
    fn paths(&self) -> impl Iterator<Item = &String> {
        [&self.windows_path, &self.executable_path, &self.bundle_path].into_iter().flatten()
    }

    /// The game's folder in a Steam library.
    pub fn steam_folder(&self) -> Option<String> {
        self.paths().find_map(|p| {
            let at = slashed(p).find("/steamapps/common/")? + "/steamapps/common/".len();
            // Lowercasing can change a string's length; then there is no match to slice.
            let rest = p.get(at..)?;
            let end = rest.find(['/', '\\'])?;
            Some(rest[..end].to_string())
        })
    }

    pub fn exe_name(&self) -> Option<String> {
        let p = self.windows_path.as_ref().or(self.executable_path.as_ref())?;
        p.rsplit(['\\', '/']).next().map(String::from)
    }

    /// A good guess, for "any game".
    pub fn is_game(&self) -> bool {
        const STORES: [&str; 7] = [
            "/epic games/",
            "/gog galaxy/games/",
            "/gog games/",
            "/xboxgames/",
            "/riot games/",
            "/ea games/",
            "/heroic/",
        ];
        self.steam_folder().is_some()
            || self.category.as_ref().is_some_and(|c| c.contains("games"))
            // Wine and Proton: on anything but Windows, a Windows program is a game.
            || (self.windows_path.is_some() && !cfg!(windows))
            || self.paths().any(|p| {
                let p = slashed(p);
                STORES.iter().any(|s| p.contains(s)) && !p.contains("launcher")
            })
    }

    /// How a layout would name this app: the most portable way that works.
    pub fn portable_name(&self) -> Option<String> {
        self.steam_folder()
            .map(|f| format!("steam:{f}"))
            .or_else(|| self.windows_path.clone())
            .or_else(|| self.bundle_id.clone())
            .or_else(|| self.bundle_path.clone())
            .or_else(|| self.executable_path.clone())
    }
}

fn is_windows_path(p: &str) -> bool {
    p.as_bytes().get(1..3).is_some_and(|b| b[0] == b':' && matches!(b[1], b'\\' | b'/'))
}

/// How closely one entry of `apps` names the app: 2 exactly, 1 by exe name.
fn entry_matches(entry: &str, app: &AppInfo) -> u8 {
    if let Some(folder) = entry.strip_prefix("steam:") {
        return 2 * app.steam_folder().is_some_and(|f| f.eq_ignore_ascii_case(folder)) as u8;
    }
    let same_exe = |name: &str| app.exe_name().is_some_and(|e| e.eq_ignore_ascii_case(name)) as u8;
    if is_windows_path(entry) {
        if app.windows_path.as_ref().is_some_and(|p| slashed(p) == slashed(entry)) {
            return 2;
        }
        return same_exe(entry.rsplit(['\\', '/']).next().unwrap_or_default());
    }
    if entry.starts_with('/') {
        let e = entry.trim_end_matches('/');
        return 2 * app.paths().any(|p| p == e || p.strip_prefix(e).is_some_and(|r| r.starts_with('/')))
            as u8;
    }
    if entry.to_lowercase().ends_with(".exe") {
        return same_exe(entry);
    }
    2 * app.bundle_id.as_ref().is_some_and(|b| b.eq_ignore_ascii_case(entry)) as u8
}

/// The layout's own profile that names this app. Whole paths win over bare
/// file names in every profile, since games share exe names (PoE 1 and 2 are
/// both PathOfExileSteam.exe).
pub fn named<'a>(app: &AppInfo, layout: &'a Layout) -> Option<&'a Profile> {
    [2, 1].iter().find_map(|rank| {
        layout.profiles.iter().find(|p| p.apps.iter().any(|e| entry_matches(e, app) == *rank))
    })
}

/// The library's entry for this app.
pub fn known_game(app: &AppInfo) -> Option<&'static Game> {
    let games = &library::get().games;
    let folder = app.steam_folder();
    let exe = app.exe_name();
    games
        .iter()
        .find(|g| {
            folder.as_ref().is_some_and(|f| g.folders.iter().any(|x| x.eq_ignore_ascii_case(f)))
                || app.bundle_id.as_ref().is_some_and(|b| g.mac.iter().any(|x| x.eq_ignore_ascii_case(b)))
        })
        // An exe name only outside Steam, where the folder already decides.
        .or_else(|| {
            games.iter().find(|g| {
                folder.is_none()
                    && exe.as_ref().is_some_and(|e| g.exe.iter().any(|x| x.eq_ignore_ascii_case(e)))
            })
        })
}

/// The profile for the app in front: one that names it, then the library's
/// for a game it knows, then "any game", "any app", and the default.
pub fn profile_for(app: Option<&AppInfo>, layout: &Layout) -> (Profile, Why) {
    let fallback = || (layout.default_profile().clone(), Why::Default);
    let Some(app) = app else { return fallback() };
    if let Some(p) = named(app, layout) {
        return (p.clone(), Why::Named);
    }
    if layout.settings.suggestions {
        if let Some(p) = known_game(app).and_then(|g| layout.suggested(&g.profile_spec()).ok()) {
            return (p, Why::Suggested);
        }
    }
    let any = |what: &str| layout.profiles.iter().find(|p| p.apps.iter().any(|a| a == what)).cloned();
    if app.is_game() {
        any(ANY_GAME).map(|p| (p, Why::AnyGame)).unwrap_or_else(fallback)
    } else {
        any(ANY_APP).map(|p| (p, Why::AnyApp)).unwrap_or_else(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(p: &str) -> AppInfo {
        AppInfo { windows_path: Some(p.into()), ..Default::default() }
    }

    #[test]
    fn steam_folders_on_every_system() {
        for p in [
            r"C:\Program Files (x86)\Steam\steamapps\common\Path of Exile 2\PathOfExileSteam.exe",
            r"D:\SteamLibrary\SteamApps\common\Path of Exile 2\x64\a.exe",
            r"Z:\home\me\.steam\steam\steamapps\common\Path of Exile 2\a.exe",
        ] {
            assert_eq!(exe(p).steam_folder().as_deref(), Some("Path of Exile 2"), "{p}");
            assert_eq!(entry_matches("steam:path of exile 2", &exe(p)), 2);
        }
        let native = AppInfo {
            executable_path: Some("/home/me/.steam/steam/steamapps/common/Hades/hades".into()),
            ..Default::default()
        };
        assert_eq!(native.portable_name().as_deref(), Some("steam:Hades"));
        assert!(native.is_game());
        assert_eq!(exe(r"C:\steamapps\common").steam_folder(), None);
    }

    #[test]
    fn entries() {
        let wow = exe(r"C:\Games\WoW\Wow.exe");
        assert_eq!(entry_matches(r"c:/games/wow/wow.exe", &wow), 2);
        assert_eq!(entry_matches(r"D:\Other\Wow.exe", &wow), 1);
        assert_eq!(entry_matches("wow.exe", &wow), 1);
        assert_eq!(entry_matches("Wow", &wow), 0);
        let app = AppInfo {
            bundle_id: Some("com.a.B".into()),
            bundle_path: Some("/Applications/B.app".into()),
            ..Default::default()
        };
        assert_eq!(entry_matches("com.a.b", &app), 2);
        assert_eq!(entry_matches("/Applications/B.app/", &app), 2);
        assert_eq!(entry_matches("/Applications", &app), 2);
        assert_eq!(entry_matches("/App", &app), 0);
    }

    #[test]
    fn games_are_recognised() {
        assert!(exe(r"C:\Program Files\Epic Games\Hades\Hades.exe").is_game());
        let store =
            AppInfo { category: Some("public.app-category.role-playing-games".into()), ..Default::default() };
        assert!(store.is_game());
        let browser = AppInfo { executable_path: Some("/usr/bin/firefox".into()), ..Default::default() };
        assert!(!browser.is_game());
    }
}
