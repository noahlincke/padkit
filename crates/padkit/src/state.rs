//! What the agent tells the app, one JSON line each time something changed
//! (`padkit watch`).

use padkit_core::{AppInfo, Control, InputFrame};
use serde_json::{json, Value};

/// An app that was in front, for the app's "recent" list. Kept in memory only.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub name: String,
    /// How a layout would name it.
    pub id: String,
    pub game: bool,
    pub info: AppInfo,
}

impl Seen {
    pub fn new(info: &AppInfo) -> Option<Seen> {
        let id = info.portable_name()?;
        let name =
            id.strip_prefix("steam:").map(String::from).or(info.name.clone()).unwrap_or_else(|| id.clone());
        Some(Seen {
            name: name.trim_end_matches(".exe").into(),
            id,
            game: info.is_game(),
            info: info.clone(),
        })
    }

    pub fn json(&self) -> Value {
        let i = &self.info;
        json!({
            "name": self.name, "id": self.id, "game": self.game, "bundleId": i.bundle_id, "bundlePath": i.bundle_path,
            "exe": i.executable_path, "windowsPath": i.windows_path, "category": i.category,
        })
    }

    pub fn parse(v: &Value) -> Option<Seen> {
        let t = |k: &str| v.get(k).and_then(Value::as_str).map(String::from);
        Some(Seen {
            name: t("name")?,
            id: t("id")?,
            game: v.get("game").and_then(Value::as_bool).unwrap_or(false),
            info: AppInfo {
                bundle_id: t("bundleId"),
                bundle_path: t("bundlePath"),
                executable_path: t("exe"),
                windows_path: t("windowsPath"),
                name: t("name"),
                category: t("category"),
            },
        })
    }
}

/// The controller right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub pressed: Vec<Control>,
    pub sticks: [f64; 4],
    pub triggers: [f64; 2],
    pub touches: [Option<(f64, f64)>; 2],
    pub layers: Vec<String>,
}

impl Live {
    pub fn new(f: &InputFrame, pressed: padkit_core::Controls, layers: Vec<String>) -> Live {
        let r = |v: f64| (v * 100.0).round() / 100.0;
        Live {
            pressed: pressed.iter().collect(),
            sticks: f.sticks.map(r),
            triggers: f.triggers.map(r),
            touches: f.touches.map(|t| t.map(|t| (r(t.x), r(t.y)))),
            layers,
        }
    }

    pub fn json(&self) -> Value {
        json!({
            "pressed": self.pressed.iter().map(|c| c.name()).collect::<Vec<_>>(),
            "sticks": self.sticks, "triggers": self.triggers,
            "touches": self.touches.map(|t| t.map(|(x, y)| [x, y])), "layers": self.layers,
        })
    }

    pub fn parse(v: &Value) -> Live {
        let nums = |k: &str| -> Vec<f64> {
            v.get(k)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|x| x.as_f64().unwrap_or(0.0))
                .collect()
        };
        let names =
            |k: &str| v.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        let touch = |i: usize| {
            let t = v.get("touches")?.get(i)?.as_array()?;
            Some((t.first()?.as_f64()?, t.get(1)?.as_f64()?))
        };
        Live {
            pressed: names("pressed").filter_map(Control::parse).collect(),
            sticks: nums("sticks").try_into().unwrap_or_default(),
            triggers: nums("triggers").try_into().unwrap_or_default(),
            touches: [touch(0), touch(1)],
            layers: names("layers").map(String::from).collect(),
        }
    }
}

/// Everything that changes seldom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub layout: String,
    pub layout_error: Option<String>,
    /// Name, USB vendor and product ids, and how it is connected.
    pub controller: Option<(String, u16, u16, String)>,
    pub profile: String,
    pub why: String,
    pub pinned: bool,
    pub suggested: bool,
    pub sealed: bool,
    /// What the user still has to do, in words.
    pub needs: Vec<String>,
    pub warnings: Vec<String>,
    pub recent: Vec<Seen>,
}

impl Summary {
    pub fn json(&self) -> Value {
        json!({
            "layout": self.layout, "layoutError": self.layout_error,
            "controller": self.controller.as_ref().map(|(n, v, p, c)| json!({"name": n, "vendor": v, "product": p, "link": c})),
            "profile": self.profile, "why": self.why, "pinned": self.pinned, "suggested": self.suggested, "sealed": self.sealed,
            "needs": self.needs, "warnings": self.warnings, "recent": self.recent.iter().map(Seen::json).collect::<Vec<_>>(),
        })
    }

    pub fn parse(v: &Value) -> Summary {
        let t = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let list = |k: &str| v.get(k).and_then(Value::as_array).into_iter().flatten();
        let id = |c: &Value, k: &str| c.get(k).and_then(Value::as_u64).unwrap_or(0) as u16;
        Summary {
            layout: t(v, "layout"),
            layout_error: v.get("layoutError").and_then(Value::as_str).map(String::from),
            controller: v
                .get("controller")
                .filter(|c| c.is_object())
                .map(|c| (t(c, "name"), id(c, "vendor"), id(c, "product"), t(c, "link"))),
            profile: t(v, "profile"),
            why: t(v, "why"),
            pinned: b("pinned"),
            suggested: b("suggested"),
            sealed: b("sealed"),
            needs: list("needs").filter_map(Value::as_str).map(String::from).collect(),
            warnings: list("warnings").filter_map(Value::as_str).map(String::from).collect(),
            recent: list("recent").filter_map(Seen::parse).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_reads_what_the_agent_writes() {
        let app = AppInfo {
            windows_path: Some(r"C:\Steam\steamapps\common\Hades\x64\Hades.exe".into()),
            name: Some("Hades.exe".into()),
            ..Default::default()
        };
        let seen =
            Seen { info: AppInfo { name: Some("Hades".into()), ..app.clone() }, ..Seen::new(&app).unwrap() };
        assert_eq!((seen.name.as_str(), seen.id.as_str(), seen.game), ("Hades", "steam:Hades", true));
        let s = Summary {
            layout: "/x".into(),
            layout_error: Some("bad".into()),
            controller: Some(("Pad".into(), 0x28de, 0x1303, "wireless".into())),
            profile: "Gamepad".into(),
            why: "w".into(),
            pinned: true,
            suggested: true,
            sealed: true,
            needs: vec!["a".into()],
            warnings: vec!["b".into()],
            recent: vec![seen],
        };
        assert_eq!(Summary::parse(&serde_json::from_str(&s.json().to_string()).unwrap()), s);
        let l = Live {
            pressed: vec![Control::A, Control::LUp],
            sticks: [0.5, -1.0, 0.0, 0.25],
            triggers: [0.0, 1.0],
            touches: [None, Some((0.5, 0.25))],
            layers: vec!["System".into()],
        };
        assert_eq!(Live::parse(&serde_json::from_str(&l.json().to_string()).unwrap()), l);
    }
}
