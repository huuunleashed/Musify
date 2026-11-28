//! Lyrics lookup through lrclib.net.
//!
//! The search runs in passes, cheapest first, and stops at the first timed
//! (karaoke) result: an exact lookup, structured searches over cleaned title
//! and artist variants, a broad query, then title-only for covers and
//! re-uploads whose channel is not the real artist. Plain lyrics are kept as a
//! fallback and used only when no pass finds timed ones.

mod pick;
mod variants;

use std::{collections::HashSet, future::Future, time::Duration};

use serde::{Deserialize, Serialize};

use self::{pick::pick_best, variants::extract_search_variants};

const LRCLIB_BASE: &str = "https://lrclib.net/api";
const FETCH_TIMEOUT: Duration = Duration::from_millis(4500);
/// How many (title, artist) pairs the structured pass tries.
const STRUCTURED_ATTEMPTS: usize = 3;
/// How many title variants the broad and title-only passes try.
const FALLBACK_TITLES: usize = 3;

/// One record from lrclib.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: Option<i64>,
    pub track_name: Option<String>,
    pub name: Option<String>,
    pub artist_name: Option<String>,
    pub duration: Option<f64>,
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
    pub instrumental: Option<bool>,
}

fn has_text(value: &Option<String>) -> bool {
    value.as_deref().is_some_and(|text| !text.trim().is_empty())
}

impl Candidate {
    pub fn has_synced(&self) -> bool {
        has_text(&self.synced_lyrics)
    }

    pub fn has_plain(&self) -> bool {
        has_text(&self.plain_lyrics)
    }

    pub fn title(&self) -> &str {
        self.track_name
            .as_deref()
            .or(self.name.as_deref())
            .unwrap_or_default()
    }

    /// Identity for de-duplicating results gathered across several searches.
    fn key(&self) -> String {
        match self.id {
            Some(id) => id.to_string(),
            None => format!(
                "{}:{}:{}",
                self.track_name.as_deref().unwrap_or_default(),
                self.artist_name.as_deref().unwrap_or_default(),
                self.duration.unwrap_or_default()
            ),
        }
    }
}

/// What the API returns for a track. Matches the Express server's shape.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Lyrics {
    pub synced: Option<String>,
    pub plain: Option<String>,
    pub instrumental: bool,
}

impl From<&Candidate> for Lyrics {
    fn from(candidate: &Candidate) -> Self {
        let non_empty = |value: &Option<String>| value.clone().filter(|text| !text.is_empty());
        Self {
            synced: non_empty(&candidate.synced_lyrics),
            plain: non_empty(&candidate.plain_lyrics),
            instrumental: candidate.instrumental.unwrap_or(false),
        }
    }
}

