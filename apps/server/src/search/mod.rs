//! Track search.
//!
//! One search is several upstream calls: the mixed results (for the top-result
//! card and artists), the song results, and — when an artist tops the results —
//! that artist's own songs. They are merged, ranked by `rank`, and then paged:
//! more song results first, plain video results once those run out.

pub mod rank;

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use self::rank::{
    RankContext, is_strong_artist_match, rank_and_dedupe_artists, rank_search_tracks,
};
use crate::{
    artist::{artist_card, artist_profile},
    ytmusic::{
        MainItem, SearchSource, SourceTrack, UNKNOWN_ARTIST, duration_label, upgrade_thumbnail_url,
    },
};

const UNKNOWN_TITLE: &str = "Unknown title";
/// Artists shown beside the results.
const MAX_ARTISTS: usize = 6;
/// Artist candidates considered when the mixed results contain none.
const ARTIST_SEARCH_CANDIDATES: usize = 5;
/// Songs taken from the top artist's own catalogue.
const ARTIST_TOP_SONGS: usize = 25;
/// Only short queries are plausibly just an artist's name.
const MAX_WORDS_FOR_ARTIST_LOOKUP: usize = 4;

/// A track in search results and artist profiles.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail: Option<String>,
    /// Seconds; 0 when unknown.
    pub duration: u32,
    pub duration_label: Option<String>,
}

/// An artist as shown in search results.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistCard {
    pub id: String,
    pub name: String,
    /// Audience size as display text; empty when unknown.
    pub subscribers: String,
    pub subtitle: String,
    pub thumbnail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub song_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TopResult {
    Artist { artist: ArtistCard },
    Track { track: SearchTrack },
}

/// What to fetch when the listener scrolls past what has been loaded.
pub enum Next<S: SearchSource> {
    /// Nothing fetched yet.
    Start,
    Songs(S::SongCursor),
    StartVideos,
    Videos(S::VideoCursor),
    Done,
}

pub struct Page<S: SearchSource> {
    pub tracks: Vec<SearchTrack>,
    pub top_result: Option<TopResult>,
    pub artists: Vec<ArtistCard>,
    pub next: Next<S>,
}

/// Shapes a source track for the API. `fallback_artist` is used when it has no credits.
pub fn search_track(track: SourceTrack, fallback_artist: &str) -> SearchTrack {
    let names: Vec<&str> = track
        .artists
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .collect();
    SearchTrack {
        artist: if names.is_empty() {
            fallback_artist.to_owned()
        } else {
            names.join(", ")
        },
        title: if track.title.trim().is_empty() {
            UNKNOWN_TITLE.to_owned()
        } else {
            track.title
        },
        thumbnail: track.thumbnail.as_deref().map(upgrade_thumbnail_url),
        duration: track.duration.unwrap_or(0),
        duration_label: track.duration.map(duration_label),
        id: track.id,
    }
}

/// Title and artist reduced to letters and digits, for spotting the same song
/// under a different video id.
fn signature(track: &SearchTrack) -> String {
    let keep = |text: &str| -> String {
        text.to_lowercase()
            .chars()
            .filter(|c| {
                c.is_ascii_alphanumeric()
                    || ('\u{00c0}'..='\u{024f}').contains(c)
                    || ('\u{1e00}'..='\u{1eff}').contains(c)
            })
            .collect()
    };
    format!("{}|{}", keep(&track.title), keep(&track.artist))
}

/// Tracks from several sources merged in arrival order, one per video id.
#[derive(Default)]
struct Merged {
    order: Vec<String>,
    by_id: HashMap<String, SearchTrack>,
    signatures: HashSet<String>,
}

impl Merged {
    fn add(&mut self, track: SearchTrack, skip_known_song: bool) {
        if track.id.is_empty() {
            return;
        }
        let sig = signature(&track);
        let meaningful = sig.chars().count() > 3;
        if skip_known_song && meaningful && self.signatures.contains(&sig) {
            return;
        }
        match self.by_id.get_mut(&track.id) {
            None => {
                self.order.push(track.id.clone());
                self.by_id.insert(track.id.clone(), track);
                if meaningful {
                    self.signatures.insert(sig);
                }
            }
            // A later copy only replaces an earlier one if it fills a gap.
            Some(existing) => {
                let fills_duration = existing.duration == 0 && track.duration != 0;
                let fills_artist =
                    existing.artist == UNKNOWN_ARTIST && track.artist != UNKNOWN_ARTIST;
                if fills_duration || fills_artist {
                    *existing = track;
                }
            }
        }
    }

    fn into_tracks(mut self) -> Vec<SearchTrack> {
        self.order
            .iter()
            .filter_map(|id| self.by_id.remove(id))
            .collect()
    }
}

