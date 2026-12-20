//! Finding the audio for a video: a direct URL on YouTube's CDN, and what it is.
//!
//! Two ways to ask, and each is good at one thing:
//!
//! 1. **InnerTube** (the client library already used for search and charts)
//!    answers in about 0.2 s once warm, but YouTube serves only the first
//!    minute of most tracks from the address it gives: enough to start playing.
//! 2. **yt-dlp** takes about 4 s per track and gives an address for the whole
//!    file. It copes with more of YouTube's defences (cookies, proxies, PO tokens).
//!
//! So a track starts from the quick address and carries on from the whole one,
//! which is looked up meanwhile and asked for the same encoding (`itag`).
//!
//! The rest of the stream path depends on the `AudioResolver` trait, not on
//! either of them: the extraction side of YouTube changes often.

use std::{
    env,
    ffi::OsString,
    future::Future,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use rustypipe::{
    client::RustyPipe,
    error::{Error as PipeError, ExtractionError, UnavailabilityReason},
    model::{AudioCodec, AudioStream, AudioTrackType},
    param::Country,
};
use tokio::process::Command;

use super::{
    format::{Candidate, Codec, Container, Quality, content_type_for, pick},
    priority::{Slots, Urgency, concurrency},
};

/// Audio on the CDN, ready to be fetched.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedAudio {
    pub url: String,
    /// `audio/webm`, `audio/mp4`…
    pub content_type: String,
    pub size: Option<u64>,
    /// Seconds.
    pub duration: Option<f64>,
    /// Headers the CDN expects with the request, when the resolver names any.
    pub headers: Vec<(String, String)>,
    /// YouTube's number for this exact encoding of the track. Two addresses
    /// with the same itag are the same file.
    pub itag: Option<u32>,
    /// How much of the file the CDN is known to serve from this address,
    /// counted from the start; `None` when it serves all of it.
    pub covers: Option<u64>,
    /// Which of the resolver's ways found it, so a refusal can be traced back.
    pub way: Option<usize>,
    /// The file carries a picture too: five times the bytes, the last resort
    /// of a client that offers nothing else.
    pub video: bool,
}

impl ResolvedAudio {
    /// Whether this can carry on a file begun in encoding `itag` (any, when
    /// none was begun) and is sound alone.
    pub fn fits(&self, itag: Option<u32>) -> bool {
        !self.video && itag.is_none_or(|itag| self.itag == Some(itag))
    }
}

/// Keep the other file found on the way to a match. The CDN may refuse
/// even a perfect match, and a new lookup can take most of the opening.
pub struct WholeFile {
    pub audio: ResolvedAudio,
    pub alternative: Option<ResolvedAudio>,
}

/// Addresses from the InnerTube player (iOS client) come without a PO token,
/// and for most tracks the CDN serves only the opening from them: a range is
/// refused (403) if it ends more than about 65 seconds in. Seconds, not bytes:
/// across five encodings of three tracks the longest range served was 64.8 s
/// of audio and the shortest refused 65.4 s.
///
/// The reach in bytes is worked out from the average bitrate, and a quiet
/// opening packs more seconds into the same bytes; hence the margin.
const QUICK_SECONDS: u64 = 40;
/// The least worth asking for, when the bitrate is unknown or tiny.
const QUICK_FLOOR: u64 = 64 * 1024;

/// How many bytes from the start a quick address can be expected to serve,
/// for a stream of `bitrate` bits per second.
pub fn quick_reach(bitrate: u32) -> u64 {
    (u64::from(bitrate) / 8 * QUICK_SECONDS).max(QUICK_FLOOR)
}

/// Why a track could not be resolved, in words fit to show a listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    /// The video itself cannot be played: removed, private, restricted. Retrying will not help.
    Unplayable(String),
    /// The source refused or could not be reached. It may work later.
    Temporary(String),
}

impl ResolveError {
    pub fn message(&self) -> &str {
        match self {
            Self::Unplayable(message) | Self::Temporary(message) => message,
        }
    }
}

pub trait AudioResolver: Send + Sync + 'static {
    /// The quickest address there is. It may cover only the start of the file
    /// (`ResolvedAudio::covers`).
    fn quick(
        &self,
        id: &str,
        quality: Quality,
        container: Container,
    ) -> impl Future<Output = Result<ResolvedAudio, ResolveError>> + Send;

    /// An address for the whole file. `itag` asks for one exact encoding, so
    /// the answer can continue a file begun from a quick address; the resolver
    /// may still return another when that one is not on offer. `urgency` says
    /// who goes first when lookups have to queue.
    fn whole(
        &self,
        id: &str,
        quality: Quality,
        container: Container,
        itag: Option<u32>,
        urgency: &Urgency,
    ) -> impl Future<Output = Result<WholeFile, ResolveError>> + Send;

    /// The CDN refused an address this resolver gave. Once may be chance;
    /// again in a row, the way it was found has stopped working for now.
    fn refused(&self, _audio: &ResolvedAudio) {}

    /// The CDN served an address this resolver gave: its way works.
    fn served(&self, _audio: &ResolvedAudio) {}
}

const UNPLAYABLE: &str = "Bài này không phát được trên YouTube (đã gỡ, riêng tư hoặc bị giới hạn).";
const BLOCKED: &str = "YouTube đang từ chối máy chủ này. Thử lại sau ít phút.";
const NO_AUDIO: &str = "Không tìm thấy luồng âm thanh phù hợp cho bài này.";
const UNREACHABLE: &str = "Không kết nối được tới YouTube. Thử lại sau giây lát.";

