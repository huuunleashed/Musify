//! Shared pieces: vector icons, buttons, artwork, track rows.

use rune::{
    Beat, Color, Cursor, Cycle, El, LineCap, Sequence, Shape, Spring, SpringPair, SurfaceFit,
    TextStyle, Transition, canvas, col, el, row, text,
};

use crate::api::{ArtistCard, Collection, Track, format_time};
use crate::app::State;
use crate::art::Size;
use crate::catalog::collection_line;
use crate::downloads::Mark;
use crate::library::model::Saved;
use crate::theme::{Theme, font, motion};

// ---------------------------------------------------------------- icons (24 × 24)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Home,
    Play,
    Pause,
    Next,
    Previous,
    Search,
    User,
    Note,
    Close,
    Spinner,
    Retry,
    Chart,
    Shuffle,
    ChevronDown,
    ArrowRight,
    Headphones,
    Flame,
    Mic,
    /// lucide `arrow-left`.
    Back,
    /// lucide `list-music`.
    ListMusic,
    ListPlus,
    /// lucide `arrow-up-right`.
    ArrowUpRight,
    /// Lucide's `library-big`, the web nav's Thư viện.
    Library,
    Heart,
    HeartFilled,
    /// Lucide's `ellipsis`: a track's menu.
    More,
    /// lucide `arrow-down-right`.
    ArrowDownRight,
    /// lucide `arrow-down-to-line`: a track kept on this computer.
    ArrowDownToLine,
}