pub type Params = Vec<(&'static str, String)>;

/// Where lyrics come from. A trait so the search logic can be tested offline.
pub trait LyricsSource: Send + Sync {
    /// Exact lookup. None for "not found" and for any failure.
    fn get(&self, params: &Params) -> impl Future<Output = Option<Candidate>> + Send;
    /// Search. None for any failure.
    fn search(&self, params: &Params) -> impl Future<Output = Option<Vec<Candidate>>> + Send;
}

/// The real lrclib.net client.
pub struct LrcLib {
    http: reqwest::Client,
}

impl LrcLib {
    pub fn new() -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .timeout(FETCH_TIMEOUT)
            .user_agent(concat!("musify-server/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { http })
    }

    async fn fetch<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        params: &Params,
    ) -> Option<T> {
        let response = self
            .http
            .get(format!("{LRCLIB_BASE}{path}"))
            .query(params)
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        response.json().await.ok()
    }
}

impl LyricsSource for LrcLib {
    async fn get(&self, params: &Params) -> Option<Candidate> {
        self.fetch("/get", params).await
    }

    async fn search(&self, params: &Params) -> Option<Vec<Candidate>> {
        self.fetch("/search", params).await
    }
}

/// Results gathered across searches, without repeats and in arrival order.
#[derive(Default)]
struct Gathered {
    seen: HashSet<String>,
    candidates: Vec<Candidate>,
    tried: HashSet<String>,
}

impl Gathered {
    /// Runs one search unless the same query already ran. True if it found timed lyrics.
    async fn search(&mut self, source: &impl LyricsSource, params: Params) -> bool {
        let signature = params
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("&");
        if !self.tried.insert(signature) {
            return false;
        }
        let Some(results) = source.search(&params).await else {
            return false;
        };
        let found_synced = results.iter().any(Candidate::has_synced);
        for candidate in results {
            if self.seen.insert(candidate.key()) {
                self.candidates.push(candidate);
            }
        }
        found_synced
    }
}

/// Finds lyrics for a track. `duration` is in seconds. None when nothing was found.
pub async fn find_lyrics(
    source: &impl LyricsSource,
    title: &str,
    artist: &str,
    duration: Option<f64>,
) -> Option<Lyrics> {
    let found = extract_search_variants(title, artist);
    let duration = duration
        .filter(|d| d.is_finite() && *d > 0.0)
        .map(f64::round);

    // Pass 1: exact lookups. A timed hit ends the search; a plain hit is kept in reserve.
    let mut exact: Vec<(String, String)> = vec![(title.to_owned(), artist.to_owned())];
    if found.clean_title != title || found.clean_artist != artist {
        exact.push((found.clean_title.clone(), found.clean_artist.clone()));
    }
    if let (Some(first_title), Some(second_artist)) = (found.titles.first(), found.artists.get(1)) {
        exact.push((first_title.clone(), second_artist.clone()));
    }

    let mut fallback_plain: Option<Candidate> = None;
    for (track_name, artist_name) in exact {
        let mut params: Params = vec![("track_name", track_name), ("artist_name", artist_name)];
        if let Some(seconds) = duration {
            params.push(("duration", format!("{seconds:.0}")));
        }
        if let Some(candidate) = source.get(&params).await {
            if candidate.has_synced() {
                return Some(Lyrics::from(&candidate));
            }
            if candidate.has_plain() && fallback_plain.is_none() {
                fallback_plain = Some(candidate);
            }
        }
    }

    // Pass 2a: structured searches over title × artist variants.
    let mut gathered = Gathered::default();
    let mut found_synced = false;
    // Owned pairs: an iterator of borrowing closures cannot be held across an await.
    let mut pairs: Vec<(String, String)> = Vec::new();
    for title in &found.titles {
        for artist in &found.artists {
            if pairs.len() < STRUCTURED_ATTEMPTS {
                pairs.push((title.clone(), artist.clone()));
            }
        }
    }
    for (track_name, artist_name) in pairs {
        let params = vec![("track_name", track_name), ("artist_name", artist_name)];
        if gathered.search(source, params).await {
            found_synced = true;
            break;
        }
    }

    // Pass 2b: one free-text query per title, with the lead artist.
    if !found_synced {
        let lead_artist = found
            .artists
            .first()
            .map(String::as_str)
            .unwrap_or_default();
        for track_name in found.titles.iter().take(FALLBACK_TITLES) {
            let query = format!("{track_name} {lead_artist}").trim().to_owned();
            if !query.is_empty() && gathered.search(source, vec![("q", query)]).await {
                found_synced = true;
                break;
            }
        }
    }

    // Pass 2c: title only, for uploads whose channel is not the performer.
    if !found_synced {
        for track_name in found.titles.iter().take(FALLBACK_TITLES) {
            if gathered
                .search(source, vec![("track_name", track_name.clone())])
                .await
            {
                break;
            }
        }
    }

    pick_best(&gathered.candidates, duration, &found.titles)
        .or(fallback_plain.as_ref())
        .map(Lyrics::from)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A scripted source that records every call it receives.
    #[derive(Default)]
    struct Scripted {
        get: Vec<Option<Candidate>>,
        search: Vec<Option<Vec<Candidate>>>,
        calls: Mutex<Vec<String>>,
    }

    impl Scripted {
        fn record(&self, kind: &str, params: &Params) -> usize {
            let mut calls = self.calls.lock().unwrap();
            let rendered = params
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("&");
            calls.push(format!("{kind}?{rendered}"));
            calls.iter().filter(|call| call.starts_with(kind)).count() - 1
        }
    }

    impl LyricsSource for Scripted {
        async fn get(&self, params: &Params) -> Option<Candidate> {
            let index = self.record("get", params);
            self.get.get(index).cloned().flatten()
        }

        async fn search(&self, params: &Params) -> Option<Vec<Candidate>> {
            let index = self.record("search", params);
            self.search.get(index).cloned().flatten()
        }
    }

    fn candidate(id: i64, synced: bool, plain: bool) -> Candidate {
        Candidate {
            id: Some(id),
            track_name: Some("Song".to_owned()),
            name: None,
            artist_name: Some("Artist".to_owned()),
            duration: Some(200.0),
            synced_lyrics: synced.then(|| "[00:01.00] la".to_owned()),
            plain_lyrics: plain.then(|| "la".to_owned()),
            instrumental: Some(false),
        }
    }

    #[tokio::test]
    async fn an_exact_timed_hit_ends_the_search_at_once() {
        let source = Scripted {
            get: vec![Some(candidate(1, true, true))],
            ..Default::default()
        };
        let lyrics = find_lyrics(&source, "Song", "Artist", Some(199.6))
            .await
            .unwrap();
        assert!(lyrics.synced.is_some());
        assert_eq!(
            *source.calls.lock().unwrap(),
            vec!["get?track_name=Song&artist_name=Artist&duration=200"]
        );
    }

    #[tokio::test]
    async fn plain_exact_lyrics_are_only_a_fallback() {
        // Exact lookup has plain lyrics; a later search finds timed ones.
        let source = Scripted {
            get: vec![Some(candidate(1, false, true))],
            search: vec![Some(vec![candidate(2, true, false)])],
            ..Default::default()
        };
        let lyrics = find_lyrics(&source, "Song", "Artist", None).await.unwrap();
        assert!(lyrics.synced.is_some());

        // Nothing timed anywhere: the plain exact hit is returned.
        let source = Scripted {
            get: vec![Some(candidate(1, false, true))],
            ..Default::default()
        };
        let lyrics = find_lyrics(&source, "Song", "Artist", None).await.unwrap();
        assert_eq!(
            lyrics,
            Lyrics {
                synced: None,
                plain: Some("la".to_owned()),
                instrumental: false
            }
        );
    }

    #[tokio::test]
    async fn searches_widen_step_by_step_and_never_repeat_a_query() {
        let source = Scripted::default();
        assert!(
            find_lyrics(&source, "Song (Official MV)", "Artist Official", None)
                .await
                .is_none()
        );
        assert_eq!(
            *source.calls.lock().unwrap(),
            vec![
                "get?track_name=Song (Official MV)&artist_name=Artist Official",
                "get?track_name=Song&artist_name=Artist",
                "search?track_name=Song&artist_name=Artist",
                "search?q=Song Artist",
                "search?track_name=Song",
            ]
        );
    }

    #[tokio::test]
    async fn results_from_several_searches_are_merged_without_duplicates() {
        let source = Scripted {
            search: vec![
                Some(vec![candidate(7, false, true)]),
                Some(vec![candidate(7, false, true), candidate(8, false, true)]),
            ],
            ..Default::default()
        };
        let mut gathered = Gathered::default();
        assert!(!gathered.search(&source, vec![("q", "a".to_owned())]).await);
        assert!(!gathered.search(&source, vec![("q", "b".to_owned())]).await);
        assert!(!gathered.search(&source, vec![("q", "a".to_owned())]).await); // repeat: skipped
        assert_eq!(gathered.candidates.len(), 2);
        assert_eq!(source.calls.lock().unwrap().len(), 2);
    }

    #[test]
    fn empty_strings_from_the_service_become_nulls() {
        let mut raw = candidate(1, true, false);
        raw.plain_lyrics = Some(String::new());
        raw.instrumental = None;
        assert_eq!(
            Lyrics::from(&raw),
            Lyrics {
                synced: Some("[00:01.00] la".to_owned()),
                plain: None,
                instrumental: false
            }
        );
    }
}