// --- InnerTube -----------------------------------------------------------------

fn candidate(stream: &AudioStream) -> Candidate {
    let content_type = stream
        .mime
        .split(';')
        .next()
        .unwrap_or("audio/webm")
        .trim()
        .to_owned();
    let codec = match stream.codec {
        AudioCodec::Opus => Codec::Opus,
        AudioCodec::Mp4a if stream.mime.contains("mp4a.40.2") => Codec::Aac,
        AudioCodec::Mp4a => Codec::OtherMp4,
        _ => Codec::Other,
    };
    Candidate {
        url: stream.url.clone(),
        content_type,
        codec,
        bitrate: stream.average_bitrate,
        size: (stream.size > 0).then_some(stream.size),
    }
}

/// A video can carry dubbed and descriptive tracks beside the original; music wants the original.
fn is_original(stream: &AudioStream) -> bool {
    stream.drm_track_type.is_none()
        && stream.track.as_ref().is_none_or(|track| {
            track.track_type == Some(AudioTrackType::Original)
                || (track.track_type.is_none() && track.is_default)
        })
}

fn explain(error: &PipeError) -> ResolveError {
    match error {
        PipeError::Extraction(ExtractionError::Unavailable { reason, .. }) => match reason {
            UnavailabilityReason::IpBan
            | UnavailabilityReason::VpnBan
            | UnavailabilityReason::Captcha
            | UnavailabilityReason::TryAgain
            | UnavailabilityReason::UnsupportedClient => ResolveError::Temporary(BLOCKED.into()),
            _ => ResolveError::Unplayable(UNPLAYABLE.into()),
        },
        PipeError::Extraction(ExtractionError::NotFound { .. }) => {
            ResolveError::Unplayable(UNPLAYABLE.into())
        }
        PipeError::Http(_) => ResolveError::Temporary(UNREACHABLE.into()),
        _ => ResolveError::Temporary(BLOCKED.into()),
    }
}

/// Whether the error says InnerTube refuses this server, not this video: the
/// next track would be refused too. A bot check comes as `IpBan`.
fn refuses_the_server(error: &PipeError) -> bool {
    matches!(
        error,
        PipeError::Extraction(ExtractionError::Unavailable {
            reason: UnavailabilityReason::IpBan
                | UnavailabilityReason::VpnBan
                | UnavailabilityReason::Captcha
                | UnavailabilityReason::TryAgain
                | UnavailabilityReason::UnsupportedClient,
            ..
        })
    )
}

/// How long the quick lookup is left alone once InnerTube refuses this server.
/// A refusal takes about a second to come, and every play would wait for it
/// before asking yt-dlp.
const QUICK_PAUSE: Duration = Duration::from_secs(10 * 60);

/// Stops asking a source that refuses this server, for a while.
#[derive(Debug)]
pub struct Pause {
    until: Mutex<Option<Instant>>,
    length: Duration,
}

impl Pause {
    pub fn new(length: Duration) -> Self {
        Self {
            until: Mutex::new(None),
            length,
        }
    }

    pub fn paused(&self, now: Instant) -> bool {
        self.until(now).is_some()
    }

    /// When the pause ends, if one is on.
    pub fn until(&self, now: Instant) -> Option<Instant> {
        self.until
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .filter(|until| now < *until)
    }

    /// Ends the pause early; true when one was on.
    pub fn clear(&self, now: Instant) -> bool {
        self.until
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .is_some_and(|until| now < until)
    }

    /// Starts a pause; true when there was none already, so it is logged once.
    pub fn start(&self, now: Instant) -> bool {
        let mut until = self
            .until
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let fresh = until.is_none_or(|until| now >= until);
        *until = Some(now + self.length);
        fresh
    }
}

async fn resolve_with_innertube(
    client: &RustyPipe,
    pause: &Pause,
    id: &str,
    quality: Quality,
    container: Container,
) -> Result<ResolvedAudio, ResolveError> {
    if pause.paused(Instant::now()) {
        return Err(ResolveError::Temporary(BLOCKED.into()));
    }
    let player = client.query().player(id).await.map_err(|error| {
        tracing::debug!(id, %error, "innertube player request failed");
        if refuses_the_server(&error) && pause.start(Instant::now()) {
            tracing::info!(
                %error,
                minutes = QUICK_PAUSE.as_secs() / 60,
                "innertube refuses this server; going straight to yt-dlp for a while"
            );
        }
        explain(&error)
    })?;

    let originals: Vec<&AudioStream> = player
        .audio_streams
        .iter()
        .filter(|s| is_original(s))
        .collect();
    // If nothing is marked original, take what there is rather than fail.
    let streams: Vec<&AudioStream> = if originals.is_empty() {
        player.audio_streams.iter().collect()
    } else {
        originals
    };
    let candidates: Vec<Candidate> = streams.iter().map(|stream| candidate(stream)).collect();
    let chosen =
        pick(&candidates, quality, container).ok_or(ResolveError::Unplayable(NO_AUDIO.into()))?;
    let stream = streams.iter().find(|stream| stream.url == chosen.url);
    let duration = stream
        .and_then(|stream| stream.duration_ms)
        .map(|ms| f64::from(ms) / 1000.0)
        .or_else(|| (player.details.duration > 0).then(|| f64::from(player.details.duration)));

    Ok(ResolvedAudio {
        url: chosen.url.clone(),
        content_type: chosen.content_type.clone(),
        size: chosen.size,
        duration,
        headers: Vec::new(),
        itag: stream.map(|stream| stream.itag),
        covers: Some(quick_reach(chosen.bitrate)),
        way: None,
        video: false,
    })
}

