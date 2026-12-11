//! The listener's library (`apps/web/src/library/store.ts`): favourites, history and
//! playlists, kept on this device as the web keeps them in localStorage, and in step with the
//! account through `sync.rs`. With it: the listening counts the library sorts by
//! (`statsStore.ts`), how each list was last shown (`TrackListView`'s `musify.listViews.v1`),
//! and the library page's own state.

pub mod disk;
pub mod model;
pub mod play_log;
pub mod sorting;
pub mod stats;
pub mod taste;
pub mod transfer;

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use rune::{TextEdit, Tx};
use serde::{Deserialize, Serialize};

use crate::api::Track;
use crate::app::{Route, State};
use crate::art::Size;
use crate::downloads::Local;
use disk::Disk;
use model::{LibraryData, Saved, Synced};
use sorting::{Direction, ListView, SortKey};
use stats::PlayStat;

/// `musify.library.v1` on the web.
const LIBRARY_FILE: &str = "library.json";
/// `musify.plays.v1`.
const PLAYS_FILE: &str = "plays.json";
/// `musify.listViews.v1`.
const VIEWS_FILE: &str = "list-views.json";

/// The library's sections (`TABS` in `LibraryPage.tsx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Favorites,
    Playlists,
    Downloads,
    History,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Favorites, Tab::Playlists, Tab::Downloads, Tab::History];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Favorites => "Yêu thích",
            Tab::Playlists => "Playlist",
            Tab::Downloads => "Đã tải",
            Tab::History => "Lịch sử",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Tab::Favorites => "favorites",
            Tab::Playlists => "playlists",
            Tab::Downloads => "downloads",
            Tab::History => "history",
        }
    }
}

/// The lists with a view of their own, by the names the web stores their choices under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum List {
    Favorites,
    Playlist,
    /// What is kept on this computer (`downloads`), newest first.
    Downloads,
}

impl List {
    pub fn name(self) -> &'static str {
        match self {
            List::Favorites => "favorites",
            List::Playlist => "playlist",
            List::Downloads => "downloads",
        }
    }

    /// The key `State::play_from` knows this list by, as it is shown.
    pub fn play_key(self) -> &'static str {
        match self {
            List::Favorites => "lib:favorites",
            List::Playlist => "lib:playlist",
            List::Downloads => "lib:downloads",
        }
    }

    /// Favourites and downloads keep the newest first; playlists the oldest first.
    fn stored_newest_first(self) -> bool {
        self != List::Playlist
    }
}

/// How one list is shown: as covers, a list or a table, and in which order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewChoice {
    pub view: ListView,
    pub sort: SortKey,
    pub direction: Direction,
}

impl Default for ViewChoice {
    fn default() -> Self {
        Self {
            view: ListView::List,
            sort: SortKey::Added,
            direction: Direction::Desc,
        }
    }
}

/// The library page as it is open now.
pub struct Page {
    pub tab: Tab,
    /// The playlist open in place of the tabs (the web's `/library/playlist/:id`).
    pub playlist: Option<String>,
    /// "Tên playlist mới".
    pub new_name: TextEdit,
    /// "Lọc theo tên, nghệ sĩ": one list shows at a time, and leaving it clears it, as on the web.
    pub filter: TextEdit,
    /// "Đã tải về": only what is kept on this computer.
    pub only_downloaded: bool,
    /// The open playlist's name, edited in place.
    pub rename: TextEdit,
    /// "Xóa playlist" asked for confirmation.
    pub confirming: bool,
    /// "Xóa tất cả" on the downloads asked for confirmation.
    pub confirming_clear: bool,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            tab: Tab::Favorites,
            playlist: None,
            new_name: TextEdit::default(),
            filter: TextEdit::default(),
            only_downloaded: false,
            rename: TextEdit::default(),
            confirming: false,
            confirming_clear: false,
        }
    }
}

/// The "more" menu of one track (`TrackMenu.tsx`), as far as the library goes.
pub struct TrackMenu {
    /// The button it hangs from.
    pub anchor: String,
    pub track: Saved,
    /// The playlist the row is in, for "Xóa khỏi playlist này".
    pub playlist: Option<String>,
    /// Showing the playlists to add to.
    pub picking: bool,
    pub name: TextEdit,
}

