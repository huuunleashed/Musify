//! The catalogue beyond the chart, as the web app's search, artist and collection features
//! (`apps/web/src/features/search`, `artist`, `collection`): what the search page holds, the
//! artist, playlist, album and genre pages fetched and kept for coming back to, and the pure
//! logic behind them. The pages are `views/search.rs`, `views/artist.rs` and
//! `views/collection.rs`.

use std::collections::hash_map::RandomState;
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, Hash};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rune::{Latest, TextEdit, Tx, Waker};

use crate::api::{
    Api, ApiError, ArtistCard, ArtistProfile, Collection, CollectionKind, CollectionPage,
    GenrePage, Genres, SearchPage, Track,
};
use crate::app::{Load, Route, State};
use crate::art::Size;

/// Typing commits the query after this pause (the web's `DEBOUNCE_MS`).
const DEBOUNCE: Duration = Duration::from_millis(320);
/// Suggestions are asked for after this pause (`SUGGEST_DEBOUNCE_MS`).
const SUGGEST_DEBOUNCE: Duration = Duration::from_millis(150);
/// Shorter queries are not searched (`MIN_QUERY_LENGTH`).
pub const MIN_QUERY: usize = 2;
/// Recent searches kept (`RECENT_SEARCH_LIMIT`).
pub const RECENT_LIMIT: usize = 8;
/// Artist songs shown before "Xem tất cả" (`INITIAL_SONGS`).
pub const INITIAL_SONGS: usize = 10;
/// Pages of each kind kept for coming back to.
const KEEP_PAGES: usize = 24;

// ---------------------------------------------------------------- the search page

/// The result types the search page can narrow to (`FILTERS`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Songs,
    Artists,
    Playlists,
    Albums,
}

impl Filter {
    pub const EVERY: [Filter; 5] = [
        Filter::All,
        Filter::Songs,
        Filter::Artists,
        Filter::Playlists,
        Filter::Albums,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "Tất cả",
            Filter::Songs => "Bài hát",
            Filter::Artists => "Nghệ sĩ",
            Filter::Playlists => "Danh sách phát",
            Filter::Albums => "Album",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Songs => "songs",
            Filter::Artists => "artists",
            Filter::Playlists => "playlists",
            Filter::Albums => "albums",
        }
    }

    /// Artists come with the track search, so asking for either asks for tracks.
    pub fn wants_tracks(self) -> bool {
        matches!(self, Filter::All | Filter::Songs | Filter::Artists)
    }

    pub fn wants_playlists(self) -> bool {
        matches!(self, Filter::All | Filter::Playlists)
    }

    pub fn wants_albums(self) -> bool {
        matches!(self, Filter::All | Filter::Albums)
    }

    pub fn shows_songs(self) -> bool {
        matches!(self, Filter::All | Filter::Songs)
    }

    pub fn shows_artists(self) -> bool {
        matches!(self, Filter::All | Filter::Artists)
    }

    /// While everything shows, each kind of card shows its first five (`preview`).
    pub fn preview(self) -> usize {
        if self == Filter::All { 5 } else { usize::MAX }
    }
}

/// What one source has for a query, as the page draws it.
pub enum Shown<'a, T> {
    /// `stale`: the answer to an earlier query, kept while this one loads (`keepPreviousData`).
    Ready {
        data: &'a T,
        stale: bool,
    },
    Pending,
    Failed(&'a str),
}

type Answer<T> = (String, Result<T, ApiError>);

/// One thing the search page asks the server for (tracks, playlists, albums), for the query
/// that was searched, keeping the last answer on show while a newer query loads.
pub struct Source<T: Send + 'static> {
    shown: Option<(String, T)>,
    asking: Option<String>,
    failed: Option<(String, String)>,
    worker: Latest<Answer<T>>,
}

impl<T: Send + 'static> Default for Source<T> {
    fn default() -> Self {
        Self {
            shown: None,
            asking: None,
            failed: None,
            worker: Latest::default(),
        }
    }
}