// --- yt-dlp ---------------------------------------------------------------------

/// One way of asking yt-dlp: which YouTube players to pose as, and whether
/// to send the cookies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Way {
    /// `None` leaves the choice to yt-dlp.
    pub clients: Option<String>,
    pub cookies: bool,
}

impl Way {
    pub fn label(&self) -> String {
        let clients = self.clients.as_deref().unwrap_or("yt-dlp's choice");
        if self.cookies {
            format!("{clients} with cookies")
        } else {
            clients.to_owned()
        }
    }
}

/// The ways to try, in order. What YouTube lets through changes by the week
/// and differs by address, so the server keeps several and moves on from one
/// that stops working:
///
/// 1. the operator's clients (`YTDLP_PLAYER_CLIENTS`; the image sets visionOS,
///    which needs no token and answers in under two seconds), no cookies;
/// 2. with a PO token provider, `web_music`, no cookies: its addresses carry a
///    token, and it was served to the end when visionOS was not;
/// 3. with cookies, `YTDLP_COOKIE_CLIENTS` (default `web_music,web_creator`)
///    with them: the only way past a bot check, while the session lasts.
pub fn ways(
    player_clients: Option<String>,
    cookie_clients: Option<String>,
    cookies: bool,
    tokens: bool,
) -> Vec<Way> {
    let mut ways = vec![Way {
        clients: player_clients,
        cookies: false,
    }];
    let candidates = [
        (tokens, Some("web_music".to_owned()), false),
        (
            cookies,
            Some(cookie_clients.unwrap_or_else(|| "web_music,web_creator".to_owned())),
            true,
        ),
    ];
    for (wanted, clients, cookies) in candidates {
        let way = Way { clients, cookies };
        if wanted && !ways.contains(&way) {
            ways.push(way);
        }
    }
    ways
}

/// The order to try the ways in, given until when each is set aside: those
/// not set aside, as configured, then the set-aside ones, the one whose pause
/// ends first leading. Every way is tried: a lookup that skipped one gave up
/// while it might still have answered (2026-12-10: once all three had been set
/// aside, a bot check on the first had nothing to fall back on for minutes).
pub fn order(set_aside_until: &[Option<Instant>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..set_aside_until.len())
        .filter(|&at| set_aside_until[at].is_none())
        .collect();
    let mut aside: Vec<(Instant, usize)> = set_aside_until
        .iter()
        .enumerate()
        .filter_map(|(at, until)| until.map(|until| (until, at)))
        .collect();
    aside.sort();
    order.extend(aside.into_iter().map(|(_, at)| at));
    order
}

/// Whether a Netscape cookies file holds a signed-in YouTube session. Signed
/// out, the cookies earn nothing: the cookie way's addresses were refused by
/// the CDN every time (2026-12-06 to 12-10) and each try cost four seconds.
pub fn signed_in(cookies: &str) -> bool {
    cookies.lines().any(|line| {
        line.split('\t')
            .nth(5)
            .is_some_and(|name| matches!(name, "SID" | "__Secure-1PSID" | "LOGIN_INFO"))
    })
}

/// Where yt-dlp is, and the options the operator set for it.
#[derive(Debug, Clone)]
pub struct YtDlp {
    bin: PathBuf,
    cache_dir: PathBuf,
    cookies: Option<PathBuf>,
    proxy: Option<String>,
    pot_provider: Option<String>,
    ways: Vec<Way>,
}

/// The first of `names` found in a directory of `path`.
pub fn find_in_path(
    names: &[&str],
    path: Option<OsString>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let path = path?;
    env::split_paths(&path)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| exists(candidate))
}

impl YtDlp {
    /// `YTDLP_PATH` if it points at a file, else the first `yt-dlp` on `PATH`.
    pub fn detect(get: impl Fn(&str) -> Option<String>, cache_dir: PathBuf) -> Option<Self> {
        let value = |key: &str| {
            get(key)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let bin = value("YTDLP_PATH")
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .or_else(|| {
                find_in_path(
                    &["yt-dlp", "yt-dlp.exe"],
                    env::var_os("PATH"),
                    Path::is_file,
                )
            })?;
        let cookies = value("YTDLP_COOKIES")
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .filter(|path| {
                let usable = std::fs::read_to_string(path).is_ok_and(|text| signed_in(&text));
                if !usable {
                    tracing::warn!(
                        "yt-dlp: the YouTube cookies are not a signed-in session; \
                         the way that uses them is left out until they are exported again"
                    );
                }
                usable
            });
        let pot_provider = value("POT_PROVIDER_URL");
        let ways = ways(
            value("YTDLP_PLAYER_CLIENTS"),
            value("YTDLP_COOKIE_CLIENTS"),
            cookies.is_some(),
            pot_provider.is_some(),
        );
        Some(Self {
            bin,
            cache_dir,
            cookies,
            proxy: value("YTDLP_PROXY"),
            pot_provider,
            ways,
        })
    }

    /// Audio-only formats first. A muxed file (video and audio) is the very last
    /// resort: it is five times the size.
    fn format_selector(quality: Quality, container: Container) -> &'static str {
        match (container, quality) {
            (Container::M4a, Quality::Best) => {
                "bestaudio[ext=m4a][acodec^=mp4a.40.2][protocol^=http]/bestaudio[ext=m4a][protocol^=http]/bestaudio[ext=m4a]/best[ext=mp4][protocol^=http]"
            }
            (Container::M4a, Quality::Low) => {
                "bestaudio[ext=m4a][abr<=80][protocol^=http]/worstaudio[ext=m4a][protocol^=http]/bestaudio[ext=m4a]/worst[ext=mp4][protocol^=http]"
            }
            (Container::Any, Quality::Best) => {
                "bestaudio[acodec^=opus][abr>=110][protocol^=http]/bestaudio[abr>=120][protocol^=http]/bestaudio[protocol^=http]/bestaudio/best[ext=mp4][protocol^=http]"
            }
            (Container::Any, Quality::Low) => {
                "bestaudio[abr<=80][protocol^=http]/worstaudio[protocol^=http]/bestaudio/worst[ext=mp4][protocol^=http]"
            }
        }
    }

