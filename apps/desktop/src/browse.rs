//! Home, mix and charts data (`apps/web/src/features/home`, `features/charts`): the loads
//! behind those pages, what the home page makes from the library, and the pure logic (mixes,
//! the week in numbers, greeting, text matching) ported from `mixes.ts`, `mixMemory.ts`,
//! `library/stats.ts`, `library/periods.ts` and `lib/format.ts`.
//!
//! The library-fed sections (recently played, Conclude, mixes, personalised suggestions,
//! "because you listened", the week strip) come from [`Home`], made again from the library,
//! its counts and its play log whenever one of them changes, not on every frame.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hash, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

use rune::{Color, Latest, LocalTime, TextEdit, Waker};

use crate::api::{
    Api, ApiError, Chart, ChartsOverview, Collection, Genres, Recommendations, Track,
};
use crate::app::{Load, Route, State};
use crate::art::Size;
use crate::library::disk::Disk;
use crate::library::model::HistoryEntry;
use crate::library::play_log::LoggedPlay;
use crate::library::stats::PlayStat;
use crate::library::taste::{self, Taste};

pub const DAY_MS: i64 = 86_400_000;

/// The chart regions, in the web app's order (`CHART_REGIONS` in `lib/api.ts`).
pub const CHART_REGIONS: &[(&str, &str)] = &[
    ("vn", "Việt Nam"),
    ("global", "Toàn cầu"),
    ("usuk", "US-UK"),
    ("kr", "Hàn Quốc"),
    ("cn", "Hoa Ngữ"),
    ("jp", "Nhật Bản"),
];

/// More of the world further down the home page (`MORE_REGIONS` in HomePage.tsx).
pub const MORE_REGIONS: &[(&str, &str)] = &[
    ("global", "Toàn cầu"),
    ("usuk", "US-UK"),
    ("kr", "Hàn Quốc"),
];

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ------------------------------------------------------------- the home page

/// "Vừa nghe" shows this many (`RECENT_COUNT`).
const RECENT_COUNT: usize = 12;
/// A shelf of suggestions (`SUGGESTION_COUNT`).
const SUGGESTION_COUNT: u32 = 20;
/// A fetched mix (`MIX_LENGTH` in MixPage.tsx).
const MIX_LENGTH: u32 = 40;

/// What the home page makes from the library (`HomePage.tsx`, `HomeExtras.tsx`).
#[derive(Default)]
pub struct Home {
    /// What it was made from, so it is made again only when that changes.
    made_for: Option<u64>,
    /// "Vừa nghe": the newest of the history. The first is the seed of "Vì bạn đã nghe".
    pub recent: Vec<Track>,
    pub mixes: Vec<MixCard>,
    /// The last seven days, or `None` without a play in them (`WeekSummary`).
    pub week: Option<WeekStats>,
    /// The Conclude in season when the page opened, and its most played tracks.
    pub season: Option<Period>,
    pub conclude: Vec<Track>,
}

/// The history's tracks the taste seeds from, in the history's order.
fn seed_tracks(history: &[HistoryEntry], taste: Option<&Taste>) -> Vec<Track> {
    let Some(taste) = taste else {
        return Vec::new();
    };
    history
        .iter()
        .filter(|e| taste.seeds.contains(&e.track.id))
        .map(|e| e.track.to_track())
        .collect()
}

/// Everything the home page is made from, in a number: it changes when any of it does.
fn home_inputs(s: &State) -> u64 {
    let lib = &s.library;
    let synced = lib.synced();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    lib.revision().hash(&mut h);
    // Reading the files at launch changes the library without a revision.
    synced.history.len().hash(&mut h);
    synced
        .history
        .first()
        .map(|e| (&e.track.id, e.played_at.to_bits()))
        .hash(&mut h);
    synced.favorites.len().hash(&mut h);
    synced.favorites.first().map(|t| &t.id).hash(&mut h);
    // A counted play moves its track to the front of the counts.
    lib.stats.len().hash(&mut h);
    lib.stats
        .first()
        .map(|st| (&st.track.id, st.count, st.last_played_at.to_bits()))
        .hash(&mut h);
    lib.play_log.revision().hash(&mut h);
    s.browse.opened_at_ms.hash(&mut h);
    s.browse.personal_mix.hash(&mut h);
    h.finish()
}

/// Makes the home page's library-fed parts again, and asks for their artwork.
fn remake_home(s: &mut State, inputs: u64) {
    let opened = s.browse.opened_at_ms;
    let lib = &s.library;
    let synced = lib.synced();
    // `useSnapshot(liveTaste, String(mix))`: the shelf keeps the taste it opened with until
    // "Làm mới", so a play does not remake it under the listener.
    if s.browse.taste.is_none() {
        s.browse.taste = taste::build_taste(&synced.history, &synced.favorites, opened as f64);
    }
    let recent: Vec<Track> = synced
        .history
        .iter()
        .take(RECENT_COUNT)
        .map(|e| e.track.to_track())
        .collect();
    let favorites: Vec<Track> = synced.favorites.iter().map(|t| t.to_track()).collect();
    let seeds = seed_tracks(&synced.history, s.browse.taste.as_ref());
    let mixes = mix_cards(&favorites, &lib.stats, &seeds, opened);
    // `readPlays(now - 60 * DAY, now)`: the week and the week before, with room to spare.
    let week = week_stats(&lib.play_log.between(opened - 60 * DAY_MS, opened), opened);
    let season = conclude_season(LocalTime::at(opened));
    let conclude = season.map_or_else(Vec::new, |period| {
        let (from, to) = period_range_ms(period);
        most_played(&lib.play_log.between(from, to - 1), 12)
    });
    s.browse.home = Home {
        made_for: Some(inputs),
        recent,
        mixes,
        week: (week.plays > 0).then_some(week),
        season,
        conclude,
    };

    let api = s.api.clone();
    let home = &s.browse.home;
    let mut wanted: Vec<(Option<String>, Size)> = Vec::new();
    for t in home.recent.iter().chain(&home.conclude) {
        wanted.push((t.thumbnail.clone(), Size::Tile));
    }
    for mix in &home.mixes {
        let art = mosaic_art(&mix.tracks);
        let size = if art.len() < 4 {
            Size::Tile
        } else {
            Size::Quarter
        };
        wanted.extend(art.into_iter().map(|url| (url, size)));
    }
    for (url, size) in wanted {
        s.art.want(&api, url.as_deref(), size);
    }
}

/// The covers a mosaic of `tracks` shows (`Mosaic`): the first four that have one.
fn mosaic_art(tracks: &[Track]) -> Vec<Option<String>> {
    tracks
        .iter()
        .filter(|t| t.thumbnail.is_some())
        .take(4)
        .map(|t| t.thumbnail.clone())
        .collect()
}

/// The artwork the home, mix, charts and library pages hand the aurora while nothing plays
/// (`usePageArt`): the seed's cover, else the chart's first; a mix's first track; the chart's
/// lead; an open playlist's first track, else the first favourite.
pub fn page_art(s: &State) -> Option<String> {
    match &s.route {
        Route::Home => s
            .browse
            .home
            .recent
            .first()
            .and_then(|t| t.thumbnail.clone())
            .or_else(|| {
                s.chart
                    .ready()
                    .and_then(|c| c.results.first())
                    .and_then(|t| t.thumbnail.clone())
            }),
        Route::Mix(id) => s
            .browse
            .mix
            .as_ref()
            .filter(|m| m.id == *id)
            .and_then(MixPage::tracks)
            .and_then(|t| t.first())
            .and_then(|t| t.thumbnail.clone()),
        // `ChartsPage`: the chart's lead.
        Route::Charts => s
            .browse
            .chart
            .ready()
            .and_then(|c| c.results.first())
            .and_then(|t| t.thumbnail.clone()),
        // `LibraryPage`: an open playlist's first track, else the first favourite.
        Route::Library => match s.library.open_playlist() {
            Some(p) => p.tracks.first().and_then(|t| t.thumbnail.clone()),
            None => s
                .library
                .data
                .synced
                .favorites
                .first()
                .and_then(|t| t.thumbnail.clone()),
        },
        // `ConcludePage`: the top track's picture.
        Route::Conclude(_) => s.conclude.page_art(),
        _ => None,
    }
}