impl<T: Send + 'static> Source<T> {
    fn set_waker(&self, waker: Waker) {
        self.worker.set_waker(waker);
    }

    /// Asks for `q` unless it is here, on its way, or failed (`retry` asks again after a failure).
    fn ask(
        &mut self,
        api: &Api,
        q: &str,
        retry: bool,
        fetch: fn(&Api, &str) -> Result<T, ApiError>,
    ) {
        let here = self.shown.as_ref().is_some_and(|(s, _)| s == q);
        let failed = self.failed.as_ref().is_some_and(|(f, _)| f == q);
        if here || self.asking.as_deref() == Some(q) || (failed && !retry) {
            return;
        }
        self.failed = None;
        self.asking = Some(q.to_owned());
        self.worker
            .request((api.clone(), q.to_owned()), move |(api, q)| {
                let answer = fetch(&api, &q);
                (q, answer)
            });
    }

    /// Takes an answer that landed: the query it answers, and whether it came back whole.
    fn take(&mut self) -> Option<(String, bool)> {
        let (q, result) = self.worker.take()?;
        if self.asking.as_deref() != Some(q.as_str()) {
            return None;
        }
        self.asking = None;
        match result {
            Ok(v) => {
                self.shown = Some((q.clone(), v));
                Some((q, true))
            }
            Err(e) => {
                self.failed = Some((q.clone(), e.message));
                Some((q, false))
            }
        }
    }

    pub fn view(&self, q: &str) -> Shown<'_, T> {
        match (&self.shown, &self.failed) {
            (Some((s, data)), _) if s == q => Shown::Ready { data, stale: false },
            (_, Some((f, message))) if f == q => Shown::Failed(message),
            (Some((_, data)), _) => Shown::Ready { data, stale: true },
            _ => Shown::Pending,
        }
    }

    /// The answer for exactly `q`, if it is here.
    fn exact(&mut self, q: &str) -> Option<&mut T> {
        match &mut self.shown {
            Some((s, data)) if s == q => Some(data),
            _ => None,
        }
    }
}

/// The track search: every page loaded so far, and the artists the first page brought.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracks {
    pub results: Vec<Track>,
    pub artists: Vec<ArtistCard>,
    pub has_more: bool,
}

impl From<SearchPage> for Tracks {
    fn from(p: SearchPage) -> Self {
        Self {
            results: p.results,
            artists: p.artists,
            has_more: p.has_more,
        }
    }
}

/// What YouTube Music would complete the field to.
pub struct Suggest {
    /// The list may show: the field has focus and nothing closed it.
    pub open: bool,
    /// Terms for the last answered query, kept while the next loads.
    terms: Vec<String>,
    cache: HashMap<String, Vec<String>>,
    worker: Latest<Answer<Vec<String>>>,
}

impl Default for Suggest {
    fn default() -> Self {
        Self {
            open: false,
            terms: Vec::new(),
            cache: HashMap::new(),
            worker: Latest::default().debounce(SUGGEST_DEBOUNCE),
        }
    }
}

impl Suggest {
    fn want(&mut self, api: &Api, typed: &str) {
        if typed.chars().count() < MIN_QUERY {
            self.worker.cancel();
            return;
        }
        if let Some(terms) = self.cache.get(&typed.to_lowercase()) {
            self.terms = terms.clone();
            self.worker.cancel();
            return;
        }
        self.worker
            .request((api.clone(), typed.to_owned()), |(api, q)| {
                let answer = api.suggestions(&q);
                (q, answer)
            });
    }

    fn take(&mut self) -> bool {
        let Some((q, result)) = self.worker.take() else {
            return false;
        };
        let Ok(terms) = result else { return false };
        if self.cache.len() > 200 {
            self.cache.clear();
        }
        self.cache.insert(q.to_lowercase(), terms.clone());
        self.terms = terms;
        true
    }

    /// The terms to offer under a field holding `value`.
    pub fn offered(&self, value: &str) -> Vec<String> {
        offered(&self.terms, value, self.open)
    }
}

/// Nothing for short queries or a closed list, and never what is already typed.
pub fn offered(terms: &[String], value: &str, open: bool) -> Vec<String> {
    let value = value.trim();
    if !open || value.chars().count() < MIN_QUERY {
        return Vec::new();
    }
    let typed = value.to_lowercase();
    terms
        .iter()
        .filter(|t| t.to_lowercase() != typed)
        .cloned()
        .collect()
}

/// Where the search page was, to come back to (the web keeps it in the address).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchAt {
    pub query: String,
    pub filter: Filter,
}

type More = (String, usize, Result<SearchPage, ApiError>);

#[derive(Default)]
pub struct Search {
    pub draft: TextEdit,
    /// What was searched for: the web's `?q=`, set once typing pauses.
    pub committed: String,
    pub filter: Filter,
    commit_at: Option<Instant>,
    pub tracks: Source<Tracks>,
    pub playlists: Source<Vec<Collection>>,
    pub albums: Source<Vec<Collection>>,
    more: Latest<More>,
    /// "Xem thêm kết quả" is on its way.
    pub more_busy: bool,
    pub suggest: Suggest,
    /// Most recent first, kept on this computer as the web keeps them in the browser.
    pub recent: Vec<String>,
}

impl Search {
    fn set_waker(&self, waker: &Waker) {
        self.tracks.set_waker(waker.clone());
        self.playlists.set_waker(waker.clone());
        self.albums.set_waker(waker.clone());
        self.more.set_waker(waker.clone());
        self.suggest.worker.set_waker(waker.clone());
    }

    pub fn searchable(&self) -> bool {
        searchable(&self.committed)
    }

    /// Nothing typed and nothing searched.
    pub fn is_blank(&self) -> bool {
        self.committed.is_empty() && self.draft.text.trim().is_empty()
    }

    pub fn at(&self) -> SearchAt {
        SearchAt {
            query: self.committed.clone(),
            filter: self.filter,
        }
    }

