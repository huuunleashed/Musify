//! YouTube Music as a data source.
//!
//! Route logic depends on the traits and plain structs here, never on the
//! client library, so it can be tested offline and the client can be swapped
//! (the extraction side of YouTube changes often).

use std::{future::Future, path::PathBuf, sync::LazyLock, time::Duration};

use regex::Regex;
use rustypipe::{
    client::RustyPipe,
    error::{Error as PipeError, ExtractionError},
    model::{
        AlbumItem, ArtistId, ArtistItem, MusicItem, MusicPlaylistItem, TrackItem, VideoItem,
        paginator::Paginator, richtext::ToPlaintext,
    },
    param::{
        Country, Language,
        search_filter::{ItemType, SearchFilter},
    },
};

/// A track as the source describes it, before any API shaping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTrack {
    pub id: String,
    pub title: String,
    pub artists: Vec<String>,
    /// Seconds.
    pub duration: Option<u32>,
    /// The largest thumbnail the source listed.
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePlaylist {
    pub title: Option<String>,
    pub tracks: Vec<SourceTrack>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceArtist {
    pub id: String,
    pub name: String,
    pub subscribers: Option<u64>,
    pub thumbnail: Option<String>,
}

/// An artist page: who they are, their best-known tracks, and where the full list lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceArtistPage {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub subscribers: Option<u64>,
    pub thumbnail: Option<String>,
    pub top_tracks: Vec<SourceTrack>,
    /// Playlist holding every song, when the source offers one.
    pub all_tracks_playlist: Option<String>,
    pub similar: Vec<SourceArtist>,
}

/// One entry of a mixed search, in the order the source returned it. Other kinds are dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainItem {
    Track(SourceTrack),
    Artist(SourceArtist),
}

/// A page of tracks and, if there are more, how to get them.
pub struct TrackPage<C> {
    pub tracks: Vec<SourceTrack>,
    pub cursor: Option<C>,
}

/// Playlists and one-shot song search: all the charts need.
pub trait MusicSource: Send + Sync {
    /// Up to `limit` tracks of a playlist, in playlist order.
    fn playlist(
        &self,
        id: &str,
        limit: usize,
    ) -> impl Future<Output = Result<SourcePlaylist, String>> + Send;

    /// Song results for a free-text query.
    fn search_tracks(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<Vec<SourceTrack>, String>> + Send;
}

/// Everything search and artist pages need on top of that.
pub trait SearchSource: MusicSource {
    type SongCursor: Send + Sync;
    type VideoCursor: Send + Sync;

    /// Mixed results (tracks and artists) in source order; the top pick comes first.
    fn search_main(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<Vec<MainItem>, String>> + Send;

    fn search_songs(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<TrackPage<Self::SongCursor>, String>> + Send;

    fn more_songs(
        &self,
        cursor: &Self::SongCursor,
    ) -> impl Future<Output = Result<TrackPage<Self::SongCursor>, String>> + Send;

    fn search_artists(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<Vec<SourceArtist>, String>> + Send;

    fn artist(&self, id: &str) -> impl Future<Output = Result<SourceArtistPage, String>> + Send;

    /// What the source would play after a track: its "radio", most similar first.
    fn radio(
        &self,
        track_id: &str,
    ) -> impl Future<Output = Result<Vec<SourceTrack>, String>> + Send;

    /// Plain video results: the last resort once song results run out.
    fn search_videos(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<TrackPage<Self::VideoCursor>, String>> + Send;

    fn more_videos(
        &self,
        cursor: &Self::VideoCursor,
    ) -> impl Future<Output = Result<TrackPage<Self::VideoCursor>, String>> + Send;
}

/// A YouTube playlist of any kind (not only music ones), as far as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceVideoList {
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub tracks: Vec<SourceTrack>,
    /// Whether the list goes on past what was read.
    pub more: bool,
}

/// Why a playlist or video could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unavailable {
    /// It does not exist, or it is private.
    Missing,
    Failed(String),
}

/// Lists and videos as people share them: what playlist import reads.
pub trait ListSource: Send + Sync {
    /// Up to `limit` videos of a playlist, in playlist order.
    fn video_list(
        &self,
        id: &str,
        limit: usize,
    ) -> impl Future<Output = Result<SourceVideoList, Unavailable>> + Send;

    fn video(&self, id: &str) -> impl Future<Output = Result<SourceTrack, Unavailable>> + Send;
}

// --- Browsing: playlists, albums, moods and genres, charts ---------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionKind {
    Playlist,
    Album,
}

/// A playlist or an album as a card: enough to show it and open it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCollection {
    pub id: String,
    pub kind: CollectionKind,
    pub name: String,
    /// Who made it: the channel of a playlist, the artists of an album.
    pub byline: Vec<String>,
    pub thumbnail: Option<String>,
    pub track_count: Option<u64>,
    pub year: Option<u16>,
}

/// A playlist or album opened: its tracks, and others like it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCollectionPage {
    pub card: SourceCollection,
    pub description: Option<String>,
    pub tracks: Vec<SourceTrack>,
    pub related: Vec<SourceCollection>,
}

