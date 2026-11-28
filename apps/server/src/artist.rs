//! Artist profiles: the page for a known artist id, and finding the right
//! artist from a credit line such as "MIN, Trúc Nhân" or "Đen - Topic".

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::{
    search::{ArtistCard, SearchTrack, rank::rank_and_dedupe_artists, search_track},
    ytmusic::{MainItem, SearchSource, SourceArtist, upgrade_thumbnail_url},
};

const UNKNOWN_ARTIST_NAME: &str = "Unknown artist";
const MAX_RELATED: usize = 10;
/// Enough to cover an artist's whole catalogue in one request.
const ALL_SONGS_LIMIT: usize = 100;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct RelatedArtist {
    pub id: String,
    pub name: String,
    pub subscribers: String,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtistProfile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub subscribers: String,
    pub thumbnail: Option<String>,
    pub songs: Vec<SearchTrack>,
    pub related_artists: Vec<RelatedArtist>,
}

/// Audience size as short Vietnamese text: "8,08 Tr người theo dõi".
pub fn audience_label(count: Option<u64>) -> String {
    let Some(count) = count.filter(|count| *count > 0) else {
        return String::new();
    };
    let scaled = |value: f64, unit: &str| {
        // Two significant decimals at most, with a decimal comma and no trailing zeros.
        let text = format!("{value:.2}");
        let text = text
            .trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",");
        format!("{text} {unit} người theo dõi")
    };
    match count {
        1_000_000_000.. => scaled(count as f64 / 1e9, "T"),
        1_000_000.. => scaled(count as f64 / 1e6, "Tr"),
        1_000.. => scaled(count as f64 / 1e3, "N"),
        _ => format!("{count} người theo dõi"),
    }
}

pub fn artist_card(artist: SourceArtist) -> ArtistCard {
    let subscribers = audience_label(artist.subscribers);
    ArtistCard {
        subtitle: if subscribers.is_empty() {
            "Nghệ sĩ".to_owned()
        } else {
            format!("Nghệ sĩ • {subscribers}")
        },
        subscribers,
        thumbnail: artist.thumbnail.as_deref().map(upgrade_thumbnail_url),
        name: if artist.name.trim().is_empty() {
            UNKNOWN_ARTIST_NAME.to_owned()
        } else {
            artist.name
        },
        id: artist.id,
        description: None,
        song_count: None,
    }
}

/// The full profile: every song the source lists for the artist, then the
/// best-known ones, without repeats.
pub async fn artist_profile<S: SearchSource>(
    source: &S,
    id: &str,
) -> Result<ArtistProfile, String> {
    let page = source.artist(id).await?;
    let name = if page.name.trim().is_empty() {
        UNKNOWN_ARTIST_NAME.to_owned()
    } else {
        page.name
    };

    let mut songs: Vec<SearchTrack> = Vec::new();
    let mut add = |tracks: Vec<crate::ytmusic::SourceTrack>| {
        for track in tracks {
            if !track.id.is_empty() && !songs.iter().any(|known| known.id == track.id) {
                songs.push(search_track(track, &name));
            }
        }
    };
    if let Some(playlist_id) = &page.all_tracks_playlist {
        match source.playlist(playlist_id, ALL_SONGS_LIMIT).await {
            Ok(playlist) => add(playlist.tracks),
            Err(error) => tracing::warn!(%error, "full song list unavailable, using top songs"),
        }
    }
    add(page.top_tracks);

    let related_artists = page
        .similar
        .into_iter()
        .filter(|artist| !artist.id.is_empty() && artist.id != id)
        .take(MAX_RELATED)
        .map(|artist| RelatedArtist {
            subscribers: audience_label(artist.subscribers),
            thumbnail: artist.thumbnail.as_deref().map(upgrade_thumbnail_url),
            name: if artist.name.trim().is_empty() {
                UNKNOWN_ARTIST_NAME.to_owned()
            } else {
                artist.name
            },
            id: artist.id,
        })
        .collect();

    Ok(ArtistProfile {
        id: id.to_owned(),
        name,
        description: page.description.unwrap_or_default(),
        subscribers: audience_label(page.subscribers),
        thumbnail: page.thumbnail.as_deref().map(upgrade_thumbnail_url),
        songs,
        related_artists,
    })
}

static TOPIC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*-\s*topic(?-u:\b)").expect("static pattern is valid"));
static LABEL_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?-u:\b)(?:official|vevo|music|records|entertainment)(?-u:\b)")
        .expect("static pattern is valid")
});
static CREDIT_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i),|&|(?-u:\b)feat\.?(?-u:\b)|(?-u:\b)ft\.?(?-u:\b)|(?-u:\b)with(?-u:\b)|(?-u:\b)x(?-u:\b)|·|•|/",
    )
    .expect("static pattern is valid")
});

