//! Which audio a listener gets: the quality they asked for, the container their
//! browser can play, and the stream that best fits both.

use regex::Regex;
use std::sync::LazyLock;

/// `?q=low` asks for a small file (mobile data); anything else is the best available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quality {
    Best,
    Low,
}

impl Quality {
    pub fn from_query(q: Option<&str>) -> Self {
        if q == Some("low") {
            Self::Low
        } else {
            Self::Best
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Best => "best",
            Self::Low => "low",
        }
    }
}

/// What the browser can decode. Apple's browsers cannot play Opus in WebM, so
/// they are given AAC in MP4; everything else takes whichever sounds best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Container {
    Any,
    M4a,
}

static APPLE_MOBILE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)iPhone|iPad|iPod").expect("valid pattern"));
static SAFARI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Safari").expect("valid pattern"));
static NOT_SAFARI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)Chrome|Chromium|Edg|OPR|Android|Firefox").expect("valid pattern")
});

impl Container {
    /// `?fmt=` wins when it names a container; otherwise the user agent decides.
    pub fn choose(fmt: Option<&str>, user_agent: &str) -> Self {
        match fmt
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("m4a" | "mp4" | "aac") => return Self::M4a,
            Some("auto" | "webm" | "opus") => return Self::Any,
            _ => {}
        }
        // Every browser on iOS and iPadOS is WebKit, whatever it calls itself.
        if APPLE_MOBILE.is_match(user_agent) {
            return Self::M4a;
        }
        // Desktop Safari: says "Safari" and none of the names other engines add.
        if SAFARI.is_match(user_agent) && !NOT_SAFARI.is_match(user_agent) {
            return Self::M4a;
        }
        Self::Any
    }
}

/// One file per (container, quality, video) in the cache.
pub fn cache_key(id: &str, quality: Quality, container: Container) -> String {
    let prefix = match container {
        Container::Any => "",
        Container::M4a => "m4a_",
    };
    format!("{prefix}{}_{id}", quality.label())
}

/// The copies that can serve a request, best first. Every browser that takes
/// any container also plays the AAC copy made for Apple devices, so a track one
/// of those has fetched is not fetched again; the reverse does not hold.
pub fn cache_keys(id: &str, quality: Quality, container: Container) -> Vec<String> {
    match container {
        Container::Any => vec![
            cache_key(id, quality, Container::Any),
            cache_key(id, quality, Container::M4a),
        ],
        Container::M4a => vec![cache_key(id, quality, Container::M4a)],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Opus,
    /// AAC-LC (`mp4a.40.2`): what every Apple device decodes.
    Aac,
    /// HE-AAC and anything else in an MP4.
    OtherMp4,
    Other,
}

/// An audio-only stream the source offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub url: String,
    /// `audio/webm` or `audio/mp4`, without parameters.
    pub content_type: String,
    pub codec: Codec,
    /// Bits per second.
    pub bitrate: u32,
    pub size: Option<u64>,
}

impl Candidate {
    fn is_mp4(&self) -> bool {
        self.content_type == "audio/mp4"
    }
}

/// Above this a "low" stream is no longer low.
const LOW_BITRATE_CEILING: u32 = 80_000;
/// Opus at or above this is transparent for music; below it, AAC at 128k is the better file.
const GOOD_OPUS_BITRATE: u32 = 110_000;

/// The stream to serve, or `None` if nothing fits the container.
///
/// - Best: Opus if it is good enough, else the highest bitrate of anything.
///   For M4A: AAC-LC before HE-AAC, then the highest bitrate.
/// - Low: the best stream under the ceiling, else the smallest there is.
pub fn pick(
    candidates: &[Candidate],
    quality: Quality,
    container: Container,
) -> Option<&Candidate> {
    let fits = |candidate: &&Candidate| container == Container::Any || candidate.is_mp4();
    let pool: Vec<&Candidate> = candidates.iter().filter(fits).collect();

    match quality {
        Quality::Low => pool
            .iter()
            .filter(|candidate| candidate.bitrate <= LOW_BITRATE_CEILING)
            .max_by_key(|candidate| candidate.bitrate)
            .or_else(|| pool.iter().min_by_key(|candidate| candidate.bitrate))
            .copied(),
        Quality::Best => {
            let preferred = |candidate: &&&Candidate| match container {
                Container::Any => {
                    candidate.codec == Codec::Opus && candidate.bitrate >= GOOD_OPUS_BITRATE
                }
                Container::M4a => candidate.codec == Codec::Aac,
            };
            pool.iter()
                .filter(preferred)
                .max_by_key(|candidate| candidate.bitrate)
                .or_else(|| pool.iter().max_by_key(|candidate| candidate.bitrate))
                .copied()
        }
    }
}

/// File extension for a content type, as the old server reported it from `/resolve`.
pub fn extension(content_type: &str) -> &'static str {
    match content_type {
        "audio/mp4" => "m4a",
        "audio/mpeg" => "mp3",
        "audio/ogg" => "ogg",
        _ => "webm",
    }
}

