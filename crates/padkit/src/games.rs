//! The games and apps on this computer, for the app's picker. It reads only
//! what stores and systems write for anyone to read: Steam's own lists, the
//! Applications folder, Epic's manifests, the desktop menu. It needs no extra
//! permission, and nothing it finds is written down or leaves the app.

use crate::paths::home;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Installed {
    pub name: String,
    /// How a layout names it.
    pub id: String,
    pub game: bool,
}

/// Steam folders that may exist: the system's, and on the Mac and Linux the
/// ones inside Wine.
fn steam_roots() -> Vec<PathBuf> {
    let h = home();
    let mut v = vec![];
    if cfg!(target_os = "macos") {
        v.push(h.join("Library/Application Support/Steam"));
        let inside = "drive_c/Program Files (x86)/Steam";
        for apps in [PathBuf::from("/Applications"), h.join("Applications"), h.join("Applications/Sikarugir")]
        {
            v.extend(
                children(&apps).into_iter().filter(|p| p.extension().is_some_and(|e| e == "app")).flat_map(
                    |p| {
                        [
                            p.join("Contents/SharedSupport/prefix").join(inside),
                            p.join("Contents/Resources").join(inside),
                        ]
                    },
                ),
            );
        }
        v.push(h.join(".wine").join(inside));
        if let Some(prefix) = std::env::var_os("WINEPREFIX").map(PathBuf::from).filter(|p| p.is_absolute()) {
            v.push(prefix.join(inside));
        }
    } else if cfg!(windows) {
        for var in ["ProgramFiles(x86)", "ProgramFiles"] {
            v.extend(std::env::var_os(var).map(|p| PathBuf::from(p).join("Steam")));
        }
        #[cfg(windows)]
        v.extend(crate::platform::steam_folder());
    } else {
        v.extend(
            [
                ".steam/steam",
                ".local/share/Steam",
                ".var/app/com.valvesoftware.Steam/.local/share/Steam",
                "snap/steam/common/.local/share/Steam",
            ]
            .map(|p| h.join(p)),
        );
    }
    v.retain(|p| p.join("steamapps").is_dir());
    v
}

fn children(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

/// `"key"  "value"` pairs of a Valve text file, however deep.
fn vdf(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let mut q = l.trim().strip_prefix('"')?.splitn(2, '"');
            let key = q.next()?;
            let value = q.next()?.trim().strip_prefix('"')?.strip_suffix('"')?;
            Some((key.to_lowercase(), value.replace("\\\\", "\\")))
        })
        .collect()
}

/// Every Steam library: the main one, and those it says are on other disks.
fn libraries() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    for root in steam_roots() {
        v.push(root.clone());
        for list in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            let text = std::fs::read_to_string(root.join(list)).unwrap_or_default();
            for (_, path) in vdf(&text).into_iter().filter(|(k, _)| k == "path") {
                // Wine's drives: C: is drive_c, Z: the whole disk.
                let real = match (cfg!(windows), path.get(..3)) {
                    (false, Some("Z:\\" | "z:\\")) => PathBuf::from(path[2..].replace('\\', "/")),
                    (false, Some(p)) if p.ends_with(":\\") => continue,
                    _ => PathBuf::from(path),
                };
                // macOS asks about other disks; a picker isn't worth a prompt.
                if !(cfg!(target_os = "macos") && real.starts_with("/Volumes")) {
                    v.push(real);
                }
            }
        }
    }
    v.iter_mut().for_each(|p| *p = p.canonicalize().unwrap_or(p.clone()));
    v.sort();
    v.dedup();
    v
}

/// What the sealed app needs to read for all this.
#[cfg(not(windows))]
pub fn folders() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        libraries().into_iter().chain(steam_roots()).map(|p| p.join("steamapps")).collect();
    v.extend(steam_roots().into_iter().map(|p| p.join("config")));
    v.extend(menu_folders());
    v
}

fn steam_games() -> Vec<Installed> {
    let mut v = vec![];
    for lib in libraries() {
        for f in children(&lib.join("steamapps")) {
            if f.extension().is_none_or(|e| e != "acf") {
                continue;
            }
            let pairs = vdf(&std::fs::read_to_string(&f).unwrap_or_default());
            let get = |k: &str| pairs.iter().find(|p| p.0 == k).map(|p| p.1.clone());
            let (Some(name), Some(folder)) = (get("name"), get("installdir")) else {
                continue;
            };
            let tool = ["Steamworks", "Proton ", "Steam Linux Runtime", "SteamVR"]
                .iter()
                .any(|t| name.starts_with(t));
            if !tool {
                v.push(Installed { name, id: format!("steam:{folder}"), game: true });
            }
        }
    }
    v
}

#[cfg(target_os = "macos")]
fn menu_folders() -> Vec<PathBuf> {
    vec!["/Applications".into(), home().join("Applications"), "/System/Applications".into()]
}

