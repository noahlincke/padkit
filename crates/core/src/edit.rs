//! Changes a layout file the way a careful person would: only the part that
//! changed, keeping notes, order and anything per platform. The app edits
//! through this; the agent sees the saved file and reloads.

use crate::action::{Platform, DIRECTION_SETS};
use crate::control::Control;
use crate::layout::Layout;
use crate::library;
use crate::matcher::{ANY_APP, ANY_GAME};
use serde_json::{Map, Value};

/// Which map of a profile: the base, or the layer of that name.
pub type On<'a> = Option<&'a str>;

#[derive(Clone, Debug, PartialEq)]
pub struct Document(pub Value);

type R<T> = Result<T, String>;

impl Document {
    pub fn parse(text: &str) -> R<Document> {
        serde_json::from_str(text).map(Document).map_err(|e| format!("not JSON: {e}"))
    }

    /// The document as text, or why it no longer is a layout.
    pub fn checked(&self, p: crate::Platform) -> R<(Layout, String)> {
        Layout::from_value(&self.0, p).map(|l| (l, pretty(&self.0))).map_err(|e| e.0)
    }

    pub(crate) fn profiles(&mut self) -> R<&mut Vec<Value>> {
        self.0.get_mut("profiles").and_then(Value::as_array_mut).ok_or("the layout has no profiles".into())
    }

    pub(crate) fn profile(&mut self, name: &str) -> R<&mut Map<String, Value>> {
        self.profiles()?
            .iter_mut()
            .find(|p| is_named(p, name))
            .and_then(Value::as_object_mut)
            .ok_or(format!("no profile is called {name}"))
    }

    /// A layer the profile uses: its own, or the shared one, which other
    /// profiles may use too. A library layer is copied into the layout first.
    fn layer(&mut self, profile: &str, name: &str) -> R<&mut Map<String, Value>> {
        let own = self
            .profile(profile)?
            .get("layers")
            .and_then(Value::as_array)
            .is_some_and(|l| l.iter().any(|l| l.is_object() && is_named(l, name)));
        if own {
            let list = self.profile(profile)?.get_mut("layers").and_then(Value::as_array_mut);
            return list
                .into_iter()
                .flatten()
                .find(|l| l.is_object() && is_named(l, name))
                .and_then(Value::as_object_mut)
                .ok_or("no such layer".into());
        }
        self.copy_library_layer(name)?;
        section(&mut self.0, "layers")?
            .get_mut(name)
            .and_then(Value::as_object_mut)
            .ok_or(format!("no layer is called {name}"))
    }

    fn copy_library_layer(&mut self, name: &str) -> R<()> {
        let layers = section(&mut self.0, "layers")?;
        if !layers.contains_key(name) {
            let l = library::get().layers.get(name).ok_or(format!("no layer is called {name}"))?;
            layers.insert(name.into(), l.clone());
        }
        Ok(())
    }

    /// How many profiles use a shared layer (0 if the profile has its own).
    pub fn sharing(&self, profile: &str, layer: &str) -> usize {
        let list: Vec<&Value> =
            self.0.get("profiles").and_then(Value::as_array).into_iter().flatten().collect();
        let uses = |p: &Value| {
            p.get("layers")
                .and_then(Value::as_array)
                .is_some_and(|l| l.iter().any(|l| l.as_str() == Some(layer)))
        };
        if !list.iter().any(|p| is_named(p, profile) && uses(p)) {
            return 0;
        }
        list.into_iter().filter(|p| uses(p)).count()
    }

    /// Sets or clears a field of a layer ("hold", "note").
    pub fn set_layer(&mut self, profile: &str, layer: &str, field: &str, value: Option<Value>) -> R<()> {
        let l = self.layer(profile, layer)?;
        match value {
            Some(v) if l.contains_key(field) => {
                l.insert(field.into(), v);
            }
            Some(v) => insert_before(l, "map", field, v),
            None => {
                l.shift_remove(field);
            }
        }
        Ok(())
    }