pub fn icon(which: Icon, size: f32, color: Color) -> El {
    let s = Shape::new().view_box(24.0, 24.0);
    let shape = match which {
        Icon::Home => s.stroke_svg("M4 10.5L12 4l8 6.5V19a1 1 0 0 1-1 1h-4.5v-6h-5v6H5a1 1 0 0 1-1-1Z", 1.9, LineCap::Round, color),
        Icon::Play => s.fill_svg("M8 5.6v12.8c0 .8.9 1.3 1.6.9l10.3-6.4c.6-.4.6-1.3 0-1.7L9.6 4.8C8.9 4.3 8 4.8 8 5.6Z", color),
        Icon::Pause => s.fill_svg("M7.5 5h2.6c.5 0 .9.4.9.9v12.2c0 .5-.4.9-.9.9H7.5c-.5 0-.9-.4-.9-.9V5.9c0-.5.4-.9.9-.9Zm6.4 0h2.6c.5 0 .9.4.9.9v12.2c0 .5-.4.9-.9.9h-2.6c-.5 0-.9-.4-.9-.9V5.9c0-.5.4-.9.9-.9Z", color),
        Icon::Next => s.fill_svg("M4.5 6.3v11.4c0 .7.8 1.1 1.4.7l8.2-5.7c.5-.4.5-1.1 0-1.5L5.9 5.6c-.6-.4-1.4 0-1.4.7ZM17 5.5h1.6c.5 0 .9.4.9.9v11.2c0 .5-.4.9-.9.9H17c-.5 0-.9-.4-.9-.9V6.4c0-.5.4-.9.9-.9Z", color),
        Icon::Previous => s.fill_svg("M19.5 6.3v11.4c0 .7-.8 1.1-1.4.7l-8.2-5.7c-.5-.4-.5-1.1 0-1.5l8.2-5.6c.6-.4 1.4 0 1.4.7ZM7 5.5H5.4c-.5 0-.9.4-.9.9v11.2c0 .5.4.9.9.9H7c.5 0 .9-.4.9-.9V6.4c0-.5-.4-.9-.9-.9Z", color),
        Icon::Search => s.stroke_svg("M10.8 4a6.8 6.8 0 1 0 0 13.6a6.8 6.8 0 1 0 0-13.6M20 20l-4.4-4.4", 2.0, LineCap::Round, color),
        Icon::User => s.stroke_svg("M12 12.2a4 4 0 1 0 0-8a4 4 0 0 0 0 8M4.6 20a7.4 7.4 0 0 1 14.8 0", 1.8, LineCap::Round, color),
        Icon::Note => s.stroke_svg("M9.5 17.5V6.2l9-1.7v11.3M9.5 17.5a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0M18.5 15.8a2.5 2.5 0 1 1-5 0a2.5 2.5 0 1 1 5 0", 1.6, LineCap::Round, color),
        Icon::Close => s.stroke_svg("M6.5 6.5l11 11M17.5 6.5l-11 11", 2.0, LineCap::Round, color),
        Icon::Retry => s.stroke_svg("M20 11.5A8 8 0 1 1 17.7 6M20 4v5h-5", 2.0, LineCap::Round, color),
        Icon::Spinner => s.stroke_svg("M12 3.5a8.5 8.5 0 1 0 8.5 8.5", 2.2, LineCap::Round, color),
        Icon::Chart => s
            .stroke_svg("M5 20v-7M12 20V5M19 20v-11", 2.0, LineCap::Round, color)
            .stroke_svg("M3 20.5h18", 2.0, LineCap::Round, color),
        Icon::Shuffle => s.stroke_svg("M18 14l4 4l-4 4M18 2l4 4l-4 4M2 18h1.97a4 4 0 0 0 3.3-1.7l5.45-7.6a4 4 0 0 1 3.3-1.7H22M2 6h1.97a4 4 0 0 1 3.45 1.97M22 18h-6.04a4 4 0 0 1-3.3-1.8l-.36-.45", 2.0, LineCap::Round, color),
        Icon::ChevronDown => s.stroke_svg("M6 9l6 6 6-6", 2.0, LineCap::Round, color),
        Icon::ArrowRight => s.stroke_svg("M4 12h15M13 5l7 7-7 7", 2.0, LineCap::Round, color),
        Icon::Headphones => s
            .stroke_svg("M4 17v-3a8 8 0 0 1 16 0v3", 1.9, LineCap::Round, color)
            .stroke_svg("M3.5 13.5h4v6.5h-4zM16.5 13.5h4V20h-4z", 1.9, LineCap::Round, color),
        Icon::Flame => s.stroke_svg(
            "M12 3c.8 2.8-.6 4.6-1.8 6.2C9 10.8 8 12.3 8 14a4 4 0 0 0 8 0c0-1.4-.5-2.5-1.1-3.6C14 9 12.8 6.2 12 3Z",
            1.9,
            LineCap::Round,
            color,
        ),
        Icon::Mic => s
            .stroke_svg("M9 4a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0Z", 1.9, LineCap::Round, color)
            .stroke_svg("M5 11a7 7 0 0 0 14 0M12 18v3M9 21h6", 1.9, LineCap::Round, color),
        Icon::Back => s.stroke_svg("M12 19l-7-7l7-7M19 12H5", 2.0, LineCap::Round, color),
        Icon::ListMusic => s.stroke_svg("M21 15V6M18.5 18a2.5 2.5 0 1 0 0-5a2.5 2.5 0 0 0 0 5M12 12H3M16 6H3M12 18H3", 2.0, LineCap::Round, color),
        Icon::ListPlus => s.stroke_svg("M11 12H3M16 6H3M16 18H3M18 9v6M21 12h-6", 2.0, LineCap::Round, color),
        Icon::ArrowUpRight => s.stroke_svg("M7 7h10v10M7 17L17 7", 2.0, LineCap::Round, color),
        Icon::Library => s.stroke_svg("M4 3h6a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1ZM7 3v18M20.4 18.9c.2.5-.1 1.1-.6 1.3l-1.9.7c-.5.2-1.1-.1-1.3-.6L11.1 5.1c-.2-.5.1-1.1.6-1.3l1.9-.7c.5-.2 1.1.1 1.3.6Z", 1.8, LineCap::Round, color),
        Icon::Heart => s.stroke_svg(HEART, 1.8, LineCap::Round, color),
        Icon::HeartFilled => s.fill_svg(HEART, color).stroke_svg(HEART, 1.8, LineCap::Round, color),
        Icon::More => s.fill_svg("M5 10.1a1.9 1.9 0 1 0 0 3.8a1.9 1.9 0 1 0 0-3.8ZM12 10.1a1.9 1.9 0 1 0 0 3.8a1.9 1.9 0 1 0 0-3.8ZM19 10.1a1.9 1.9 0 1 0 0 3.8a1.9 1.9 0 1 0 0-3.8Z", color),
        Icon::ArrowDownRight => s.stroke_svg("M7 7l10 10M17 7v10H7", 2.0, LineCap::Round, color),
        Icon::ArrowDownToLine => s.stroke_svg("M12 17V3M6 11l6 6 6-6M19 21H5", 2.0, LineCap::Round, color),
    };
    canvas(shape).size(size, size).a11y_hidden()
}