/// The lead artist of a credit line, without channel boilerplate. None if nothing is left.
pub fn primary_artist_name(raw: &str) -> Option<String> {
    let without_topic = TOPIC.replace_all(raw, "");
    let without_labels = LABEL_WORDS.replace_all(&without_topic, "");
    let cleaned = without_labels
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        return None;
    }
    let lead = CREDIT_SEPARATOR
        .split(&cleaned)
        .map(str::trim)
        .find(|part| !part.is_empty())
        .unwrap_or(&cleaned);
    Some(lead.to_owned())
}

/// Finds the artist a credit line refers to and loads their profile.
/// `Ok(None)` when nobody matches.
pub async fn resolve_artist_by_name<S: SearchSource>(
    source: &S,
    raw_name: &str,
) -> Result<Option<ArtistProfile>, String> {
    let Some(name) = primary_artist_name(raw_name) else {
        return Ok(None);
    };

    let mut candidates: Vec<ArtistCard> = match source.search_artists(&name).await {
        Ok(found) => found.into_iter().map(artist_card).collect(),
        Err(error) => {
            tracing::warn!(%error, "artist search failed");
            Vec::new()
        }
    };
    if candidates.is_empty()
        && let Ok(items) = source.search_main(&name).await
    {
        candidates = items
            .into_iter()
            .filter_map(|item| match item {
                MainItem::Artist(artist) => Some(artist_card(artist)),
                MainItem::Track(_) => None,
            })
            .collect();
    }

    let Some(best) = rank_and_dedupe_artists(candidates, &name)
        .into_iter()
        .next()
    else {
        return Ok(None);
    };

    Ok(Some(match artist_profile(source, &best.id).await {
        Ok(mut profile) => {
            if profile.thumbnail.is_none() {
                profile.thumbnail = best.thumbnail;
            }
            if profile.subscribers.is_empty() {
                profile.subscribers = best.subscribers;
            }
            profile
        }
        // The page would not load; what search told us is still worth showing.
        Err(_) => ArtistProfile {
            id: best.id,
            name: best.name,
            description: String::new(),
            subscribers: best.subscribers,
            thumbnail: best.thumbnail,
            songs: Vec::new(),
            related_artists: Vec::new(),
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audiences_are_shortened_with_vietnamese_units() {
        assert_eq!(audience_label(Some(8_080_000)), "8,08 Tr người theo dõi");
        assert_eq!(audience_label(Some(2_000_000)), "2 Tr người theo dõi");
        assert_eq!(audience_label(Some(45_300)), "45,3 N người theo dõi");
        assert_eq!(audience_label(Some(1_250_000_000)), "1,25 T người theo dõi");
        assert_eq!(audience_label(Some(4)), "4 người theo dõi");
        assert_eq!(audience_label(Some(0)), "");
        assert_eq!(audience_label(None), "");
    }

    #[test]
    fn cards_carry_a_subtitle_and_an_upgraded_portrait() {
        let card = artist_card(SourceArtist {
            id: "UC1".to_owned(),
            name: "Đen".to_owned(),
            subscribers: Some(5_000_000),
            thumbnail: Some("https://yt3.googleusercontent.com/x=w60-h60".to_owned()),
        });
        assert_eq!(card.subtitle, "Nghệ sĩ • 5 Tr người theo dõi");
        assert_eq!(
            card.thumbnail.as_deref(),
            Some("https://yt3.googleusercontent.com/x=w544-h544-l90-rj")
        );

        let bare = artist_card(SourceArtist {
            id: "UC2".to_owned(),
            name: " ".to_owned(),
            subscribers: None,
            thumbnail: None,
        });
        assert_eq!(
            (
                bare.name.as_str(),
                bare.subtitle.as_str(),
                bare.subscribers.as_str()
            ),
            ("Unknown artist", "Nghệ sĩ", "")
        );
    }

    #[test]
    fn the_lead_artist_is_extracted_from_messy_credits() {
        assert_eq!(
            primary_artist_name("MIN, Trúc Nhân").as_deref(),
            Some("MIN")
        );
        assert_eq!(
            primary_artist_name("Sơn Tùng M-TP - Topic").as_deref(),
            Some("Sơn Tùng M-TP")
        );
        assert_eq!(
            primary_artist_name("Đen ft. JustaTee").as_deref(),
            Some("Đen")
        );
        assert_eq!(
            primary_artist_name("AB Official Music").as_deref(),
            Some("AB")
        );
        assert_eq!(primary_artist_name("A • B").as_deref(), Some("A"));
        assert_eq!(primary_artist_name("Official Music"), None);
        assert_eq!(primary_artist_name("   "), None);
        // "x" only separates when it stands alone.
        assert_eq!(
            primary_artist_name("Alexx Max").as_deref(),
            Some("Alexx Max")
        );
    }
}