/// First page of a search.
pub async fn start<S: SearchSource>(source: &S, query: &str) -> Result<Page<S>, String> {
    let (main, songs, found_artists) = tokio::join!(
        source.search_main(query),
        source.search_songs(query),
        source.search_artists(query),
    );
    if main.is_err() && songs.is_err() {
        // YouTube Music is not answering; plain video search is the last resort.
        return first_videos(source, query).await;
    }
    let found_artists = found_artists.unwrap_or_default();
    let main = main.unwrap_or_default();
    let (raw_songs, song_cursor) = match songs {
        Ok(page) => (page.tracks, page.cursor),
        Err(_) => (Vec::new(), None),
    };

    // The source's own top pick is the first mixed result.
    let mut top_result: Option<TopResult> = None;
    let mut card_tracks: Vec<SearchTrack> = Vec::new();
    let mut artists: Vec<ArtistCard> = Vec::new();
    for (position, item) in main.into_iter().enumerate() {
        match item {
            MainItem::Artist(artist) => {
                let card = artist_card(artist);
                if position == 0 {
                    top_result = Some(TopResult::Artist {
                        artist: card.clone(),
                    });
                }
                if !artists.iter().any(|known| known.id == card.id) {
                    artists.push(card);
                }
            }
            MainItem::Track(track) if position == 0 => {
                let track = search_track(track, UNKNOWN_ARTIST);
                top_result = Some(TopResult::Track {
                    track: track.clone(),
                });
                card_tracks.push(track);
            }
            MainItem::Track(_) => {}
        }
    }

    // The mixed results rarely list more than the top artist, so the dedicated
    // artist search (fetched alongside) fills in the rest.
    for artist in found_artists.into_iter().take(ARTIST_SEARCH_CANDIDATES) {
        let card = artist_card(artist);
        if !artists.iter().any(|known| known.id == card.id) {
            artists.push(card);
        }
    }
    artists = rank_and_dedupe_artists(artists, query);
    if !matches!(top_result, Some(TopResult::Artist { .. }))
        && query.split_whitespace().count() <= MAX_WORDS_FOR_ARTIST_LOOKUP
        && let Some(best) = artists
            .first()
            .filter(|best| is_strong_artist_match(&best.name, query))
    {
        // A short query that is plainly an artist name leads with that artist.
        top_result = Some(TopResult::Artist {
            artist: best.clone(),
        });
    }

    // When an artist tops the results, lead with their own songs.
    let mut artist_songs: Vec<SearchTrack> = Vec::new();
    let mut artist_track_ids: HashSet<String> = HashSet::new();
    if let Some(TopResult::Artist { artist }) = &mut top_result {
        match artist_profile(source, &artist.id).await {
            Ok(profile) => {
                if artist.thumbnail.is_none() {
                    artist.thumbnail = profile.thumbnail.clone();
                }
                if artist.subscribers.is_empty() {
                    artist.subscribers = profile.subscribers.clone();
                }
                if !profile.description.is_empty() {
                    artist.description = Some(profile.description.clone());
                }
                artist.song_count = Some(profile.songs.len());
                artist_songs = profile.songs.into_iter().take(ARTIST_TOP_SONGS).collect();
                artist_track_ids = artist_songs.iter().map(|track| track.id.clone()).collect();
                // The same artist in the side list shows the same enriched card.
                if let Some(listed) = artists.iter_mut().find(|listed| listed.id == artist.id) {
                    *listed = artist.clone();
                }
            }
            Err(error) => tracing::warn!(%error, "artist enrichment skipped"),
        }
    }

    let mut merged = Merged::default();
    for track in artist_songs {
        merged.add(track, false);
    }
    for track in raw_songs {
        merged.add(search_track(track, UNKNOWN_ARTIST), false);
    }
    for track in card_tracks {
        merged.add(track, true);
    }

    let (top_track_id, top_artist_name) = match &top_result {
        Some(TopResult::Track { track }) => (Some(track.id.clone()), None),
        Some(TopResult::Artist { artist }) => (None, Some(artist.name.clone())),
        None => (None, None),
    };
    let ranked = rank_search_tracks(
        merged.into_tracks(),
        query,
        &RankContext {
            top_track_id: top_track_id.as_deref(),
            top_artist_name: top_artist_name.as_deref(),
            artist_track_ids: Some(&artist_track_ids),
        },
    );

    // A track in the top slot is always our best-ranked one, with its full details.
    if !top_is_artist_now(&top_result)
        && let Some(best) = ranked.first()
    {
        top_result = Some(TopResult::Track {
            track: best.clone(),
        });
    }

    if ranked.is_empty() && song_cursor.is_none() {
        return first_videos(source, query).await;
    }
    artists.truncate(MAX_ARTISTS);
    Ok(Page {
        tracks: ranked,
        top_result,
        artists,
        next: song_cursor.map_or(Next::StartVideos, Next::Songs),
    })
}

fn top_is_artist_now(top: &Option<TopResult>) -> bool {
    matches!(top, Some(TopResult::Artist { .. }))
}

async fn first_videos<S: SearchSource>(source: &S, query: &str) -> Result<Page<S>, String> {
    let page = source.search_videos(query).await?;
    Ok(Page {
        tracks: page
            .tracks
            .into_iter()
            .map(|track| search_track(track, UNKNOWN_ARTIST))
            .collect(),
        top_result: None,
        artists: Vec::new(),
        next: page.cursor.map_or(Next::Done, Next::Videos),
    })
}

/// Fetches the page `next` points at. `Next::Done` yields an empty, final page.
pub async fn fetch<S: SearchSource>(
    source: &S,
    query: &str,
    next: &Next<S>,
) -> Result<Page<S>, String> {
    let plain = |tracks: Vec<SourceTrack>, next: Next<S>| Page {
        tracks: tracks
            .into_iter()
            .map(|track| search_track(track, UNKNOWN_ARTIST))
            .collect(),
        top_result: None,
        artists: Vec::new(),
        next,
    };
    match next {
        Next::Start => start(source, query).await,
        Next::Songs(cursor) => {
            let page = source.more_songs(cursor).await?;
            Ok(plain(
                page.tracks,
                page.cursor.map_or(Next::StartVideos, Next::Songs),
            ))
        }
        Next::StartVideos => first_videos(source, query).await,
        Next::Videos(cursor) => {
            let page = source.more_videos(cursor).await?;
            Ok(plain(
                page.tracks,
                page.cursor.map_or(Next::Done, Next::Videos),
            ))
        }
        Next::Done => Ok(plain(Vec::new(), Next::Done)),
    }
}
