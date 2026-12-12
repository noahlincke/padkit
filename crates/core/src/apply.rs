//! `padkit apply`: folds part of a layout into one. What it names ends up as
//! it says, everything else stays, and a second time changes nothing.

use crate::control::Control;
use crate::edit::{inline, is_named, section, Document};
use crate::library;
use serde_json::{Map, Value};

type R<T> = Result<T, String>;
type Object = Map<String, Value>;

impl Document {
    /// Returns what changed, a line each.
    pub fn apply(&mut self, part: &Value) -> R<Vec<String>> {
        let before = self.0.clone();
        for (k, v) in object(part, "the layout")? {
            match k.as_str() {
                "profiles" => {
                    for p in v.as_array().ok_or("profiles is a list")? {
                        self.apply_profile(object(p, "a profile")?)?;
                    }
                }
                "layers" => {
                    for (name, l) in object(v, "layers")? {
                        let shared = section(&mut self.0, "layers")?;
                        // A library layer starts as it is in the library.
                        if let (false, Some(l)) = (shared.contains_key(name), library::get().layers.get(name))
                        {
                            shared.insert(name.clone(), l.clone());
                        }
                        merge_into(shared, name, l, name)?;
                    }
                }
                "settings" => merge(section(&mut self.0, k)?, object(v, k)?, k)?,
                _ => {
                    self.0.as_object_mut().ok_or("the layout is not an object")?.insert(k.clone(), v.clone());
                }
            }
        }
        let mut changes = vec![];
        differ("", &before, &self.0, &mut changes);
        Ok(changes)
    }

    fn apply_profile(&mut self, part: &Object) -> R<()> {
        let name = part.get("name").and_then(Value::as_str).ok_or("a profile needs a name")?;
        let there =
            |d: &Document| d.0["profiles"].as_array().is_some_and(|l| l.iter().any(|p| is_named(p, name)));
        if !there(self) {
            let new = Value::Object(Object::from_iter([("name".to_string(), name.into())]));
            self.0["profiles"].as_array_mut().ok_or("the layout has no profiles")?.push(new);
        }
        for (k, v) in part.iter().filter(|(k, _)| *k != "name") {
            match (k.as_str(), v) {
                (_, Value::Null) => self.set(name, k, None)?,
                // An app has one profile, so it leaves the one it had.
                ("apps", _) => {
                    for app in strings(v).ok_or(format!("{name}: apps is a list of names"))? {
                        let has = self.profile(name)?.get("apps").and_then(strings).unwrap_or_default();
                        if !has.iter().any(|a| a.eq_ignore_ascii_case(app)) {
                            self.assign(app, Some(name))?;
                        }
                    }
                }
                ("layers", Value::Array(layers)) => {
                    for l in layers {
                        self.apply_layer(name, l)?;
                    }
                }
                ("default", Value::Bool(true)) => {
                    for p in self.profiles()?.iter_mut().filter_map(Value::as_object_mut) {
                        p.shift_remove("default");
                    }
                    self.set(name, k, Some(true.into()))?;
                }
                _ => merge_into(self.profile(name)?, k, v, name)?,
            }
        }
        Ok(())
    }

    /// A shared layer by name, or one of the profile's own.
    fn apply_layer(&mut self, profile: &str, layer: &Value) -> R<()> {
        let name =
            layer.as_str().or(layer.get("name").and_then(Value::as_str)).ok_or("a layer needs a name")?;
        let list = self.profile(profile)?.get_mut("layers").and_then(Value::as_array_mut);
        match list.into_iter().flatten().find(|l| l.as_str() == Some(name) || is_named(l, name)) {
            None => self.add_layer(profile, layer.clone()),
            Some(own) if own.is_object() && layer.is_object() => {
                merge(own.as_object_mut().unwrap(), object(layer, name)?, name)
            }
            Some(there) => {
                *there = layer.clone();
                Ok(())
            }
        }
    }
}

fn object<'a>(v: &'a Value, what: &str) -> R<&'a Object> {
    v.as_object().ok_or(format!("{what} is not an object"))
}

fn strings(v: &Value) -> Option<Vec<&str>> {
    match v {
        Value::String(s) => Some(vec![s]),
        Value::Array(a) => a.iter().map(Value::as_str).collect(),
        _ => None,
    }
}

fn merge_into(o: &mut Object, key: &str, part: &Value, at: &str) -> R<()> {
    if part.is_object() && o.get(key).is_none_or(|v| !v.is_object()) {
        o.insert(key.into(), Value::Object(Map::new()));
    }
    match part {
        Value::Object(p) => {
            let into = o.get_mut(key).and_then(Value::as_object_mut).unwrap();
            if key == "map" {
                merge_map(into, p);
                Ok(())
            } else {
                merge(into, p, at)
            }
        }
        _ => {
            o.insert(key.into(), part.clone());
            Ok(())
        }
    }
}

/// Null takes a field out, here; in a map it means nothing happens.
fn merge(into: &mut Object, part: &Object, at: &str) -> R<()> {
    for (k, v) in part {
        if v.is_null() {
            into.shift_remove(k);
        } else {
            merge_into(into, k, v, at)?;
        }
    }
    Ok(())
}

/// A whole stick takes the place of the directions it had, as in the app.
fn merge_map(into: &mut Object, part: &Object) {
    for c in part.keys().filter_map(|k| Control::parse(k)) {
        for d in c.directions().into_iter().flatten() {
            into.shift_remove(d.name());
        }
    }
    for (k, v) in part {
        into.insert(k.clone(), v.clone());
    }
}

