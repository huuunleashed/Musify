//! Playlist import: a link someone pastes, turned into a list of tracks.
//!
//! - YouTube and YouTube Music playlists and videos are read through
//!   `ListSource`. Their tracks carry a video id: ready to play.
//! - Spotify playlists, albums and tracks are read from Spotify's public embed
//!   page: no account or key, first 100 tracks. They carry a title, an artist
//!   line and a length; the client finds each one on YouTube by search.
//!
//! Everything here but `from_youtube` is pure. Fetching lives in the route.

use std::sync::LazyLock;

use regex::Regex;
use reqwest::Url;
use serde::Serialize;
use serde_json::Value;

use crate::ytmusic::{
    ListSource, SourceTrack, SourceVideoList, UNKNOWN_ARTIST, Unavailable, artist_line,
    is_video_id, upgrade_thumbnail_url,
};

/// The most tracks one import brings in.
pub const MAX_TRACKS: usize = 1000;
/// What Spotify's embed page lists at most.
pub const SPOTIFY_EMBED_LIMIT: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Playlist,
    Album,
    Track,
}

impl Kind {
    pub fn path(self) -> &'static str {
        match self {
            Self::Playlist => "playlist",
            Self::Album => "album",
            Self::Track => "track",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Youtube,
    Spotify,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedTrack {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub title: String,
    pub artist: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    /// Seconds; 0 when unknown.
    pub duration: u32,
    /// Has a video id and can be played as it is.
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub source: Origin,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub name: String,
    pub cover: Option<String>,
    pub tracks: Vec<ImportedTrack>,
    /// Something the listener should know, such as a list that was cut short.
    pub note: Option<String>,
    /// Where to turn a long Spotify playlist into a YouTube one.
    pub convert_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// The link, or what it points to, is the problem: unsupported, missing,
    /// private, empty.
    Rejected(String),
    /// Reading it failed; it may work later.
    Failed(String),
}

impl ImportError {
    pub fn message(&self) -> &str {
        match self {
            Self::Rejected(message) | Self::Failed(message) => message,
        }
    }
}

const EMPTY_INPUT: &str = "Vui lòng dán đường link playlist hoặc bài hát.";
const UNSUPPORTED: &str = "Link chưa được hỗ trợ. Hãy dán link playlist/album/bài hát từ Spotify, YouTube hoặc YouTube Music.";
const PLAYLIST_MISSING: &str = "Không tìm thấy playlist YouTube này hoặc playlist đang ở chế độ Riêng tư. Hãy chuyển playlist sang Công khai (Public) hoặc Không công khai (Unlisted) rồi thử lại.";
const PLAYLIST_EMPTY: &str =
    "Không tìm thấy bài hát nào trong playlist YouTube này (hoặc playlist đang ở chế độ riêng tư).";
const PLAYLIST_FAILED: &str = "Không đọc được playlist YouTube này. Thử lại sau giây lát.";
const VIDEO_MISSING: &str = "Không tìm thấy video YouTube này (hoặc video đang ở chế độ riêng tư).";
const VIDEO_FAILED: &str = "Không đọc được video YouTube này. Thử lại sau giây lát.";
pub const SPOTIFY_MISSING: &str =
    "Không tìm thấy playlist/bài hát Spotify này (hoặc playlist đang để chế độ riêng tư).";
const SPOTIFY_UNREADABLE: &str = "Không đọc được dữ liệu từ link Spotify này.";
const SPOTIFY_PRIVATE: &str = "Playlist Spotify trống hoặc không công khai.";
const SPOTIFY_EMPTY: &str = "Không lấy được bài hát nào từ link Spotify này. Hãy kiểm tra playlist đã bật Công khai (Public) chưa.";
const SPOTIFY_LIMIT_NOTE: &str = "Link Spotify chỉ lấy được tối đa 100 bài đầu. Nếu playlist của bạn dài hơn 100 bài, hãy chuyển sang YouTube Playlist rồi dán link YouTube vào đây để nhập tới 1.000 bài.";
const CONVERT_URL: &str = "https://www.tunemymusic.com/transfer/spotify-to-youtube";

/// Whitespace of any kind (no-break spaces included) collapsed to one space.
pub fn clean_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where a link points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    Spotify {
        kind: Kind,
        id: String,
    },
    YouTube {
        list: Option<String>,
        video: Option<String>,
    },
}

static SPOTIFY_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"/(playlist|album|track)/([A-Za-z0-9]+)").expect("static pattern is valid")
});
static SPOTIFY_URI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^spotify:(playlist|album|track):([A-Za-z0-9]+)$").expect("static pattern is valid")
});
static LIST_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{2,64}$").expect("static pattern is valid"));