// ---------------------------------------------------------------- the mix page

/// A mix opened as a page (`MixPage.tsx`).
pub struct MixPage {
    pub id: String,
    /// When the page opened: a mix is made for that day.
    pub now: i64,
    /// The mix as the page opened with it (`useSnapshot(live, id)`); `None` while the library
    /// has no such mix.
    pub card: Option<MixCard>,
    /// What the server made of a discover or artist mix, or what was kept of it today.
    pub fetched: Load<Vec<Track>>,
}

impl MixPage {
    /// `Math.floor(now / DAY)`: the day a mix is made for and kept under.
    pub fn day(&self) -> i64 {
        self.now.div_euclid(DAY_MS)
    }

    /// What the page lists, once there is something to.
    pub fn tracks(&self) -> Option<&[Track]> {
        let card = self.card.as_ref()?;
        if card.kind.fetched() {
            self.fetched.ready().map(Vec::as_slice)
        } else {
            Some(&card.tracks)
        }
    }
}

/// `mixMemory.ts`: the mixes fetched today (`musify.mixes.v1` on the web).
const MIXES_FILE: &str = "mixes.json";

/// The mix `id` as the library makes it now, and the taste it is made from.
fn live_mix(s: &State, id: &str, now: i64) -> (Option<Taste>, Option<MixCard>) {
    let synced = s.library.synced();
    let taste = taste::build_taste(&synced.history, &synced.favorites, now as f64);
    let seeds = seed_tracks(&synced.history, taste.as_ref());
    let favorites: Vec<Track> = synced.favorites.iter().map(|t| t.to_track()).collect();
    let card = mix_cards(&favorites, &s.library.stats, &seeds, now)
        .into_iter()
        .find(|c| c.id == id);
    (taste, card)
}

fn arrive_mix(s: &mut State, id: String) {
    s.browse.mix = Some(MixPage {
        id,
        now: now_ms(),
        card: None,
        fetched: Load::Idle,
    });
    take_mix_card(s);
}

/// Takes the mix for the page once the library has it, and starts making it.
fn take_mix_card(s: &mut State) {
    let Some(page) = s.browse.mix.as_ref().filter(|m| m.card.is_none()) else {
        return;
    };
    let (taste, card) = live_mix(s, &page.id, page.now);
    let Some(card) = card else { return };
    let fetched = card.kind.fetched();
    if let Some(page) = s.browse.mix.as_mut() {
        page.card = Some(card);
    }
    if fetched {
        make_mix(s, taste);
    }
    want_mix_art(s);
}

/// A discover or artist mix: today's if it was made already, else asked of the server.
fn make_mix(s: &mut State, taste: Option<Taste>) {
    let Some(page) = s.browse.mix.as_ref() else {
        return;
    };
    let (id, day) = (page.id.clone(), page.day());
    let Some(card) = page.card.clone() else {
        return;
    };
    let made = s
        .browse
        .made
        .get(&id)
        .filter(|(d, _)| *d == day)
        .map(|(_, tracks)| tracks.clone())
        .or_else(|| s.browse.kept_mix(&id, day));
    if let Some(page) = s.browse.mix.as_mut() {
        page.fetched = match &made {
            Some(tracks) => Load::Ready(tracks.clone()),
            None => Load::Loading,
        };
    }
    if let Some(tracks) = made {
        s.browse.made.insert(id, (day, tracks));
        return;
    }
    let api = s.api.clone();
    s.browse.mix_w.request((), move |()| {
        let made = fetch_mix(&api, &card, taste.as_ref(), day);
        (id, day, made)
    });
}

/// "Thử lại" after a mix could not be made.
pub fn retry_mix(s: &mut State) {
    let Some(page) = s.browse.mix.as_ref() else {
        return;
    };
    let (taste, _) = live_mix(s, &page.id, page.now);
    make_mix(s, taste);
}

/// Some mixes are the listener's own tracks, some ask the server for more (`make`).
fn fetch_mix(
    api: &Api,
    card: &MixCard,
    taste: Option<&Taste>,
    day: i64,
) -> Result<Vec<Track>, ApiError> {
    match (card.kind, taste, card.tracks.first()) {
        (MixKind::Discover, Some(t), _) => Ok(api
            .personalized(
                &t.seeds,
                &t.artists,
                &t.genres,
                &t.exclude,
                MIX_LENGTH,
                u32::try_from(day).unwrap_or(0),
            )?
            .results),
        (MixKind::Artist, _, Some(lead)) => {
            let radio = api.recommendations(&lead.id, MIX_LENGTH)?;
            // The artist's own favourites lead, then the radio, mixed in.
            let mut seen = HashSet::new();
            Ok(card
                .tracks
                .iter()
                .take(8)
                .chain(radio.results.iter())
                .filter(|t| seen.insert(t.id.clone()))
                .cloned()
                .collect())
        }
        _ => Ok(card.tracks.clone()),
    }
}

/// Covers for the mix page: the mosaic and the rows.
fn want_mix_art(s: &mut State) {
    let Some(tracks) = s.browse.mix.as_ref().and_then(MixPage::tracks) else {
        return;
    };
    let art = mosaic_art(tracks);
    let single = art.len() < 4;
    let rows: Vec<Option<String>> = tracks.iter().map(|t| t.thumbnail.clone()).collect();
    let api = s.api.clone();
    for url in art {
        s.art.want(
            &api,
            url.as_deref(),
            if single { Size::Cover } else { Size::Quarter },
        );
    }
    for url in rows {
        s.art.want(&api, url.as_deref(), Size::Thumb);
    }
}

/// "Phát" and "Trộn bài" on the mix page (`CollectionView`): the list in order with shuffle
/// off, or from a random track with shuffle on.
pub fn play_mix(s: &mut State, shuffle: bool) {
    let Some(tracks) = list_for(s, "mix").filter(|t| !t.is_empty()) else {
        return;
    };
    let start = if shuffle {
        (std::collections::hash_map::RandomState::new().hash_one(now_ms()) as usize) % tracks.len()
    } else {
        0
    };
    if s.playback.shuffle != shuffle {
        s.playback.toggle_shuffle();
    }
    s.play_tracks(tracks, start);
}

// ------------------------------------------------------------------- mixes

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixKind {
    Discover,
    Repeat,
    Favorites,
    Throwback,
    Artist,
}