    fn arguments(
        &self,
        id: &str,
        quality: Quality,
        container: Container,
        itag: Option<u32>,
        way: &Way,
    ) -> Vec<OsString> {
        let mut args: Vec<OsString> = [
            "--no-config",
            "--no-playlist",
            "--no-warnings",
            "--skip-download",
            "--socket-timeout",
            "12",
            "--cache-dir",
        ]
        .map(OsString::from)
        .to_vec();
        args.push(self.cache_dir.clone().into());
        if let Some(clients) = &way.clients {
            args.push("--extractor-args".into());
            args.push(format!("youtube:player_client={clients}").into());
        }
        if let Some(base) = &self.pot_provider {
            args.push("--extractor-args".into());
            args.push(format!("youtubepot-bgutilhttp:base_url={base}").into());
        }
        if let Some(cookies) = self.cookies.as_ref().filter(|_| way.cookies) {
            args.push("--cookies".into());
            args.push(cookies.clone().into());
        }
        if let Some(proxy) = &self.proxy {
            args.push("--proxy".into());
            args.push(proxy.into());
        }
        args.push("-f".into());
        let selector = Self::format_selector(quality, container);
        args.push(match itag {
            // That exact encoding if it is on offer, the usual choice if not.
            Some(itag) => format!("{itag}/{selector}").into(),
            None => selector.into(),
        });
        // One value per line, in this order; `parse_output` reads them back.
        for field in [
            "%(url)s",
            "%(ext)s",
            "%(filesize,filesize_approx)s",
            "%(duration)s",
            "%(http_headers)j",
            "%(format_id)s",
            "%(vcodec)s",
        ] {
            args.push("--print".into());
            args.push(field.into());
        }
        args.push(format!("https://www.youtube.com/watch?v={id}").into());
        args
    }