    /// Back to a search left earlier; `arrive` asks for what it needs.
    pub fn restore(&mut self, at: SearchAt) {
        self.draft.replace_text(&at.query);
        self.committed = at.query;
        self.filter = at.filter;
        self.commit_at = None;
        self.suggest.open = false;
    }

    /// A fresh search, as the web's link to `/search` opens one.
    pub fn reset(&mut self) {
        self.restore(SearchAt {
            query: String::new(),
            filter: Filter::All,
        });
    }

    fn commit(&mut self, api: &Api, q: String) {
        self.commit_at = None;
        self.committed = q;
        self.ensure(api, false);
    }

    /// Asks for what the filter shows for the searched query.
    fn ensure(&mut self, api: &Api, retry: bool) {
        if !self.searchable() {
            return;
        }
        let q = self.committed.clone();
        if self.filter.wants_tracks() {
            self.tracks
                .ask(api, &q, retry, |api, q| api.search(q, 0).map(Tracks::from));
        }
        if self.filter.wants_playlists() {
            self.playlists.ask(api, &q, retry, |api, q| {
                api.search_collections(q, CollectionKind::Playlist)
            });
        }
        if self.filter.wants_albums() {
            self.albums.ask(api, &q, retry, |api, q| {
                api.search_collections(q, CollectionKind::Album)
            });
        }
    }

    /// The songs on show, as the list a row plays from.
    fn songs(&self) -> Option<Vec<Track>> {
        if !self.filter.shows_songs() {
            return None;
        }
        match self.tracks.view(&self.committed) {
            Shown::Ready { data, .. } => Some(data.results.clone()),
            _ => None,
        }
    }
}

pub fn searchable(q: &str) -> bool {
    q.chars().count() >= MIN_QUERY
}

/// Most recent first, unique regardless of case, at most `RECENT_LIMIT` (`rememberSearch`).
pub fn remember(recent: &[String], term: &str) -> Vec<String> {
    let clean = term.trim();
    if clean.is_empty() {
        return recent.to_vec();
    }
    let key = clean.to_lowercase();
    std::iter::once(clean.to_owned())
        .chain(recent.iter().filter(|r| r.to_lowercase() != key).cloned())
        .take(RECENT_LIMIT)
        .collect()
}

fn recent_file() -> Option<PathBuf> {
    let dir = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(dir)
            .join("Musify Desktop")
            .join("recent-searches.json"),
    )
}

/// The recent searches kept on this computer; anything unreadable counts as none.
fn load_recent() -> Vec<String> {
    let Some(text) = recent_file().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Vec::new();
    };
    parse_recent(&text)
}

pub fn parse_recent(text: &str) -> Vec<String> {
    let list: Vec<serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
    list.iter()
        .filter_map(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(RECENT_LIMIT)
        .map(str::to_owned)
        .collect()
}

fn save_recent(list: Vec<String>) {
    let Some(path) = recent_file() else { return };
    let _ = rune::task::spawn("musify-recent-searches", move || {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string(&list)
            && let Err(e) = std::fs::write(&path, json)
        {
            eprintln!("musify: could not keep recent searches: {e}");
        }
    });
}

// ---------------------------------------------------------------- pages kept for coming back

/// A small map that forgets its oldest entry past `KEEP_PAGES`.
pub struct Kept<K, V> {
    map: HashMap<K, V>,
    order: VecDeque<K>,
    cap: usize,
}

impl<K, V> Default for Kept<K, V> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
            cap: KEEP_PAGES,
        }
    }
}

impl<K: Clone + Eq + Hash, V> Kept<K, V> {
    pub fn get(&self, k: &K) -> Option<&V> {
        self.map.get(k)
    }

    pub fn put(&mut self, k: K, v: V) {
        self.order.retain(|o| o != &k);
        self.order.push_back(k.clone());
        self.map.insert(k, v);
        while self.order.len() > self.cap {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }

    pub fn remove(&mut self, k: &K) {
        self.order.retain(|o| o != k);
        self.map.remove(k);
    }
}

/// A page's data: here, or why it is not. Loading is "not kept and asked for".
pub type Fetched<T> = Result<T, String>;

/// One kind of page fetched by id, latest asked wins.
pub struct Pages<K: Send + 'static, T: Send + 'static> {
    pub kept: Kept<K, Fetched<T>>,
    asking: Option<K>,
    worker: Latest<(K, Result<T, ApiError>)>,
}

impl<K: Send + 'static, T: Send + 'static> Default for Pages<K, T> {
    fn default() -> Self {
        Self {
            kept: Kept::default(),
            asking: None,
            worker: Latest::default(),
        }
    }
}

impl<K: Clone + Eq + Hash + Send + 'static, T: Send + 'static> Pages<K, T> {
    fn set_waker(&self, waker: Waker) {
        self.worker.set_waker(waker);
    }

    pub fn get(&self, k: &K) -> Option<&Fetched<T>> {
        self.kept.get(k)
    }