impl MixKind {
    /// Made by the server from the listener's taste or an artist, rather than of their tracks.
    pub fn fetched(self) -> bool {
        matches!(self, MixKind::Discover | MixKind::Artist)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixCard {
    /// Its address: `discover`, `artist-<name>`…
    pub id: String,
    pub kind: MixKind,
    pub title: String,
    /// What it is made from, in a line.
    pub subtitle: String,
    /// Known before anything is fetched: the cover, and local mixes in full.
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FavouriteArtist {
    pub name: String,
    pub seed: Track,
    pub tracks: Vec<Track>,
}

/// Shuffles the same way all day, so a mix does not change under the listener.
pub fn daily_shuffle<T: Clone>(items: &[T], now: i64, salt: u32) -> Vec<T> {
    let day = now.div_euclid(DAY_MS) as u32;
    let mut seed = day
        .wrapping_mul(2_654_435_761)
        .wrapping_add(salt.wrapping_mul(40_503));
    let mut random = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed) / 4_294_967_296.0
    };
    let mut copy = items.to_vec();
    for index in (1..copy.len()).rev() {
        let other = (random() * (index + 1) as f64) as usize;
        copy.swap(index, other);
    }
    copy
}

/// Played most in the last 30 days: what the listener has on repeat.
pub fn on_repeat(stats: &[PlayStat], now: i64, limit: usize) -> Vec<Track> {
    let month = 30.0 * DAY_MS as f64;
    let mut kept: Vec<&PlayStat> = stats
        .iter()
        .filter(|s| s.count >= 2 && now as f64 - s.last_played_at <= month)
        .collect();
    kept.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then(b.last_played_at.total_cmp(&a.last_played_at))
    });
    kept.into_iter()
        .take(limit)
        .map(|s| s.track.to_track())
        .collect()
}

/// Loved once (played three times or more) but not heard for a month.
pub fn throwback(stats: &[PlayStat], now: i64, limit: usize) -> Vec<Track> {
    let month = 30.0 * DAY_MS as f64;
    let mut kept: Vec<&PlayStat> = stats
        .iter()
        .filter(|s| s.count >= 3 && now as f64 - s.last_played_at > month)
        .collect();
    kept.sort_by_key(|a| std::cmp::Reverse(a.count));
    kept.into_iter()
        .take(limit)
        .map(|s| s.track.to_track())
        .collect()
}

/// The listener's most played artists, by plays, best track as the seed.
pub fn favourite_artists(stats: &[PlayStat], limit: usize) -> Vec<FavouriteArtist> {
    struct Entry {
        name: String,
        plays: u64,
        tracks: Vec<PlayStat>,
    }
    let mut by_key: HashMap<String, Entry> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for stat in stats {
        let Some(lead) = credited_artists(&stat.track.artist).first().cloned() else {
            continue;
        };
        let key = artist_key(&lead);
        if !by_key.contains_key(&key) {
            order.push(key.clone());
            by_key.insert(
                key.clone(),
                Entry {
                    name: lead,
                    plays: 0,
                    tracks: Vec::new(),
                },
            );
        }
        let entry = by_key.get_mut(&key).expect("just inserted");
        entry.plays += stat.count;
        entry.tracks.push(stat.clone());
    }
    let mut entries: Vec<Entry> = order
        .into_iter()
        .filter_map(|k| by_key.remove(&k))
        .filter(|e| e.plays >= 3)
        .collect();
    entries.sort_by_key(|a| std::cmp::Reverse(a.plays));
    entries.truncate(limit);
    entries
        .into_iter()
        .filter_map(|mut e| {
            e.tracks.sort_by_key(|a| std::cmp::Reverse(a.count));
            let seed = e.tracks.first()?.track.to_track();
            Some(FavouriteArtist {
                name: e.name,
                seed,
                tracks: e.tracks.iter().map(|s| s.track.to_track()).collect(),
            })
        })
        .collect()
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The mixes worth offering, best first. Mixes with too little in them are left out.
pub fn mix_cards(
    favorites: &[Track],
    stats: &[PlayStat],
    personal_seeds: &[Track],
    now: i64,
) -> Vec<MixCard> {
    let mut cards = Vec::new();
    if !personal_seeds.is_empty() {
        cards.push(MixCard {
            id: "discover".into(),
            kind: MixKind::Discover,
            title: "Mix khám phá".into(),
            subtitle: "Bài mới hợp gu của bạn".into(),
            tracks: personal_seeds.to_vec(),
        });
    }
    let repeat = on_repeat(stats, now, 40);
    if repeat.len() >= 4 {
        cards.push(MixCard {
            id: "repeat".into(),
            kind: MixKind::Repeat,
            title: "Nghe lại".into(),
            subtitle: "Những bài bạn nghe nhiều nhất tháng này".into(),
            tracks: repeat,
        });
    }
    if favorites.len() >= 4 {
        cards.push(MixCard {
            id: "favorites".into(),
            kind: MixKind::Favorites,
            title: "Mix yêu thích".into(),
            subtitle: "Bài bạn yêu thích, xếp lại mỗi ngày".into(),
            tracks: daily_shuffle(favorites, now, 0)
                .into_iter()
                .take(60)
                .collect(),
        });
    }
    for artist in favourite_artists(stats, 2) {
        cards.push(MixCard {
            id: format!("artist-{}", percent_encode(&artist.name)),
            kind: MixKind::Artist,
            title: format!("Mix {}", artist.name),
            subtitle: format!("{} và những nghệ sĩ tương tự", artist.name),
            tracks: artist.tracks,
        });
    }
    let old = throwback(stats, now, 40);
    if old.len() >= 4 {
        cards.push(MixCard {
            id: "throwback".into(),
            kind: MixKind::Throwback,
            title: "Hoài niệm".into(),
            subtitle: "Những bài bạn từng nghe mãi, lâu rồi chưa mở lại".into(),
            tracks: old,
        });
    }
    cards
}

/// Today's mixes from what was stored; anything from another day, or damaged, is dropped
/// (`parseKept` in `mixMemory.ts`).
pub fn parse_kept(stored: Option<&serde_json::Value>, day: i64) -> HashMap<String, Vec<Track>> {
    let mut mixes = HashMap::new();
    let Some(stored) = stored else { return mixes };
    if stored.get("day").and_then(serde_json::Value::as_i64) != Some(day) {
        return mixes;
    }
    let Some(obj) = stored.get("mixes").and_then(serde_json::Value::as_object) else {
        return mixes;
    };
    let is_track = |v: &serde_json::Value| {
        v.get("id").is_some_and(|x| x.is_string()) && v.get("title").is_some_and(|x| x.is_string())
    };
    for (id, tracks) in obj {
        let Some(list) = tracks.as_array() else {
            continue;
        };
        if list.is_empty() || !list.iter().all(is_track) {
            continue;
        }
        let parsed: Vec<Track> = list
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect();
        if parsed.len() == list.len() {
            mixes.insert(id.clone(), parsed);
        }
    }
    mixes
}

/// The tracks heard most often in a list of timed plays, most first; ties to the latest.
pub fn most_played(plays: &[LoggedPlay], limit: usize) -> Vec<Track> {
    struct Tally {
        track: Track,
        count: usize,
        last: i64,
    }
    let mut tallies: Vec<Tally> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for play in plays {
        match at.get(play.track.id.as_str()) {
            Some(&i) => {
                let t = &mut tallies[i];
                t.count += 1;
                if play.at >= t.last {
                    t.track = play.track.clone();
                    t.last = play.at;
                }
            }
            None => {
                at.insert(&play.track.id, tallies.len());
                tallies.push(Tally {
                    track: play.track.clone(),
                    count: 1,
                    last: play.at,
                });
            }
        }
    }
    tallies.sort_by(|a, b| b.count.cmp(&a.count).then(b.last.cmp(&a.last)));
    tallies.into_iter().take(limit).map(|t| t.track).collect()
}

// ------------------------------------------------------------ the week strip

#[derive(Clone, Debug, PartialEq)]
pub struct WeekStats {
    pub seconds: f64,
    pub plays: usize,
    pub change: Option<f64>,
    pub top_artist: Option<String>,
    pub top_track: Option<Track>,
    pub streak: usize,
}

fn local_day(at: i64) -> i64 {
    let lt = LocalTime::at(at);
    (at.div_euclid(1000) + i64::from(lt.offset)).div_euclid(86_400)
}

/// A track of unknown length counts as three and a half minutes.
fn length_of(track: &Track) -> f64 {
    if track.duration > 0.0 {
        track.duration
    } else {
        210.0
    }
}

pub fn week_stats(plays: &[LoggedPlay], now: i64) -> WeekStats {
    let week_start = now - 7 * DAY_MS;
    let this_week: Vec<&LoggedPlay> = plays
        .iter()
        .filter(|p| p.at > week_start && p.at <= now)
        .collect();
    let last_week: Vec<&LoggedPlay> = plays
        .iter()
        .filter(|p| p.at > week_start - 7 * DAY_MS && p.at <= week_start)
        .collect();
    let seconds = this_week.iter().map(|p| length_of(&p.track)).sum::<f64>();
    let before = last_week.iter().map(|p| length_of(&p.track)).sum::<f64>();

    // First-heard order is kept so ties go to whoever was heard first, as on the web.
    let mut artists: Vec<(String, String, usize)> = Vec::new();
    let mut tracks: Vec<(String, Track, usize)> = Vec::new();
    for play in &this_week {
        for name in credited_artists(&play.track.artist) {
            let key = artist_key(&name);
            match artists.iter_mut().find(|(k, _, _)| *k == key) {
                Some((_, _, count)) => *count += 1,
                None => artists.push((key, name, 1)),
            }
        }
        match tracks.iter_mut().find(|(id, _, _)| *id == play.track.id) {
            Some((_, _, count)) => *count += 1,
            None => tracks.push((play.track.id.clone(), play.track.clone(), 1)),
        }
    }
    artists.sort_by_key(|a| std::cmp::Reverse(a.2));
    tracks.sort_by_key(|a| std::cmp::Reverse(a.2));

    let days: HashSet<i64> = plays.iter().map(|p| local_day(p.at)).collect();
    let today = local_day(now);
    let mut day = if days.contains(&today) {
        today
    } else {
        today - 1
    };
    let mut streak = 0;
    while days.contains(&day) {
        streak += 1;
        day -= 1;
    }

    WeekStats {
        seconds,
        plays: this_week.len(),
        change: if before > 0.0 {
            Some((seconds - before) / before)
        } else {
            None
        },
        top_artist: artists.first().map(|(_, name, _)| name.clone()),
        top_track: tracks.first().map(|(_, track, _)| track.clone()),
        streak,
    }
}

/// "45 phút", "3 giờ 20 phút", "2 ngày 4 giờ" (`formatListening` in stats.ts).
pub fn format_listening(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0).floor() as i64;
    if minutes < 60 {
        return format!("{minutes} phút");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return if minutes % 60 == 0 {
            format!("{hours} giờ")
        } else {
            format!("{hours} giờ {} phút", minutes % 60)
        };
    }
    let days = hours / 24;
    if hours % 24 == 0 {
        format!("{days} ngày")
    } else {
        format!("{days} ngày {} giờ", hours % 24)
    }
}