/// Lucide's heart.
const HEART: &str = "M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z";

// ---------------------------------------------------------------- buttons

/// A round icon button. `label` is what a screen reader says and the tooltip.
pub fn icon_button(key: &str, label: &str, which: Icon, size: f32, t: &Theme) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(size, size)
        .radius(size / 2.0)
        .center()
        .hover_fill(t.hover)
        .press_fill(t.press)
        .press_scale(0.92)
        .press_motion(motion::snappy(), motion::snappy())
        .child(icon(which, size * 0.5, t.text))
}

pub fn text_button(key: &str, label: &str, primary: bool, t: &Theme) -> El {
    let (fill, ink) = if primary {
        (t.text, t.on_accent)
    } else {
        (t.field, t.text)
    };
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(38.0)
        .px(18.0)
        .radius(19.0)
        .center()
        .fill(fill)
        .hover_brightness(if primary { 0.92 } else { 1.25 })
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .child(text(label).font(font::strong()).color(ink))
}

// ---------------------------------------------------------------- artwork

/// A square cover, or a quiet placeholder until it arrives.
pub fn cover(s: &State, url: Option<&str>, size_pt: f32, radius: f32, which: Size) -> El {
    let t = &s.theme;
    let frame = el()
        .size(size_pt, size_pt)
        .radius(radius)
        .clip_rounded(radius)
        .fill(t.field);
    match s.art.get(url, which) {
        Some(pixels) => frame.child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fill)),
        None => {
            // Fetched once it shows (`Art::see`): a page wants far more than fits on screen.
            let frame = match url {
                Some(url) => {
                    let url = url.to_owned();
                    frame.on_intersection(
                        rune::IntersectionSpec::new().threshold(0.0),
                        move |s: &mut State, e: rune::IntersectionEntry, _: &mut rune::Tx| {
                            if e.is_intersecting {
                                s.art.see(&url, which);
                            }
                        },
                    )
                }
                None => frame,
            };
            frame
                .center()
                .child(icon(Icon::Note, size_pt * 0.42, t.text3))
        }
    }
}

// ---------------------------------------------------------------- cards & shelves

/// A track as a card on a shelf (`TrackCard` in `Shelf.tsx`). Pressing it plays the shelf from
/// it. Under the pointer the cover grows a little and a play button shows at its corner.
pub fn track_card(s: &State, list_key: &str, list: &[Track], index: usize, width: f32) -> El {
    let t = &s.theme;
    let track = &list[index];
    let current = s.playback.current().is_some_and(|c| c.id == track.id);
    let list_key_owned = list_key.to_owned();
    // `size-10 bg-ink text-on-ink shadow-lg`, at `bottom-2 right-2`.
    let play = el()
        .pin(None, None, Some(8.0), Some(8.0))
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .fill(t.text)
        .shadow(4.0, 12.0, Color::BLACK.alpha(0.3))
        .group_opacity(0.0, 1.0)
        .group_motion(motion::reveal(), motion::reveal())
        .a11y_hidden()
        .child(icon(Icon::Play, 16.0, t.on_accent));
    col()
        .key(format!("{list_key}-card-{index}-{}", track.id))
        .role("button")
        .label(format!("{} – {}", track.title, track.artist))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w(width)
        .gap(8.0)
        .hover_group()
        .press_scale(0.98)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| s.play_from(&list_key_owned, index))
        .child(
            el().size(width, width)
                .child(grows(cover(
                    s,
                    track.thumbnail.as_deref(),
                    width,
                    16.0,
                    Size::Tile,
                )))
                .child(play),
        )
        .child(
            text(track.title.clone())
                .font(font::strong())
                .color(if current { t.accent } else { t.text })
                .truncate(),
        )
        .child(
            text(track.artist.clone())
                .font(font::small())
                .color(t.text2)
                .truncate(),
        )
}

/// A cover that grows a little while its card is under the pointer
/// (`group-hover:scale-[1.03]`, 300 ms `ease-out-soft`). The card is the hover group.
fn grows(cover: El) -> El {
    cover
        .group_scale(1.03)
        .group_motion(motion::grow(), motion::grow())
}

