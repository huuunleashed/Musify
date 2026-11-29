//! Browsing YouTube Music: playlists and albums as cards and pages, moods and
//! genres, and the charts overview. Shaping only; `routes/browse.rs` fetches
//! and caches.

use serde::Serialize;

use crate::{
    artist::artist_card,
    search::{ArtistCard, SearchTrack, search_track},
    ytmusic::{
        CollectionKind, SourceCharts, SourceCollection, SourceCollectionPage, SourceGenre,
        SourceGenrePage, is_video_id, upgrade_thumbnail_url,
    },
};

/// A playlist or an album, as a card.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectionCard {
    pub id: String,
    /// "playlist" or "album".
    pub kind: &'static str,
    pub name: String,
    /// Who made it, as one line; empty when unknown.
    pub subtitle: String,
    pub thumbnail: Option<String>,
    pub track_count: Option<u64>,
    pub year: Option<u16>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectionPage {
    #[serde(flatten)]
    pub card: CollectionCard,
    pub description: Option<String>,
    pub tracks: Vec<SearchTrack>,
    pub related: Vec<CollectionCard>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenreChip {
    pub id: String,
    pub name: String,
    /// `#rrggbb`.
    pub color: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenreList {
    pub moods: Vec<GenreChip>,
    pub genres: Vec<GenreChip>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenreSection {
    pub title: String,
    pub items: Vec<CollectionCard>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenrePage {
    pub id: String,
    pub name: String,
    pub sections: Vec<GenreSection>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChartsOverview {
    pub country: String,
    pub countries: Vec<String>,
    pub top: Vec<SearchTrack>,
    pub trending: Vec<SearchTrack>,
    pub artists: Vec<ArtistCard>,
    pub playlists: Vec<CollectionCard>,
}

/// Playlist, album and genre ids: letters, digits, `-` and `_`.
pub fn is_browse_id(id: &str) -> bool {
    (2..=128).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

pub fn card(source: SourceCollection) -> CollectionCard {
    CollectionCard {
        kind: match source.kind {
            CollectionKind::Playlist => "playlist",
            CollectionKind::Album => "album",
        },
        subtitle: source
            .byline
            .iter()
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        thumbnail: source.thumbnail.as_deref().map(upgrade_thumbnail_url),
        name: source.name,
        id: source.id,
        track_count: source.track_count,
        year: source.year,
    }
}

/// Cards in order, without repeats or entries that cannot be opened.
pub fn cards(sources: Vec<SourceCollection>) -> Vec<CollectionCard> {
    let mut seen = std::collections::HashSet::new();
    sources
        .into_iter()
        .filter(|source| is_browse_id(&source.id) && !source.name.trim().is_empty())
        .filter(|source| seen.insert(source.id.clone()))
        .map(card)
        .collect()
}

/// Playable tracks only (a deleted video leaves an empty slot), without repeats.
pub fn tracks(
    sources: Vec<crate::ytmusic::SourceTrack>,
    fallback_artist: &str,
) -> Vec<SearchTrack> {
    let mut seen = std::collections::HashSet::new();
    sources
        .into_iter()
        .filter(|track| is_video_id(&track.id) && seen.insert(track.id.clone()))
        .map(|track| search_track(track, fallback_artist))
        .collect()
}

pub fn page(source: SourceCollectionPage) -> CollectionPage {
    let card = card(source.card);
    let fallback = card.subtitle.clone();
    CollectionPage {
        tracks: tracks(source.tracks, &fallback),
        related: cards(source.related)
            .into_iter()
            .filter(|related| related.id != card.id)
            .collect(),
        description: source.description.map(|text| text.trim().to_owned()),
        card,
    }
}

pub fn color(argb: u32) -> String {
    format!("#{:06x}", argb & 0x00ff_ffff)
}

pub fn genre_list(sources: Vec<SourceGenre>) -> GenreList {
    let (moods, genres): (Vec<_>, Vec<_>) = sources
        .into_iter()
        .filter(|genre| is_browse_id(&genre.id))
        .partition(|genre| genre.is_mood);
    let chip = |genre: SourceGenre| GenreChip {
        color: color(genre.color),
        id: genre.id,
        name: genre.name,
    };
    GenreList {
        moods: moods.into_iter().map(chip).collect(),
        genres: genres.into_iter().map(chip).collect(),
    }
}

pub fn genre_page(source: SourceGenrePage) -> GenrePage {
    GenrePage {
        id: source.id,
        name: source.name,
        sections: source
            .sections
            .into_iter()
            .map(|(title, items)| GenreSection {
                title,
                items: cards(items),
            })
            .filter(|section| !section.items.is_empty())
            .collect(),
    }
}

pub fn overview(country: &str, source: SourceCharts) -> ChartsOverview {
    ChartsOverview {
        country: country.to_uppercase(),
        countries: source.countries,
        top: tracks(source.top, ""),
        trending: tracks(source.trending, ""),
        artists: source.artists.into_iter().map(artist_card).collect(),
        playlists: cards(source.playlists),
    }
}

/// What to ask the source for suggestions: trimmed, at most 80 characters; None when too short.
pub fn suggestion_query(raw: &str) -> Option<String> {
    let query: String = raw.trim().chars().take(80).collect();
    (query.chars().count() >= 2).then_some(query)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ytmusic::SourceTrack;

    fn collection(id: &str, name: &str) -> SourceCollection {
        SourceCollection {
            id: id.to_owned(),
            kind: CollectionKind::Playlist,
            name: name.to_owned(),
            byline: vec!["  YouTube Music ".to_owned(), String::new()],
            thumbnail: Some("https://lh3.googleusercontent.com/abc=w120-h120".to_owned()),
            track_count: Some(40),
            year: None,
        }
    }

    #[test]
    fn ids_are_url_safe_and_bounded() {
        assert!(is_browse_id("PL4fGSI1pDJn5kI81J1fYWK5eZRl1zJ5kM"));
        assert!(is_browse_id("MPREb_O2gXCdCVGsZ"));
        assert!(!is_browse_id("a"));
        assert!(!is_browse_id("../etc"));
        assert!(!is_browse_id(&"x".repeat(200)));
    }

    #[test]
    fn cards_drop_repeats_and_blanks_and_get_large_art() {
        let shaped = cards(vec![
            collection("PLaaa", "Nhạc chill"),
            collection("PLaaa", "Nhạc chill"),
            collection("PLbbb", "  "),
            collection("bad id!", "x"),
        ]);
        assert_eq!(shaped.len(), 1);
        assert_eq!(shaped[0].subtitle, "YouTube Music");
        assert_eq!(shaped[0].kind, "playlist");
        assert!(shaped[0].thumbnail.as_deref().unwrap().ends_with("-l90-rj"));
    }

    #[test]
    fn pages_keep_playable_tracks_and_leave_themselves_out_of_related() {
        let track = |id: &str| SourceTrack {
            id: id.to_owned(),
            title: "Bài".to_owned(),
            artists: vec![],
            duration: Some(200),
            thumbnail: None,
        };
        let shaped = page(SourceCollectionPage {
            card: collection("PLaaa", "Nhạc chill"),
            description: Some("  Thư giãn  ".to_owned()),
            tracks: vec![track("hGu7BVQy5G0"), track("hGu7BVQy5G0"), track("")],
            related: vec![
                collection("PLaaa", "Nhạc chill"),
                collection("PLccc", "Khác"),
            ],
        });
        assert_eq!(shaped.tracks.len(), 1);
        assert_eq!(shaped.tracks[0].artist, "YouTube Music");
        assert_eq!(shaped.related.len(), 1);
        assert_eq!(shaped.description.as_deref(), Some("Thư giãn"));
        let json = serde_json::to_value(&shaped).unwrap();
        assert_eq!(json["trackCount"], 40);
        assert_eq!(json["id"], "PLaaa");
    }

    #[test]
    fn genres_split_into_moods_and_genres_with_css_colours() {
        let list = genre_list(vec![
            SourceGenre {
                id: "ggMPOchill".to_owned(),
                name: "Chill".to_owned(),
                is_mood: true,
                color: 0xff1a2b3c,
            },
            SourceGenre {
                id: "ggMPOkpop".to_owned(),
                name: "K-Pop".to_owned(),
                is_mood: false,
                color: 0xffff0000,
            },
        ]);
        assert_eq!(list.moods[0].color, "#1a2b3c");
        assert_eq!(list.genres[0].name, "K-Pop");
    }

    #[test]
    fn suggestions_need_two_characters() {
        assert_eq!(suggestion_query(" d "), None);
        assert_eq!(suggestion_query(" đen ").as_deref(), Some("đen"));
        assert_eq!(suggestion_query(&"a".repeat(200)).unwrap().len(), 80);
    }
}
