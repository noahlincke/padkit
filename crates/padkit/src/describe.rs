//! `padkit show`: a profile as text.

use padkit_core::layout::{Layer, Map, Profile};

fn map(out: &mut Vec<String>, m: &Map, indent: &str) {
    let w = m.entries.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
    for (k, v) in &m.entries {
        out.push(format!("{indent}{k:<w$}  {}", if v.is_empty() { "nothing".into() } else { v.join(", ") }));
    }
}

/// "hold Guide", "RB or LB in System".
pub fn how(l: &Layer) -> String {
    let list = |v: &[padkit_core::Control]| v.iter().map(|c| c.name()).collect::<Vec<_>>().join(" or ");
    let mut s = if l.hold.is_empty() {
        format!("press {}", list(&l.toggle))
    } else {
        format!("hold {}", list(&l.hold))
    };
    if let Some(h) = &l.within {
        s += &format!(" in {h}");
    }
    s
}

pub fn profile(p: &Profile) -> String {
    let mut out = vec![format!(
        "{}{}{}",
        p.name,
        if p.is_default { " (default)" } else { "" },
        if p.suggested { " (from padkit's game library)" } else { "" }
    )];
    if !p.note.is_empty() {
        out.push(format!("  {}", p.note));
    }
    for a in &p.apps {
        out.push(format!("  app: {a}"));
    }
    if let Some(r) = &p.click_to_move {
        let name = |c: Option<padkit_core::Control>| c.map_or("no stick", |c| c.name());
        out.push(format!(
            "  click to move: {} walks with {}{}, {} aims",
            name(r.walk),
            r.with.map_or("nothing", |a| a.name()),
            if r.repeat_ms > 0.0 { format!(" every {} ms", r.repeat_ms) } else { " held".into() },
            name(r.aim),
        ));
    }
    if p.gamepad {
        out.push("  an Xbox pad, except:".into());
    }
    map(&mut out, &p.map, "    ");
    for l in &p.layers {
        out.push(format!(
            "  {} ({}){}",
            l.name,
            how(l),
            if l.exclusive { ", nothing else works meanwhile" } else { "" }
        ));
        map(&mut out, &l.map, "    ");
    }
    out.join("\n")
}