/// A playlist or album on a shelf or in a grid (`CollectionCard`). Opens its page. Under the
/// pointer the cover grows and a list mark shows at its corner.
pub fn collection_card(s: &State, c: &Collection, size: f32, key: String) -> El {
    let t = &s.theme;
    let (kind, id) = (c.kind, c.id.clone());
    // `size-9 bg-ink/80 text-on-ink`, at `bottom-2 right-2`.
    let badge = el()
        .pin(None, None, Some(8.0), Some(8.0))
        .size(36.0, 36.0)
        .radius(18.0)
        .center()
        .fill(t.text.alpha(0.8))
        .group_opacity(0.0, 1.0)
        .group_motion(motion::reveal(), motion::reveal())
        .a11y_hidden()
        .child(icon(Icon::ListMusic, 16.0, t.on_accent));
    col()
        .key(key)
        .role("link")
        .label(c.name.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w(size)
        .hover_group()
        .press_scale(0.98)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| s.open_collection(kind, id.clone()))
        .child(
            el().size(size, size)
                .child(grows(cover(
                    s,
                    c.thumbnail.as_deref(),
                    size,
                    16.0,
                    Size::Tile,
                )))
                .child(badge),
        )
        .child(
            text(c.name.clone())
                .font(font::medium())
                .color(t.text)
                .truncate()
                .mt(8.0),
        )
        .child(
            text(collection_line(c))
                .font(font::small())
                .color(t.text2)
                .truncate(),
        )
}

/// An artist as a round portrait (`ArtistChip` on the web). Opens the artist page.
pub fn artist_chip(s: &State, artist: &ArtistCard, width: f32) -> El {
    let t = &s.theme;
    let id = artist.id.clone();
    col()
        .key(format!("artist-{}", artist.id))
        .role("button")
        .label(artist.name.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w(width)
        .gap(8.0)
        .items_center()
        .hover_group()
        .press_scale(0.98)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| s.open_artist(id.clone()))
        // `group-hover:scale-[1.04]` on the portrait, `duration-300`.
        .child(
            cover(
                s,
                artist.thumbnail.as_deref(),
                width,
                width / 2.0,
                Size::Tile,
            )
            .group_scale(1.04)
            .group_motion(motion::grow(), motion::grow()),
        )
        .child(
            text(artist.name.clone())
                .font(font::strong())
                .color(t.text)
                .truncate(),
        )
}

/// Four covers in a square, for a list made of many tracks (`Mosaic` on the web).
pub fn mosaic(s: &State, tracks: &[Track], width: f32) -> El {
    let covers: Vec<&Track> = tracks
        .iter()
        .filter(|t| t.thumbnail.is_some())
        .take(4)
        .collect();
    if covers.len() < 4 {
        let url = covers.first().and_then(|t| t.thumbnail.as_deref());
        return cover(s, url, width, 16.0, Size::Tile);
    }
    let half = width / 2.0;
    let pair = |a: &Track, b: &Track| {
        row()
            .gap(0.0)
            .child(cover(s, a.thumbnail.as_deref(), half, 0.0, Size::Quarter))
            .child(cover(s, b.thumbnail.as_deref(), half, 0.0, Size::Quarter))
    };
    el().size(width, width)
        .radius(16.0)
        .clip_rounded(16.0)
        .child(
            col()
                .w_full()
                .gap(0.0)
                .child(pair(covers[0], covers[1]))
                .child(pair(covers[2], covers[3])),
        )
}

/// A titled row that scrolls sideways, snapping card by card (`Shelf` on the web,
/// without the snap: Rune's horizontal viewport has no snap).
pub fn shelf(
    s: &State,
    key: &str,
    title: &str,
    subtitle: Option<&str>,
    action: Option<El>,
    strip: El,
) -> El {
    let t = &s.theme;
    let mut head_text = col().grow(1.0).shrink().gap(3.0).child(
        text(title.to_owned())
            .font(font::display())
            .color(t.text)
            .role("heading")
            .level(2)
            .truncate(),
    );
    if let Some(sub) = subtitle {
        head_text = head_text.child(
            text(sub.to_owned())
                .font(font::body())
                .color(t.text2)
                .truncate(),
        );
    }
    let mut head = row().w_full().gap(16.0).center_y().child(head_text);
    if let Some(action) = action {
        head = head.child(action);
    }
    col().key(key).w_full().gap(8.0).child(head).child(
        strip
            .key(format!("{key}-strip"))
            .w_full()
            .scroll_x()
            .py(6.0),
    )
}