/// A mood or a genre YouTube Music offers to browse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceGenre {
    pub id: String,
    pub name: String,
    pub is_mood: bool,
    /// 0xAARRGGBB.
    pub color: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceGenrePage {
    pub id: String,
    pub name: String,
    pub sections: Vec<(String, Vec<SourceCollection>)>,
}

/// One country's charts as YouTube Music shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCharts {
    pub top: Vec<SourceTrack>,
    pub trending: Vec<SourceTrack>,
    pub artists: Vec<SourceArtist>,
    pub playlists: Vec<SourceCollection>,
    /// ISO codes, upper case.
    pub countries: Vec<String>,
}

fn from_playlist_item(item: MusicPlaylistItem) -> SourceCollection {
    SourceCollection {
        id: item.id,
        kind: CollectionKind::Playlist,
        name: item.name,
        byline: item
            .channel
            .into_iter()
            .map(|channel| channel.name)
            .collect(),
        thumbnail: item
            .thumbnail
            .into_iter()
            .next_back()
            .map(|thumb| thumb.url),
        track_count: item.track_count,
        year: None,
    }
}

fn names(artists: Vec<ArtistId>) -> Vec<String> {
    artists.into_iter().map(|artist| artist.name).collect()
}

fn from_album_item(item: AlbumItem) -> SourceCollection {
    SourceCollection {
        id: item.id,
        kind: CollectionKind::Album,
        name: item.name,
        byline: names(item.artists),
        thumbnail: item.cover.into_iter().next_back().map(|thumb| thumb.url),
        track_count: None,
        year: item.year,
    }
}

/// A country code the source knows, from text such as "vn" or "US".
fn country(code: &str) -> Option<Country> {
    serde_json::from_value(serde_json::Value::String(code.trim().to_uppercase())).ok()
}

fn country_code(country: Country) -> Option<String> {
    match serde_json::to_value(country).ok()? {
        serde_json::Value::String(code) => Some(code),
        _ => None,
    }
}

/// The real client.
pub struct YtMusic {
    client: RustyPipe,
}

impl YtMusic {
    /// `storage_dir` holds the client cache (visitor data, player info).
    pub fn new(storage_dir: PathBuf) -> Result<Self, String> {
        let client = RustyPipe::builder()
            .storage_dir(storage_dir)
            // Results are ranked for the country asked for; the app is Vietnamese.
            .country(Country::Vn)
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Self { client })
    }
}

fn from_track_item(track: TrackItem) -> SourceTrack {
    SourceTrack {
        id: track.id,
        title: track.name,
        artists: track
            .artists
            .into_iter()
            .map(|artist| artist.name)
            .collect(),
        duration: track.duration,
        thumbnail: track.cover.into_iter().next_back().map(|thumb| thumb.url),
    }
}

fn from_artist_item(artist: ArtistItem) -> SourceArtist {
    SourceArtist {
        id: artist.id,
        name: artist.name,
        subscribers: artist.subscriber_count,
        thumbnail: artist.avatar.into_iter().next_back().map(|thumb| thumb.url),
    }
}