    /// Asks for `k` unless it is kept or on its way.
    fn want(&mut self, api: &Api, k: &K, fetch: fn(&Api, K) -> Result<T, ApiError>) {
        if self.kept.get(k).is_some() || self.asking.as_ref() == Some(k) {
            return;
        }
        self.asking = Some(k.clone());
        self.worker
            .request((api.clone(), k.clone()), move |(api, k)| {
                let answer = fetch(&api, k.clone());
                (k, answer)
            });
    }

    fn retry(&mut self, api: &Api, k: &K, fetch: fn(&Api, K) -> Result<T, ApiError>) {
        self.kept.remove(k);
        self.want(api, k, fetch);
    }

    /// Keeps an answer that landed and says which page it is for.
    fn take(&mut self) -> Option<K> {
        let (k, result) = self.worker.take()?;
        if self.asking.as_ref() == Some(&k) {
            self.asking = None;
        }
        self.kept.put(k.clone(), result.map_err(|e| e.message));
        Some(k)
    }
}

fn fetch_artist(api: &Api, id: String) -> Result<ArtistProfile, ApiError> {
    api.artist(&id)
}

fn fetch_named(api: &Api, name: String) -> Result<Option<ArtistCard>, ApiError> {
    api.resolve_artist(&name)
}

fn fetch_collection(
    api: &Api,
    (kind, id): (CollectionKind, String),
) -> Result<CollectionPage, ApiError> {
    api.collection(kind, &id)
}

fn fetch_genre(api: &Api, id: String) -> Result<GenrePage, ApiError> {
    api.genre(&id)
}

// ---------------------------------------------------------------- the catalogue

#[derive(Default)]
pub struct Catalog {
    pub search: Search,
    pub artists: Pages<String, ArtistProfile>,
    /// Artists looked up by the name a track credits (`/artist/name/:name`).
    pub named: Pages<String, Option<ArtistCard>>,
    pub collections: Pages<(CollectionKind, String), CollectionPage>,
    pub genre_pages: Pages<String, GenrePage>,
    /// The moods and genres the search page offers to explore.
    pub genres: Load<Genres>,
    genres_worker: Latest<Result<Genres, ApiError>>,
    /// The artist page's own toggles (the web's component state), fresh for every page.
    pub all_songs: bool,
    pub about_open: bool,
}

impl Catalog {
    pub fn setup(&mut self, waker: Waker) {
        self.search.set_waker(&waker);
        self.artists.set_waker(waker.clone());
        self.named.set_waker(waker.clone());
        self.collections.set_waker(waker.clone());
        self.genre_pages.set_waker(waker.clone());
        self.genres_worker.set_waker(waker);
    }

    /// After the first frame: what was searched on this computer before.
    pub fn start(&mut self) {
        self.search.recent = load_recent();
    }

    fn want_genres(&mut self, api: &Api) {
        if matches!(self.genres, Load::Idle | Load::Failed(_)) {
            self.genres = Load::Loading;
            self.genres_worker.request(api.clone(), |api| api.genres());
        }
    }

