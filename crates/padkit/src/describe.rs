//! `padkit show`: a profile's rows, layers and ring, as the layout names them.

use padkit_core::layout::{Layer, Layout, Mode, Profile, Row};

fn rows(out: &mut Vec<String>, rows: &[Row], indent: &str) {
    let w = rows.iter().map(|r| r.target.len()).max().unwrap_or(0);
    for r in rows {
        out.push(format!("{indent}{:<w$}  <- {}", r.target, r.inputs.join(" | ")));
    }
}

fn layer_head(l: &Layer) -> String {
    let how: Vec<String> = l
        .activators
        .iter()
        .map(|a| {
            let mut s = format!("{} {}", if a.mode == Mode::Hold { "hold" } else { "toggle" }, a.input);
            if let Some(h) = &a.host {
                s += &format!(" (in {h})");
            }
            s
        })
        .collect();
    format!("layer {} [{}]{}", l.name, how.join(", "), if l.inherit_unmapped { ", inherits" } else { "" })
}

pub fn profile(p: &Profile, layout: &Layout) -> String {
    let mut out = vec![format!(
        "profile {}{}{}",
        p.name,
        if p.is_default { " (default)" } else { "" },
        if p.mac_only { " (Mac only)" } else { "" }
    )];
    for g in &p.games {
        out.push(format!("  game: {g}"));
    }
    for a in &p.mac_apps {
        out.push(format!("  mac app: {a}"));
    }
    if let Some(r) = &p.ring {
        out.push(format!(
            "  ring: move {} {} {}, radius {}; aim {} {}..{}; center {},{}{}",
            r.move_stick.as_deref().unwrap_or("-"),
            r.move_key.as_deref().unwrap_or("(no key)"),
            if r.move_repeat_ms > 0.0 { format!("every {} ms", r.move_repeat_ms) } else { "held".into() },
            r.move_radius,
            r.aim_stick.as_deref().unwrap_or("-"),
            r.aim_min,
            r.aim_max,
            r.center_x,
            r.center_y,
            if r.hold_off_keys.is_empty() { String::new() } else { format!("; hold-off {} ms after {}", r.hold_off_ms, r.hold_off_keys.join(" ")) }
        ));
    }
    out.push("  keys and mouse:".into());
    rows(&mut out, &p.kbm_show, "    ");
    if !p.pad.is_empty() {
        out.push("  virtual pad:".into());
        rows(&mut out, &p.pad, "    ");
    }
    for l in &p.layers {
        out.push(format!("  {}", layer_head(l)));
        if l.has_kbm {
            rows(&mut out, &l.kbm_show, "    ");
        }
        match &l.pad {
            Some(pr) if !pr.is_empty() => {
                out.push("    virtual pad:".into());
                rows(&mut out, pr, "      ");
            }
            Some(_) => out.push("    virtual pad: silent".into()),
            None => {}
        }
    }
    for n in layout.notes.iter().filter(|n| n.starts_with(&format!("{}:", p.name))) {
        out.push(format!("  note: {n}"));
    }
    out.join("\n")
}