    async fn resolve(
        &self,
        id: &str,
        quality: Quality,
        container: Container,
        itag: Option<u32>,
        way: &Way,
    ) -> Result<ResolvedAudio, ResolveError> {
        let run = Command::new(&self.bin)
            .args(self.arguments(id, quality, container, itag, way))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(YTDLP_TIMEOUT, run)
            .await
            .map_err(|_| ResolveError::Temporary(BLOCKED.into()))?
            .map_err(|error| {
                tracing::warn!(%error, "yt-dlp could not be started");
                ResolveError::Temporary(UNREACHABLE.into())
            })?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(resolved) = parse_output(&stdout) {
            return Ok(resolved);
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        tracing::debug!(id, stderr = %stderr.trim(), "yt-dlp returned no playable url");
        // YouTube's own words, so the log says why (a bot check, a removed video)
        // and not only the message the listener sees.
        if let Some(reason) = error_line(&stderr) {
            tracing::warn!(id, way = %way.label(), %reason, "yt-dlp was refused");
        }
        Err(explain_stderr(&stderr))
    }
}

const YTDLP_TIMEOUT: Duration = Duration::from_secs(25);

/// Reads what `YtDlp::arguments` asked yt-dlp to print.
pub fn parse_output(stdout: &str) -> Option<ResolvedAudio> {
    let lines: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let at = lines
        .iter()
        .position(|line| line.starts_with("https://") || line.starts_with("http://"))?;
    let field = |offset: usize| lines.get(at + offset).copied().filter(|v| *v != "NA");

    let url = lines[at];
    // A playlist manifest is not a file that can be fetched with byte ranges.
    if url.contains(".m3u8") {
        return None;
    }
    let headers = field(4)
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .and_then(|value| value.as_object().cloned())
        .map(|object| {
            object
                .into_iter()
                .filter_map(|(name, value)| Some((name, value.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default();

    Some(ResolvedAudio {
        url: url.to_owned(),
        content_type: content_type_for(field(1).unwrap_or("webm")).to_owned(),
        size: field(2)
            .and_then(|raw| raw.parse::<u64>().ok())
            .filter(|n| *n > 0),
        duration: field(3)
            .and_then(|raw| raw.parse::<f64>().ok())
            .filter(|s| *s > 0.0),
        headers,
        // A format id is the itag, sometimes with a suffix ("251-drc", "140-0").
        itag: field(5).and_then(|raw| raw.parse().ok()),
        covers: None,
        way: None,
        video: field(6).is_some_and(|codec| codec != "none"),
    })
}

/// yt-dlp's first error, with any address in it left out: those carry signed
/// tokens. Short enough for one log line.
pub fn error_line(stderr: &str) -> Option<String> {
    let line = stderr.lines().find(|line| line.starts_with("ERROR:"))?;
    let words: Vec<&str> = line
        .split_whitespace()
        .map(|word| {
            if word.contains("://") {
                "<address>"
            } else {
                word
            }
        })
        .collect();
    Some(words.join(" ").chars().take(200).collect())
}

/// Turns what yt-dlp complained about into something a listener can act on.
pub fn explain_stderr(stderr: &str) -> ResolveError {
    let text = stderr.to_ascii_lowercase();
    let unplayable = [
        "video unavailable",
        "video is unavailable",
        "private video",
        "has been removed",
        "confirm your age",
        "members-only",
        "not available in your country",
        "this video is not available",
        "premieres in",
        "requires payment",
    ];
    if unplayable.iter().any(|needle| text.contains(needle)) {
        ResolveError::Unplayable(UNPLAYABLE.into())
    } else {
        ResolveError::Temporary(BLOCKED.into())
    }
}

// --- Both, in order ---------------------------------------------------------------

/// How long a way that stopped working is set aside.
const WAY_PAUSE: Duration = Duration::from_secs(15 * 60);
/// Refusals in a row before the CDN's word sets a way aside. One is often
/// chance: a fresh lookup the same way was served every time in the 2026-12
/// logs, while setting a way aside at the first refusal emptied the list.
const REFUSALS_TO_SET_ASIDE: u32 = 2;

/// How one way of asking yt-dlp is doing.
#[derive(Debug)]
pub struct Health {
    pause: Pause,
    /// The CDN's refusals of this way's addresses since one was last served.
    refusals: AtomicU32,
}

impl Health {
    pub fn new() -> Self {
        Self {
            pause: Pause::new(WAY_PAUSE),
            refusals: AtomicU32::new(0),
        }
    }

    /// The CDN refused an address; true when that sets the way aside afresh.
    pub fn refused(&self, now: Instant) -> bool {
        let refusals = self.refusals.fetch_add(1, Ordering::Relaxed) + 1;
        refusals >= REFUSALS_TO_SET_ASIDE && self.pause.start(now)
    }

    /// The CDN served an address; true when the way had been set aside.
    pub fn served(&self, now: Instant) -> bool {
        self.refusals.store(0, Ordering::Relaxed);
        self.pause.clear(now)
    }
}

impl Default for Health {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Resolvers {
    innertube: RustyPipe,
    quick_pause: Pause,
    ytdlp: Option<YtDlp>,
    ytdlp_slots: Slots,
    /// One per way of asking yt-dlp, in the same order.
    health: Vec<Health>,
}

impl Resolvers {
    /// `storage_dir` holds the client's cache (visitor data, player code) and yt-dlp's.
    pub fn new(storage_dir: &Path, get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let innertube = RustyPipe::builder()
            .storage_dir(storage_dir.join("player"))
            .country(Country::Vn)
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|error| error.to_string())?;
        let slots = Slots::new(concurrency(get("YTDLP_CONCURRENCY").as_deref()));
        let ytdlp = YtDlp::detect(get, storage_dir.join("ytdlp"));
        match &ytdlp {
            Some(found) => tracing::info!(
                bin = %found.bin.display(),
                at_once = slots.size(),
                ways = %found.ways.iter().map(Way::label).collect::<Vec<_>>().join("; "),
                "yt-dlp found"
            ),
            None => tracing::warn!(
                "yt-dlp not found: most tracks will stop after their first minute. \
                 Install it or set YTDLP_PATH."
            ),
        }
        let ways = ytdlp.as_ref().map_or(0, |found| found.ways.len()).max(1);
        Ok(Self {
            innertube,
            quick_pause: Pause::new(QUICK_PAUSE),
            ytdlp,
            ytdlp_slots: slots,
            health: (0..ways).map(|_| Health::new()).collect(),
        })
    }

    fn label(&self, at: usize) -> Option<String> {
        let way = self.ytdlp.as_ref()?.ways.get(at)?;
        // With one way there is nothing to set aside or bring back.
        (self.health.len() > 1).then(|| way.label())
    }

    /// Sets a way aside, saying so once.
    fn set_aside(&self, at: usize, why: &str) {
        if let Some(health) = self.health.get(at)
            && health.pause.start(Instant::now())
        {
            self.log_aside(at, why);
        }
    }

    fn log_aside(&self, at: usize, why: &str) {
        if let Some(way) = self.label(at) {
            tracing::info!(
                way,
                why,
                minutes = WAY_PAUSE.as_secs() / 60,
                "yt-dlp way set aside"
            );
        }
    }
}

impl Resolvers {
    /// Where yt-dlp was found, if it was.
    pub fn ytdlp_bin(&self) -> Option<&Path> {
        self.ytdlp.as_ref().map(|found| found.bin.as_path())
    }
}

/// What `yt-dlp --version` prints, or None when it does not answer in time.
/// An old yt-dlp is the usual reason YouTube starts refusing it.
pub async fn ytdlp_version(bin: &Path) -> Option<String> {
    let run = Command::new(bin)
        .arg("--version")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(Duration::from_secs(15), run)
        .await
        .ok()?
        .ok()?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (output.status.success() && !version.is_empty()).then_some(version)
}

const NO_YTDLP: &str = "Máy chủ chưa cài yt-dlp nên không tải được trọn bài.";

impl AudioResolver for Resolvers {
    async fn quick(
        &self,
        id: &str,
        quality: Quality,
        container: Container,
    ) -> Result<ResolvedAudio, ResolveError> {
        resolve_with_innertube(&self.innertube, &self.quick_pause, id, quality, container).await
    }

    async fn whole(
        &self,
        id: &str,
        quality: Quality,
        container: Container,
        itag: Option<u32>,
        urgency: &Urgency,
    ) -> Result<WholeFile, ResolveError> {
        let Some(ytdlp) = &self.ytdlp else {
            return Err(ResolveError::Temporary(NO_YTDLP.into()));
        };
        let asked = Instant::now();
        let _slot = self
            .ytdlp_slots
            .take(urgency)
            .await
            .map_err(|_| ResolveError::Temporary(UNREACHABLE.into()))?;
        let now = Instant::now();
        let queued = now.duration_since(asked);
        let set_aside: Vec<Option<Instant>> = self
            .health
            .iter()
            .map(|health| health.pause.until(now))
            .collect();
        let mut last = ResolveError::Temporary(BLOCKED.into());
        // An answer that does not fit, kept in case no way does better.
        let mut fallback: Option<ResolvedAudio> = None;
        for at in order(&set_aside) {
            let Some(way) = ytdlp.ways.get(at) else {
                continue;
            };
            let started = Instant::now();
            let result = ytdlp.resolve(id, quality, container, itag, way).await;
            // The figures that say whether there are slots enough, and which
            // ways work.
            tracing::info!(
                id,
                now = urgency.is_now(),
                way = %way.label(),
                queued_ms = queued.as_millis(),
                ms = started.elapsed().as_millis(),
                ok = result.is_ok(),
                asked_itag = ?itag,
                itag = ?result.as_ref().ok().and_then(|audio| audio.itag),
                video = result.as_ref().is_ok_and(|audio| audio.video),
                "yt-dlp lookup"
            );
            match result {
                Ok(mut audio) => {
                    audio.way = Some(at);
                    if audio.fits(itag) {
                        return Ok(WholeFile {
                            audio,
                            alternative: fallback,
                        });
                    }
                    // A video file means the way could not get the audio
                    // (2026-12-05: web_music without a PO token offered only
                    // format 18). Another encoding only means this track's
                    // opening came from one this way does not offer; joining
                    // the two is refused, so another way is asked first.
                    if audio.video {
                        self.set_aside(at, "offered only a video file");
                    }
                    if fallback
                        .as_ref()
                        .is_none_or(|old| old.video && !audio.video)
                    {
                        fallback = Some(audio);
                    }
                }
                // The video, or yt-dlp itself: another way would fare no better.
                Err(error @ ResolveError::Unplayable(_)) => return Err(error),
                Err(error) if error.message() == UNREACHABLE => return Err(error),
                Err(error) => {
                    self.set_aside(at, "refused by YouTube");
                    last = error;
                }
            }
        }
        fallback
            .map(|audio| WholeFile {
                audio,
                alternative: None,
            })
            .ok_or(last)
    }

    fn refused(&self, audio: &ResolvedAudio) {
        if let Some(at) = audio.way
            && let Some(health) = self.health.get(at)
            && health.refused(Instant::now())
        {
            self.log_aside(at, "its addresses were refused by the CDN twice in a row");
        }
    }

    fn served(&self, audio: &ResolvedAudio) {
        // A video file served says nothing about whether the way gives audio,
        // which is what it was set aside for.
        if !audio.video
            && let Some(at) = audio.way
            && let Some(health) = self.health.get(at)
            && health.served(Instant::now())
            && let Some(way) = self.label(at)
        {
            tracing::info!(way, "yt-dlp way works again; back in its place");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_ytdlp_prints() {
        let stdout = "https://rr3.googlevideo.com/videoplayback?id=abc\nwebm\n4518360\n260\n{\"User-Agent\": \"Mozilla/5.0\", \"Accept\": \"*/*\"}\n251\n";
        let resolved = parse_output(stdout).unwrap();
        assert_eq!(
            resolved.url,
            "https://rr3.googlevideo.com/videoplayback?id=abc"
        );
        assert_eq!(resolved.content_type, "audio/webm");
        assert_eq!(resolved.size, Some(4_518_360));
        assert_eq!(resolved.duration, Some(260.0));
        assert_eq!(resolved.itag, Some(251));
        assert_eq!(resolved.covers, None);
        assert!(
            resolved
                .headers
                .contains(&("User-Agent".to_owned(), "Mozilla/5.0".to_owned()))
        );
    }

    #[test]
    fn tolerates_missing_fields_and_noise_before_the_url() {
        let stdout = "WARNING: something\nhttps://cdn.test/a\nm4a\nNA\nNA\nNA\n";
        let resolved = parse_output(stdout).unwrap();
        assert_eq!(resolved.content_type, "audio/mp4");
        assert_eq!(resolved.size, None);
        assert_eq!(resolved.duration, None);
        assert_eq!(resolved.itag, None);
        assert!(resolved.headers.is_empty());
    }

    #[test]
    fn a_format_id_that_is_not_a_plain_itag_is_not_trusted_as_one() {
        let stdout = "https://cdn.test/a\nwebm\n100\n10\n{}\n251-drc\n";
        assert_eq!(parse_output(stdout).unwrap().itag, None);
    }

    #[test]
    fn the_quick_start_stays_well_inside_the_first_minute() {
        // 128 kbit/s: 16 000 bytes a second, 40 seconds of it.
        assert_eq!(quick_reach(128_000), 640_000);
        assert_eq!(quick_reach(48_800), 244_000);
        // An unknown bitrate still gets the header and the first few seconds.
        assert_eq!(quick_reach(0), 64 * 1024);
    }

    fn selector_of(args: &[OsString]) -> String {
        let at = args.iter().position(|arg| arg == "-f").unwrap();
        args[at + 1].to_string_lossy().into_owned()
    }

    fn ytdlp(cookies: Option<&str>) -> YtDlp {
        YtDlp {
            bin: PathBuf::from("yt-dlp"),
            cache_dir: PathBuf::from("cache"),
            cookies: cookies.map(PathBuf::from),
            proxy: None,
            pot_provider: None,
            ways: Vec::new(),
        }
    }

    const ANY_WAY: Way = Way {
        clients: None,
        cookies: false,
    };

    #[test]
    fn asks_ytdlp_for_the_same_encoding_first_when_one_is_named() {
        let ytdlp = ytdlp(None);
        let usual = YtDlp::format_selector(Quality::Best, Container::Any);
        let plain = ytdlp.arguments("abc", Quality::Best, Container::Any, None, &ANY_WAY);
        assert_eq!(selector_of(&plain), usual);
        let exact = ytdlp.arguments("abc", Quality::Best, Container::Any, Some(251), &ANY_WAY);
        assert_eq!(selector_of(&exact), format!("251/{usual}"));
        assert!(exact.iter().any(|arg| arg == "%(format_id)s"));
    }

    #[test]
    fn a_way_says_which_players_and_whether_the_cookies_go() {
        let ytdlp = ytdlp(Some("cookies.txt"));
        let with = Way {
            clients: Some("web_music".into()),
            cookies: true,
        };
        let args = ytdlp.arguments("abc", Quality::Best, Container::Any, None, &with);
        assert!(
            args.iter()
                .any(|arg| arg == "youtube:player_client=web_music")
        );
        assert!(args.iter().any(|arg| arg == "cookies.txt"));
        let without = ytdlp.arguments("abc", Quality::Best, Container::Any, None, &ANY_WAY);
        assert!(!without.iter().any(|arg| arg == "--cookies"));
        assert!(!without.iter().any(|arg| arg == "--extractor-args"));
    }

    #[test]
    fn keeps_several_ways_to_ask() {
        let all = ways(Some("visionos".into()), None, true, true);
        let labels: Vec<String> = all.iter().map(Way::label).collect();
        assert_eq!(
            labels,
            [
                "visionos",
                "web_music",
                "web_music,web_creator with cookies"
            ]
        );
        // Locally: no cookies, no token provider, yt-dlp's own choice.
        assert_eq!(ways(None, None, false, false), [ANY_WAY]);
        // The operator's clients already being web_music adds nothing.
        assert_eq!(ways(Some("web_music".into()), None, false, true).len(), 1);
        let chosen = ways(None, Some("tv".into()), true, false);
        assert_eq!(chosen[1].label(), "tv with cookies");
    }

    #[test]
    fn an_answer_fits_when_it_is_sound_alone_in_the_encoding_begun() {
        let audio = |itag: Option<u32>, video: bool| ResolvedAudio {
            url: "https://cdn.test/a".into(),
            content_type: "audio/webm".into(),
            size: None,
            duration: None,
            headers: Vec::new(),
            itag,
            covers: None,
            way: None,
            video,
        };
        assert!(audio(Some(251), false).fits(Some(251)));
        assert!(audio(Some(251), false).fits(None));
        assert!(!audio(Some(140), false).fits(Some(251)));
        assert!(!audio(None, false).fits(Some(251)));
        assert!(!audio(Some(18), true).fits(None));
    }

    #[test]
    fn knows_a_file_with_a_picture() {
        let muxed = "https://cdn.test/a\nmp4\n100\n10\n{}\n18\navc1.42001E\n";
        assert!(parse_output(muxed).unwrap().video);
        let audio = "https://cdn.test/a\nwebm\n100\n10\n{}\n251\nnone\n";
        assert!(!parse_output(audio).unwrap().video);
    }

    #[test]
    fn tries_every_way_those_set_aside_last() {
        let now = Instant::now();
        let soon = Some(now + Duration::from_secs(60));
        let later = Some(now + Duration::from_secs(600));
        assert_eq!(order(&[None, None, None]), [0, 1, 2]);
        assert_eq!(order(&[later, None, None]), [1, 2, 0]);
        assert_eq!(order(&[later, soon, None]), [2, 1, 0]);
        // All set aside: still all of them, the nearest to coming back first.
        assert_eq!(order(&[later, soon, later]), [1, 0, 2]);
        assert_eq!(order(&[soon]), [0]);
        assert!(order(&[]).is_empty());
    }

    #[test]
    fn one_refusal_by_the_cdn_is_chance_two_in_a_row_set_a_way_aside() {
        let now = Instant::now();
        let health = Health::new();
        assert!(!health.refused(now));
        assert!(!health.pause.paused(now));
        // A served address in between starts the count again.
        assert!(!health.served(now));
        assert!(!health.refused(now));
        assert!(health.refused(now));
        assert!(health.pause.paused(now + Duration::from_secs(60)));
        // Refused again while aside: the pause goes on, but it is not news.
        assert!(!health.refused(now));
        // Served while aside (tried last, and it worked): back in its place.
        assert!(health.served(now));
        assert!(!health.pause.paused(now));
        assert!(!health.refused(now));
    }

    #[test]
    fn a_pause_says_when_it_ends_and_can_end_early() {
        let pause = Pause::new(Duration::from_secs(600));
        let now = Instant::now();
        assert_eq!(pause.until(now), None);
        assert!(!pause.clear(now));
        pause.start(now);
        assert_eq!(pause.until(now), Some(now + Duration::from_secs(600)));
        assert_eq!(pause.until(now + Duration::from_secs(600)), None);
        assert!(pause.clear(now));
        assert!(!pause.paused(now));
        // A pause that has run out is not "on" when cleared.
        pause.start(now);
        assert!(!pause.clear(now + Duration::from_secs(700)));
    }

    #[test]
    fn tells_a_signed_in_cookies_file_from_a_signed_out_one() {
        let row = |name: &str| format!(".youtube.com\tTRUE\t/\tTRUE\t1893456000\t{name}\tvalue");
        let signed_out = format!(
            "# Netscape HTTP Cookie File\n{}\n{}\n",
            row("VISITOR_INFO1_LIVE"),
            row("YSC")
        );
        assert!(!signed_in(&signed_out));
        assert!(!signed_in(""));
        for name in ["SID", "__Secure-1PSID", "LOGIN_INFO"] {
            assert!(signed_in(&format!("{signed_out}{}\n", row(name))), "{name}");
        }
        // HttpOnly rows carry a prefix on the domain, not the name.
        assert!(signed_in(
            "#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t1893456000\t__Secure-1PSID\tvalue\n"
        ));
        // A name that only contains one of them is not it.
        assert!(!signed_in(&format!("{}\n", row("SIDCC"))));
        assert!(!signed_in("SID is mentioned in a comment\n"));
    }

    #[test]
    fn refuses_output_without_a_fetchable_url() {
        assert!(parse_output("").is_none());
        assert!(parse_output("ERROR: nothing here\n").is_none());
        assert!(parse_output("https://manifest.googlevideo.com/x/playlist.m3u8\nmp4\n").is_none());
    }

    #[test]
    fn tells_an_unplayable_video_from_a_refusal() {
        assert!(matches!(
            explain_stderr("ERROR: [youtube] abc: Video unavailable. This video is private"),
            ResolveError::Unplayable(_)
        ));
        assert!(matches!(
            explain_stderr("ERROR: [youtube] abc: Sign in to confirm your age"),
            ResolveError::Unplayable(_)
        ));
        // yt-dlp 2026.11.23's words for an id that names no video: not worth
        // asking again.
        assert!(matches!(
            explain_stderr("ERROR: [youtube] aaaaaaaaaaa: This video is unavailable"),
            ResolveError::Unplayable(_)
        ));
        assert!(matches!(
            explain_stderr("ERROR: [youtube] abc: Sign in to confirm you're not a bot"),
            ResolveError::Temporary(_)
        ));
        assert!(matches!(explain_stderr(""), ResolveError::Temporary(_)));
    }

    #[test]
    fn logs_youtubes_reason_without_addresses() {
        let stderr = "WARNING: [youtube] No title found
ERROR: [youtube] abc: Sign in to confirm you're not a bot. See https://example.test/x?sig=secret for how
ERROR: later";
        let line = error_line(stderr).unwrap();
        assert!(line.starts_with("ERROR: [youtube] abc: Sign in to confirm"));
        assert!(line.contains("<address>"));
        assert!(!line.contains("secret"));
        assert_eq!(error_line("WARNING: only a warning"), None);
        assert!(
            error_line(&format!("ERROR: {}", "x".repeat(500)))
                .unwrap()
                .len()
                <= 200
        );
    }

    #[test]
    fn a_refusal_pauses_the_quick_lookup_for_a_while() {
        let pause = Pause::new(Duration::from_secs(600));
        let now = Instant::now();
        assert!(!pause.paused(now));
        assert!(pause.start(now));
        assert!(pause.paused(now + Duration::from_secs(599)));
        assert!(!pause.paused(now + Duration::from_secs(600)));
        // Refused again within the pause: it lasts longer but is not news.
        assert!(!pause.start(now + Duration::from_secs(10)));
        assert!(pause.paused(now + Duration::from_secs(609)));
        assert!(pause.start(now + Duration::from_secs(700)));
    }

    #[test]
    fn finds_the_first_binary_on_the_path() {
        let path = env::join_paths(["/opt/a", "/opt/b"]).unwrap();
        let found = find_in_path(&["yt-dlp", "yt-dlp.exe"], Some(path.clone()), |candidate| {
            candidate == Path::new("/opt/b").join("yt-dlp.exe")
        });
        assert_eq!(found, Some(Path::new("/opt/b").join("yt-dlp.exe")));
        assert_eq!(find_in_path(&["yt-dlp"], Some(path), |_| false), None);
        assert_eq!(find_in_path(&["yt-dlp"], None, |_| true), None);
    }

    #[test]
    fn asks_for_audio_only_before_anything_muxed() {
        for quality in [Quality::Best, Quality::Low] {
            for container in [Container::Any, Container::M4a] {
                let selector = YtDlp::format_selector(quality, container);
                let muxed = selector
                    .find("best[ext=mp4]")
                    .or(selector.find("worst[ext=mp4]"));
                let audio = selector.find("bestaudio").unwrap();
                assert!(muxed.is_some_and(|at| at > audio), "{selector}");
                assert!(
                    selector.ends_with("[ext=mp4][protocol^=http]"),
                    "{selector}"
                );
            }
        }
    }
}