    /// The list a row plays from, by the key the row was drawn with.
    pub fn list(&self, key: &str, route: &Route) -> Option<Vec<Track>> {
        let songs = match (key, route) {
            ("search", _) => return self.search.songs(),
            ("artist" | "artist-shuffled", Route::Artist(id)) => match self.artists.get(id) {
                Some(Ok(a)) => a.songs.clone(),
                _ => return None,
            },
            ("collection" | "collection-shuffled", Route::Collection(kind, id)) => {
                match self.collections.get(&(*kind, id.clone())) {
                    Some(Ok(c)) => c.tracks.clone(),
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(if key.ends_with("-shuffled") {
            shuffled(&songs, seed())
        } else {
            songs
        })
    }

    /// Artwork the page nominates for the aurora while nothing plays (`usePageArt`).
    pub fn page_art(&self, route: &Route) -> Option<String> {
        match route {
            Route::Artist(id) => match self.artists.get(id) {
                Some(Ok(a)) => a.thumbnail.clone(),
                _ => None,
            },
            Route::Collection(kind, id) => match self.collections.get(&(*kind, id.clone())) {
                Some(Ok(c)) => c
                    .card
                    .thumbnail
                    .clone()
                    .or_else(|| c.tracks.first().and_then(|t| t.thumbnail.clone())),
                _ => None,
            },
            _ => None,
        }
    }
}

/// The route changed: ask for what the new page shows, and start its toggles fresh.
pub fn arrive(s: &mut State) {
    let api = s.api.clone();
    let c = &mut s.catalog;
    c.all_songs = false;
    c.about_open = false;
    match s.route.clone() {
        Route::Search => {
            c.search.ensure(&api, false);
            c.want_genres(&api);
        }
        Route::Artist(id) => c.artists.want(&api, &id, fetch_artist),
        Route::ArtistNamed(name) => {
            if let Some(Ok(Some(card))) = c.named.get(&name) {
                // As the web's `<Navigate replace>`: the name lookup is not a page to come back to.
                s.route = Route::Artist(card.id.clone());
                return arrive(s);
            }
            c.named.want(&api, &name, fetch_named);
        }
        Route::Collection(kind, id) => c.collections.want(&api, &(kind, id), fetch_collection),
        Route::Genre(id) => c.genre_pages.want(&api, &id, fetch_genre),
        Route::Home
        | Route::Charts
        | Route::Library
        | Route::Mix(_)
        | Route::Account
        | Route::Admin(_)
        | Route::Settings
        | Route::Conclude(_)
        | Route::Notices
        | Route::Rooms
        | Route::Room(_) => {}
    }
    want_page_art(s);
}

/// Artwork for what the page shows first.
fn want_page_art(s: &mut State) {
    let State {
        api,
        art,
        catalog,
        route,
        ..
    } = s;
    let mut want = |url: Option<&str>, size: Size| art.want(api, url, size);
    match &*route {
        Route::Search => {
            let se = &catalog.search;
            if let Shown::Ready { data, .. } = se.tracks.view(&se.committed) {
                for t in &data.results {
                    want(t.thumbnail.as_deref(), Size::Thumb);
                }
                for a in &data.artists {
                    want(a.thumbnail.as_deref(), Size::Tile);
                }
            }
            for source in [&se.playlists, &se.albums] {
                if let Shown::Ready { data, .. } = source.view(&se.committed) {
                    for c in data {
                        want(c.thumbnail.as_deref(), Size::Tile);
                    }
                }
            }
        }
        Route::Artist(id) => {
            if let Some(Ok(a)) = catalog.artists.get(id) {
                want(a.thumbnail.as_deref(), Size::Cover);
                let shown = if catalog.all_songs {
                    a.songs.len()
                } else {
                    INITIAL_SONGS
                };
                for t in a.songs.iter().take(shown) {
                    want(t.thumbnail.as_deref(), Size::Thumb);
                }
                for r in &a.related_artists {
                    want(r.thumbnail.as_deref(), Size::Tile);
                }
            }
        }
        Route::Collection(kind, id) => {
            if let Some(Ok(c)) = catalog.collections.get(&(*kind, id.clone())) {
                want(c.card.thumbnail.as_deref(), Size::Cover);
                for t in &c.tracks {
                    want(t.thumbnail.as_deref(), Size::Thumb);
                }
                for r in &c.related {
                    want(r.thumbnail.as_deref(), Size::Tile);
                }
            }
        }
        Route::Genre(id) => {
            if let Some(Ok(g)) = catalog.genre_pages.get(id) {
                for c in g.sections.iter().flat_map(|s| &s.items) {
                    want(c.thumbnail.as_deref(), Size::Tile);
                }
            }
        }
        Route::Home
        | Route::Charts
        | Route::Library
        | Route::Mix(_)
        | Route::ArtistNamed(_)
        | Route::Account
        | Route::Admin(_)
        | Route::Settings
        | Route::Conclude(_)
        | Route::Notices
        | Route::Rooms
        | Route::Room(_) => {}
    }
}

/// Runs at the start of a frame: commits a paused query, takes what workers finished.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let api = s.api.clone();
    let mut changed = false;

    if let Some(at) = s.catalog.search.commit_at {
        let now = Instant::now();
        if now >= at {
            let typed = s.catalog.search.draft.text.trim().to_owned();
            s.catalog.search.commit(&api, typed);
            changed = true;
        } else {
            tx.wake_after(at - now);
        }
    }

    let se = &mut s.catalog.search;
    if let Some((q, ok)) = se.tracks.take() {
        let found = se.tracks.exact(&q).is_some_and(|t| !t.results.is_empty());
        // A search counts as made once it returns something, not on every keystroke.
        if ok && found && q == se.committed {
            se.recent = remember(&se.recent, &q);
            save_recent(se.recent.clone());
        }
        changed = true;
    }
    changed |= se.playlists.take().is_some();
    changed |= se.albums.take().is_some();
    changed |= se.suggest.take();
    if let Some((q, offset, result)) = se.more.take() {
        se.more_busy = false;
        match result {
            Ok(page) => {
                if let Some(t) = se.tracks.exact(&q)
                    && t.results.len() == offset
                {
                    t.results.extend(page.results);
                    t.has_more = page.has_more;
                }
            }
            Err(e) => eprintln!("musify: more results: {}", e.message),
        }
        changed = true;
    }

    let c = &mut s.catalog;
    changed |= c.artists.take().is_some();
    changed |= c.collections.take().is_some();
    changed |= c.genre_pages.take().is_some();
    if let Some(name) = c.named.take() {
        if s.route == Route::ArtistNamed(name) {
            arrive(s);
        }
        changed = true;
    }
    if let Some(result) = s.catalog.genres_worker.take() {
        s.catalog.genres = match result {
            Ok(g) => Load::Ready(g),
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }

    if changed {
        want_page_art(s);
    }
    changed
}

// ---------------------------------------------------------------- what pages call

/// The lead artist of a credit line such as "MIN, Trúc Nhân" or "A ft. B" (`leadArtist` in
/// `TrackMenu.tsx`): what comes before the first `,`, `&`, `ft`, `feat` or a lone `x`, read as
/// the web's regex reads them (`\bft\.?`, `\bfeat\.?`, `\bx\b`, ASCII word boundaries, any
/// case).
pub fn lead_artist(credit: &str) -> String {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    let chars: Vec<(usize, char)> = credit.char_indices().collect();
    let mut cut = credit.len();
    for (k, &(at, c)) in chars.iter().enumerate() {
        let before = k.checked_sub(1).map(|p| chars[p].1);
        let after = |n: usize| chars.get(k + n).map(|&(_, c)| c);
        let starts = |w: &str| {
            w.chars()
                .enumerate()
                .all(|(n, wc)| after(n).is_some_and(|c| c.eq_ignore_ascii_case(&wc)))
        };
        let boundary = !word(before) && word(Some(c));
        let splits = c == ','
            || c == '&'
            || (boundary && (starts("ft") || starts("feat")))
            || (boundary && c.eq_ignore_ascii_case(&'x') && !word(after(1)));
        if splits {
            cut = at;
            break;
        }
    }
    credit[..cut].trim().to_owned()
}

impl State {
    pub fn open_artist(&mut self, id: impl Into<String>) {
        self.visit(Route::Artist(id.into()));
    }

    /// An artist known by the name a track credits: looked up first (`/artist/name/:name`).
    #[allow(
        dead_code,
        reason = "the web opens it from the track menu and the listening stats, not ported yet"
    )]
    pub fn open_artist_named(&mut self, name: impl Into<String>) {
        self.visit(Route::ArtistNamed(name.into()));
    }

    pub fn open_collection(&mut self, kind: CollectionKind, id: impl Into<String>) {
        self.visit(Route::Collection(kind, id.into()));
    }

    pub fn open_genre(&mut self, id: impl Into<String>) {
        self.visit(Route::Genre(id.into()));
    }

    /// The field changed: suggestions follow at once, the search after a pause.
    pub fn search_typed(&mut self, tx: &mut Tx) {
        let se = &mut self.catalog.search;
        se.suggest.open = true;
        let typed = se.draft.text.trim().to_owned();
        se.suggest.want(&self.api, &typed);
        if typed == se.committed {
            se.commit_at = None;
            return;
        }
        se.commit_at = Some(Instant::now() + DEBOUNCE);
        tx.wake_after(DEBOUNCE);
    }

    /// Enter: search now and put the list away.
    pub fn search_submit(&mut self, tx: &mut Tx) {
        let se = &mut self.catalog.search;
        se.suggest.open = false;
        let typed = se.draft.text.trim().to_owned();
        se.commit(&self.api, typed);
        tx.blur();
        arrive(self);
    }

    /// A suggestion or a recent search: put it in the field and search for it now.
    pub fn search_for(&mut self, term: &str, tx: &mut Tx) {
        let se = &mut self.catalog.search;
        se.suggest.open = false;
        se.draft.replace_text(term);
        se.commit(&self.api, term.trim().to_owned());
        tx.blur();
        arrive(self);
    }

    pub fn search_filter(&mut self, filter: Filter) {
        self.catalog.search.filter = filter;
        arrive(self);
    }

    pub fn clear_recent_searches(&mut self) {
        self.catalog.search.recent.clear();
        save_recent(Vec::new());
    }

    /// "Xem thêm kết quả": the next page of tracks.
    pub fn search_more(&mut self) {
        let se = &mut self.catalog.search;
        let q = se.committed.clone();
        let Some(t) = se.tracks.exact(&q) else { return };
        if !t.has_more || se.more_busy {
            return;
        }
        let offset = t.results.len();
        se.more_busy = true;
        se.more
            .request((self.api.clone(), q, offset), |(api, q, offset)| {
                let page = api.search(&q, offset);
                (q, offset, page)
            });
    }

    pub fn search_retry(&mut self) {
        let api = self.api.clone();
        self.catalog.search.ensure(&api, true);
    }

    pub fn retry_page(&mut self) {
        let api = self.api.clone();
        let c = &mut self.catalog;
        match self.route.clone() {
            Route::Artist(id) => c.artists.retry(&api, &id, fetch_artist),
            Route::ArtistNamed(name) => c.named.retry(&api, &name, fetch_named),
            Route::Collection(kind, id) => c.collections.retry(&api, &(kind, id), fetch_collection),
            Route::Genre(id) => c.genre_pages.retry(&api, &id, fetch_genre),
            Route::Home
            | Route::Search
            | Route::Charts
            | Route::Library
            | Route::Mix(_)
            | Route::Account
            | Route::Admin(_)
            | Route::Settings
            | Route::Conclude(_)
            | Route::Notices
            | Route::Rooms
            | Route::Room(_) => {}
        }
    }

    pub fn toggle_all_songs(&mut self) {
        self.catalog.all_songs = !self.catalog.all_songs;
        want_page_art(self);
    }
}

// ---------------------------------------------------------------- words and shapes

/// "Album · 2024 · 50 bài · Sơn Tùng M-TP": what kind of thing a card is, in one line
/// (`collectionLine`).
pub fn collection_line(c: &Collection) -> String {
    let mut parts = vec![kind_label(c.kind).to_owned()];
    if let Some(year) = c.year {
        parts.push(year.to_string());
    }
    if let Some(n) = c.track_count.filter(|n| *n > 0) {
        parts.push(format!("{n} bài"));
    }
    if let Some(sub) = c.subtitle.as_deref().filter(|s| !s.is_empty()) {
        parts.push(sub.to_owned());
    }
    parts.join(" · ")
}

pub fn kind_label(kind: CollectionKind) -> &'static str {
    match kind {
        CollectionKind::Album => "Album",
        CollectionKind::Playlist => "Danh sách phát",
    }
}

/// "Album · 2015", or just the kind.
pub fn collection_eyebrow(kind: CollectionKind, year: Option<i32>) -> String {
    match year {
        Some(y) => format!("{} · {y}", kind_label(kind)),
        None => kind_label(kind).to_owned(),
    }
}

/// "Nghệ sĩ · 10,4 Tr người theo dõi".
pub fn artist_eyebrow(subscribers: &str) -> String {
    let subscribers = subscribers.trim();
    if subscribers.is_empty() {
        "Nghệ sĩ".to_owned()
    } else {
        format!("Nghệ sĩ · {subscribers}")
    }
}

/// Total length in words: "1 giờ 12 phút", "34 phút" (`totalLength`).
pub fn total_length(tracks: &[Track]) -> String {
    let seconds: f64 = tracks
        .iter()
        .map(|t| t.duration)
        .filter(|d| d.is_finite() && *d > 0.0)
        .fold(0.0, |sum, d| sum + d);
    let hours = (seconds / 3600.0).floor() as u64;
    let minutes = ((seconds % 3600.0) / 60.0).round() as u64;
    if hours > 0 {
        format!("{hours} giờ {minutes} phút")
    } else {
        format!("{minutes} phút")
    }
}

/// How many equal columns a grid takes at a window width, from Tailwind's breakpoints
/// (`sm` 640, `lg` 1024, `xl` 1280, `2xl` 1536): `steps` lists (min width, columns), widest last.
pub fn columns(window_w: f32, base: usize, steps: &[(f32, usize)]) -> usize {
    steps
        .iter()
        .filter(|(min, _)| window_w >= *min)
        .map(|(_, n)| *n)
        .next_back()
        .unwrap_or(base)
}

/// Fisher–Yates on a copy, from a seed (`shuffleUpcoming` with nothing playing).
pub fn shuffled<T: Clone>(items: &[T], seed: u64) -> Vec<T> {
    let mut out = items.to_vec();
    let mut x = seed | 1;
    for i in (1..out.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let j = (x % (i as u64 + 1)) as usize;
        out.swap(i, j);
    }
    out
}

fn seed() -> u64 {
    RandomState::new().hash_one(Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lead_artist_is_the_first_name_in_the_credit() {
        assert_eq!(lead_artist("MIN, Trúc Nhân"), "MIN");
        assert_eq!(lead_artist("Osad & Hà An Huy"), "Osad");
        assert_eq!(lead_artist("Sơn Tùng M-TP ft. Snoop Dogg"), "Sơn Tùng M-TP");
        assert_eq!(lead_artist("A feat B"), "A");
        assert_eq!(lead_artist("Đen x Chi Pu"), "Đen");
        assert_eq!(lead_artist("Wham!"), "Wham!");
        // `x` and `ft` only on their own, as the web's word boundaries have them.
        assert_eq!(lead_artist("Xuân Mai"), "Xuân Mai");
        assert_eq!(lead_artist("Lexx"), "Lexx");
        assert_eq!(lead_artist("Soft Cell"), "Soft Cell");
        assert_eq!(lead_artist(", nobody"), "");
    }

    fn track(id: &str, duration: f64) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            duration,
            ..Track::default()
        }
    }