#[cfg(target_os = "macos")]
fn other_apps() -> Vec<Installed> {
    use core_foundation::{bundle::CFBundle, string::CFString, url::CFURL};
    let mut dirs = menu_folders();
    dirs.push("/Applications/Utilities".into());
    let text = |b: &CFBundle, k: &str| {
        let info = b.info_dictionary();
        let v = info.find(CFString::new(k))?.clone();
        Some(v.downcast::<CFString>()?.to_string())
    };
    let mut v = vec![];
    for p in dirs.iter().flat_map(|d| children(d)).filter(|p| p.extension().is_some_and(|e| e == "app")) {
        let Some(b) = CFURL::from_path(&p, true).and_then(CFBundle::new) else {
            continue;
        };
        let Some(id) = text(&b, "CFBundleIdentifier") else {
            continue;
        };
        let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        v.push(Installed {
            name,
            id,
            game: text(&b, "LSApplicationCategoryType").is_some_and(|c| c.contains("games")),
        });
    }
    v
}

#[cfg(windows)]
fn other_apps() -> Vec<Installed> {
    let manifests = std::env::var_os("ProgramData")
        .map(|p| PathBuf::from(p).join(r"Epic\EpicGamesLauncher\Data\Manifests"));
    let mut v = vec![];
    for f in manifests.iter().flat_map(|d| children(d)).filter(|p| p.extension().is_some_and(|e| e == "item"))
    {
        v.extend(std::fs::read_to_string(f).ok().and_then(|t| epic(&t)));
    }
    v
}

/// One of Epic's manifests.
#[cfg_attr(not(windows), allow(dead_code))]
fn epic(text: &str) -> Option<Installed> {
    let m: Value = serde_json::from_str(text).ok()?;
    let t = |k: &str| m.get(k).and_then(Value::as_str);
    let exe = t("LaunchExecutable")?.replace('/', "\\");
    let id = format!(r"{}\{exe}", t("InstallLocation")?.replace('/', "\\").trim_end_matches('\\'));
    Some(Installed { name: t("DisplayName")?.into(), id, game: true })
}

#[cfg(target_os = "linux")]
fn menu_folders() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [
        "/usr/share/applications",
        "/usr/local/share/applications",
        "/var/lib/flatpak/exports/share/applications",
    ]
    .map(PathBuf::from)
    .into();
    v.extend(
        [".local/share/applications", ".local/share/flatpak/exports/share/applications"]
            .map(|p| home().join(p)),
    );
    v
}

#[cfg(target_os = "linux")]
fn other_apps() -> Vec<Installed> {
    let files = menu_folders()
        .into_iter()
        .flat_map(|d| children(&d))
        .filter(|p| p.extension().is_some_and(|e| e == "desktop"));
    files.filter_map(|f| desktop_entry(&std::fs::read_to_string(f).ok()?, find_program)).collect()
}

#[cfg(target_os = "linux")]
fn find_program(name: &str) -> Option<String> {
    let p = PathBuf::from(name);
    if p.is_absolute() {
        return Some(name.into());
    }
    ["/usr/bin", "/usr/local/bin", "/usr/games"]
        .iter()
        .map(|d| Path::new(d).join(&p))
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
}

/// One .desktop file. Wrappers (flatpak, env, sh) don't say which program
/// will be in front, so they are left out; the recent list has those.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn desktop_entry(text: &str, find: impl Fn(&str) -> Option<String>) -> Option<Installed> {
    let main = text.split("\n[").next()?;
    let get = |k: &str| main.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('='));
    if get("NoDisplay") == Some("true") || get("Type") != Some("Application") {
        return None;
    }
    let exe = get("Exec")?.split_whitespace().next()?.trim_matches('"');
    let base = exe.rsplit('/').next()?;
    if ["flatpak", "env", "sh", "bash", "steam", "snap"].contains(&base) {
        return None;
    }
    let game = get("Categories").is_some_and(|c| c.split(';').any(|c| c == "Game"));
    Some(Installed { name: get("Name")?.into(), id: find(exe)?, game })
}

/// Everything found, games first, each once.
pub fn installed() -> Vec<Installed> {
    let mut v = steam_games();
    v.extend(other_apps());
    v.sort_by_key(|a| (!a.game, a.name.to_lowercase()));
    let mut seen = std::collections::HashSet::new();
    v.retain(|a| seen.insert(a.id.to_lowercase()));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_steams_lists() {
        let text = "\"libraryfolders\"\n{\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t\t\"label\"\t\t\"\"\n\t}\n}";
        assert_eq!(vdf(text), [("path".into(), r"D:\SteamLibrary".into()), ("label".into(), "".into())]);
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"620\"\n\t\"name\"\t\t\"Portal 2\"\n\t\"installdir\"\t\t\"Portal 2\"\n}";
        assert!(vdf(acf).contains(&("name".into(), "Portal 2".into())));
    }

    #[test]
    fn reads_epics_and_the_menu() {
        let e = epic(r#"{"DisplayName": "Fortnite", "InstallLocation": "C:\\Games\\Fortnite", "LaunchExecutable": "Bin/Win64/F.exe"}"#).unwrap();
        assert_eq!(e.id, r"C:\Games\Fortnite\Bin\Win64\F.exe");
        let d = |exec: &str| {
            format!("[Desktop Entry]\nType=Application\nName=Dolphin\nExec={exec} %f\nCategories=Game;Emulator;\n\n[Desktop Action x]\nName=No")
        };
        let find = |p: &str| Some(format!("/usr/bin/{p}"));
        assert_eq!(
            desktop_entry(&d("dolphin-emu"), find),
            Some(Installed { name: "Dolphin".into(), id: "/usr/bin/dolphin-emu".into(), game: true })
        );
        assert_eq!(desktop_entry(&d("flatpak run x"), find), None);
    }
}