fn from_video_item(video: VideoItem) -> SourceTrack {
    SourceTrack {
        id: video.id,
        title: video.name,
        artists: video
            .channel
            .into_iter()
            .map(|channel| channel.name)
            .collect(),
        duration: video.duration,
        thumbnail: video
            .thumbnail
            .into_iter()
            .next_back()
            .map(|thumb| thumb.url),
    }
}

/// Splits a paginator into its items and, if it has more pages, itself as the cursor.
fn page_of<T: Clone>(
    paginator: Paginator<T>,
    shape: fn(T) -> SourceTrack,
) -> TrackPage<Paginator<T>> {
    let tracks = paginator.items.iter().cloned().map(shape).collect();
    let cursor = (!paginator.is_exhausted()).then_some(paginator);
    TrackPage { tracks, cursor }
}

fn text_error(error: rustypipe::error::Error) -> String {
    error.to_string()
}

fn unavailable(error: PipeError) -> Unavailable {
    match error {
        PipeError::Extraction(
            ExtractionError::NotFound { .. } | ExtractionError::Unavailable { .. },
        ) => Unavailable::Missing,
        other => Unavailable::Failed(other.to_string()),
    }
}

impl YtMusic {
    /// A playlist through YouTube Music: artist credits rather than channel
    /// names, and the reader that keeps up with YouTube's responses.
    async fn music_list(&self, id: &str, limit: usize) -> Result<SourceVideoList, Unavailable> {
        let query = self.client.query();
        let mut playlist = query.music_playlist(id).await.map_err(unavailable)?;
        if playlist.tracks.items.len() < limit
            && let Err(error) = playlist.tracks.extend_limit(&query, limit).await
        {
            // What was read so far is still worth importing.
            tracing::warn!(id, %error, "the rest of the playlist could not be read");
        }
        let more = playlist.tracks.items.len() > limit || !playlist.tracks.is_exhausted();
        Ok(SourceVideoList {
            title: Some(playlist.name).filter(|name| !name.trim().is_empty()),
            thumbnail: playlist
                .thumbnail
                .into_iter()
                .next_back()
                .map(|thumb| thumb.url),
            tracks: playlist
                .tracks
                .items
                .into_iter()
                .take(limit)
                .map(from_track_item)
                .collect(),
            more,
        })
    }

    /// The same through plain YouTube, for lists YouTube Music will not show.
    async fn plain_list(&self, id: &str, limit: usize) -> Result<SourceVideoList, Unavailable> {
        let query = self.client.query();
        let mut playlist = query.playlist(id).await.map_err(unavailable)?;
        if playlist.videos.items.len() < limit
            && let Err(error) = playlist.videos.extend_limit(&query, limit).await
        {
            // What was read so far is still worth importing.
            tracing::warn!(id, %error, "the rest of the playlist could not be read");
        }
        let more = playlist.videos.items.len() > limit || !playlist.videos.is_exhausted();
        Ok(SourceVideoList {
            title: Some(playlist.name).filter(|name| !name.trim().is_empty()),
            thumbnail: playlist
                .thumbnail
                .into_iter()
                .next_back()
                .map(|thumb| thumb.url),
            tracks: playlist
                .videos
                .items
                .into_iter()
                .take(limit)
                .map(from_video_item)
                .collect(),
            more,
        })
    }
}

impl YtMusic {
    /// A list read as YouTube Music's play queue for it. The only way in for
    /// "RD…" lists (YouTube Music's own curated playlists and mixes), which
    /// neither playlist reader can open; the queue does not carry their name.
    async fn queue_list(&self, id: &str, limit: usize) -> Result<SourceVideoList, Unavailable> {
        let query = self.client.query();
        let mut queue = query.music_radio(id).await.map_err(unavailable)?;
        if queue.items.len() < limit
            && let Err(error) = queue.extend_limit(&query, limit).await
        {
            tracing::warn!(id, %error, "the rest of the queue could not be read");
        }
        let more = queue.items.len() > limit || !queue.is_exhausted();
        Ok(SourceVideoList {
            title: None,
            thumbnail: None,
            tracks: queue
                .items
                .into_iter()
                .take(limit)
                .map(from_track_item)
                .collect(),
            more,
        })
    }
}

