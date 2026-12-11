//! The poster (`apps/web/src/features/conclude/poster.ts`): 1080 × 1920 in its own dark canvas
//! whatever the app's scheme, drawn as an element tree that Rune reads back
//! (`Tx::capture_subtree`) while it is mounted off the left edge of the window. Every size here
//! is in the poster's own pixels and is divided by the window's scale on the way in, so a capture
//! comes back the poster's size on a display at 100 %, 125 %, 150 % and the like (any other
//! scale is resampled to size afterwards, `conclude::poster::encode`).
//!
//! It is its own canvas, which is why it may use literal colours.

use rune::{Color, El, TextStyle, el, row, text};

use crate::app::State;
use crate::art::Size;
use crate::browse::parse_hex_color;
use crate::conclude::periods::{self, Period};
use crate::conclude::poster::{self, Content, HEIGHT, MARGIN, WIDTH};
use crate::conclude::report::PERSONA_MIN_PLAYS;
use crate::conclude::{Poster, Story};
use crate::theme::font;

/// Where a baseline sits in a line box of `LINE` times the type's size, as a share of its size.
/// Be Vietnam Pro and Bricolage Grotesque both draw their baseline close to here; the poster's
/// lines are placed by their baselines, as the canvas places its text.
const LEAD: f32 = 1.3;
const ASCENT_SANS: f32 = 1.015;
const ASCENT_DISPLAY: f32 = 0.99;

/// `#0b0c12`, the canvas.
const CANVAS: &str = "#0b0c12";
/// `#f4f5f8` and its two quieter forms (`INK`, `INK_2`, `INK_3`).
fn ink(share: f32) -> Color {
    Color {
        a: share,
        ..parse_hex_color("#f4f5f8")
    }
}

/// The poster, while it waits to be read back.
pub(super) fn poster(s: &State) -> Option<El> {
    if !matches!(s.conclude.poster, Poster::Drawing(_)) {
        return None;
    }
    let story = s.conclude.story()?;
    Some(draw(s, story, s.conclude.scale.max(0.5)))
}

/// Which face a line is set in.
#[derive(Clone, Copy)]
enum Face {
    Sans,
    Display,
}

/// One line, its left edge at `x` and its baseline at `y`, truncated to `width` points.
struct Lines {
    root: El,
    u: f32,
}

impl Lines {
    #[allow(clippy::too_many_arguments)] // a line is its face, size, colour, place and words
    fn put(
        mut self,
        face: Face,
        weight: f32,
        size: f32,
        color: Color,
        (x, baseline): (f32, f32),
        width: f32,
        content: String,
    ) -> Self {
        let u = self.u;
        let (style, ascent) = match face {
            Face::Sans => (TextStyle::new(size * u, weight), ASCENT_SANS),
            Face::Display => (font::display_face(size * u, weight), ASCENT_DISPLAY),
        };
        let style = style.lh(size * LEAD * u);
        // The line box is `LEAD` times the type tall, with its baseline `ascent` down it.
        let top = baseline - size * (ascent + (LEAD - 1.0) / 2.0 - 0.18);
        self.root = self.root.child(
            text(content)
                .font(style)
                .color(color)
                .pin(Some(x * u), Some(top * u), None, None)
                .w(width * u)
                .truncate(),
        );
        self
    }
}

fn count(n: u64) -> String {
    crate::account::model::format_count(n)
}

