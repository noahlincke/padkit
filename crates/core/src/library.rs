//! padkit's own layouts for games it knows: library/ in the repository, built
//! into the program. docs/library.md says how to add one.

use serde_json::{Map, Value};
use std::sync::OnceLock;

// LAYERS, GAMES and PROFILES: build.rs reads library/.
include!(concat!(env!("OUT_DIR"), "/library.rs"));

#[derive(Clone, Debug)]
pub struct Game {
    pub name: String,
    /// The Steam app id, for people checking the entry.
    pub steam: Option<u64>,
    /// Its folders under steamapps/common.
    pub folders: Vec<String>,
    /// Exe names, for copies that didn't come from Steam.
    pub exe: Vec<String>,
    /// Mac bundle ids.
    pub mac: Vec<String>,
    /// The file in library/profiles it uses.
    pub profile: String,
    entry: Value,
}

pub struct Library {
    pub layers: Map<String, Value>,
    pub profiles: Vec<(String, Value)>,
    pub games: Vec<Game>,
}

pub fn get() -> &'static Library {
    static L: OnceLock<Library> = OnceLock::new();
    L.get_or_init(|| load().expect("the library's own tests read every file"))
}

fn load() -> Result<Library, String> {
    let json = |what: &str, text: &str| {
        serde_json::from_str::<Value>(text).map_err(|e| format!("library/{what}: {e}"))
    };
    let profiles =
        PROFILES.iter().map(|(n, t)| Ok((n.to_string(), json(n, t)?))).collect::<Result<Vec<_>, String>>()?;
    let list = |v: &Value, k: &str| -> Vec<String> {
        v.get(k)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect()
    };
    let games = json("games.json", GAMES)?
        .as_array()
        .ok_or("library/games.json is a list")?
        .iter()
        .map(|g| {
            let text = |k: &str| g.get(k).and_then(Value::as_str).map(String::from);
            Ok(Game {
                name: text("name").ok_or("library/games.json: a game has no name")?,
                steam: g.get("steam").and_then(Value::as_u64),
                folders: list(g, "folders"),
                exe: list(g, "exe"),
                mac: list(g, "mac"),
                profile: text("profile").unwrap_or("gamepad".into()),
                entry: g.clone(),
            })
        })
        .collect::<Result<_, String>>()?;
    let layers =
        json("layers.json", LAYERS)?.as_object().cloned().ok_or("library/layers.json is an object")?;
    Ok(Library { layers, profiles, games })
}

impl Game {
    /// The profile as a layout would write it: the template, under the game's
    /// name, with the game's own "map" and "note" over it.
    pub fn profile_spec(&self) -> Value {
        let lib = get();
        let mut p = lib
            .profiles
            .iter()
            .find(|(n, _)| *n == self.profile)
            .map(|(_, v)| v.clone())
            .unwrap_or(Value::Object(Map::new()));
        let Some(o) = p.as_object_mut() else { return p };
        o.insert("name".into(), self.name.clone().into());
        if let Some(over) = self.entry.get("map").and_then(Value::as_object) {
            let map = o.entry("map").or_insert_with(|| Value::Object(Map::new()));
            if let Some(m) = map.as_object_mut() {
                m.extend(over.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
        }
        if let Some(n) = self.entry.get("note") {
            o.insert("note".into(), n.clone());
        }
        p
    }

    /// How a layout names it.
    pub fn app_names(&self) -> Vec<String> {
        self.folders
            .iter()
            .map(|f| format!("steam:{f}"))
            .chain(self.exe.iter().cloned())
            .chain(self.mac.iter().cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Platform;
    use crate::layout::Layout;

    #[test]
    fn every_game_has_a_layout_that_works() {
        let lib = load().unwrap();
        assert!(!lib.games.is_empty());
        for p in Platform::ALL {
            let l = Layout::parse(r#"{"profiles": [{"name": "D", "default": true}]}"#, p).unwrap();
            for g in &lib.games {
                assert!(
                    lib.profiles.iter().any(|(n, _)| *n == g.profile),
                    "{}: no profile {}",
                    g.name,
                    g.profile
                );
                assert!(!g.app_names().is_empty(), "{}: nothing to recognise it by", g.name);
                let parsed = l.suggested(&g.profile_spec()).unwrap_or_else(|e| panic!("{}: {e}", g.name));
                assert!(parsed.suggested && parsed.name == g.name);
            }
        }
    }

    #[test]
    fn games_are_listed_once_in_order() {
        let lib = load().unwrap();
        let names: Vec<String> = lib.games.iter().map(|g| g.name.to_lowercase()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted, "keep library/games.json sorted by name");
        let mut seen: Vec<String> =
            lib.games.iter().flat_map(|g| g.app_names()).map(|a| a.to_lowercase()).collect();
        let n = seen.len();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), n, "two games are recognised by the same thing");
    }
}