// ------------------------------------------------------------- text helpers

/// Where a separator of `credit.split(/,|&|\bft\.?|\bfeat\.?|\bx\b/i)` that starts exactly at
/// `at` ends. `\b` is JavaScript's ASCII one: "Đft" splits, "Craft" does not.
fn credit_separator_at(text: &[char], at: usize) -> Option<usize> {
    let word = |i: usize| {
        text.get(i)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
    };
    let starts_word = at == 0 || !word(at - 1);
    let is = |i: usize, letter: char| text.get(i).is_some_and(|c| c.eq_ignore_ascii_case(&letter));
    let dot = |i: usize| if text.get(i) == Some(&'.') { i + 1 } else { i };
    match text.get(at)? {
        ',' | '&' => Some(at + 1),
        _ if !starts_word => None,
        _ if is(at, 'f') && is(at + 1, 't') => Some(dot(at + 2)),
        _ if is(at, 'f') && is(at + 1, 'e') && is(at + 2, 'a') && is(at + 3, 't') => {
            Some(dot(at + 4))
        }
        _ if is(at, 'x') && !word(at + 1) => Some(at + 1),
        _ => None,
    }
}

/// Everyone credited on a track: "MIN, Trúc Nhân" and "A ft. B" are two artists each
/// (`creditedArtists` in stats.ts).
pub fn credited_artists(credit: &str) -> Vec<String> {
    let text: Vec<char> = credit.chars().collect();
    let mut parts: Vec<String> = Vec::new();
    let (mut p, mut q) = (0, 0);
    while q < text.len() {
        match credit_separator_at(&text, q) {
            Some(end) => {
                parts.push(text[p..q].iter().collect());
                p = end;
                q = end;
            }
            None => q += 1,
        }
    }
    parts.push(text[p..].iter().collect());
    parts
        .iter()
        .map(|part| part.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// Lower-cased with Vietnamese tone and vowel marks removed: "Sơn Tùng" -> "son tung".
/// NFC text is folded by table; combining marks (U+0300..U+036F) are dropped.
pub fn fold_text(text: &str) -> String {
    const A: &str = "àáảãạăằắẳẵặâầấẩẫậäåāạảấầẩẫậắằẳẵặ";
    const E: &str = "èéẻẽẹêềếểễệëēẹẻẽếềểễệ";
    const I: &str = "ìíỉĩịïīìíỉĩị";
    const O: &str = "òóỏõọôồốổỗộơờớởỡọöōọỏốồổỗộớờởỡợ";
    const U: &str = "ùúủũụưừứửữựüūụủứừửữự";
    const Y: &str = "ỳýỷỹỵÿỳýỷỹỵ";
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if ('\u{0300}'..='\u{036f}').contains(&c) {
            continue;
        }
        for lower in c.to_lowercase() {
            if ('\u{0300}'..='\u{036f}').contains(&lower) {
                continue;
            }
            let mapped = if A.contains(lower) {
                'a'
            } else if E.contains(lower) {
                'e'
            } else if I.contains(lower) {
                'i'
            } else if O.contains(lower) {
                'o'
            } else if U.contains(lower) {
                'u'
            } else if Y.contains(lower) {
                'y'
            } else if lower == 'đ' || lower == 'ð' {
                'd'
            } else if lower == 'ñ' {
                'n'
            } else if lower == 'ç' {
                'c'
            } else if lower == 'ş' {
                's'
            } else {
                lower
            };
            out.push(mapped);
        }
    }
    out
}

/// One key per artist however the credit is spelled (`artistKey` in stats.ts).
pub fn artist_key(name: &str) -> String {
    fold_text(name)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `haystack` contains `needle`, ignoring case and diacritics. An empty needle matches.
pub fn matches_text(haystack: &str, needle: &str) -> bool {
    let folded = fold_text(needle.trim());
    folded.is_empty() || fold_text(haystack).contains(&folded)
}

/// "Chào buổi sáng" and so on, by the listener's clock (`greeting` in mixes.ts).
pub fn greeting(hour: u32) -> &'static str {
    if hour < 5 {
        "Khuya rồi"
    } else if hour < 11 {
        "Chào buổi sáng"
    } else if hour < 14 {
        "Chào buổi trưa"
    } else if hour < 18 {
        "Chào buổi chiều"
    } else {
        "Chào buổi tối"
    }
}

/// The whole list shuffled, as the charts page's "Trộn bài" shuffles it
/// (`shuffleUpcoming(tracks, null)` in the web player queue).
pub fn shuffle_upcoming(tracks: &[Track], seed: u64) -> Vec<Track> {
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize
    };
    let mut copy = tracks.to_vec();
    for index in (1..copy.len()).rev() {
        let other = next() % (index + 1);
        copy.swap(index, other);
    }
    copy
}