#[derive(Default)]
pub struct Library {
    pub data: LibraryData,
    pub stats: Vec<PlayStat>,
    /// Every counted play with its time (`playLog.ts`), for the home page's week and Conclude.
    pub play_log: play_log::PlayLog,
    pub page: Page,
    pub menu: Option<TrackMenu>,
    /// The tracks kept on this computer: the "Đã tải" list and the "Đã tải về" filter.
    pub local: Local,
    views: HashMap<String, ViewChoice>,
    /// Counts changes to what syncs, so `sync.rs` sees them as the web's store subscription does.
    revision: u64,
    disk: Disk,
    /// The play (the player's open count) already in the history, and already counted.
    heard: Option<u64>,
    counted: Option<u64>,
    /// What the page last asked artwork for.
    art_for: u64,
}

/// Milliseconds since the epoch, as `Date.now()`.
pub fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64)
}

impl Library {
    pub fn setup(&mut self, waker: rune::Waker) {
        self.play_log.setup(waker);
    }

    /// Reads what this device kept. Runs once, after the first frame.
    pub fn load(&mut self) {
        self.disk = Disk::open();
        self.play_log.load(self.disk.dir());
        if let Some(raw) = self.disk.read(LIBRARY_FILE) {
            self.data = model::sanitize_library(&raw);
        }
        if let Some(raw) = self.disk.read(PLAYS_FILE) {
            self.stats = stats::sanitize_stats(&raw);
        }
        if let Some(raw) = self.disk.read(VIEWS_FILE) {
            self.views = serde_json::from_value(raw).unwrap_or_default();
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn synced(&self) -> &Synced {
        &self.data.synced
    }

    pub fn is_favorite(&self, id: &str) -> bool {
        self.data.synced.favorites.iter().any(|t| t.id == id)
    }

    pub fn playlist(&self, id: &str) -> Option<&model::Playlist> {
        self.data.synced.playlists.iter().find(|p| p.id == id)
    }

    pub fn open_playlist(&self) -> Option<&model::Playlist> {
        self.page
            .playlist
            .as_deref()
            .and_then(|id| self.playlist(id))
    }

    pub fn choice(&self, list: List) -> ViewChoice {
        self.views.get(list.name()).copied().unwrap_or_default()
    }

    pub fn stat_map(&self) -> HashMap<String, PlayStat> {
        self.stats
            .iter()
            .map(|s| (s.track.id.clone(), s.clone()))
            .collect()
    }

    fn tracks_of(&self, list: List) -> Cow<'_, [Saved]> {
        match list {
            List::Favorites => Cow::Borrowed(&self.data.synced.favorites),
            List::Playlist => {
                Cow::Borrowed(self.open_playlist().map_or(&[], |p| p.tracks.as_slice()))
            }
            List::Downloads => Cow::Owned(self.local.tracks()),
        }
    }

    /// The list as shown: sorted as chosen, narrowed to what is on this computer if asked, then
    /// filtered by text. Playing a row queues exactly this.
    pub fn shown(&self, list: List) -> Vec<Saved> {
        let choice = self.choice(list);
        let sorted = sorting::sort_tracks(
            &self.tracks_of(list),
            &self.stat_map(),
            list.stored_newest_first(),
            choice.sort,
            choice.direction,
        );
        let kept: Vec<Saved> = if self.page.only_downloaded && list != List::Downloads {
            sorted
                .into_iter()
                .filter(|t| self.local.has(&t.id))
                .collect()
        } else {
            sorted
        };
        sorting::filter_tracks(&kept, &self.page.filter.text)
    }

    /// A list `State::play_from` can play, by key.
    pub fn list(&self, key: &str) -> Option<Vec<Track>> {
        let saved = match key {
            "lib:favorites" => self.shown(List::Favorites),
            "lib:playlist" => self.shown(List::Playlist),
            "lib:downloads" => self.shown(List::Downloads),
            "lib:playlist-all" => self.open_playlist()?.tracks.clone(),
            "lib:history" => self
                .data
                .synced
                .history
                .iter()
                .map(|e| e.track.clone())
                .collect(),
            _ => return None,
        };
        Some(saved.iter().map(Saved::to_track).collect())
    }

    // ------------------------------------------------------------ changes

    /// Applies a change to what syncs and writes the library through to the disk.
    fn commit(&mut self) {
        self.revision += 1;
        match serde_json::to_string(&self.data) {
            Ok(text) => self.disk.write(LIBRARY_FILE, text),
            Err(e) => eprintln!("musify: could not write the library: {e}"),
        }
    }

    pub fn toggle_favorite(&mut self, track: &Saved) {
        self.data.synced.favorites = model::toggle_favorite(&self.data.synced.favorites, track);
        self.commit();
    }

    fn record_heard(&mut self, track: &Saved) {
        self.data.synced.history = model::record_play(&self.data.synced.history, track, now_ms());
        self.commit();
    }

    pub fn clear_history(&mut self) {
        self.data.synced.history.clear();
        self.commit();
    }

    /// Forgets every count and the timed log (`statsStore.clear`): the account page's "Xóa số
    /// liệu trên thiết bị này".
    pub fn clear_stats(&mut self) {
        self.stats.clear();
        self.disk.write(PLAYS_FILE, "[]".to_owned());
        self.play_log.clear();
    }

    /// The new playlist's id, or `None` if the name is empty.
    pub fn create_playlist(&mut self, name: &str, first: Option<&Saved>) -> Option<String> {
        let name = model::clean_playlist_name(name);
        if name.is_empty() {
            return None;
        }
        let id = model::new_id();
        let mut playlists = vec![model::Playlist {
            id: id.clone(),
            name,
            created_at: now_ms(),
            tracks: Vec::new(),
        }];
        playlists.append(&mut self.data.synced.playlists);
        if let Some(t) = first {
            playlists = model::add_to_playlist(&playlists, &id, t);
        }
        self.data.synced.playlists = playlists;
        self.commit();
        Some(id)
    }

    pub fn rename_playlist(&mut self, id: &str, name: &str) {
        let name = model::clean_playlist_name(name);
        let Some(p) = self.data.synced.playlists.iter_mut().find(|p| p.id == id) else {
            return;
        };
        if name.is_empty() || p.name == name {
            return;
        }
        p.name = name;
        self.commit();
    }

    pub fn delete_playlist(&mut self, id: &str) {
        self.data.synced.playlists.retain(|p| p.id != id);
        self.commit();
    }

    pub fn add_to_playlist(&mut self, id: &str, track: &Saved) {
        self.data.synced.playlists = model::add_to_playlist(&self.data.synced.playlists, id, track);
        self.commit();
    }

    pub fn add_all_to_playlist(&mut self, id: &str, tracks: &[Saved]) {
        self.data.synced.playlists =
            model::add_all_to_playlist(&self.data.synced.playlists, id, tracks);
        self.commit();
    }

    pub fn remove_from_playlist(&mut self, id: &str, track_id: &str) {
        self.data.synced.playlists =
            model::remove_from_playlist(&self.data.synced.playlists, id, track_id);
        self.commit();
    }

    /// Takes the library as merged with the account's copy. Recent searches stay as they are.
    pub fn adopt(&mut self, synced: Synced) {
        self.data.synced = synced;
        self.commit();
    }

    /// Merges an exported library into this one (`importData`): nothing already here is lost.
    pub fn import_data(&mut self, incoming: &LibraryData) {
        self.data = transfer::merge_libraries(&self.data, incoming);
        self.commit();
    }

    // ------------------------------------------------------------ the page

    pub fn choose(&mut self, list: List, change: impl FnOnce(&mut ViewChoice)) {
        let mut choice = self.choice(list);
        change(&mut choice);
        self.views.insert(list.name().to_owned(), choice);
        if let Ok(text) = serde_json::to_string(&self.views) {
            self.disk.write(VIEWS_FILE, text);
        }
    }

    pub fn show_tab(&mut self, tab: Tab) {
        if self.page.tab != tab {
            self.page.filter = TextEdit::default();
        }
        self.page.tab = tab;
        self.page.playlist = None;
        self.page.only_downloaded = false;
        self.page.confirming = false;
        self.page.confirming_clear = false;
    }

    pub fn show_playlist(&mut self, id: &str) {
        let name = self
            .playlist(id)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        self.page.playlist = Some(id.to_owned());
        self.page.rename = TextEdit::default();
        self.page.rename.replace_text(name);
        self.page.filter = TextEdit::default();
        self.page.only_downloaded = false;
        self.page.confirming = false;
    }

    /// Takes the name field's text as the open playlist's name, or puts the kept name back.
    pub fn commit_rename(&mut self) {
        let Some(id) = self.page.playlist.clone() else {
            return;
        };
        let typed = self.page.rename.text.clone();
        self.rename_playlist(&id, &typed);
        let kept = self
            .playlist(&id)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        if self.page.rename.text != kept {
            self.page.rename.replace_text(kept);
        }
    }

    pub fn open_menu(&mut self, anchor: String, track: Saved, playlist: Option<String>) {
        let again = self.menu.as_ref().is_some_and(|m| m.anchor == anchor);
        self.menu = (!again).then(|| TrackMenu {
            anchor,
            track,
            playlist,
            picking: false,
            name: TextEdit::default(),
        });
    }
}

impl State {
    /// Opens the library at a playlist (the web's `navigate('/library/playlist/:id')`).
    pub fn open_library_playlist(&mut self, id: &str, tx: &mut Tx) {
        self.library.menu = None;
        self.go(Route::Library, tx);
        self.library.show_playlist(id);
    }
}

/// Reads what the device kept: the library, the counts, the views. After the first frame.
pub fn start(s: &mut State) {
    s.library.load();
    s.sync.load();
}

/// The player's part: a track goes into the history when it first sounds, and counts as played
/// once enough of it has been heard, as the web player does (`player/store.ts`). A counted play
/// also goes to the server while signed in (`POST /stats/play`), for Conclude and the admin.
pub fn poll(s: &mut State) -> bool {
    let mut changed = s.library.play_log.poll();
    let play = s.playback.generation();
    if let Some(track) = s.playback.current().map(Saved::from_track) {
        if s.library.heard != Some(play) && s.playback.is_playing() {
            s.library.heard = Some(play);
            s.library.record_heard(&track);
            changed = true;
        }
        if s.library.counted != Some(play)
            && stats::counts_as_play(s.playback.time(), s.playback.duration())
        {
            s.library.counted = Some(play);
            let at = now_ms();
            s.library.stats = stats::count_play(&s.library.stats, &track, at);
            if let Ok(text) = serde_json::to_string(&s.library.stats) {
                s.library.disk.write(PLAYS_FILE, text);
            }
            s.library.play_log.log(&track, at as i64);
            if s.account.user.is_some() {
                let (api, t) = (s.api.clone(), track.to_track());
                // Losing one to a network error is not worth a retry queue, as on the web.
                let _ = rune::task::spawn("musify-play", move || {
                    let _ = api.record_play(&t);
                });
            }
            changed = true;
        }
    }
    if s.route == Route::Library {
        want_art(s);
    }
    changed
}

/// Asks for the covers the library page shows, once per change of what it shows.
fn want_art(s: &mut State) {
    let lib = &s.library;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (
        lib.revision,
        lib.local.revision(),
        lib.page.tab,
        &lib.page.playlist,
        &lib.page.filter.text,
        lib.page.only_downloaded,
    )
        .hash(&mut h);
    for list in [List::Favorites, List::Playlist, List::Downloads] {
        let c = lib.choice(list);
        (c.view as u8, c.sort, c.direction as u8).hash(&mut h);
    }
    let sig = h.finish();
    if sig == lib.art_for {
        return;
    }
    s.library.art_for = sig;
    let mut wanted: Vec<(Option<String>, Size)> = Vec::new();
    let list_art = |lib: &Library, list: List, out: &mut Vec<(Option<String>, Size)>| {
        let size = if lib.choice(list).view == ListView::Grid {
            Size::Tile
        } else {
            Size::Thumb
        };
        out.extend(lib.shown(list).into_iter().map(|t| (t.thumbnail, size)));
    };
    let lib = &s.library;
    match (lib.open_playlist(), lib.page.tab) {
        (Some(p), _) => {
            wanted.extend(cover_art(p, Size::Cover));
            list_art(lib, List::Playlist, &mut wanted);
        }
        (None, Tab::Favorites) => list_art(lib, List::Favorites, &mut wanted),
        (None, Tab::Downloads) => list_art(lib, List::Downloads, &mut wanted),
        (None, Tab::Playlists) => {
            for p in &lib.data.synced.playlists {
                wanted.extend(cover_art(p, Size::Tile));
            }
        }
        (None, Tab::History) => wanted.extend(
            lib.data
                .synced
                .history
                .iter()
                .map(|e| (e.track.thumbnail.clone(), Size::Thumb)),
        ),
    }
    let api = s.api.clone();
    for (url, size) in wanted {
        s.art.want(&api, url.as_deref(), size);
    }
}

/// A playlist's cover: its first picture, or a mosaic of four once it has four tracks.
fn cover_art(p: &model::Playlist, size: Size) -> Vec<(Option<String>, Size)> {
    if p.tracks.len() >= 4 {
        p.tracks[..4]
            .iter()
            .map(|t| (t.thumbnail.clone(), Size::Quarter))
            .collect()
    } else {
        p.tracks
            .first()
            .map(|t| (t.thumbnail.clone(), size))
            .into_iter()
            .collect()
    }
}