fn differ(at: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    if inline(a) == inline(b) {
        return;
    }
    let under = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at} / {k}") };
    let mut each = |k: &str, a: Option<&Value>, b: Option<&Value>| match (a, b) {
        (Some(a), Some(b)) => differ(&under(k), a, b, out),
        (None, Some(b)) => out.push(format!("{}: {} (new)", under(k), inline(b))),
        (Some(a), None) => out.push(format!("{}: gone (was {})", under(k), inline(a))),
        (None, None) => {}
    };
    let name = |v: &Value| v.get("name").and_then(Value::as_str).map(String::from);
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                each(k, x.get(k), y.get(k));
            }
        }
        (Value::Array(x), Value::Array(y)) if x.iter().chain(y).all(|v| name(v).is_some()) => {
            let find = |l: &'_ Vec<Value>, n: &str| l.iter().position(|v| is_named(v, n));
            for v in x.iter().chain(y.iter().filter(|v| find(x, &name(v).unwrap()).is_none())) {
                let n = name(v).unwrap();
                each(&n, find(x, &n).map(|i| &x[i]), find(y, &n).map(|i| &y[i]));
            }
        }
        _ => out.push(format!("{at}: {} (was {})", inline(b), inline(a))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Platform;
    use serde_json::json;

    const START: &str = include_str!("../../../layouts/default.json");

    /// Applies it twice: the second time must change nothing.
    fn apply(d: &mut Document, part: Value) -> Vec<String> {
        let changes = d.apply(&part).unwrap();
        for p in Platform::ALL {
            d.checked(p).unwrap();
        }
        // As read back from the file.
        let mut again = Document::parse(&crate::edit::pretty(&d.0)).unwrap();
        assert_eq!(again.apply(&part), Ok(vec![]), "twice");
        changes
    }

    #[test]
    fn changes_only_what_it_names() {
        let mut d = Document::parse(START).unwrap();
        let name = d.0["profiles"][0]["name"].as_str().unwrap().to_string();
        let menu = d.0["profiles"][0]["map"]["Menu"].clone();
        let c = apply(
            &mut d,
            json!({ "settings": { "pointerSpeed": 1300.0 },
                    "profiles": [{ "name": name, "map": { "X": "Mod+C", "B": null } }] }),
        );
        assert_eq!(c.len(), 3, "{c:?}");
        assert!(c.iter().any(|l| l.starts_with(&format!("profiles / {name} / map / X: \"Mod+C\" (was "))));
        assert_eq!(d.0["profiles"][0]["map"]["Menu"], menu);
        assert!(d.0["profiles"][0]["map"]["B"].is_null());
    }

    #[test]
    fn adds_profiles_and_layers() {
        let mut d = Document::parse(START).unwrap();
        let part = json!({
            "layers": { "Editing": { "map": { "X": "Mod+X" } }, "Mine": { "hold": "R5", "map": { "A": "F1" } } },
            "profiles": [
                { "name": "Browser", "apps": ["com.apple.Safari", "firefox.exe"], "map": { "X": "Mod+W" },
                  "layers": ["Editing", "Mine", { "name": "Own", "hold": "L5", "map": { "A": "F2" } }] },
                { "name": "Other", "apps": "any app", "gamepad": true, "clickToMove": { "walk": "LeftStick", "with": "LeftClick" } }
            ]
        });
        apply(&mut d, part);
        assert_eq!(d.0["layers"]["Editing"]["map"]["X"], "Mod+X");
        assert_eq!(d.0["layers"]["Editing"]["map"]["Y"], "Mod+V", "the rest of the layer stays");
        let owners = |d: &Document, app: &str| {
            let l = d.0["profiles"].as_array().unwrap().clone();
            l.iter().filter(|p| inline(p).contains(app)).map(|p| p["name"].clone()).collect::<Vec<_>>()
        };
        assert_eq!(owners(&d, "any app"), ["Other"], "taken from the one that had it");
        // One more app, and one more key on the profile's own layer.
        apply(
            &mut d,
            json!({ "profiles": [{ "name": "browser", "apps": ["chrome.exe"], "layers": [{ "name": "Own", "map": { "B": "F3" } }] }] }),
        );
        assert_eq!(owners(&d, "firefox.exe"), owners(&d, "chrome.exe"));
        assert!(owners(&d, "F3") == ["Browser"] && owners(&d, "F2") == ["Browser"]);
        // Null takes a field out.
        apply(&mut d, json!({ "profiles": [{ "name": "Other", "clickToMove": null }] }));
        assert!(!inline(&d.0).contains("clickToMove"));
    }

    #[test]
    fn a_whole_stick_replaces_its_directions() {
        let mut d = Document::parse(START).unwrap();
        let on = |m: Value| json!({ "profiles": [{ "name": "New", "map": m }] });
        apply(&mut d, on(json!({ "LeftStick.Up": "W", "A": "Enter" })));
        apply(&mut d, on(json!({ "LeftStick": "Scroll" })));
        let new = d.0["profiles"].as_array().unwrap().last().unwrap();
        assert_eq!(new["map"], json!({ "A": "Enter", "LeftStick": "Scroll" }));
    }

    #[test]
    fn one_default() {
        let mut d = Document::parse(START).unwrap();
        apply(&mut d, json!({ "profiles": [{ "name": "New", "default": true }] }));
        let l = d.0["profiles"].as_array().unwrap();
        assert_eq!(l.iter().filter(|p| p["default"] == true).count(), 1);
    }

    #[test]
    fn mistakes_are_named() {
        let mut d = Document::parse(START).unwrap();
        assert!(d.apply(&json!([])).is_err());
        assert!(d.apply(&json!({ "profiles": [{ "map": {} }] })).is_err());
        d.apply(&json!({ "profiles": [{ "name": "X", "map": { "Nope": "A" } }] })).unwrap();
        assert!(d.checked(Platform::Mac).unwrap_err().contains("Nope"));
    }
}