impl ListSource for YtMusic {
    async fn video_list(&self, id: &str, limit: usize) -> Result<SourceVideoList, Unavailable> {
        if id.starts_with("RD") {
            match self.queue_list(id, limit).await {
                Ok(found) if !found.tracks.is_empty() => return Ok(found),
                Ok(_) | Err(Unavailable::Missing) => return Err(Unavailable::Missing),
                Err(failed) => return Err(failed),
            }
        }
        let music = match self.music_list(id, limit).await {
            Ok(found) if !found.tracks.is_empty() => return Ok(found),
            other => other,
        };
        match (music, self.plain_list(id, limit).await) {
            (_, Ok(found)) => Ok(found),
            // Missing as far as either can tell is missing.
            (Err(Unavailable::Missing), _) | (_, Err(Unavailable::Missing)) => {
                Err(Unavailable::Missing)
            }
            (Ok(empty), Err(_)) => Ok(empty),
            (Err(Unavailable::Failed(_)), Err(failed)) => Err(failed),
        }
    }

    async fn video(&self, id: &str) -> Result<SourceTrack, Unavailable> {
        let details = self
            .client
            .query()
            .music_details(id)
            .await
            .map_err(unavailable)?;
        Ok(from_track_item(details.track))
    }
}

impl YtMusic {
    pub async fn playlist_page(
        &self,
        id: &str,
        limit: usize,
    ) -> Result<SourceCollectionPage, Unavailable> {
        let query = self.client.query();
        let mut playlist = query.music_playlist(id).await.map_err(unavailable)?;
        if playlist.tracks.items.len() < limit {
            // A short first page is fine; only a failure of the first read is fatal.
            let _ = playlist.tracks.extend_limit(&query, limit).await;
        }
        Ok(SourceCollectionPage {
            card: SourceCollection {
                id: playlist.id,
                kind: CollectionKind::Playlist,
                name: playlist.name,
                byline: playlist
                    .channel
                    .into_iter()
                    .map(|channel| channel.name)
                    .collect(),
                thumbnail: playlist
                    .thumbnail
                    .into_iter()
                    .next_back()
                    .map(|thumb| thumb.url),
                track_count: playlist.track_count,
                year: None,
            },
            description: playlist
                .description
                .map(|text| text.to_plaintext())
                .filter(|text| !text.trim().is_empty()),
            tracks: playlist
                .tracks
                .items
                .into_iter()
                .take(limit)
                .map(from_track_item)
                .collect(),
            related: playlist
                .related_playlists
                .items
                .into_iter()
                .take(12)
                .map(from_playlist_item)
                .collect(),
        })
    }

    pub async fn album_page(&self, id: &str) -> Result<SourceCollectionPage, Unavailable> {
        let album = self
            .client
            .query()
            .music_album(id)
            .await
            .map_err(unavailable)?;
        let cover = album.cover.into_iter().next_back().map(|thumb| thumb.url);
        let byline = names(album.artists);
        Ok(SourceCollectionPage {
            card: SourceCollection {
                id: album.id,
                kind: CollectionKind::Album,
                name: album.name,
                byline: byline.clone(),
                thumbnail: cover.clone(),
                track_count: Some(u64::from(album.track_count)),
                year: album.year,
            },
            description: album
                .description
                .map(|text| text.to_plaintext())
                .filter(|text| !text.trim().is_empty()),
            // Album tracks list no cover of their own: they share the album's.
            tracks: album
                .tracks
                .into_iter()
                .map(|track| {
                    let mut shaped = from_track_item(track);
                    if shaped.thumbnail.is_none() {
                        shaped.thumbnail.clone_from(&cover);
                    }
                    if shaped.artists.is_empty() {
                        shaped.artists.clone_from(&byline);
                    }
                    shaped
                })
                .collect(),
            related: album.variants.into_iter().map(from_album_item).collect(),
        })
    }

