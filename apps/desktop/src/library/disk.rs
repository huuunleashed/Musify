//! The library's files, in the user's roaming app data folder (`%APPDATA%\Musify`, from
//! Rune's app directories; `RUNE_DIRS_ROOT` moves it, which keeps test runs off the real one).
//! The web keeps the same documents in localStorage under the same names.
//!
//! Reads happen once at launch. Writes go to a worker: the newest text for each file waits in
//! a slot, and whichever write task holds the lock takes it, so a slow disk never shows in the
//! window and an older text never lands after a newer one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::Value;

/// The folder under the app data root: the product's name, where the listener would look.
const APP_FOLDER: &str = "Musify";

#[derive(Clone, Default)]
pub struct Disk {
    dir: Option<PathBuf>,
    waiting: Arc<Mutex<HashMap<&'static str, String>>>,
    writing: Arc<Mutex<()>>,
}

impl Disk {
    pub fn open() -> Self {
        Self {
            dir: rune::dirs::AppDirs::new(APP_FOLDER).map(|d| d.data().to_path_buf()),
            ..Self::default()
        }
    }

    /// Files kept in `dir`, by whoever the folder belongs to (the downloads' index).
    pub fn at(dir: PathBuf) -> Self {
        Self {
            dir: Some(dir),
            ..Self::default()
        }
    }

    /// The folder, for a file kept in its own way (the play log is appended to, not replaced).
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// A file's JSON, or `None` when it is missing or unreadable.
    pub fn read(&self, name: &str) -> Option<Value> {
        let path = self.dir.as_ref()?.join(name);
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Replaces a file's contents, soon, on a worker.
    pub fn write(&self, name: &'static str, text: String) {
        let Some(dir) = self.dir.clone() else { return };
        if let Ok(mut w) = self.waiting.lock() {
            w.insert(name, text);
        }
        let (waiting, writing) = (self.waiting.clone(), self.writing.clone());
        let _ = rune::task::spawn("musify-library-write", move || {
            let Ok(_held) = writing.lock() else { return };
            let Some(text) = waiting.lock().ok().and_then(|mut w| w.remove(name)) else {
                return;
            };
            if let Err(e) = write_atomic(&dir, name, &text) {
                eprintln!("musify: could not save {name}: {e}");
            }
        });
    }
}

/// Writes beside the file and renames over it, so a crash mid-write leaves the old file whole.
fn write_atomic(dir: &Path, name: &str, text: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let part = dir.join(format!("{name}.part"));
    std::fs::write(&part, text)?;
    std::fs::rename(&part, dir.join(name))
}