/// A shelf's cards, at the web's widths by window size (`w-36 sm:w-44 xl:w-52 2xl:w-60`).
pub fn card_width(window_w: f32) -> f32 {
    if window_w >= 1536.0 {
        240.0
    } else if window_w >= 1280.0 {
        208.0
    } else if window_w >= 640.0 {
        176.0
    } else {
        144.0
    }
}

/// `font-display text-2xl font-bold`: a section's title.
pub fn section_font() -> TextStyle {
    font::title()
}

/// A section's title, as a level-2 heading.
pub fn section_title(label: impl Into<String>, t: &Theme) -> El {
    text(label.into())
        .font(section_font())
        .color(t.text)
        .role("heading")
        .level(2)
}

/// The quiet capsule the web uses for "more" and "fewer" (`rounded-full bg-wash px-5 py-2.5
/// text-sm font-semibold`).
pub fn wash_button(key: impl Into<String>, label: impl Into<String>, t: &Theme) -> El {
    let label = label.into();
    el().key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(40.0)
        .px(20.0)
        .radius(20.0)
        .center()
        .fill(t.hover)
        .hover_fill(t.press)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .child(text(label).font(font::strong()).color(t.text))
}

/// `PlayingBars`: three accent bars bouncing while the track plays, held while it pauses.
pub fn playing_bars(playing: bool, t: &Theme) -> El {
    const A: &[Beat] = &[
        Beat::new(0.0).translate(0.0, 12.0),
        Beat::new(0.9).translate(0.0, 0.0),
        Beat::new(1.8).translate(0.0, 12.0),
    ];
    const B: &[Beat] = &[
        Beat::new(0.0).translate(0.0, 0.0),
        Beat::new(0.64).translate(0.0, 12.0),
        Beat::new(1.28).translate(0.0, 0.0),
    ];
    const C: &[Beat] = &[
        Beat::new(0.0).translate(0.0, 6.0),
        Beat::new(0.78).translate(0.0, 0.0),
        Beat::new(1.56).translate(0.0, 12.0),
        Beat::new(2.34).translate(0.0, 6.0),
    ];
    let mut bars = row()
        .key("bars")
        .h(16.0)
        .gap(2.0)
        .items_end()
        .clip_rounded(0.0)
        .a11y_hidden();
    for (i, (frames, rest)) in [(A, 5.0), (B, 0.0), (C, 8.0)].into_iter().enumerate() {
        let bar = el()
            .key(format!("bar-{i}"))
            .size(3.0, 16.0)
            .radius(1.0)
            .fill(t.accent);
        bars = bars.child(if playing {
            bar.sequence(Sequence::new(frames).repeating())
        } else {
            bar.offset(0.0, rest)
        });
    }
    bars
}

/// `.track-row`'s entrance (`rise-in 420ms var(--ease-out-soft)`, each row 22 ms after the one
/// above, the first fifteen): it rises 12 points as it fades in. A row that leaves goes at
/// once, as on the web, so a filtered or re-sorted list never shows two rows in one place.
pub fn rise_in(row: El, index: usize) -> El {
    const RISE: Spring = Spring::new(0.42, 0.0);
    row.transition(Transition::asymmetric(
        Transition::offset(0.0, 12.0)
            .combined(Transition::opacity())
            .springs(SpringPair::new(RISE, RISE)),
        Transition::none(),
    ))
    .enter_delay(index.min(14) as f32 * 0.022)
}

/// One track in a list, as the web's `TrackRow`: an optional lead (a rank or a track number),
/// the cover, the title and artist, the length. Pressing it plays `list` from `index`. The web's
/// favourite button and track menu are not built here yet, so the row ends at the length.
pub fn track_row(
    s: &State,
    list_key: &str,
    list: &[Track],
    index: usize,
    lead: Option<usize>,
) -> El {
    track_row_led(s, list_key, list, index, lead.map(|n| n.to_string()))
}