    /// Gives a profile a layer: a shared one by name, or a new one of its own.
    pub fn add_layer(&mut self, profile: &str, layer: Value) -> R<()> {
        if let Some(name) = layer.as_str() {
            self.copy_library_layer(name)?;
        }
        let name = layer
            .as_str()
            .or(layer.get("name").and_then(Value::as_str))
            .unwrap_or_default()
            .trim()
            .to_string();
        if name.is_empty() {
            return Err("a layer needs a name".into());
        }
        let p = self.profile(profile)?;
        let list = p
            .entry("layers")
            .or_insert_with(|| Value::Array(vec![]))
            .as_array_mut()
            .ok_or("layers is not a list")?;
        if list.iter().any(|l| l.as_str().map_or(is_named(l, &name), |n| n == name)) {
            return Err(format!("{profile} already has a layer called {name}"));
        }
        list.push(layer);
        Ok(())
    }

    pub fn remove_layer(&mut self, profile: &str, layer: &str) -> R<()> {
        let p = self.profile(profile)?;
        if let Some(list) = p.get_mut("layers").and_then(Value::as_array_mut) {
            list.retain(|l| !l.as_str().map_or(is_named(l, layer), |n| n == layer));
        }
        Ok(())
    }

    /// Turns a shared layer into this profile's own copy, so that changing it
    /// changes nothing elsewhere.
    pub fn own_layer(&mut self, profile: &str, layer: &str) -> R<()> {
        let mut copy = Map::new();
        copy.insert("name".into(), layer.into());
        copy.extend(self.layer(profile, layer)?.clone());
        let list = self.profile(profile)?.get_mut("layers").and_then(Value::as_array_mut);
        if let Some(l) = list.into_iter().flatten().find(|l| l.as_str() == Some(layer)) {
            *l = Value::Object(copy);
        }
        Ok(())
    }

    /// Sets what a key ("A", "Guide.Tap", "LeftStick") does; None takes the
    /// entry out, so it does what it would without one. A whole stick's entry
    /// replaces its directions'.
    pub fn bind(&mut self, profile: &str, on: On, key: &str, outputs: Option<&[String]>) -> R<()> {
        let target = match on {
            None => self.profile(profile)?,
            Some(l) => self.layer(profile, l)?,
        };
        let map = target
            .entry("map")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or("map is not an object")?;
        let Some(outputs) = outputs else {
            map.shift_remove(key);
            return Ok(());
        };
        if let Some(c) = Control::parse(key) {
            if c.is_whole() {
                for d in c.directions().into_iter().flatten() {
                    map.shift_remove(d.name());
                }
            } else if c.is_stick_direction() {
                // One key of WASD can differ; a stick that points can't press.
                let whole = c.whole().unwrap().name();
                if !map
                    .get(whole)
                    .and_then(Value::as_str)
                    .is_some_and(|w| DIRECTION_SETS.iter().any(|s| s.0 == w))
                {
                    map.shift_remove(whole);
                }
            }
        }
        let value = match outputs {
            [] => Value::Null,
            [one] => one.clone().into(),
            many => many.to_vec().into(),
        };
        match map.get_mut(key) {
            // Other systems keep theirs.
            Some(Value::Object(each)) => {
                each.insert(Platform::current().key().into(), value);
            }
            _ => {
                map.insert(key.into(), value);
            }
        }
        Ok(())
    }

    /// Sets or clears a field of a profile.
    pub fn set(&mut self, profile: &str, field: &str, value: Option<Value>) -> R<()> {
        let p = self.profile(profile)?;
        match value {
            Some(v) => {
                p.insert(field.into(), v);
            }
            None => {
                p.shift_remove(field);
            }
        }
        Ok(())
    }

    pub fn setting(&mut self, key: &str, value: Value) -> R<()> {
        section(&mut self.0, "settings")?.insert(key.into(), value);
        Ok(())
    }