/// A "#rrggbb" colour (a genre tile's) as a Rune colour, for its lit glow behind glass.
pub fn parse_hex_color(hex: &str) -> Color {
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    if digits.len() != 6 {
        return Color::TRANSPARENT;
    }
    let byte = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).unwrap_or(0);
    let linear = |v: u8| -> f32 {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Color {
        r: linear(byte(0)),
        g: linear(byte(2)),
        b: linear(byte(4)),
        a: 1.0,
    }
}

pub fn with_alpha(mut c: Color, a: f32) -> Color {
    c.a = a;
    c
}

// ------------------------------------------------------------------- periods

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Year(i32),
    Month { year: i32, month: u32 },
}

impl Period {
    pub fn label(self) -> String {
        match self {
            Period::Year(y) => format!("Năm {y}"),
            Period::Month { month, .. } => format!("Tháng {month}"),
        }
    }
}

pub(crate) fn days_from_civil(y_in: i64, m: u32, d: u32) -> i64 {
    let y_adj = if m <= 2 { y_in - 1 } else { y_in };
    let era = y_adj.div_euclid(400);
    let yoe = y_adj.rem_euclid(400);
    let mp = if m > 2 {
        i64::from(m) - 3
    } else {
        i64::from(m) + 9
    };
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn period_range_ms(period: Period) -> (i64, i64) {
    let (from_y, from_m, to_y, to_m) = match period {
        Period::Year(y) => (i64::from(y), 1, i64::from(y) + 1, 1),
        Period::Month { year, month } => {
            let y = i64::from(year);
            if month == 12 {
                (y, 12, y + 1, 1)
            } else {
                (y, month, y, month + 1)
            }
        }
    };
    let from_days = days_from_civil(from_y, from_m, 1);
    let to_days = days_from_civil(to_y, to_m, 1);
    // The offset at midday of the first day; a change inside the period is ignored.
    let offset_at =
        |days: i64| -> i64 { i64::from(LocalTime::at(days * DAY_MS + DAY_MS / 2).offset) * 1000 };
    (
        from_days * DAY_MS - offset_at(from_days),
        to_days * DAY_MS - offset_at(to_days),
    )
}

/// When the home page offers a Conclude (`concludeSeason` in periods.ts).
pub fn conclude_season(local: LocalTime) -> Option<Period> {
    if local.month == 12 {
        Some(Period::Year(local.year))
    } else if local.month == 1 {
        Some(Period::Year(local.year - 1))
    } else if local.day <= 7 {
        // January is a year's season, so last month is always in this year.
        Some(Period::Month {
            year: local.year,
            month: local.month - 1,
        })
    } else {
        None
    }
}

// ------------------------------------------------------------------ countries

/// A country code in Vietnamese (`Intl.DisplayNames(['vi'], region)` on the web;
/// there is no ICU here, so the codes YouTube Music offers are listed by hand).
pub fn country_name(code: &str) -> String {
    let name = match code.to_ascii_uppercase().as_str() {
        "AE" => "Các Tiểu Vương quốc Ả Rập Thống nhất",
        "AR" => "Argentina",
        "AT" => "Áo",
        "AU" => "Úc",
        "BE" => "Bỉ",
        "BO" => "Bolivia",
        "BR" => "Brazil",
        "CA" => "Canada",
        "CH" => "Thụy Sĩ",
        "CL" => "Chile",
        "CN" => "Trung Quốc",
        "CO" => "Colombia",
        "CR" => "Costa Rica",
        "CZ" => "Séc",
        "DE" => "Đức",
        "DK" => "Đan Mạch",
        "DO" => "Cộng hòa Dominica",
        "EC" => "Ecuador",
        "EE" => "Estonia",
        "EG" => "Ai Cập",
        "ES" => "Tây Ban Nha",
        "FI" => "Phần Lan",
        "FR" => "Pháp",
        "GB" => "Vương quốc Anh",
        "GT" => "Guatemala",
        "HK" => "Hồng Kông",
        "HN" => "Honduras",
        "HU" => "Hungary",
        "ID" => "Indonesia",
        "IE" => "Ireland",
        "IL" => "Israel",
        "IN" => "Ấn Độ",
        "IS" => "Iceland",
        "IT" => "Ý",
        "JP" => "Nhật Bản",
        "KE" => "Kenya",
        "KR" => "Hàn Quốc",
        "LU" => "Luxembourg",
        "MX" => "Mexico",
        "MY" => "Malaysia",
        "NG" => "Nigeria",
        "NI" => "Nicaragua",
        "NL" => "Hà Lan",
        "NO" => "Na Uy",
        "NZ" => "New Zealand",
        "PA" => "Panama",
        "PE" => "Peru",
        "PH" => "Philippines",
        "PL" => "Ba Lan",
        "PT" => "Bồ Đào Nha",
        "PY" => "Paraguay",
        "RO" => "Romania",
        "RS" => "Serbia",
        "RU" => "Nga",
        "SA" => "Ả Rập Xê Út",
        "SE" => "Thụy Điển",
        "SG" => "Singapore",
        "SV" => "El Salvador",
        "TH" => "Thái Lan",
        "TR" => "Thổ Nhĩ Kỳ",
        "TW" => "Đài Loan",
        "TZ" => "Tanzania",
        "UA" => "Ukraine",
        "UG" => "Uganda",
        "US" => "Hoa Kỳ",
        "UY" => "Uruguay",
        "VN" => "Việt Nam",
        "ZA" => "Nam Phi",
        "ZW" => "Zimbabwe",
        _ => return code.to_owned(),
    };
    name.to_owned()
}

/// Country codes sorted by their Vietnamese name, as the web sorts them.
pub fn sorted_countries(countries: &[String]) -> Vec<String> {
    let mut codes = countries.to_vec();
    codes.sort_by(|a, b| {
        fold_text(&country_name(a))
            .cmp(&fold_text(&country_name(b)))
            .then(a.cmp(b))
    });
    codes
}

// ---------------------------------------------------------------------- state

pub struct Browse {
    pub genres: Load<Genres>,
    pub new_releases: Load<Vec<Collection>>,
    /// The home page's further regions, in MORE_REGIONS order.
    pub more: [Load<Chart>; 3],
    /// The charts page's own chart (100 tracks; the page slices it).
    pub chart: Load<Chart>,
    pub chart_region: String,
    pub chart_limit: usize,
    pub chart_filter: TextEdit,
    pub overview: Load<ChartsOverview>,
    pub country: String,
    pub country_open: bool,
    /// "Gợi ý cho bạn". While "Làm mới" fetches another, the last one stays on the shelf.
    pub personal: Load<Recommendations>,
    pub personal_fetching: bool,
    personal_key: String,
    /// How many times "Làm mới" was pressed: the server's shuffle seed.
    pub personal_mix: u32,
    pub for_you: Load<Recommendations>,
    pub for_you_key: String,
    /// When the home page opened: the greeting, the daily mixes, the week strip and the
    /// Conclude season are judged from then, as the web's page judges them from its mount.
    pub opened_at_ms: i64,
    /// The taste the suggestions shelf was made for (`useSnapshot`); see `remake_home`.
    pub taste: Option<Taste>,
    pub home: Home,
    /// The mix page open now, or last.
    pub mix: Option<MixPage>,
    /// Mixes fetched this session, by id, with the day they were made for (the web's query
    /// cache, which never goes stale for a mix).
    made: HashMap<String, (i64, Vec<Track>)>,
    mix_disk: Option<Disk>,
    /// The page the last poll saw, so arriving on one is noticed whichever way it came.
    seen: Option<Route>,
    genres_w: Latest<Result<Genres, ApiError>>,
    new_w: Latest<Result<Vec<Collection>, ApiError>>,
    more_w: [Latest<Result<Chart, ApiError>>; 3],
    chart_w: Latest<Result<Chart, ApiError>>,
    overview_w: Latest<Result<ChartsOverview, ApiError>>,
    personal_w: Latest<Result<Recommendations, ApiError>>,
    foryou_w: Latest<Result<Recommendations, ApiError>>,
    mix_w: Latest<(String, i64, Result<Vec<Track>, ApiError>)>,
}

impl Default for Browse {
    fn default() -> Self {
        Self {
            genres: Load::Idle,
            new_releases: Load::Idle,
            more: std::array::from_fn(|_| Load::Idle),
            chart: Load::Idle,
            chart_region: "vn".into(),
            chart_limit: 50,
            chart_filter: TextEdit::default(),
            overview: Load::Idle,
            country: "VN".into(),
            country_open: false,
            personal: Load::Idle,
            personal_fetching: false,
            personal_key: String::new(),
            personal_mix: 0,
            for_you: Load::Idle,
            for_you_key: String::new(),
            opened_at_ms: now_ms(),
            taste: None,
            home: Home::default(),
            mix: None,
            made: HashMap::new(),
            mix_disk: None,
            seen: None,
            genres_w: Latest::default(),
            new_w: Latest::default(),
            more_w: std::array::from_fn(|_| Latest::default()),
            chart_w: Latest::default(),
            overview_w: Latest::default(),
            personal_w: Latest::default(),
            foryou_w: Latest::default(),
            mix_w: Latest::default(),
        }
    }
}

impl Browse {
    pub fn setup(&mut self, waker: Waker) {
        self.genres_w.set_waker(waker.clone());
        self.new_w.set_waker(waker.clone());
        for worker in &mut self.more_w {
            worker.set_waker(waker.clone());
        }
        self.chart_w.set_waker(waker.clone());
        self.overview_w.set_waker(waker.clone());
        self.personal_w.set_waker(waker.clone());
        self.foryou_w.set_waker(waker.clone());
        self.mix_w.set_waker(waker);
    }

    /// Everything both pages show, asked for once at launch.
    pub fn load_all(&mut self, api: &Api) {
        self.load_genres(api);
        self.load_new(api);
        for i in 0..self.more_w.len() {
            self.load_more(api, i);
        }
        self.load_chart(api);
        self.load_overview(api);
    }

    pub fn load_genres(&mut self, api: &Api) {
        self.genres = Load::Loading;
        let api = api.clone();
        self.genres_w.request((), move |()| api.genres());
    }

    pub fn load_new(&mut self, api: &Api) {
        self.new_releases = Load::Loading;
        let api = api.clone();
        self.new_w.request((), move |()| api.new_releases());
    }

    pub fn load_more(&mut self, api: &Api, index: usize) {
        self.more[index] = Load::Loading;
        let region = MORE_REGIONS[index].0.to_owned();
        let api = api.clone();
        self.more_w[index].request((), move |()| api.chart_n(&region, 100));
    }

    pub fn load_chart(&mut self, api: &Api) {
        self.chart = Load::Loading;
        let region = self.chart_region.clone();
        let api = api.clone();
        self.chart_w
            .request((), move |()| api.chart_n(&region, 100));
    }

    pub fn set_chart_region(&mut self, api: &Api, region: &str) {
        if region == self.chart_region && self.chart.ready().is_some() {
            return;
        }
        self.chart_region = region.to_owned();
        self.load_chart(api);
    }

    pub fn load_overview(&mut self, api: &Api) {
        self.overview = Load::Loading;
        let country = self.country.clone();
        let api = api.clone();
        self.overview_w
            .request((), move |()| api.charts_overview(&country));
    }

    pub fn set_country(&mut self, api: &Api, country: &str) {
        self.country = country.to_owned();
        self.country_open = false;
        self.load_overview(api);
    }

    /// "Làm mới": another mix, of the taste as it is by now.
    pub fn refresh_personal(&mut self) {
        if self.personal_fetching {
            return;
        }
        self.personal_mix += 1;
        self.taste = None;
    }

    fn ensure_personal(&mut self, api: &Api) -> bool {
        let Some(t) = &self.taste else {
            return false;
        };
        let key = format!("{}|{}", t.signature, self.personal_mix);
        if key == self.personal_key {
            return false;
        }
        self.personal_key = key;
        self.personal_fetching = true;
        // `keepPreviousData`: the shelf shows what it had until the new mix arrives.
        if self.personal.ready().is_none() {
            self.personal = Load::Loading;
        }
        let (seeds, artists, genres, exclude, mix) = (
            t.seeds.clone(),
            t.artists.clone(),
            t.genres.clone(),
            t.exclude.clone(),
            self.personal_mix,
        );
        let api = api.clone();
        self.personal_w.request((), move |()| {
            api.personalized(&seeds, &artists, &genres, &exclude, SUGGESTION_COUNT, mix)
        });
        true
    }

    fn ensure_for_you(&mut self, api: &Api) -> bool {
        let Some(seed) = self.home.recent.first() else {
            return false;
        };
        if seed.id == self.for_you_key {
            return false;
        }
        self.for_you_key = seed.id.clone();
        self.for_you = Load::Loading;
        let track_id = seed.id.clone();
        let api = api.clone();
        self.foryou_w
            .request((), move |()| api.recommendations(&track_id, 20));
        true
    }

    fn mix_disk(&mut self) -> &Disk {
        self.mix_disk.get_or_insert_with(Disk::open)
    }

    /// `keptMix`: today's copy of a mix, if this device made it already.
    fn kept_mix(&mut self, id: &str, day: i64) -> Option<Vec<Track>> {
        parse_kept(self.mix_disk().read(MIXES_FILE).as_ref(), day).remove(id)
    }

    /// `keepMix`: keeps a mix for the rest of the day; another day's are dropped.
    fn keep_mix(&mut self, id: &str, day: i64, tracks: &[Track]) {
        if tracks.is_empty() {
            return;
        }
        let disk = self.mix_disk().clone();
        let mut mixes: serde_json::Map<String, serde_json::Value> =
            parse_kept(disk.read(MIXES_FILE).as_ref(), day)
                .into_iter()
                .map(|(id, kept)| (id, tracks_json(&kept)))
                .collect();
        mixes.insert(id.to_owned(), tracks_json(tracks));
        let stored = serde_json::json!({ "day": day, "mixes": mixes });
        disk.write(MIXES_FILE, stored.to_string());
    }
}

/// Tracks as the web stores them: the library's fields.
fn tracks_json(tracks: &[Track]) -> serde_json::Value {
    serde_json::Value::Array(
        tracks
            .iter()
            .filter_map(|t| serde_json::to_value(crate::library::model::Saved::from_track(t)).ok())
            .collect(),
    )
}

/// The playback lists the home and charts pages play from, by key.
pub fn list_for(s: &State, key: &str) -> Option<Vec<Track>> {
    let b = &s.browse;
    match key {
        "charts" => b
            .chart
            .ready()
            .map(|c| c.results.iter().take(b.chart_limit).cloned().collect()),
        "overview-top" => b
            .overview
            .ready()
            .map(|o| o.top.iter().take(20).cloned().collect()),
        "overview-trending" => b.overview.ready().map(|o| o.trending.clone()),
        "personal" => b.personal.ready().map(|r| r.results.clone()),
        "foryou" => b.for_you.ready().map(|r| r.results.clone()),
        "recent" => Some(b.home.recent.clone()).filter(|t| !t.is_empty()),
        "conclude" => Some(b.home.conclude.clone()).filter(|t| !t.is_empty()),
        "mix" => match &s.route {
            Route::Mix(id) => b
                .mix
                .as_ref()
                .filter(|m| m.id == *id)
                .and_then(MixPage::tracks)
                .map(<[Track]>::to_vec),
            _ => None,
        },
        _ => {
            let index = MORE_REGIONS
                .iter()
                .position(|(r, _)| matches!(key, k if k == format!("home-{r}")))?;
            b.more[index]
                .ready()
                .map(|c| c.results.iter().take(20).cloned().collect())
        }
    }
}

/// Covers for a shelf of track cards.
fn want_cards(s: &mut State, tracks: &[Track]) {
    let api = s.api.clone();
    for t in tracks {
        s.art.want(&api, t.thumbnail.as_deref(), Size::Tile);
    }
}

/// A page was arrived at: the home page opens afresh, as the web's page mounts again, and a
/// mix page takes its mix.
fn arrive(s: &mut State) {
    s.browse.seen = Some(s.route.clone());
    match s.route.clone() {
        Route::Home => {
            s.browse.opened_at_ms = now_ms();
            s.browse.taste = None;
            s.browse.home.made_for = None;
        }
        Route::Mix(id) => arrive_mix(s, id),
        _ => {}
    }
}

/// Takes what the browse workers finished, and makes the home page again when the library
/// changed. True when anything shown changed.
pub fn poll(s: &mut State) -> bool {
    let mut changed = false;
    if s.browse.seen.as_ref() != Some(&s.route) {
        arrive(s);
        changed = true;
    }
    let inputs = home_inputs(s);
    if s.browse.home.made_for != Some(inputs) {
        remake_home(s, inputs);
        // The library may have arrived after the mix page opened.
        take_mix_card(s);
        changed = true;
    }
    let art = page_art(s);
    if art.is_some() {
        let api = s.api.clone();
        s.art.want(&api, art.as_deref(), Size::Cover);
    }
    let api = s.api.clone();
    changed |= s.browse.ensure_personal(&api);
    changed |= s.browse.ensure_for_you(&api);

    if let Some((id, day, result)) = s.browse.mix_w.take() {
        let current = s
            .browse
            .mix
            .as_ref()
            .is_some_and(|m| m.id == id && m.day() == day);
        if let Ok(tracks) = &result {
            s.browse.keep_mix(&id, day, tracks);
            s.browse.made.insert(id, (day, tracks.clone()));
        }
        if current && let Some(page) = s.browse.mix.as_mut() {
            page.fetched = match result {
                Ok(tracks) => Load::Ready(tracks),
                Err(e) => Load::Failed(e.message),
            };
        }
        want_mix_art(s);
        changed = true;
    }

    if let Some(result) = s.browse.genres_w.take() {
        s.browse.genres = match result {
            Ok(g) => Load::Ready(g),
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    if let Some(result) = s.browse.new_w.take() {
        s.browse.new_releases = match result {
            Ok(albums) => {
                let api = s.api.clone();
                for a in albums.iter().take(20) {
                    s.art.want(&api, a.thumbnail.as_deref(), Size::Tile);
                }
                Load::Ready(albums)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    for i in 0..s.browse.more_w.len() {
        if let Some(result) = s.browse.more_w[i].take() {
            s.browse.more[i] = match result {
                Ok(chart) => {
                    let api = s.api.clone();
                    for (j, track) in chart.results.iter().enumerate() {
                        s.art.want(
                            &api,
                            track.thumbnail.as_deref(),
                            if j < 20 { Size::Tile } else { Size::Thumb },
                        );
                    }
                    Load::Ready(chart)
                }
                Err(e) => Load::Failed(e.message),
            };
            changed = true;
        }
    }
    if let Some(result) = s.browse.chart_w.take() {
        s.browse.chart = match result {
            Ok(chart) => {
                let api = s.api.clone();
                if let Some(lead) = chart.results.first() {
                    s.art.want(&api, lead.thumbnail.as_deref(), Size::Cover);
                }
                for track in &chart.results {
                    s.art.want(&api, track.thumbnail.as_deref(), Size::Thumb);
                }
                Load::Ready(chart)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    if let Some(result) = s.browse.overview_w.take() {
        s.browse.overview = match result {
            Ok(overview) => {
                let api = s.api.clone();
                for track in overview.top.iter().chain(overview.trending.iter()) {
                    s.art.want(&api, track.thumbnail.as_deref(), Size::Thumb);
                }
                for artist in &overview.artists {
                    s.art.want(&api, artist.thumbnail.as_deref(), Size::Tile);
                }
                for playlist in &overview.playlists {
                    s.art.want(&api, playlist.thumbnail.as_deref(), Size::Tile);
                }
                Load::Ready(overview)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    if let Some(result) = s.browse.personal_w.take() {
        s.browse.personal_fetching = false;
        match result {
            Ok(r) => {
                want_cards(s, &r.results);
                s.browse.personal = Load::Ready(r);
            }
            // A failed "Làm mới" leaves the shelf as it was.
            Err(e) if s.browse.personal.ready().is_none() => {
                s.browse.personal = Load::Failed(e.message);
            }
            Err(_) => {}
        }
        changed = true;
    }
    if let Some(result) = s.browse.foryou_w.take() {
        s.browse.for_you = match result {
            Ok(r) => {
                want_cards(s, &r.results);
                Load::Ready(r)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, artist: &str, duration: f64) -> Track {
        Track {
            id: id.to_owned(),
            title: format!("Bài {id}"),
            artist: artist.to_owned(),
            duration,
            ..Track::default()
        }
    }

    fn stat(id: &str, count: u64, days_ago: i64, artist: &str) -> PlayStat {
        PlayStat {
            track: crate::library::model::Saved::from_track(&track(id, artist, 200.0)),
            count,
            first_played_at: (NOW - 90 * DAY_MS) as f64,
            last_played_at: (NOW - days_ago * DAY_MS) as f64,
        }
    }

    fn play(id: &str, artist: &str, duration: f64, at: i64) -> LoggedPlay {
        LoggedPlay {
            track: track(id, artist, duration),
            at,
        }
    }

    const NOW: i64 = 19_800_000_000_000;

    #[test]
    fn shuffles_the_same_within_a_day_and_differently_the_next() {
        let items: Vec<i32> = (0..20).collect();
        assert_eq!(
            daily_shuffle(&items, NOW, 0),
            daily_shuffle(&items, NOW + 60_000, 0)
        );
        assert_ne!(
            daily_shuffle(&items, NOW, 0),
            daily_shuffle(&items, NOW + DAY_MS, 0)
        );
        let mut sorted = daily_shuffle(&items, NOW, 0);
        sorted.sort_unstable();
        assert_eq!(sorted, items);
    }

    #[test]
    fn recent_plays_repeat_and_old_ones_throw_back() {
        let stats = vec![
            stat("a", 9, 1, "Đen"),
            stat("b", 2, 3, "Đen"),
            stat("c", 1, 1, "Đen"),
            stat("d", 6, 60, "Đen"),
        ];
        let repeated = on_repeat(&stats, NOW, 40);
        let repeat: Vec<&str> = repeated.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(repeat, ["a", "b"]);
        let old = throwback(&stats, NOW, 40);
        let back: Vec<&str> = old.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(back, ["d"]);
    }

    #[test]
    fn favourite_artists_rank_by_plays_with_the_best_track_as_seed() {
        let stats = vec![
            stat("a", 5, 1, "Đen, JustaTee"),
            stat("b", 2, 1, "MIN"),
            stat("c", 4, 2, "MIN"),
        ];
        let artists = favourite_artists(&stats, 2);
        let names: Vec<&str> = artists.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["MIN", "Đen"]);
        assert_eq!(artists[0].seed.id, "c");
    }

    #[test]
    fn only_full_enough_mixes_are_offered() {
        let favorites: Vec<Track> = ["a", "b", "c"]
            .iter()
            .map(|id| track(id, "X", 100.0))
            .collect();
        assert!(mix_cards(&favorites, &[], &[], NOW).is_empty());
        let mut four = favorites.clone();
        four.push(track("d", "X", 100.0));
        let cards = mix_cards(&four, &[], &[track("s", "X", 100.0)], NOW);
        let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["discover", "favorites"]);
        assert_eq!(cards[0].title, "Mix khám phá");
    }

    #[test]
    fn the_week_adds_up_and_counts_the_streak() {
        let plays = vec![
            play("a", "Đen, MIN", 300.0, NOW - 60_000),
            play("a", "Đen, MIN", 300.0, NOW - DAY_MS),
            play("b", "MIN", 0.0, NOW - 2 * DAY_MS),
            play("c", "Vũ", 120.0, NOW - 9 * DAY_MS),
        ];
        let week = week_stats(&plays, NOW);
        assert_eq!(week.plays, 3);
        assert_eq!(week.seconds, 810.0);
        assert_eq!(week.change, Some((810.0 - 120.0) / 120.0));
        assert_eq!(week.top_artist.as_deref(), Some("MIN"));
        assert_eq!(week.top_track.as_ref().map(|t| t.id.as_str()), Some("a"));
        assert_eq!(week.streak, 3);
    }

    #[test]
    fn a_streak_ended_yesterday_still_counts() {
        let plays = vec![play("a", "Đen", 200.0, NOW - DAY_MS)];
        assert_eq!(week_stats(&plays, NOW).streak, 1);
        let empty = week_stats(&[], NOW);
        assert_eq!(empty.streak, 0);
        assert_eq!(empty.change, None);
        assert_eq!(empty.top_artist, None);
    }

    #[test]
    fn listening_time_reads_like_the_web() {
        assert_eq!(format_listening(45.0 * 60.0), "45 phút");
        assert_eq!(format_listening(3.0 * 3600.0), "3 giờ");
        assert_eq!(
            format_listening(3.0 * 3600.0 + 20.0 * 60.0),
            "3 giờ 20 phút"
        );
        assert_eq!(format_listening(26.0 * 3600.0), "1 ngày 2 giờ");
    }

    #[test]
    fn kept_mixes_survive_only_their_day() {
        let json = |raw: &str| serde_json::from_str::<serde_json::Value>(raw).unwrap();
        let raw = json(
            r#"{"day":20425,"mixes":{"discover":[{"id":"a","title":"Bài a"},{"id":"b","title":"Bài b"}]}}"#,
        );
        let kept = parse_kept(Some(&raw), 20425);
        let ids: Vec<&str> = kept["discover"].iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert!(parse_kept(Some(&raw), 20424).is_empty());
        assert!(parse_kept(Some(&json("\"not a mix\"")), 1).is_empty());
        assert!(parse_kept(None, 1).is_empty());
        let damaged = json(
            r#"{"day":1,"mixes":{"discover":[{"id":3}],"repeat":[],"ok":[{"id":"c","title":"Bài c"}]}}"#,
        );
        let kept_damaged = parse_kept(Some(&damaged), 1);
        let keys: Vec<&String> = kept_damaged.keys().collect();
        assert_eq!(keys, [&"ok".to_owned()]);
        // What `keep_mix` writes reads back.
        let stored = serde_json::json!({ "day": 7, "mixes": { "repeat": tracks_json(&[track("x", "A", 0.0)]) } });
        assert_eq!(parse_kept(Some(&stored), 7)["repeat"][0].id, "x");
    }

    #[test]
    fn most_played_counts_and_keeps_the_latest_spelling() {
        let mut renamed = play("a", "A", 0.0, 30);
        renamed.track.title = "Tên mới".into();
        let plays = vec![
            play("b", "B", 0.0, 10),
            play("a", "A", 0.0, 20),
            renamed,
            play("c", "C", 0.0, 40),
            play("b", "B", 0.0, 50),
        ];
        let top = most_played(&plays, 2);
        let got: Vec<(&str, &str)> = top
            .iter()
            .map(|t| (t.id.as_str(), t.title.as_str()))
            .collect();
        // Two plays each: "b" was heard last.
        assert_eq!(got, [("b", "Bài b"), ("a", "Tên mới")]);
    }

    #[test]
    fn text_matches_without_tones() {
        assert!(matches_text("Sơn Tùng M-TP", "son tung"));
        assert!(matches_text("Đen", "den"));
        assert!(matches_text("anything", ""));
        assert!(!matches_text("Đen", "min"));
        assert_eq!(fold_text("ĐẶNG"), "dang");
        assert_eq!(artist_key("  Sơn   Tùng "), "son tung");
    }

    #[test]
    fn credits_split_into_artists() {
        assert_eq!(credited_artists("Đen, JustaTee"), ["Đen", "JustaTee"]);
        assert_eq!(credited_artists("MIN ft. Trúc Nhân"), ["MIN", "Trúc Nhân"]);
        assert_eq!(credited_artists("A x B"), ["A", "B"]);
        assert_eq!(credited_artists("A feat B & C"), ["A", "B", "C"]);
        assert_eq!(credited_artists(""), Vec::<String>::new());
        // `\b` is ASCII in the web's pattern: "ft" inside a word does not split it, and "x"
        // must stand alone.
        assert_eq!(credited_artists("Craft Max"), ["Craft Max"]);
        assert_eq!(credited_artists("Xuân x Hạ"), ["Xuân", "Hạ"]);
    }

    #[test]
    fn the_greeting_follows_the_hour_and_countries_read_in_vietnamese() {
        assert_eq!(greeting(7), "Chào buổi sáng");
        assert_eq!(greeting(21), "Chào buổi tối");
        assert_eq!(greeting(2), "Khuya rồi");
        assert_eq!(country_name("VN"), "Việt Nam");
        assert_eq!(country_name("US"), "Hoa Kỳ");
        assert_eq!(country_name("ZZ"), "ZZ");
        let sorted = sorted_countries(&["US".into(), "VN".into(), "DE".into()]);
        assert_eq!(sorted, ["DE", "US", "VN"]);
    }

    #[test]
    fn shuffling_for_the_charts_keeps_every_track() {
        let tracks: Vec<Track> = (0..10).map(|i| track(&i.to_string(), "X", 100.0)).collect();
        let shuffled = shuffle_upcoming(&tracks, 42);
        assert_eq!(shuffled.len(), tracks.len());
        let mut ids: Vec<&str> = shuffled.iter().map(|t| t.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids.len(), 10);
        assert_eq!(shuffle_upcoming(&tracks, 42), shuffled);
    }

    #[test]
    fn seasons_match_the_web_rule() {
        // LocalTime is non-exhaustive to build, so fabricate instants at +07:00.
        let at = |y: i64, m: u32, d: u32| {
            LocalTime::at_offset(
                days_from_civil(y, m, d) * DAY_MS + 9 * 3_600_000 - 25_200_000,
                7 * 3600,
            )
        };
        assert_eq!(conclude_season(at(2026, 12, 10)), Some(Period::Year(2026)));
        assert_eq!(conclude_season(at(2026, 1, 3)), Some(Period::Year(2025)));
        assert_eq!(
            conclude_season(at(2026, 6, 5)),
            Some(Period::Month {
                year: 2026,
                month: 5
            })
        );
        assert_eq!(conclude_season(at(2026, 6, 20)), None);
    }

    #[test]
    fn hex_colours_become_rune_colours() {
        let c = parse_hex_color("#337dff");
        assert!(c.b > c.r && c.r > 0.0);
        assert_eq!(parse_hex_color("nope"), Color::TRANSPARENT);
        assert_eq!(with_alpha(c, 0.5).a, 0.5);
    }
}