fn kind_of(name: &str) -> Kind {
    match name {
        "playlist" => Kind::Playlist,
        "album" => Kind::Album,
        _ => Kind::Track,
    }
}

/// What was pasted: a link to look at, or one that must be followed first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pasted {
    Link(Link),
    /// A short link (spotify.link, spoti.fi) to follow to its destination.
    Short(Url),
}

/// Reads what someone pasted: a URL, with or without `https://`, or a
/// `spotify:` URI.
pub fn read_pasted(raw: &str) -> Result<Pasted, ImportError> {
    let text = clean_text(raw);
    if text.is_empty() {
        return Err(ImportError::Rejected(EMPTY_INPUT.into()));
    }
    if let Some(found) = SPOTIFY_URI.captures(&text) {
        return Ok(Pasted::Link(Link::Spotify {
            kind: kind_of(&found[1]),
            id: found[2].to_owned(),
        }));
    }
    let lower = text.to_ascii_lowercase();
    let absolute = if lower.starts_with("http://") || lower.starts_with("https://") {
        text
    } else {
        format!("https://{text}")
    };
    let url = Url::parse(&absolute).map_err(|_| ImportError::Rejected(UNSUPPORTED.into()))?;
    if matches!(url.host_str(), Some("spotify.link" | "spoti.fi")) {
        return Ok(Pasted::Short(url));
    }
    link_of(&url)
        .map(Pasted::Link)
        .ok_or_else(|| ImportError::Rejected(UNSUPPORTED.into()))
}

/// Where a full URL points, if it is one this importer reads.
pub fn link_of(url: &Url) -> Option<Link> {
    let host = url.host_str()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);

    if host == "spotify.com" || host.ends_with(".spotify.com") {
        let found = SPOTIFY_PATH.captures(url.path())?;
        return Some(Link::Spotify {
            kind: kind_of(&found[1]),
            id: found[2].to_owned(),
        });
    }
    if !matches!(
        host,
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be"
    ) {
        return None;
    }
    let param = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.trim().to_owned())
    };
    let list = param("list").filter(|id| LIST_ID.is_match(id));
    let mut segments = url.path_segments().into_iter().flatten();
    let video = param("v")
        .or_else(|| match (host, segments.next()) {
            ("youtu.be", Some(id)) => Some(id.to_owned()),
            (_, Some("shorts")) => segments.next().map(str::to_owned),
            _ => None,
        })
        .filter(|id| is_video_id(id));
    (list.is_some() || video.is_some()).then_some(Link::YouTube { list, video })
}

/// A video as an imported track.
fn imported_video(track: SourceTrack) -> Option<ImportedTrack> {
    let title = clean_text(&track.title);
    if !is_video_id(&track.id)
        || title.is_empty()
        || title == "[Deleted video]"
        || title == "[Private video]"
    {
        return None;
    }
    let artist = artist_line(&track.artists);
    // A video's own thumbnail is always there at this address; a music track's
    // cover may be a square from another host, which is better still.
    let thumbnail = track.thumbnail.as_deref().map_or_else(
        || {
            upgrade_thumbnail_url(&format!(
                "https://i.ytimg.com/vi/{}/hqdefault.jpg",
                track.id
            ))
        },
        upgrade_thumbnail_url,
    );
    Some(ImportedTrack {
        artist: if artist == UNKNOWN_ARTIST {
            "YouTube".into()
        } else {
            artist
        },
        title,
        thumbnail: Some(thumbnail),
        duration: track.duration.unwrap_or(0),
        ready: true,
        id: Some(track.id),
    })
}