    /// Gives an app to a profile, taking it from any other. None: nobody's.
    pub fn assign(&mut self, app: &str, profile: Option<&str>) -> R<()> {
        for p in self.profiles()? {
            let Some(o) = p.as_object_mut() else { continue };
            let Some(v) = o.get_mut("apps") else { continue };
            if v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(app)) {
                o.shift_remove("apps");
            } else if let Some(a) = v.as_array_mut() {
                a.retain(|x| !x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(app)));
                if a.is_empty() {
                    o.shift_remove("apps");
                }
            }
        }
        if let Some(name) = profile {
            let p = self.profile(name)?;
            let mut apps = match p.get("apps") {
                Some(Value::String(s)) => vec![Value::String(s.clone())],
                Some(Value::Array(a)) => a.clone(),
                _ => vec![],
            };
            apps.push(app.into());
            if p.contains_key("apps") {
                p.insert("apps".into(), Value::Array(apps));
            } else {
                insert_after(p, &["name", "note", "default", "on"], "apps", Value::Array(apps));
            }
        }
        Ok(())
    }

    fn free_name(&self, want: &str) -> String {
        let taken = |n: &str| {
            self.0.get("profiles").and_then(Value::as_array).into_iter().flatten().any(|p| is_named(p, n))
        };
        if !taken(want) {
            return want.into();
        }
        (2..).map(|i| format!("{want} {i}")).find(|n| !taken(n)).unwrap()
    }

    /// Adds a profile (a library one, say) and returns the name it got. The
    /// shared layers it names come along, so the file says everything.
    pub fn add(&mut self, mut spec: Value) -> R<String> {
        let want = spec.get("name").and_then(Value::as_str).unwrap_or("New profile").to_string();
        let name = self.free_name(&want);
        let o = spec.as_object_mut().ok_or("a profile is an object")?;
        o.insert("name".into(), name.clone().into());
        o.shift_remove("default");
        let named: Vec<String> = o
            .get("layers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str().map(String::from))
            .collect();
        for l in named {
            self.copy_library_layer(&l)?;
        }
        self.profiles()?.push(spec);
        Ok(name)
    }

    /// A copy of a profile, without its apps.
    pub fn duplicate(&mut self, profile: &str) -> R<String> {
        let mut copy = self.profile(profile)?.clone();
        copy.shift_remove("apps");
        copy.insert("name".into(), format!("{profile} copy").into());
        self.add(Value::Object(copy))
    }

    pub fn rename(&mut self, profile: &str, to: &str) -> R<()> {
        let to = to.trim();
        if to.is_empty() {
            return Err("a profile needs a name".into());
        }
        if !to.eq_ignore_ascii_case(profile) && self.profile(to).is_ok() {
            return Err(format!("another profile is called {to}"));
        }
        self.profile(profile)?.insert("name".into(), to.into());
        Ok(())
    }

    pub fn delete(&mut self, profile: &str) -> R<()> {
        if self.profile(profile)?.get("default").and_then(Value::as_bool) == Some(true) {
            return Err(format!("{profile} is the default, for everything no other profile names"));
        }
        self.profiles()?.retain(|p| !is_named(p, profile));
        Ok(())
    }
}

/// Whether an app name is one of the two that stand for many apps.
pub fn is_wildcard(app: &str) -> bool {
    app == ANY_GAME || app == ANY_APP
}

pub(crate) fn is_named(v: &Value, name: &str) -> bool {
    v.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(name))
}

pub(crate) fn section<'a>(root: &'a mut Value, name: &str) -> R<&'a mut Map<String, Value>> {
    let o = root.as_object_mut().ok_or("the layout is not an object")?;
    if !o.contains_key(name) {
        insert_before(o, "profiles", name, Value::Object(Map::new()));
    }
    o.get_mut(name).and_then(Value::as_object_mut).ok_or(format!("{name} is not an object"))
}

fn insert_before(o: &mut Map<String, Value>, before: &str, key: &str, v: Value) {
    let at = o.keys().position(|k| k == before).unwrap_or(o.len());
    o.shift_insert(at, key.into(), v);
}

fn insert_after(o: &mut Map<String, Value>, after: &[&str], key: &str, v: Value) {
    let at = o.keys().rposition(|k| after.contains(&k.as_str())).map_or(0, |i| i + 1);
    o.shift_insert(at, key.into(), v);
}

/// JSON with anything short kept on one line, so a map reads as a table.
pub fn pretty(v: &Value) -> String {
    let mut s = String::new();
    write(&mut s, v, 0, 0);
    s.push('\n');
    s
}