fn draw(s: &State, story: &Story, scale: f32) -> El {
    let u = 1.0 / scale;
    let r = &story.report;
    let (first, second) = (
        parse_hex_color(r.persona.colors[0]),
        parse_hex_color(r.persona.colors[1]),
    );
    let top = r.top_tracks.first();
    let artists: Vec<&str> = r
        .top_artists
        .iter()
        .take(3)
        .map(|a| a.name.as_str())
        .collect();
    let rows = r.top_tracks.len().min(5);
    let persona = r.plays >= PERSONA_MIN_PLAYS;
    let layout = poster::fitted(Content {
        level_is_year: matches!(r.period, Period::Year(_)),
        top_track: top.is_some(),
        rows,
        artists: !artists.is_empty(),
        persona,
    });

    let glow = |at: (f32, f32), radius: f32, color: Color| {
        el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radial_gradient(
                [at.0 / WIDTH as f32, at.1 / HEIGHT as f32],
                [radius * u, radius * u],
                [
                    (0.0, Color { a: 0.667, ..color }),
                    (1.0, Color { a: 0.0, ..color }),
                ],
            )
    };
    let root = el()
        .key(poster::KEY)
        // Off the left edge: it is drawn for the read-back, not for the window.
        .pin(Some(-(WIDTH as f32) * 2.0 * u), Some(0.0), None, None)
        .size(WIDTH as f32 * u, HEIGHT as f32 * u)
        .fill(parse_hex_color(CANVAS))
        .clip_soft(0.0)
        .a11y_hidden()
        .child(glow((160.0, 260.0), 980.0, first))
        .child(glow((980.0, 1560.0), 1100.0, second));
    let mut p = Lines { root, u };
    let room = WIDTH as f32 - MARGIN * 2.0;

    p = p.put(
        Face::Sans,
        600.0,
        38.0,
        ink(0.7),
        (MARGIN, layout.owner),
        room,
        match &story.owner {
            Some(name) => format!("Musify Conclude · {name}"),
            None => "Musify Conclude".to_owned(),
        },
    );
    match r.period {
        Period::Year(year) => {
            p = p.put(
                Face::Display,
                800.0,
                270.0,
                ink(1.0),
                (MARGIN - 8.0, layout.title),
                room + 8.0,
                year.to_string(),
            );
        }
        Period::Month { year, month } => {
            p = p
                .put(
                    Face::Display,
                    800.0,
                    200.0,
                    ink(1.0),
                    (MARGIN - 8.0, layout.title),
                    room + 8.0,
                    format!("Tháng {month}"),
                )
                .put(
                    Face::Sans,
                    600.0,
                    64.0,
                    ink(0.7),
                    (MARGIN, layout.year_line.unwrap_or(layout.title)),
                    room,
                    year.to_string(),
                );
        }
    }
    // The minutes and what they are of, on one baseline.
    let minutes = count((r.seconds / 60.0).round().max(0.0) as u64);
    let top_of = |baseline: f32, size: f32, ascent: f32| {
        (baseline - size * (ascent + (LEAD - 1.0) / 2.0 - 0.18)) * u
    };
    p.root = p.root.child(
        row()
            .pin(
                Some(MARGIN * u),
                Some(top_of(layout.minutes, 96.0, ASCENT_DISPLAY)),
                None,
                None,
            )
            .items_baseline()
            .gap(24.0 * u)
            .child(
                text(minutes)
                    .font(font::display_face(96.0 * u, 800.0).lh(96.0 * LEAD * u))
                    .color(ink(1.0)),
            )
            .child(
                text("phút nghe nhạc")
                    .font(TextStyle::new(40.0 * u, 400.0).lh(40.0 * LEAD * u))
                    .color(ink(0.7)),
            ),
    );

    if let (Some(top), Some(block)) = (top, layout.top) {
        let artwork = s.art.get(top.track.thumbnail.as_deref(), Size::Cover);
        let left = if let Some(pixels) = artwork {
            p.root = p.root.child(
                el().pin(Some(MARGIN * u), Some(block * u), None, None)
                    .size(300.0 * u, 300.0 * u)
                    .radius(28.0 * u)
                    .clip_rounded(28.0 * u)
                    .child(
                        el().w_full()
                            .h_full()
                            .pixels_fit(pixels, rune::SurfaceFit::Fill),
                    ),
            );
            MARGIN + 300.0 + 48.0
        } else {
            MARGIN
        };
        let beside = WIDTH as f32 - MARGIN - left;
        p = p
            .put(
                Face::Sans,
                600.0,
                32.0,
                ink(0.5),
                (left, block + 50.0),
                beside,
                match r.period {
                    Period::Year(_) => "Bài hát của năm",
                    Period::Month { .. } => "Bài hát của tháng",
                }
                .to_owned(),
            )
            .put(
                Face::Display,
                800.0,
                64.0,
                ink(1.0),
                (left, block + 132.0),
                beside,
                top.track.title.clone(),
            )
            .put(
                Face::Sans,
                400.0,
                36.0,
                ink(0.7),
                (left, block + 190.0),
                beside,
                top.track.artist.clone(),
            )
            .put(
                Face::Sans,
                400.0,
                36.0,
                ink(0.7),
                (left, block + 246.0),
                beside,
                format!("{} lượt nghe", count(top.plays)),
            );
    }

    if let Some(label) = layout.list_label {
        p = p.put(
            Face::Sans,
            600.0,
            32.0,
            ink(0.5),
            (MARGIN, label),
            room,
            "Nghe nhiều nhất".to_owned(),
        );
        for (index, (rank, baseline)) in r.top_tracks.iter().zip(&layout.rows).enumerate() {
            p = p
                .put(
                    Face::Display,
                    800.0,
                    48.0,
                    ink(0.5),
                    (MARGIN, *baseline),
                    72.0,
                    (index + 1).to_string(),
                )
                .put(
                    Face::Sans,
                    600.0,
                    38.0,
                    ink(1.0),
                    (MARGIN + 72.0, *baseline),
                    room - 72.0,
                    format!("{} — {}", rank.track.title, rank.track.artist),
                );
        }
    }

    if let (Some(label), Some(names)) = (layout.artists_label, layout.artists) {
        p = p
            .put(
                Face::Sans,
                600.0,
                32.0,
                ink(0.5),
                (MARGIN, label),
                room,
                "Nghệ sĩ gắn bó".to_owned(),
            )
            .put(
                Face::Display,
                800.0,
                60.0,
                ink(1.0),
                (MARGIN, names),
                room,
                artists.join(" · "),
            );
    }

    // As on the page: below a handful of plays a persona would be a guess.
    if let (Some(label), Some(name)) = (layout.persona_label, layout.persona) {
        p = p
            .put(
                Face::Sans,
                600.0,
                32.0,
                ink(0.5),
                (MARGIN, label),
                room,
                "Bạn là".to_owned(),
            )
            .put(
                Face::Display,
                800.0,
                72.0,
                ink(1.0),
                (MARGIN, name),
                room,
                r.persona.name.to_owned(),
            );
    }

    p = p.put(
        Face::Sans,
        400.0,
        30.0,
        ink(0.5),
        (MARGIN, layout.footer),
        room,
        format!(
            "{} · {} lượt · {} bài · {} ngày",
            periods::label(r.period),
            count(r.plays),
            count(r.tracks as u64),
            count(r.active_days as u64)
        ),
    );
    p.root
}