/// A YouTube playlist, read, as an import.
pub fn from_video_list(list: SourceVideoList) -> Result<Imported, ImportError> {
    let mut seen = std::collections::HashSet::new();
    let tracks: Vec<ImportedTrack> = list
        .tracks
        .into_iter()
        .filter_map(imported_video)
        .filter(|track| track.id.as_ref().is_some_and(|id| seen.insert(id.clone())))
        .take(MAX_TRACKS)
        .collect();
    if tracks.is_empty() {
        return Err(ImportError::Rejected(PLAYLIST_EMPTY.into()));
    }
    let cover = list
        .thumbnail
        .as_deref()
        .map(upgrade_thumbnail_url)
        .or_else(|| tracks[0].thumbnail.clone());
    Ok(Imported {
        source: Origin::Youtube,
        kind: Kind::Playlist,
        name: list
            .title
            .map(|title| clean_text(&title))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| "YouTube Playlist".into()),
        cover,
        note: list
            .more
            .then(|| format!("Playlist rất dài — hiện đang lấy tối đa {MAX_TRACKS} bài đầu tiên.")),
        tracks,
        convert_url: None,
    })
}

/// Reads a YouTube link: its playlist, or else its video.
pub async fn from_youtube<S: ListSource>(
    source: &S,
    list: Option<&str>,
    video: Option<&str>,
) -> Result<Imported, ImportError> {
    // "RD…" lists are mixes YouTube makes up for each listener, not playlists
    // anyone can read; with a video in the link, that is what was meant.
    let mix = list.is_some_and(|id| id.starts_with("RD"));
    if let Some(list) = list.filter(|_| !(mix && video.is_some())) {
        match source.video_list(list, MAX_TRACKS).await {
            Ok(found) => return from_video_list(found),
            // A watch link inside a playlist that has since gone: the video may not have.
            Err(Unavailable::Missing) if video.is_some() => {}
            Err(Unavailable::Missing) => {
                return Err(ImportError::Rejected(PLAYLIST_MISSING.into()));
            }
            Err(Unavailable::Failed(error)) => {
                tracing::warn!(list, %error, "youtube playlist could not be read");
                return Err(ImportError::Failed(PLAYLIST_FAILED.into()));
            }
        }
    }
    let Some(video) = video else {
        return Err(ImportError::Rejected(UNSUPPORTED.into()));
    };
    let track = match source.video(video).await {
        Ok(track) => track,
        Err(Unavailable::Missing) => return Err(ImportError::Rejected(VIDEO_MISSING.into())),
        Err(Unavailable::Failed(error)) => {
            tracing::warn!(video, %error, "youtube video could not be read");
            return Err(ImportError::Failed(VIDEO_FAILED.into()));
        }
    };
    let track = imported_video(track).ok_or_else(|| ImportError::Rejected(VIDEO_MISSING.into()))?;
    Ok(Imported {
        source: Origin::Youtube,
        kind: Kind::Track,
        name: track.title.clone(),
        cover: track.thumbnail.clone(),
        tracks: vec![track],
        note: None,
        convert_url: None,
    })
}

// --- Spotify --------------------------------------------------------------------

pub fn spotify_embed_url(kind: Kind, id: &str) -> String {
    format!("https://open.spotify.com/embed/{}/{id}", kind.path())
}

static NEXT_DATA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<script[^>]*id="__NEXT_DATA__"[^>]*>(.*?)</script>"#)
        .expect("static pattern is valid")
});