    #[test]
    fn recent_searches_lead_with_the_newest_and_stay_unique() {
        let recent = vec!["Đen".to_owned(), "son tung".to_owned()];
        assert_eq!(
            remember(&recent, "  Sơn Tùng "),
            ["Sơn Tùng", "Đen", "son tung"]
        );
        assert_eq!(remember(&recent, "SON TUNG"), ["SON TUNG", "Đen"]);
        assert_eq!(remember(&recent, "   "), recent);
        let full: Vec<String> = (0..RECENT_LIMIT).map(|i| i.to_string()).collect();
        let next = remember(&full, "new");
        assert_eq!(next.len(), RECENT_LIMIT);
        assert_eq!(next[0], "new");
        assert!(!next.contains(&(RECENT_LIMIT - 1).to_string()));
    }

    #[test]
    fn stored_recent_searches_are_read_warily() {
        assert_eq!(parse_recent(r#"["a", 3, " b ", ""]"#), ["a", "b"]);
        assert!(parse_recent("not json").is_empty());
        assert_eq!(
            parse_recent(r#"["1","2","3","4","5","6","7","8","9"]"#).len(),
            RECENT_LIMIT
        );
    }

    #[test]
    fn suggestions_skip_what_is_typed_and_short_queries() {
        let terms = vec!["sơn tùng m-tp".to_owned(), "Sơn Tùng".to_owned()];
        assert_eq!(offered(&terms, "sơn tùng ", true), ["sơn tùng m-tp"]);
        assert!(offered(&terms, "s", true).is_empty());
        assert!(offered(&terms, "sơn", false).is_empty());
    }

    #[test]
    fn queries_shorter_than_two_characters_are_not_searched() {
        assert!(!searchable(""));
        assert!(!searchable("đ"));
        assert!(searchable("đe"));
    }

    #[test]
    fn filters_ask_for_what_they_show() {
        assert!(Filter::Artists.wants_tracks() && !Filter::Artists.shows_songs());
        assert!(Filter::All.wants_playlists() && Filter::All.wants_albums());
        assert!(!Filter::Songs.wants_albums());
        assert_eq!(Filter::All.preview(), 5);
        assert_eq!(Filter::Albums.preview(), usize::MAX);
    }

    #[test]
    fn a_source_keeps_the_last_answer_on_show_while_the_next_loads() {
        let mut source: Source<u32> = Source::default();
        assert!(matches!(source.view("ab"), Shown::Pending));
        source.shown = Some(("ab".into(), 7));
        assert!(matches!(
            source.view("ab"),
            Shown::Ready {
                data: 7,
                stale: false
            }
        ));
        assert!(matches!(
            source.view("abc"),
            Shown::Ready {
                data: 7,
                stale: true
            }
        ));
        source.failed = Some(("abc".into(), "Máy chủ đang gặp sự cố.".into()));
        assert!(matches!(source.view("abc"), Shown::Failed(_)));
    }

    #[test]
    fn kept_pages_forget_the_oldest() {
        let mut kept: Kept<u32, u32> = Kept {
            cap: 2,
            ..Kept::default()
        };
        kept.put(1, 1);
        kept.put(2, 2);
        kept.put(1, 10);
        kept.put(3, 3);
        assert_eq!(kept.get(&1), Some(&10));
        assert_eq!(kept.get(&2), None);
        assert_eq!(kept.get(&3), Some(&3));
    }

    #[test]
    fn cards_say_what_they_are_in_one_line() {
        let mut c = Collection {
            kind: CollectionKind::Album,
            year: Some(2015),
            subtitle: Some("Sơn Tùng M-TP".into()),
            ..Collection::default()
        };
        assert_eq!(collection_line(&c), "Album · 2015 · Sơn Tùng M-TP");
        c.kind = CollectionKind::Playlist;
        c.year = None;
        c.track_count = Some(58);
        c.subtitle = Some(String::new());
        assert_eq!(collection_line(&c), "Danh sách phát · 58 bài");
        assert_eq!(
            collection_eyebrow(CollectionKind::Album, Some(2015)),
            "Album · 2015"
        );
        assert_eq!(
            collection_eyebrow(CollectionKind::Playlist, None),
            "Danh sách phát"
        );
        assert_eq!(artist_eyebrow(""), "Nghệ sĩ");
        assert_eq!(artist_eyebrow("10,4 Tr"), "Nghệ sĩ · 10,4 Tr");
    }

    #[test]
    fn lengths_read_in_hours_and_minutes() {
        assert_eq!(total_length(&[track("a", 248.0)]), "4 phút");
        assert_eq!(
            total_length(&[track("a", 3600.0), track("b", 720.0)]),
            "1 giờ 12 phút"
        );
        assert_eq!(total_length(&[]), "0 phút");
    }

    #[test]
    fn columns_follow_the_breakpoints() {
        let steps = [(640.0, 3), (1024.0, 5), (1536.0, 7)];
        assert_eq!(columns(500.0, 2, &steps), 2);
        assert_eq!(columns(920.0, 2, &steps), 3);
        assert_eq!(columns(1280.0, 2, &steps), 5);
        assert_eq!(columns(1600.0, 2, &steps), 7);
    }

    #[test]
    fn shuffling_keeps_every_track_once() {
        let list: Vec<u32> = (0..50).collect();
        let a = shuffled(&list, 42);
        let mut sorted = a.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, list);
        assert_ne!(a, list);
        assert_eq!(a, shuffled(&list, 42));
        assert!(shuffled::<u32>(&[], 1).is_empty());
    }
}
