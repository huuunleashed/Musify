//! The tracks on this computer, as the rest of the app asks about them: the player (is there a
//! copy to play from disk, and where), the lyrics panel (are the lyrics saved), the library
//! (which tracks to list, which of a list's are saved). This is the web's `setLocalAudio`
//! (`has` answered at once, so streaming a track that is not saved stays synchronous), as a
//! handle every one of them holds a clone of; `Downloads` is the only writer.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use super::disk;
use super::model::SavedTrack;
use crate::api::Lyrics;
use crate::library::model::Saved;

#[derive(Default)]
struct Inner {
    dir: Option<PathBuf>,
    /// Newest first.
    rows: Vec<SavedTrack>,
    by_id: HashMap<String, usize>,
}

#[derive(Clone, Default)]
pub struct Local {
    inner: Arc<RwLock<Inner>>,
    /// Counts changes, so a page can tell its covers are out of date.
    revision: Arc<AtomicU64>,
}

impl Local {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes the list as it now stands (newest first).
    pub fn set(&self, dir: Option<PathBuf>, rows: Vec<SavedTrack>) {
        let by_id = rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id.clone(), i))
            .collect();
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        *inner = Inner { dir, rows, by_id };
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    pub fn has(&self, id: &str) -> bool {
        self.read().by_id.contains_key(id)
    }

    /// The audio file of a saved track.
    pub fn path(&self, id: &str) -> Option<PathBuf> {
        let inner = self.read();
        inner.by_id.get(id)?;
        inner.dir.as_deref().map(|dir| disk::audio_path(dir, id))
    }

    /// The lyrics saved with a track: `None` when there is no saved answer (ask the server),
    /// `Some(None)` when the server had none for it (`savedLyrics`).
    pub fn lyrics(&self, id: &str) -> Option<Option<Lyrics>> {
        let inner = self.read();
        inner.rows.get(*inner.by_id.get(id)?)?.lyrics.answer()
    }

    pub fn count(&self) -> usize {
        self.read().rows.len()
    }

    /// Bytes of audio on the disk.
    pub fn total_size(&self) -> u64 {
        self.read().rows.iter().map(|r| r.size).sum()
    }

    /// Every saved track, newest first.
    pub fn rows(&self) -> Vec<SavedTrack> {
        self.read().rows.clone()
    }

    /// The tracks, newest first, as a list shows them.
    pub fn tracks(&self) -> Vec<Saved> {
        self.read().rows.iter().map(|r| r.track.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads::model::Kept;

    fn row(id: &str, lyrics: Kept) -> SavedTrack {
        SavedTrack {
            id: id.into(),
            track: Saved {
                id: id.into(),
                title: id.into(),
                artist: String::new(),
                thumbnail: None,
                duration: None,
            },
            size: 100,
            mime: "audio/mp4".into(),
            saved_at: 0.0,
            lyrics,
        }
    }

    #[test]
    fn it_answers_for_what_it_was_given_and_for_nothing_else() {
        let local = Local::default();
        assert!(!local.has("a"));
        assert!(local.path("a").is_none());
        local.set(
            Some(PathBuf::from("dl")),
            vec![row("a", Kept::Missing), row("b", Kept::Unknown)],
        );
        assert!(local.has("a") && local.has("b") && !local.has("c"));
        assert_eq!(local.path("a"), Some(PathBuf::from("dl").join("a.m4a")));
        assert!(local.path("c").is_none());
        assert_eq!(local.count(), 2);
        assert_eq!(local.total_size(), 200);
        let titles: Vec<_> = local.tracks().into_iter().map(|t| t.title).collect();
        assert_eq!(titles, ["a", "b"]);
    }

    #[test]
    fn saved_lyrics_tell_apart_none_and_not_asked() {
        let local = Local::default();
        local.set(
            None,
            vec![
                row("none", Kept::Missing),
                row("unknown", Kept::Unknown),
                row("some", Kept::Found(Lyrics::default())),
            ],
        );
        assert_eq!(local.lyrics("none"), Some(None));
        assert_eq!(local.lyrics("unknown"), None);
        assert_eq!(local.lyrics("some"), Some(Some(Lyrics::default())));
        assert_eq!(local.lyrics("absent"), None);
    }

    #[test]
    fn a_clone_sees_what_the_original_is_given_and_the_revision_moves() {
        let local = Local::default();
        let other = local.clone();
        let before = other.revision();
        local.set(None, vec![row("a", Kept::Unknown)]);
        assert!(other.has("a"));
        assert_ne!(other.revision(), before);
    }
}