    pub async fn search_playlists(&self, query: &str) -> Result<Vec<SourceCollection>, String> {
        let found = self
            .client
            .query()
            .music_search_playlists(query, false)
            .await
            .map_err(text_error)?;
        Ok(found
            .items
            .items
            .into_iter()
            .map(from_playlist_item)
            .collect())
    }

    pub async fn search_albums(&self, query: &str) -> Result<Vec<SourceCollection>, String> {
        let found = self
            .client
            .query()
            .music_search_albums(query)
            .await
            .map_err(text_error)?;
        Ok(found.items.items.into_iter().map(from_album_item).collect())
    }

    pub async fn suggestions(&self, query: &str) -> Result<Vec<String>, String> {
        let found = self
            .client
            .query()
            .music_search_suggestion(query)
            .await
            .map_err(text_error)?;
        Ok(found.terms)
    }

    pub async fn genres(&self) -> Result<Vec<SourceGenre>, String> {
        let found = self
            .client
            .query()
            // Mood and genre names read in Vietnamese, like the rest of the app.
            .lang(Language::Vi)
            .music_genres()
            .await
            .map_err(text_error)?;
        Ok(found
            .into_iter()
            .map(|genre| SourceGenre {
                id: genre.id,
                name: genre.name,
                is_mood: genre.is_mood,
                color: genre.color,
            })
            .collect())
    }

    pub async fn genre(&self, id: &str) -> Result<SourceGenrePage, Unavailable> {
        let genre = self
            .client
            .query()
            .lang(Language::Vi)
            .music_genre(id)
            .await
            .map_err(unavailable)?;
        Ok(SourceGenrePage {
            id: genre.id,
            name: genre.name,
            sections: genre
                .sections
                .into_iter()
                .map(|section| {
                    let lists: Vec<SourceCollection> = section
                        .playlists
                        .into_iter()
                        .map(from_playlist_item)
                        .collect();
                    (section.name, lists)
                })
                .filter(|(_, lists)| !lists.is_empty())
                .collect(),
        })
    }

    /// Charts for `code` (ISO country), or the source's default when it does not know it.
    pub async fn charts_overview(&self, code: &str) -> Result<SourceCharts, String> {
        let charts = self
            .client
            .query()
            .music_charts(country(code))
            .await
            .map_err(text_error)?;
        Ok(SourceCharts {
            top: charts.top_tracks.into_iter().map(from_track_item).collect(),
            trending: charts
                .trending_tracks
                .into_iter()
                .map(from_track_item)
                .collect(),
            artists: charts.artists.into_iter().map(from_artist_item).collect(),
            playlists: charts
                .playlists
                .into_iter()
                .map(from_playlist_item)
                .collect(),
            countries: charts
                .available_countries
                .into_iter()
                .filter_map(country_code)
                .collect(),
        })
    }

    pub async fn new_albums(&self) -> Result<Vec<SourceCollection>, String> {
        let found = self
            .client
            .query()
            .music_new_albums()
            .await
            .map_err(text_error)?;
        Ok(found.into_iter().map(from_album_item).collect())
    }
}

impl MusicSource for YtMusic {
    async fn playlist(&self, id: &str, limit: usize) -> Result<SourcePlaylist, String> {
        let query = self.client.query();
        let mut playlist = query.music_playlist(id).await.map_err(text_error)?;
        // The first page holds about a hundred tracks; fetch more only if asked for more.
        if playlist.tracks.items.len() < limit {
            playlist
                .tracks
                .extend_limit(&query, limit)
                .await
                .map_err(text_error)?;
        }
        Ok(SourcePlaylist {
            title: Some(playlist.name).filter(|name| !name.trim().is_empty()),
            tracks: playlist
                .tracks
                .items
                .into_iter()
                .take(limit)
                .map(from_track_item)
                .collect(),
        })
    }

    async fn search_tracks(&self, query: &str) -> Result<Vec<SourceTrack>, String> {
        Ok(self.search_songs(query).await?.tracks)
    }
}