/// [`track_row`] with any text before the cover, as the web's `lead` (the account page's
/// "3×").
pub fn track_row_led(
    s: &State,
    list_key: &str,
    list: &[Track],
    index: usize,
    lead: Option<String>,
) -> El {
    let t = &s.theme;
    let track = &list[index];
    let current = s.playback.current().is_some_and(|c| c.id == track.id);
    let list_key_owned = list_key.to_owned();
    let key = format!("{list_key}-{index}-{}", track.id);
    let mut button = row()
        .key(key.clone())
        .role("button")
        .label(track_label(s, &track.id, &track.title, &track.artist))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .min_w(0.0)
        .py(8.0)
        .pl(12.0)
        .pr(12.0)
        .gap(16.0)
        .center_y()
        .radius(16.0)
        .hover_group()
        .hover_fill(t.hover)
        .press_fill(t.press)
        .on_press(move |s: &mut State| s.play_from(&list_key_owned, index));
    if current {
        button = button.fill(t.hover);
    }
    button = rise_in(button, index);
    if let Some(lead) = lead {
        let mark = if current {
            playing_bars(s.playback.is_playing(), t)
        } else {
            text(lead)
                .font(font::display_face(18.0, 600.0).features("'tnum' 1"))
                .color(t.text3)
                .group_color(t.text)
        };
        button = button.child(el().w(36.0).center().child(mark));
    }
    button
        .child(cover(
            s,
            track.thumbnail.as_deref(),
            48.0,
            10.0,
            Size::Thumb,
        ))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    text(track.title.clone())
                        .font(TextStyle::new(16.0, 500.0))
                        .color(if current { t.accent } else { t.text })
                        .truncate(),
                )
                .child(artist_line(
                    s,
                    &track.id,
                    &track.artist,
                    font::body(),
                    t.text2,
                )),
        )
        .child(
            text(if track.duration > 0.0 {
                format_time(track.duration)
            } else {
                String::new()
            })
            .font(font::body().features("'tnum' 1"))
            .color(t.text3),
        )
        .child(favorite_button(s, &format!("{key}-heart"), track))
        .child(more_button(s, &format!("{key}-more"), track, None))
}

/// `DownloadMark`: a small mark before the artist when the track is on this computer, or on its
/// way (a loader that turns).
pub fn download_mark(s: &State, id: &str, size: f32, color: Color) -> Option<El> {
    Some(match s.downloads.mark(id)? {
        Mark::Saved => icon(Icon::ArrowDownToLine, size, color),
        Mark::Loading => {
            const TURN: &[Beat] = &[
                Beat::new(0.0).rotate(0.0),
                Beat::new(1.0)
                    .rotate(std::f32::consts::TAU)
                    .easing(rune::Easing::LINEAR),
            ];
            el().size(size, size)
                .sequence(Sequence::new(TURN).repeating())
                .child(icon(Icon::Spinner, size, color))
        }
    })
}

/// What a row of a track says to a screen reader: "Title – Artist", and what `DownloadMark`
/// draws (the web's hidden text beside it).
pub fn track_label(s: &State, id: &str, title: &str, artist: &str) -> String {
    let line = format!("{title} – {artist}");
    match s.downloads.mark(id) {
        Some(Mark::Saved) => format!("{line}. Đã tải về máy."),
        Some(Mark::Loading) => format!("{line}. Đang tải về."),
        None => line,
    }
}

/// What a row says of a track's artist: the name, with `DownloadMark` before it when there is one.
pub fn artist_line(s: &State, id: &str, artist: &str, font: TextStyle, color: Color) -> El {
    let name = text(artist.to_owned()).font(font).color(color).truncate();
    match download_mark(s, id, 14.0, color) {
        Some(mark) => row().min_w(0.0).gap(6.0).center_y().child(mark).child(name),
        None => name,
    }
}