pub(crate) fn inline(v: &Value) -> String {
    match v {
        Value::Object(o) if o.is_empty() => "{}".into(),
        Value::Object(o) => {
            let items: Vec<String> =
                o.iter().map(|(k, v)| format!("{}: {}", Value::from(k.as_str()), inline(v))).collect();
            format!("{{ {} }}", items.join(", "))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(inline).collect::<Vec<_>>().join(", ")),
        // 4.0 from a slider is 4 in a file people read.
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        v => v.to_string(),
    }
}

fn write(out: &mut String, v: &Value, depth: usize, before: usize) {
    const WIDTH: usize = 100;
    let one = inline(v);
    let nested = |v: &Value| v.is_object() || v.is_array();
    let deep = match v {
        Value::Object(o) => o.values().any(|x| x.as_object().is_some_and(|o| !o.is_empty())) || o.len() > 6,
        Value::Array(a) => a.iter().any(nested),
        _ => false,
    };
    let pad = "  ".repeat(depth + 1);
    if !nested(v) || (!deep && pad.len() + before + one.len() <= WIDTH) {
        out.push_str(&one);
        return;
    }
    let (open, close, items): (char, char, Vec<(String, &Value)>) = match v {
        Value::Object(o) => {
            ('{', '}', o.iter().map(|(k, v)| (format!("{}: ", Value::from(k.as_str())), v)).collect())
        }
        Value::Array(a) => ('[', ']', a.iter().map(|v| (String::new(), v)).collect()),
        _ => unreachable!("scalars are inline"),
    };
    out.push(open);
    let last = items.len().saturating_sub(1);
    for (i, (key, v)) in items.into_iter().enumerate() {
        out.push('\n');
        out.push_str(&pad);
        out.push_str(&key);
        write(out, v, depth + 1, key.len());
        if i < last {
            out.push(',');
        }
    }
    out.push('\n');
    out.push_str(&"  ".repeat(depth));
    out.push(close);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Origin;
    use crate::Platform::Mac;

    const DOC: &str = r#"{
      "layers": { "Extra": { "hold": "L4", "note": "kept", "map": { "A": "1" } } },
      "profiles": [
        { "name": "Desktop", "default": true, "note": "mine", "map": { "A": {"mac": "Cmd+C", "other": "Ctrl+C"} }, "layers": ["Extra"] },
        { "name": "Game", "apps": ["a.exe", "b.exe"], "gamepad": true, "layers": ["Extra"] }
      ]
    }"#;

    fn doc() -> Document {
        Document::parse(DOC).unwrap()
    }
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn binding_changes_one_entry() {
        let mut d = doc();
        d.bind("Desktop", None, "B", Some(&s(&["Esc"]))).unwrap();
        d.bind("Desktop", Some("Extra"), "X", Some(&s(&["Mod+X", "Shift"]))).unwrap();
        let (l, text) = d.checked(Mac).unwrap();
        assert!(
            text.contains(r#""note": "mine""#) && text.contains(r#"{ "mac": "Cmd+C", "other": "Ctrl+C" }"#),
            "{text}"
        );
        let p = l.profile("Desktop").unwrap();
        assert_eq!(p.shown(None, "B"), (s(&["Esc"]), Origin::Here));
        assert_eq!(p.shown(Some(0), "X"), (s(&["Mod+X", "Shift"]), Origin::Here));
        assert_eq!(p.shown(Some(0), "B"), (s(&["Esc"]), Origin::Below(None)));
        assert_eq!(d.sharing("Desktop", "Extra"), 2);
        d.bind("Desktop", None, "B", None).unwrap();
        assert_eq!(d.checked(Mac).unwrap().0.profile("Desktop").unwrap().shown(None, "B").1, Origin::Nothing);
    }

    #[test]
    fn each_system_keeps_its_own() {
        let mut d = doc();
        d.bind("Desktop", None, "A", Some(&s(&["F5"]))).unwrap();
        let a = |p| d.checked(p).unwrap().0.profile("Desktop").unwrap().shown(None, "A").0;
        for p in Platform::ALL {
            let old = if p == Mac { "Cmd+C" } else { "Ctrl+C" };
            assert_eq!(a(p), s(&[if p == Platform::current() { "F5" } else { old }]));
        }
    }

    #[test]
    fn layers_come_and_go() {
        let mut d = doc();
        d.add_layer("Desktop", "Numbers".into()).unwrap();
        assert!(d.add_layer("Desktop", "Numbers".into()).is_err());
        d.add_layer("Desktop", serde_json::json!({"name": "Mine", "hold": "R4", "map": {}})).unwrap();
        d.own_layer("Desktop", "Extra").unwrap();
        d.bind("Desktop", Some("Extra"), "A", Some(&s(&["9"]))).unwrap();
        d.set_layer("Desktop", "Extra", "hold", Some("L5".into())).unwrap();
        let (l, text) = d.checked(Mac).unwrap();
        let names = |p: &str| l.profile(p).unwrap().layers.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("Desktop"), ["Extra", "Numbers", "Mine"], "{text}");
        assert_eq!(l.profile("Desktop").unwrap().shown(Some(0), "A").0, s(&["9"]));
        assert_eq!(
            l.profile("Game").unwrap().shown(Some(0), "A").0,
            s(&["1"]),
            "the shared one is as it was"
        );
        d.remove_layer("Desktop", "Extra").unwrap();
        d.remove_layer("Desktop", "Numbers").unwrap();
        assert_eq!(d.checked(Mac).unwrap().0.profile("Desktop").unwrap().layers.len(), 1);
    }

    #[test]
    fn sticks_are_whole_or_not() {
        let mut d = doc();
        d.bind("Game", None, "LeftStick", Some(&s(&["WASD"]))).unwrap();
        d.bind("Game", None, "LeftStick.Up", Some(&s(&["Q"]))).unwrap();
        let p = d.checked(Mac).unwrap().0.profile("Game").unwrap().clone();
        assert_eq!(p.shown(None, "LeftStick.Up").0, s(&["Q"]));
        assert_eq!(p.shown(None, "LeftStick.Down").0, s(&["S"]));
        d.bind("Game", None, "LeftStick", Some(&s(&["Scroll"]))).unwrap();
        d.bind("Game", None, "LeftStick.Up", Some(&s(&["Q"]))).unwrap();
        let p = d.checked(Mac).unwrap().0.profile("Game").unwrap().clone();
        assert_eq!(p.shown(None, "LeftStick.Down").0, s(&[]), "a stick that scrolled doesn't press");
        d.bind("Game", None, "LeftStick", Some(&s(&["WASD"]))).unwrap();
        let p = d.checked(Mac).unwrap().0.profile("Game").unwrap().clone();
        assert_eq!(p.shown(None, "LeftStick.Up").0, s(&["W"]));
        assert_eq!(p.shown(None, "RightStick"), (s(&["Xbox.RightStick"]), Origin::Gamepad));
    }

    #[test]
    fn apps_belong_to_one_profile() {
        let mut d = doc();
        d.assign("a.exe", Some("Desktop")).unwrap();
        let l = d.checked(Mac).unwrap().0;
        assert_eq!(l.profile("Desktop").unwrap().apps, ["a.exe"]);
        assert_eq!(l.profile("Game").unwrap().apps, ["b.exe"]);
        d.assign("B.EXE", None).unwrap();
        assert!(d.checked(Mac).unwrap().0.profile("Game").unwrap().apps.is_empty());
    }

    #[test]
    fn profiles_come_and_go() {
        let mut d = doc();
        assert_eq!(d.duplicate("Game").unwrap(), "Game copy");
        assert!(d.rename("Game copy", "desktop").is_err());
        d.rename("Game copy", "Other").unwrap();
        assert!(d.delete("Desktop").is_err());
        d.delete("Game").unwrap();
        let l = d.checked(Mac).unwrap().0;
        assert_eq!(l.profiles.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Desktop", "Other"]);
    }

    #[test]
    fn every_library_game_can_be_added() {
        let mut d = doc();
        for g in &library::get().games {
            d.add(g.profile_spec()).unwrap();
        }
        let (_, text) = d.checked(Mac).unwrap();
        assert_eq!(Document::parse(&text).unwrap(), d, "pretty printing keeps everything");
    }
}