impl SearchSource for YtMusic {
    type SongCursor = Paginator<TrackItem>;
    type VideoCursor = Paginator<VideoItem>;

    async fn search_main(&self, query: &str) -> Result<Vec<MainItem>, String> {
        let found = self
            .client
            .query()
            .music_search_main(query)
            .await
            .map_err(text_error)?;
        Ok(found
            .items
            .items
            .into_iter()
            .filter_map(|item| match item {
                MusicItem::Track(track) => Some(MainItem::Track(from_track_item(track))),
                MusicItem::Artist(artist) => Some(MainItem::Artist(from_artist_item(artist))),
                _ => None,
            })
            .collect())
    }

    async fn search_songs(&self, query: &str) -> Result<TrackPage<Self::SongCursor>, String> {
        let found = self
            .client
            .query()
            .music_search_tracks(query)
            .await
            .map_err(text_error)?;
        Ok(page_of(found.items, from_track_item))
    }

    async fn more_songs(
        &self,
        cursor: &Self::SongCursor,
    ) -> Result<TrackPage<Self::SongCursor>, String> {
        match cursor.next(self.client.query()).await.map_err(text_error)? {
            Some(next) => Ok(page_of(next, from_track_item)),
            None => Ok(TrackPage {
                tracks: Vec::new(),
                cursor: None,
            }),
        }
    }

    async fn search_artists(&self, query: &str) -> Result<Vec<SourceArtist>, String> {
        let found = self
            .client
            .query()
            .music_search_artists(query)
            .await
            .map_err(text_error)?;
        Ok(found
            .items
            .items
            .into_iter()
            .map(from_artist_item)
            .collect())
    }

    async fn radio(&self, track_id: &str) -> Result<Vec<SourceTrack>, String> {
        let radio = self
            .client
            .query()
            .music_radio_track(track_id)
            .await
            .map_err(text_error)?;
        Ok(radio.items.into_iter().map(from_track_item).collect())
    }

    async fn artist(&self, id: &str) -> Result<SourceArtistPage, String> {
        let artist = self
            .client
            .query()
            .music_artist(id, false)
            .await
            .map_err(text_error)?;
        Ok(SourceArtistPage {
            id: artist.id,
            name: artist.name,
            description: artist.description,
            subscribers: artist.subscriber_count,
            thumbnail: artist
                .header_image
                .into_iter()
                .next_back()
                .map(|thumb| thumb.url),
            top_tracks: artist.tracks.into_iter().map(from_track_item).collect(),
            all_tracks_playlist: artist.tracks_playlist_id,
            similar: artist
                .similar_artists
                .into_iter()
                .map(from_artist_item)
                .collect(),
        })
    }

    async fn search_videos(&self, query: &str) -> Result<TrackPage<Self::VideoCursor>, String> {
        let filter = SearchFilter::new().item_type(ItemType::Video);
        let found = self
            .client
            .query()
            .search_filter::<VideoItem, _>(query, &filter)
            .await
            .map_err(text_error)?;
        Ok(page_of(found.items, from_video_item))
    }

    async fn more_videos(
        &self,
        cursor: &Self::VideoCursor,
    ) -> Result<TrackPage<Self::VideoCursor>, String> {
        match cursor.next(self.client.query()).await.map_err(text_error)? {
            Some(next) => Ok(page_of(next, from_video_item)),
            None => Ok(TrackPage {
                tracks: Vec::new(),
                cursor: None,
            }),
        }
    }
}

// --- Shaping helpers shared by the routes -----------------------------------

/// The square edge requested from Google's image CDN: what YouTube Music's own
/// player uses for full-screen art, and it scales down cleanly.
const TARGET_ART_SIZE: u32 = 544;

static YTIMG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(https?://i\.ytimg\.com/vi(?:_webp)?/[^/]+/)[^/?]+?(\.[A-Za-z0-9_]+)")
        .expect("static pattern is valid")
});