/// `ErrorNotice`: what failed, the server's reason, and a way to try again.
pub fn error_notice(
    key: &str,
    title: &str,
    message: &str,
    t: &Theme,
    retry: impl Fn(&mut State) + 'static,
) -> El {
    col()
        .key(key.to_owned())
        .role("alert")
        .w_full()
        .mt(40.0)
        .padding(24.0)
        .radius(24.0)
        .fill(t.hover)
        .child(
            text(title.to_owned())
                .font(TextStyle::new(16.0, 600.0))
                .color(t.text)
                .wrap(),
        )
        .child(
            text(message.to_owned())
                .font(font::body())
                .color(t.text2)
                .wrap()
                .mt(4.0),
        )
        .child(
            row()
                .key(format!("{key}-retry"))
                .role("button")
                .label("Thử lại")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .self_start()
                .mt(16.0)
                .h(36.0)
                .px(16.0)
                .gap(8.0)
                .center_y()
                .radius(18.0)
                .fill(t.text)
                .hover_brightness(0.92)
                .press_scale(0.96)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(retry)
                .child(icon(Icon::Retry, 16.0, t.on_accent))
                .child(text("Thử lại").font(font::strong()).color(t.on_accent)),
        )
}

/// `EmptyState`: one line on what goes here, and how to fill it.
pub fn empty_state(key: &str, title: &str, hint: &str, t: &Theme) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .mt(40.0)
        .gap(8.0)
        .child(
            text(title.to_owned())
                .font(section_font())
                .color(t.text)
                .wrap(),
        )
        .child(
            text(hint.to_owned())
                .font(TextStyle::new(16.0, 400.0))
                .color(t.text2)
                .wrap(),
        )
}

/// `RowSkeletons`: placeholder rows shaped like a track list.
pub fn row_skeletons(count: usize, t: &Theme) -> El {
    let mut rows = col().w_full().mt(32.0).gap(8.0).a11y_hidden();
    for _ in 0..count {
        rows = rows.child(el().w_full().h(64.0).radius(16.0).fill(t.hover));
    }
    pulse(rows)
}

/// Tailwind's `animate-pulse` on a placeholder: its opacity dips to half and back every two
/// seconds (`cubic-bezier(0.4, 0, 0.6, 1)`, near enough), every placeholder in step. Under
/// Reduce Motion it holds still.
pub fn pulse(placeholder: El) -> El {
    const STOPS: &[(f32, f32)] = &[
        (0.0, 1.0),
        (0.15, 0.9),
        (0.35, 0.58),
        (0.5, 0.5),
        (0.65, 0.58),
        (0.85, 0.9),
        (1.0, 1.0),
    ];
    placeholder.cycle(Cycle {
        period: 2.0,
        phase: 0.0,
        stops: STOPS,
        still: 1.0,
        fps: Cycle::DISPLAY_RATE,
    })
}

// ---------------------------------------------------------------- the library on a track

/// The heart on a track (`FavoriteButton` in `TrackRow.tsx`): keeps it in Yêu thích, or takes
/// it out. `size-10`, a 20 pt heart, filled with the accent while it is a favourite.
pub fn favorite_button(s: &State, key: &str, track: &Track) -> El {
    let t = &s.theme;
    let on = s.library.is_favorite(&track.id);
    let saved = Saved::from_track(track);
    el().key(key)
        .role("button")
        .label(if on {
            format!("Bỏ yêu thích {}", track.title)
        } else {
            format!("Yêu thích {}", track.title)
        })
        .checked(on)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .hover_fill(t.press)
        .press_scale(0.9)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| s.library.toggle_favorite(&saved))
        .child(icon(
            if on { Icon::HeartFilled } else { Icon::Heart },
            20.0,
            if on { t.accent } else { t.text3 },
        ))
}

/// The "more" button on a track (`TrackMenu.tsx`). Its menu holds the library's entries:
/// favourite, add to a playlist, and leave the playlist the row is in (`playlist`).
pub fn more_button(s: &State, key: &str, track: &Track, playlist: Option<&str>) -> El {
    let t = &s.theme;
    let open = s.library.menu.as_ref().is_some_and(|m| m.anchor == key);
    let anchor = key.to_owned();
    let saved = Saved::from_track(track);
    let playlist = playlist.map(str::to_owned);
    el().key(key)
        .role("button")
        .label(format!("Tùy chọn cho {}", track.title))
        .expanded(open)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .fill(if open { t.press } else { Color::TRANSPARENT })
        .hover_fill(t.press)
        .press_scale(0.9)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| {
            s.library
                .open_menu(anchor.clone(), saved.clone(), playlist.clone())
        })
        .child(icon(Icon::More, 20.0, if open { t.text } else { t.text3 }))
}