/// The content type for an extension reported by yt-dlp.
pub fn content_type_for(extension: &str) -> &'static str {
    match extension.to_ascii_lowercase().as_str() {
        "m4a" | "mp4" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        _ => "audio/webm",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/151.0.0.0 Safari/537.36";
    const SAFARI_MAC: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Safari/605.1.15";
    const CHROME_IOS: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/151.0.0.0 Mobile/15E148 Safari/604.1";
    const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";

    fn stream(content_type: &str, codec: Codec, bitrate: u32) -> Candidate {
        Candidate {
            url: format!("https://cdn.test/{bitrate}"),
            content_type: content_type.to_owned(),
            codec,
            bitrate,
            size: None,
        }
    }

    /// What YouTube offers for an ordinary music track.
    fn usual() -> Vec<Candidate> {
        vec![
            stream("audio/mp4", Codec::OtherMp4, 48_836),
            stream("audio/webm", Codec::Opus, 53_454),
            stream("audio/webm", Codec::Opus, 71_018),
            stream("audio/mp4", Codec::Aac, 129_528),
            stream("audio/webm", Codec::Opus, 138_951),
        ]
    }

    #[test]
    fn only_low_is_low() {
        assert_eq!(Quality::from_query(Some("low")), Quality::Low);
        assert_eq!(Quality::from_query(Some("best")), Quality::Best);
        assert_eq!(Quality::from_query(Some("LOW")), Quality::Best);
        assert_eq!(Quality::from_query(None), Quality::Best);
    }

    #[test]
    fn apple_browsers_get_m4a() {
        assert_eq!(Container::choose(None, SAFARI_MAC), Container::M4a);
        assert_eq!(Container::choose(None, CHROME_IOS), Container::M4a);
    }

    #[test]
    fn other_browsers_take_whatever_is_best() {
        assert_eq!(Container::choose(None, CHROME), Container::Any);
        assert_eq!(Container::choose(None, FIREFOX), Container::Any);
        assert_eq!(Container::choose(None, ""), Container::Any);
    }

    #[test]
    fn an_explicit_format_overrides_the_user_agent() {
        assert_eq!(Container::choose(Some("m4a"), CHROME), Container::M4a);
        assert_eq!(Container::choose(Some(" AAC "), CHROME), Container::M4a);
        assert_eq!(Container::choose(Some("webm"), SAFARI_MAC), Container::Any);
        // Not a container at all: fall back to the user agent.
        assert_eq!(Container::choose(Some("flac"), SAFARI_MAC), Container::M4a);
    }

    #[test]
    fn cache_keys_match_the_old_server() {
        assert_eq!(
            cache_key("hGu7BVQy5G0", Quality::Best, Container::Any),
            "best_hGu7BVQy5G0"
        );
        assert_eq!(
            cache_key("hGu7BVQy5G0", Quality::Low, Container::M4a),
            "m4a_low_hGu7BVQy5G0"
        );
    }

    #[test]
    fn a_listener_who_takes_anything_can_have_the_apple_copy() {
        assert_eq!(
            cache_keys("abc", Quality::Best, Container::Any),
            ["best_abc", "m4a_best_abc"]
        );
        assert_eq!(
            cache_keys("abc", Quality::Low, Container::M4a),
            ["m4a_low_abc"]
        );
    }

    #[test]
    fn best_prefers_good_opus() {
        let streams = usual();
        let picked = pick(&streams, Quality::Best, Container::Any).unwrap();
        assert_eq!((picked.codec, picked.bitrate), (Codec::Opus, 138_951));
    }

    #[test]
    fn best_falls_back_to_the_highest_bitrate_when_opus_is_thin() {
        let mut streams = usual();
        streams.pop();
        let picked = pick(&streams, Quality::Best, Container::Any).unwrap();
        assert_eq!((picked.codec, picked.bitrate), (Codec::Aac, 129_528));
    }

    #[test]
    fn m4a_prefers_aac_lc_and_never_leaves_mp4() {
        let streams = usual();
        let picked = pick(&streams, Quality::Best, Container::M4a).unwrap();
        assert_eq!((picked.codec, picked.bitrate), (Codec::Aac, 129_528));

        let only_he = vec![
            stream("audio/mp4", Codec::OtherMp4, 48_836),
            stream("audio/webm", Codec::Opus, 138_951),
        ];
        let picked = pick(&only_he, Quality::Best, Container::M4a).unwrap();
        assert_eq!(picked.content_type, "audio/mp4");

        let no_mp4 = vec![stream("audio/webm", Codec::Opus, 138_951)];
        assert!(pick(&no_mp4, Quality::Best, Container::M4a).is_none());
    }

    #[test]
    fn low_takes_the_best_small_stream() {
        let streams = usual();
        let picked = pick(&streams, Quality::Low, Container::Any).unwrap();
        assert_eq!(picked.bitrate, 71_018);
        let streams = usual();
        let picked = pick(&streams, Quality::Low, Container::M4a).unwrap();
        assert_eq!(picked.bitrate, 48_836);
    }

    #[test]
    fn low_takes_the_smallest_when_nothing_is_small() {
        let streams = vec![
            stream("audio/webm", Codec::Opus, 138_951),
            stream("audio/mp4", Codec::Aac, 129_528),
        ];
        assert_eq!(
            pick(&streams, Quality::Low, Container::Any)
                .unwrap()
                .bitrate,
            129_528
        );
    }

    #[test]
    fn nothing_to_pick_from() {
        assert!(pick(&[], Quality::Best, Container::Any).is_none());
    }

    #[test]
    fn extensions_and_content_types_round_trip() {
        assert_eq!(extension("audio/mp4"), "m4a");
        assert_eq!(extension("audio/webm"), "webm");
        assert_eq!(content_type_for("M4A"), "audio/mp4");
        assert_eq!(content_type_for("webm"), "audio/webm");
        assert_eq!(content_type_for("opus"), "audio/ogg");
        assert_eq!(content_type_for("???"), "audio/webm");
    }
}