/// Rewrites a thumbnail URL to the largest variant that is guaranteed to exist.
///
/// YouTube hands back small artwork by default; both of its image hosts serve a
/// bigger file if the URL asks for one.
pub fn upgrade_thumbnail_url(url: &str) -> String {
    if url.contains("googleusercontent.com") || url.contains("ggpht.com") {
        let base = url.rfind('=').map_or(url, |cut| &url[..cut]);
        return format!("{base}=w{TARGET_ART_SIZE}-h{TARGET_ART_SIZE}-l90-rj");
    }
    if let Some(found) = YTIMG.captures(url) {
        // `sddefault` (640×480) always exists; `maxresdefault` does not.
        return format!("{}sddefault{}", &found[1], &found[2]);
    }
    url.to_owned()
}

/// `m:ss`, or `h:mm:ss` from an hour up — the form YouTube itself shows.
pub fn duration_label(seconds: u32) -> String {
    let (hours, minutes, rest) = (seconds / 3600, (seconds % 3600) / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes}:{rest:02}")
    }
}

static TOPIC_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*-\s*Topic$").expect("static pattern is valid"));

/// Credits as one line: names joined with commas, without YouTube's "- Topic" suffix.
pub fn artist_line(artists: &[String]) -> String {
    let names: Vec<&str> = artists
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .collect();
    let joined = names.join(", ");
    let cleaned = TOPIC_SUFFIX.replace(&joined, "").trim().to_owned();
    if cleaned.is_empty() {
        UNKNOWN_ARTIST.to_owned()
    } else {
        cleaned
    }
}

pub const UNKNOWN_ARTIST: &str = "Unknown artist";

static VIDEO_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9_-]{11}$").expect("static pattern is valid"));

pub fn is_video_id(id: &str) -> bool {
    VIDEO_ID.is_match(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_thumbnails_become_the_largest_guaranteed_variant() {
        assert_eq!(
            upgrade_thumbnail_url(
                "https://i.ytimg.com/vi/hGu7BVQy5G0/hqdefault.jpg?sqp=-oaymwEWCJ&rs=AMzJL3k"
            ),
            "https://i.ytimg.com/vi/hGu7BVQy5G0/sddefault.jpg"
        );
        assert_eq!(
            upgrade_thumbnail_url("https://i.ytimg.com/vi_webp/abc/mqdefault.webp"),
            "https://i.ytimg.com/vi_webp/abc/sddefault.webp"
        );
    }

    #[test]
    fn google_image_urls_get_a_large_square() {
        assert_eq!(
            upgrade_thumbnail_url("https://yt3.googleusercontent.com/AbC=w120-h120-l90-rj"),
            "https://yt3.googleusercontent.com/AbC=w544-h544-l90-rj"
        );
        assert_eq!(
            upgrade_thumbnail_url("https://lh3.googleusercontent.com/plain"),
            "https://lh3.googleusercontent.com/plain=w544-h544-l90-rj"
        );
    }

    #[test]
    fn other_urls_are_left_alone() {
        assert_eq!(
            upgrade_thumbnail_url("https://example.test/a.png"),
            "https://example.test/a.png"
        );
    }

    #[test]
    fn durations_read_like_a_clock() {
        assert_eq!(duration_label(180), "3:00");
        assert_eq!(duration_label(65), "1:05");
        assert_eq!(duration_label(3725), "1:02:05");
        assert_eq!(duration_label(0), "0:00");
    }

    #[test]
    fn credits_are_joined_and_cleaned() {
        let names = |list: &[&str]| list.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            artist_line(&names(&["Osad", "Hà An Huy"])),
            "Osad, Hà An Huy"
        );
        assert_eq!(artist_line(&names(&["Đen - Topic"])), "Đen");
        assert_eq!(artist_line(&names(&["", "  "])), UNKNOWN_ARTIST);
        assert_eq!(artist_line(&[]), UNKNOWN_ARTIST);
    }

    #[test]
    fn video_ids_are_eleven_url_safe_characters() {
        assert!(is_video_id("hGu7BVQy5G0"));
        assert!(is_video_id("a-b_c-d_e-f"));
        assert!(!is_video_id("short"));
        assert!(!is_video_id("hGu7BVQy5G0x"));
        assert!(!is_video_id("hGu7BVQy5G!"));
    }
}