fn text_at<'a>(value: &'a Value, pointers: &[&str]) -> Option<&'a str> {
    pointers
        .iter()
        .find_map(|pointer| value.pointer(pointer)?.as_str())
        .filter(|text| !text.trim().is_empty())
}

/// Milliseconds as whole seconds.
fn seconds(value: Option<&Value>) -> u32 {
    value
        .and_then(Value::as_f64)
        .filter(|ms| ms.is_finite() && *ms > 0.0)
        .map_or(0, |ms| (ms / 1000.0).round() as u32)
}

/// Reads a Spotify embed page.
pub fn from_spotify_embed(html: &str, kind: Kind) -> Result<Imported, ImportError> {
    let unreadable = || ImportError::Failed(SPOTIFY_UNREADABLE.into());
    let data = NEXT_DATA.captures(html).ok_or_else(unreadable)?;
    let data: Value = serde_json::from_str(&data[1]).map_err(|_| unreadable())?;
    let entity = data
        .pointer("/props/pageProps/state/data/entity")
        .filter(|entity| entity.is_object())
        .ok_or_else(|| ImportError::Rejected(SPOTIFY_PRIVATE.into()))?;

    let name = clean_text(text_at(entity, &["/name", "/title"]).unwrap_or("Spotify Playlist"));
    let cover = text_at(
        entity,
        &["/coverArt/sources/0/url", "/visualIdentity/image/0/url"],
    )
    .map(str::to_owned);

    let listed = entity.get("trackList").and_then(Value::as_array);
    let mut tracks: Vec<ImportedTrack> = match listed {
        Some(items) if !items.is_empty() => items
            .iter()
            .take(MAX_TRACKS)
            .map(|item| ImportedTrack {
                id: None,
                title: clean_text(text_at(item, &["/title", "/name"]).unwrap_or("")),
                artist: clean_text(text_at(item, &["/subtitle"]).unwrap_or("")),
                thumbnail: None,
                duration: seconds(item.get("duration")),
                ready: false,
            })
            .filter(|track| !track.title.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    if tracks.is_empty() && kind == Kind::Track && !name.is_empty() {
        let artists: Vec<String> = entity
            .get("artists")
            .and_then(Value::as_array)
            .map(|artists| {
                artists
                    .iter()
                    .filter_map(|artist| artist.get("name")?.as_str())
                    .map(clean_text)
                    .filter(|artist| !artist.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        tracks.push(ImportedTrack {
            id: None,
            title: name.clone(),
            artist: if artists.is_empty() {
                clean_text(text_at(entity, &["/subtitle"]).unwrap_or(""))
            } else {
                artists.join(", ")
            },
            thumbnail: None,
            duration: seconds(entity.get("duration")),
            ready: false,
        });
    }
    if tracks.is_empty() {
        return Err(ImportError::Rejected(SPOTIFY_EMPTY.into()));
    }

    let cut_short = kind == Kind::Playlist && tracks.len() >= SPOTIFY_EMBED_LIMIT;
    Ok(Imported {
        source: Origin::Spotify,
        kind,
        name,
        cover,
        tracks,
        note: cut_short.then(|| SPOTIFY_LIMIT_NOTE.to_owned()),
        convert_url: cut_short.then(|| CONVERT_URL.to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn link(text: &str) -> Result<Pasted, ImportError> {
        read_pasted(text)
    }

    fn youtube(list: Option<&str>, video: Option<&str>) -> Result<Pasted, ImportError> {
        Ok(Pasted::Link(Link::YouTube {
            list: list.map(str::to_owned),
            video: video.map(str::to_owned),
        }))
    }

    #[test]
    fn reads_youtube_links_in_every_shape() {
        let list = "PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI";
        assert_eq!(
            link(&format!("https://www.youtube.com/playlist?list={list}")),
            youtube(Some(list), None)
        );
        assert_eq!(
            link(&format!("music.youtube.com/playlist?list={list}&si=x")),
            youtube(Some(list), None)
        );
        assert_eq!(
            link("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ"),
            youtube(Some("RDdQw4w9WgXcQ"), Some("dQw4w9WgXcQ"))
        );
        assert_eq!(
            link("https://youtu.be/dQw4w9WgXcQ?t=10"),
            youtube(None, Some("dQw4w9WgXcQ"))
        );
        assert_eq!(
            link("https://m.youtube.com/shorts/dQw4w9WgXcQ"),
            youtube(None, Some("dQw4w9WgXcQ"))
        );
    }

    #[test]
    fn reads_spotify_links_and_uris() {
        let expected = Ok(Pasted::Link(Link::Spotify {
            kind: Kind::Playlist,
            id: "37i9dQZF1DXcBWIGoYBM5M".into(),
        }));
        assert_eq!(
            link("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc"),
            expected
        );
        assert_eq!(
            link("open.spotify.com/intl-vi/playlist/37i9dQZF1DXcBWIGoYBM5M"),
            expected
        );
        assert_eq!(link("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"), expected);
        assert_eq!(
            link("https://open.spotify.com/album/6N9PS4QXF1D0OWPk0Sxtb4"),
            Ok(Pasted::Link(Link::Spotify {
                kind: Kind::Album,
                id: "6N9PS4QXF1D0OWPk0Sxtb4".into()
            }))
        );
        assert!(matches!(
            link("https://spotify.link/abc123"),
            Ok(Pasted::Short(_))
        ));
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        let unsupported = Err(ImportError::Rejected(UNSUPPORTED.into()));
        assert_eq!(link("https://example.com/x"), unsupported);
        assert_eq!(link("https://notspotify.com/playlist/abc"), unsupported);
        assert_eq!(link("https://www.youtube.com/feed/trending"), unsupported);
        // A video id that is not one, and a list id with characters YouTube never uses.
        assert_eq!(link("https://youtu.be/short"), unsupported);
        assert_eq!(link("https://youtube.com/playlist?list=a%20b"), unsupported);
        assert_eq!(link("https://"), unsupported);
        assert_eq!(link("   "), Err(ImportError::Rejected(EMPTY_INPUT.into())));
    }

    fn video(id: &str, title: &str, channel: &str) -> SourceTrack {
        SourceTrack {
            id: format!("{id:_<11}"),
            title: title.into(),
            artists: vec![channel.into()],
            duration: Some(200),
            thumbnail: None,
        }
    }

    #[test]
    fn a_playlist_keeps_playable_videos_once_each() {
        let list = SourceVideoList {
            title: Some("  Nhạc   chill ".into()),
            thumbnail: None,
            tracks: vec![
                video("a", "Lạc Trôi", "Sơn Tùng M-TP - Topic"),
                video("b", "[Deleted video]", ""),
                video("a", "Lạc Trôi", "Sơn Tùng M-TP"),
                video("c", "Untitled", ""),
            ],
            more: false,
        };
        let imported = from_video_list(list).unwrap();
        assert_eq!(imported.name, "Nhạc chill");
        assert_eq!(imported.kind, Kind::Playlist);
        assert_eq!(imported.tracks.len(), 2);
        assert_eq!(imported.tracks[0].artist, "Sơn Tùng M-TP");
        assert_eq!(imported.tracks[1].artist, "YouTube");
        assert!(imported.tracks.iter().all(|track| track.ready));
        assert_eq!(
            imported.tracks[0].thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/a__________/sddefault.jpg")
        );
        // Without a cover of its own, the list takes its first track's.
        assert_eq!(imported.cover, imported.tracks[0].thumbnail);
        assert_eq!(imported.note, None);
    }

    #[test]
    fn a_playlist_that_goes_on_says_so_and_an_empty_one_is_refused() {
        let long = SourceVideoList {
            title: None,
            thumbnail: None,
            tracks: vec![video("a", "One", "A")],
            more: true,
        };
        let imported = from_video_list(long).unwrap();
        assert_eq!(imported.name, "YouTube Playlist");
        assert!(imported.note.unwrap().contains("1000"));

        let empty = SourceVideoList {
            title: None,
            thumbnail: None,
            tracks: vec![video("b", "[Private video]", "")],
            more: false,
        };
        assert_eq!(
            from_video_list(empty),
            Err(ImportError::Rejected(PLAYLIST_EMPTY.into()))
        );
    }

    struct Fake {
        list: Result<SourceVideoList, Unavailable>,
        video: Result<SourceTrack, Unavailable>,
    }

    impl ListSource for Fake {
        async fn video_list(
            &self,
            _id: &str,
            _limit: usize,
        ) -> Result<SourceVideoList, Unavailable> {
            self.list.clone()
        }
        async fn video(&self, _id: &str) -> Result<SourceTrack, Unavailable> {
            self.video.clone()
        }
    }

    fn one_list() -> SourceVideoList {
        SourceVideoList {
            title: Some("List".into()),
            thumbnail: None,
            tracks: vec![video("a", "From the list", "A")],
            more: false,
        }
    }

    #[tokio::test]
    async fn a_watch_link_in_a_mix_imports_the_video() {
        let fake = Fake {
            list: Ok(one_list()),
            video: Ok(video("v", "The video", "V")),
        };
        let imported = from_youtube(&fake, Some("RDxyz"), Some("v__________"))
            .await
            .unwrap();
        assert_eq!(imported.kind, Kind::Track);
        assert_eq!(imported.name, "The video");
        // A real playlist in the same kind of link is imported as a playlist.
        let imported = from_youtube(&fake, Some("PLxyz"), Some("v__________"))
            .await
            .unwrap();
        assert_eq!(imported.kind, Kind::Playlist);
    }

    #[tokio::test]
    async fn a_missing_playlist_falls_back_to_the_video_in_the_link() {
        let fake = Fake {
            list: Err(Unavailable::Missing),
            video: Ok(video("v", "The video", "V")),
        };
        let imported = from_youtube(&fake, Some("PLgone"), Some("v__________"))
            .await
            .unwrap();
        assert_eq!(imported.kind, Kind::Track);
        assert_eq!(
            from_youtube(&fake, Some("PLgone"), None).await,
            Err(ImportError::Rejected(PLAYLIST_MISSING.into()))
        );
    }

    #[tokio::test]
    async fn failures_are_told_apart_from_missing_things() {
        let broken = Fake {
            list: Err(Unavailable::Failed("timeout".into())),
            video: Err(Unavailable::Failed("timeout".into())),
        };
        assert_eq!(
            from_youtube(&broken, Some("PLx"), None).await,
            Err(ImportError::Failed(PLAYLIST_FAILED.into()))
        );
        assert_eq!(
            from_youtube(&broken, None, Some("v__________")).await,
            Err(ImportError::Failed(VIDEO_FAILED.into()))
        );
        let gone = Fake {
            list: Err(Unavailable::Missing),
            video: Err(Unavailable::Missing),
        };
        assert_eq!(
            from_youtube(&gone, None, Some("v__________")).await,
            Err(ImportError::Rejected(VIDEO_MISSING.into()))
        );
    }

    fn embed(entity: &Value) -> String {
        let data =
            json!({ "props": { "pageProps": { "state": { "data": { "entity": entity } } } } });
        format!(
            r#"<html><head></head><body><script id="__NEXT_DATA__" type="application/json">{data}</script></body></html>"#
        )
    }

    #[test]
    fn reads_a_spotify_playlist_embed() {
        let entity = json!({
            "type": "playlist",
            "name": "Today’s Top Hits",
            "coverArt": { "sources": [{ "url": "https://i.scdn.co/image/cover" }] },
            "trackList": [
                { "title": "Babydoll", "subtitle": "Jamie Miller", "duration": 178_822 },
                { "title": "Song", "subtitle": "A,\u{a0}B", "duration": 200_400 },
                { "title": "", "subtitle": "Nobody" }
            ]
        });
        let imported = from_spotify_embed(&embed(&entity), Kind::Playlist).unwrap();
        assert_eq!(imported.source, Origin::Spotify);
        assert_eq!(imported.name, "Today’s Top Hits");
        assert_eq!(
            imported.cover.as_deref(),
            Some("https://i.scdn.co/image/cover")
        );
        assert_eq!(imported.tracks.len(), 2);
        assert_eq!(imported.tracks[0].duration, 179);
        assert_eq!(imported.tracks[1].artist, "A, B");
        assert!(
            imported
                .tracks
                .iter()
                .all(|track| !track.ready && track.id.is_none())
        );
        assert_eq!(imported.note, None);
    }

    #[test]
    fn a_full_spotify_embed_says_it_may_be_cut_short() {
        let list: Vec<Value> = (0..100)
            .map(|n| json!({ "title": format!("Song {n}"), "subtitle": "A", "duration": 1000 }))
            .collect();
        let entity = json!({ "name": "Long", "trackList": list });
        let imported = from_spotify_embed(&embed(&entity), Kind::Playlist).unwrap();
        assert!(imported.note.is_some());
        assert_eq!(imported.convert_url.as_deref(), Some(CONVERT_URL));
        // An album of the same length is complete: Spotify lists albums whole.
        let album = from_spotify_embed(&embed(&entity), Kind::Album).unwrap();
        assert_eq!(album.note, None);
    }

    #[test]
    fn reads_a_single_spotify_track() {
        let entity = json!({
            "type": "track",
            "name": "Never Gonna Give You Up",
            "artists": [{ "name": "Rick Astley" }],
            "duration": 213_573,
            "visualIdentity": { "image": [{ "url": "https://image-cdn/cover" }] }
        });
        let imported = from_spotify_embed(&embed(&entity), Kind::Track).unwrap();
        assert_eq!(imported.cover.as_deref(), Some("https://image-cdn/cover"));
        assert_eq!(
            imported.tracks,
            vec![ImportedTrack {
                id: None,
                title: "Never Gonna Give You Up".into(),
                artist: "Rick Astley".into(),
                thumbnail: None,
                duration: 214,
                ready: false,
            }]
        );
    }

    #[test]
    fn says_why_a_spotify_page_could_not_be_used() {
        assert_eq!(
            from_spotify_embed("<html>no data</html>", Kind::Playlist),
            Err(ImportError::Failed(SPOTIFY_UNREADABLE.into()))
        );
        let no_entity = r#"<script id="__NEXT_DATA__">{"props":{}}</script>"#;
        assert_eq!(
            from_spotify_embed(no_entity, Kind::Playlist),
            Err(ImportError::Rejected(SPOTIFY_PRIVATE.into()))
        );
        assert_eq!(
            from_spotify_embed(
                &embed(&json!({ "name": "Empty", "trackList": [] })),
                Kind::Playlist
            ),
            Err(ImportError::Rejected(SPOTIFY_EMPTY.into()))
        );
    }

    #[test]
    fn serialises_like_the_old_server() {
        let track = ImportedTrack {
            id: None,
            title: "T".into(),
            artist: "A".into(),
            thumbnail: None,
            duration: 3,
            ready: false,
        };
        assert_eq!(
            serde_json::to_string(&track).unwrap(),
            r#"{"title":"T","artist":"A","duration":3,"ready":false}"#
        );
        let imported = Imported {
            source: Origin::Spotify,
            kind: Kind::Album,
            name: "N".into(),
            cover: None,
            tracks: vec![],
            note: None,
            convert_url: None,
        };
        assert_eq!(
            serde_json::to_string(&imported).unwrap(),
            r#"{"source":"spotify","type":"album","name":"N","cover":null,"tracks":[],"note":null,"convertUrl":null}"#
        );
    }
}
