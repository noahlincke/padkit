//! What the app knows: the layout it edits, what the agent says is going on,
//! and the games on this computer.

use crate::games::Installed;
use crate::state::{Live, Summary};
use padkit_core::edit::Document;
use padkit_core::{Layout, Platform};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// What arrives from other threads.
#[derive(Default)]
pub struct Shared {
    /// None while no agent answers.
    pub agent: Option<(Summary, Live)>,
    pub installed: Option<Vec<Installed>>,
}

pub struct Store {
    pub path: PathBuf,
    pub doc: Document,
    pub layout: Layout,
    /// Why the file as it is now can't be used.
    pub broken: Option<String>,
    pub shared: Arc<Mutex<Shared>>,
    undo: Vec<Document>,
    stamp: Option<SystemTime>,
    looked: Instant,
    /// Something to tell the user, and until when.
    pub toast: Option<(String, Instant)>,
}

fn stamp(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok()?.modified().ok()
}

impl Store {
    pub fn open(path: PathBuf) -> Store {
        let doc = Document::parse(crate::STARTING_LAYOUT).expect("tested");
        let layout = doc.checked(Platform::current()).expect("tested").0;
        let mut s = Store {
            path,
            doc,
            layout,
            broken: None,
            shared: Default::default(),
            undo: vec![],
            stamp: None,
            looked: Instant::now(),
            toast: None,
        };
        s.read();
        s
    }

    fn read(&mut self) {
        self.stamp = stamp(&self.path);
        let text = std::fs::read_to_string(&self.path).map_err(|e| e.to_string());
        let parsed =
            text.and_then(|t| Document::parse(&t)).and_then(|d| Ok((d.checked(Platform::current())?.0, d)));
        match parsed {
            Ok((layout, doc)) => (self.layout, self.doc, self.broken) = (layout, doc, None),
            Err(e) => self.broken = Some(e),
        }
    }

    /// Picks up changes made elsewhere: in an editor, by git.
    pub fn refresh(&mut self) {
        if self.looked.elapsed() > Duration::from_millis(700) {
            self.looked = Instant::now();
            if stamp(&self.path) != self.stamp {
                self.undo.clear();
                self.read();
            }
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now() + Duration::from_secs(4)));
    }

    /// Makes one change and saves it, or says why not.
    pub fn edit<T>(&mut self, change: impl FnOnce(&mut Document) -> Result<T, String>) -> Option<T> {
        let mut doc = self.doc.clone();
        let done = change(&mut doc).and_then(|t| {
            let (layout, text) = doc.checked(Platform::current())?;
            if doc != self.doc {
                save(&self.path, &text).map_err(|e| format!("{}: {e}", self.path.display()))?;
            }
            Ok((t, layout))
        });
        match done {
            Ok((t, layout)) => {
                if doc != self.doc {
                    self.undo.push(std::mem::replace(&mut self.doc, doc));
                    self.undo.drain(..self.undo.len().saturating_sub(100));
                }
                self.layout = layout;
                self.stamp = stamp(&self.path);
                Some(t)
            }
            Err(e) => {
                self.say(e);
                None
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn undo(&mut self) {
        let Some(last) = self.undo.pop() else { return };
        let left = std::mem::take(&mut self.undo);
        self.edit(|d| {
            *d = last;
            Ok(())
        });
        self.undo = left;
    }

    /// Puts a layout that can't be read aside and starts over.
    pub fn start_over(&mut self) {
        let aside = self.path.with_extension("json.broken");
        let done = std::fs::rename(&self.path, &aside)
            .and_then(|_| std::fs::write(&self.path, crate::STARTING_LAYOUT));
        match done {
            Ok(()) => self.say(format!("the old layout is at {}", aside.display())),
            Err(e) => self.say(e.to_string()),
        }
        self.read();
    }
}

/// Writes the whole file or none of it. A link, into a dotfiles folder say,
/// stays a link.
pub fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let real = path.canonicalize().unwrap_or(path.into());
    let new = real.with_extension("json.new");
    std::fs::write(&new, text)?;
    if let Ok(m) = std::fs::metadata(&real) {
        let _ = std::fs::set_permissions(&new, m.permissions());
    }
    std::fs::rename(&new, &real).inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })
}

/// Follows the agent for as long as the app runs.
pub fn follow_agent(shared: Arc<Mutex<Shared>>, wake: fn()) {
    std::thread::spawn(move || loop {
        if let Ok(mut lines) = crate::control::open("watch") {
            let mut line = String::new();
            while lines.read_line(&mut line).is_ok_and(|n| n > 0) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                    let mut s = shared.lock().unwrap();
                    let a = s.agent.get_or_insert_with(Default::default);
                    if let Some(x) = v.get("state") {
                        a.0 = Summary::parse(x);
                    }
                    if let Some(x) = v.get("live") {
                        a.1 = Live::parse(x);
                    }
                }
                line.clear();
                wake();
            }
        }
        if shared.lock().unwrap().agent.take().is_some() {
            wake();
        }
        std::thread::sleep(Duration::from_millis(800));
    });
}

pub fn find_games(shared: Arc<Mutex<Shared>>, wake: fn()) {
    std::thread::spawn(move || {
        let found = crate::games::installed();
        shared.lock().unwrap().installed = Some(found);
        wake();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("padkit-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn edits_are_saved_and_undone() {
        let file = folder("store").join("layout.json");
        std::fs::write(&file, crate::STARTING_LAYOUT).unwrap();
        let mut s = Store::open(file.clone());
        assert_eq!(s.broken, None);
        let before = s.doc.clone();
        s.edit(|d| d.bind("Desktop", None, "A", Some(&["F5".into()])));
        assert!(std::fs::read_to_string(&file).unwrap().contains("\"A\": \"F5\""));
        assert!(s.can_undo());
        assert_eq!(
            s.edit(|d| d.bind("Desktop", None, "A", Some(&["Nope".into()]))),
            None,
            "a mistake isn't saved"
        );
        assert!(s.toast.as_ref().unwrap().0.contains("Nope"));
        s.undo();
        assert_eq!(s.doc, before);
        assert!(!s.can_undo());
        assert_eq!(Document::parse(&std::fs::read_to_string(&file).unwrap()).unwrap(), before);
    }

    #[cfg(unix)]
    #[test]
    fn saving_keeps_a_link_a_link() {
        let d = folder("link");
        let (real, link) = (d.join("real.json"), d.join("layout.json"));
        std::fs::write(&real, crate::STARTING_LAYOUT).unwrap();
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&real, &link).unwrap();
        save(&link, "{}").unwrap();
        assert!(link.symlink_metadata().unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "{}");
    }
}
