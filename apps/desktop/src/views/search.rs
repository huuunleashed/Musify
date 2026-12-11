//! Tìm kiếm (`features/search/SearchPage.tsx`): a glass field that stays at the top while
//! results scroll under it, with what YouTube Music would complete it to; filters; recent
//! searches and moods and genres before anything is searched; then artists, playlists, albums
//! and songs. The mood and genre tiles (`tracks/GenreChips.tsx`) live here too.

use rune::{
    Color, Cursor, El, Key, KeyEvent, TextStyle, Tx, col, el, oklcha, row, text, text_input,
};

use super::artist::{artist_chip, chip_width};
use super::collection::side_scroller;
use super::{PAGE_PAD, glass_panel};
use crate::api::{ArtistCard, Collection, GenreChip, Track};
use crate::app::{Load, State};
use crate::catalog::{Filter, Shown, columns};
use crate::glass::{Variant, mark};
use crate::settings::scheme::Tone;
use crate::theme::{font, motion};
use crate::ui::{
    Icon, collection_card, empty_state, error_notice, icon, row_skeletons, section_title,
    track_row, wash_button,
};

/// Where the field holds while the page scrolls (`md:top-20`).
const STICKY_TOP: f32 = 80.0;
const FIELD_H: f32 = 56.0;

pub fn search(s: &State, window_w: f32) -> El {
    let se = &s.catalog.search;
    let mut page = col()
        .key("search")
        .role("region")
        .label("Tìm kiếm")
        .w_full()
        .child(field(s))
        .child(filters(s));
    if se.searchable() {
        page = page.child(results(s, window_w));
    } else {
        if !se.recent.is_empty() {
            page = page.child(recent(s));
        }
        page = page.child(discover(s, window_w));
    }
    page
}

// ---------------------------------------------------------------- the field

fn field(s: &State) -> El {
    let t = &s.theme;
    let se = &s.catalog.search;
    let terms = se.suggest.offered(&se.draft.text);
    let showing = !terms.is_empty();
    let input = text_input(&se.draft, TextStyle::new(18.0, 400.0))
        .key("search-field")
        .label("Tìm kiếm")
        .placeholder("Bài hát, nghệ sĩ, album, danh sách phát…", t.text3)
        .color(t.text)
        .expanded(showing)
        .grow(1.0)
        .shrink()
        .on_edit(|s: &mut State| &mut s.catalog.search.draft)
        .on_input_change(|s: &mut State, tx: &mut Tx| s.search_typed(tx))
        .on_submit(|s: &mut State, tx: &mut Tx| s.search_submit(tx))
        .on_focus_change(|s: &mut State, focused: bool, _: &mut Tx| {
            if focused {
                s.catalog.search.suggest.open = true;
            }
        })
        .on_input_key(
            move |s: &mut State, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                Key::Down if showing => {
                    tx.focus("suggest-0", true);
                    true
                }
                Key::Escape if s.catalog.search.suggest.open => {
                    s.catalog.search.suggest.open = false;
                    true
                }
                _ => false,
            },
        );
    let mut inner = row()
        .w_full()
        .h_full()
        .pl(20.0)
        .pr(8.0)
        .gap(12.0)
        .center_y()
        .child(icon(Icon::Search, 20.0, t.text2))
        .child(input);
    if !se.draft.text.is_empty() {
        inner = inner.child(
            el().key("search-clear")
                .role("button")
                .label("Xóa nội dung tìm kiếm")
                .help("Xóa nội dung tìm kiếm")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .size(40.0, 40.0)
                .radius(20.0)
                .center()
                .hover_fill(t.press)
                .press_scale(0.92)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(|s: &mut State, tx: &mut Tx| {
                    s.catalog.search.draft.replace_text("");
                    s.search_typed(tx);
                    tx.focus("search-field", false);
                })
                .child(icon(Icon::Close, 20.0, t.text2)),
        );
    }
    let bar = glass_panel(mark::SEARCH, FIELD_H / 2.0, Variant::Regular)
        .key("search-bar")
        .role("search")
        .w_full()
        .h(FIELD_H)
        .child(inner);
    let mut wrap = el()
        .key("search-sticky")
        .w_full()
        .h(FIELD_H)
        .sticky_top(STICKY_TOP)
        // Focus leaving both the field and its list puts the list away (the web's `onBlur`).
        .on_focus_within_change(|s: &mut State, inside: bool, _: &mut Tx| {
            if !inside {
                s.catalog.search.suggest.open = false;
            }
        })
        .child(bar);
    if showing {
        wrap = wrap.child(suggestions(s, terms));
    }
    wrap
}

/// What YouTube Music would complete the field to, under it (`absolute inset-x-0 top-16`).
fn suggestions(s: &State, terms: Vec<String>) -> El {
    let t = &s.theme;
    let count = terms.len();
    let mut list = col().w_full().padding(8.0);
    for (i, term) in terms.into_iter().enumerate() {
        let picked = term.clone();
        list = list.child(
            row()
                .key(format!("suggest-{i}"))
                .role("option")
                .label(term.clone())
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w_full()
                .min_h(44.0)
                .px(12.0)
                .gap(12.0)
                .center_y()
                .radius(16.0)
                .hover_fill(t.press)
                .on_press(move |s: &mut State, tx: &mut Tx| s.search_for(&picked, tx))
                .on_key(
                    move |s: &mut State, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                        Key::Down => {
                            tx.focus(format!("suggest-{}", (i + 1).min(count - 1)), true);
                            true
                        }
                        Key::Up if i == 0 => {
                            tx.focus("search-field", true);
                            true
                        }
                        Key::Up => {
                            tx.focus(format!("suggest-{}", i - 1), true);
                            true
                        }
                        Key::Escape => {
                            s.catalog.search.suggest.open = false;
                            tx.focus("search-field", true);
                            true
                        }
                        _ => false,
                    },
                )
                .child(icon(Icon::Search, 16.0, t.text3))
                .child(
                    text(term)
                        .font(TextStyle::new(16.0, 500.0))
                        .color(t.text)
                        .truncate(),
                ),
        );
    }
    glass_panel(mark::SUGGEST, 24.0, Variant::Panel)
        .key("suggest")
        .role("listbox")
        .label("Gợi ý")
        .pin(Some(0.0), Some(FIELD_H + 8.0), Some(0.0), None)
        .child(list)
}

fn filters(s: &State) -> El {
    let t = &s.theme;
    let current = s.catalog.search.filter;
    let mut bar = row()
        .key("search-filters")
        .role("group")
        .label("Loại kết quả")
        .mt(16.0)
        .gap(6.0);
    for f in Filter::EVERY {
        let on = f == current;
        bar = bar.child(
            el().key(format!("filter-{}", f.key()))
                .role("button")
                .label(f.label())
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(16.0)
                .radius(18.0)
                .center()
                .fill(if on { t.text } else { t.hover })
                .hover_fill(if on { t.text } else { t.press })
                .press_scale(0.96)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(move |s: &mut State| s.search_filter(f))
                .child(text(f.label()).font(font::medium()).color(if on {
                    t.on_accent
                } else {
                    t.text
                })),
        );
    }
    bar
}

// ---------------------------------------------------------------- before searching

/// "Tìm gần đây": what was searched on this computer.
fn recent(s: &State) -> El {
    let t = &s.theme;
    let mut chips = el().w_full().mt(16.0).flex_wrap().gap(8.0);
    for (i, term) in s.catalog.search.recent.iter().enumerate() {
        let picked = term.clone();
        chips = chips.child(
            el().key(format!("recent-{i}"))
                .role("button")
                .label(term.clone())
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(16.0)
                .radius(18.0)
                .center()
                .fill(t.hover)
                .hover_fill(t.press)
                .press_scale(0.96)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(move |s: &mut State, tx: &mut Tx| s.search_for(&picked, tx))
                .child(text(term.clone()).font(font::medium()).color(t.text)),
        );
    }
    col()
        .key("recent")
        .w_full()
        .mt(40.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(section_title("Tìm gần đây", t))
                .child(
                    el().key("recent-clear")
                        .role("button")
                        .label("Xóa")
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .hover_group()
                        .on_press(|s: &mut State| s.clear_recent_searches())
                        .child(
                            text("Xóa")
                                .font(font::medium())
                                .color(t.text2)
                                .group_color(t.text),
                        ),
                ),
        )
        .child(chips)
}

/// "Khám phá": moods and genres to open.
fn discover(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let mut section = col()
        .key("discover")
        .w_full()
        .mt(40.0)
        .child(section_title("Khám phá", t));
    let cols = columns(window_w, 2, &[(640.0, 3), (1024.0, 4), (1280.0, 6)]);
    let avail = (window_w - 2.0 * PAGE_PAD).max(320.0);
    let tile_w = ((avail - 12.0 * (cols as f32 - 1.0)) / cols as f32).floor();
    match &s.catalog.genres {
        Load::Idle | Load::Loading => {
            let mut grid = el().w_full().mt(32.0).flex_wrap().gap(12.0).a11y_hidden();
            for _ in 0..6 {
                grid = grid.child(el().size(tile_w, 72.0).radius(22.0).fill(t.hover));
            }
            section = section.child(grid);
        }
        // As the web, nothing to explore when the list could not be had.
        Load::Failed(_) => {}
        Load::Ready(g) => {
            section = section
                .child(tiles(s, "moods", "Tâm trạng", &g.moods, tile_w))
                .child(tiles(s, "genres", "Thể loại", &g.genres, tile_w));
        }
    }
    section
}

fn tiles(s: &State, key: &str, title: &str, list: &[GenreChip], tile_w: f32) -> El {
    let t = &s.theme;
    if list.is_empty() {
        return el().key(format!("{key}-none"));
    }
    let mut grid = el().w_full().mt(12.0).flex_wrap().gap(12.0);
    for (i, g) in list.iter().enumerate() {
        grid = grid.child(genre_tile(s, g, tile_w, format!("{key}-{i}")));
    }
    col()
        .key(key.to_owned())
        .w_full()
        .mt(32.0)
        .child(
            text(title.to_owned())
                .font(font::strong())
                .color(t.text2)
                .role("heading")
                .level(3),
        )
        .child(grid)
}

/// A mood or genre with its colour lit inside it. The web makes each tile a pane of glass whose
/// light sits under it, cut off at the tile's edge and softened by the lens. Glass costs a copy
/// of the frame per pane and this page has dozens, so here the tile is a dark pane, clipped to
/// its corners, over a softer light, with the top-lit rim the glass has. On hover the light
/// spreads down and to the left, as `.genre-tile:hover .genre-light` does.
fn genre_tile(s: &State, g: &GenreChip, w: f32, key: String) -> El {
    let t = &s.theme;
    const H: f32 = 72.0;
    const RADIUS: f32 = 22.0;
    let hue = rune::color::hex(&g.color).unwrap_or(t.accent);
    let id = g.id.clone();
    // A light scheme's glass is white where a dark one's is ink.
    let (pane, tint, rim_top, rim_bottom) = match t.tone {
        Tone::Dark => (
            oklcha(0.13, 0.015, 265.0, 0.62),
            oklcha(0.18, 0.02, 265.0, 0.18),
            Color::WHITE.alpha(0.34),
            Color::WHITE.alpha(0.08),
        ),
        Tone::Light => (
            Color::WHITE.alpha(0.5),
            Color::WHITE.alpha(0.12),
            Color::WHITE.alpha(0.9),
            Color::WHITE.alpha(0.3),
        ),
    };
    // `.genre-light`: `inset: -18% -4% 34% 44%`, a radial glow out to its closest sides. The
    // web's lens blurs it; the extra stops give the same soft edge without one.
    let (lw, lh) = (w * 0.60, H * 0.84);
    let light = el()
        .absolute(w * 0.44, -H * 0.18)
        .size(lw, lh)
        .radial_gradient(
            [0.5, 0.5],
            [lw / 2.0, lh / 2.0],
            [
                (0.0, hue.alpha(0.95)),
                (0.3, hue.alpha(0.7)),
                (0.6, hue.alpha(0.28)),
                (0.85, hue.alpha(0.06)),
                (1.0, hue.alpha(0.0)),
            ],
        )
        // Hover: `translate: -38% 18%; scale: 1.45 1.25`. One scale about a pivot right of the
        // light lands its centre where that translate and scale put it.
        .origin(1.59, -0.01)
        .group_scale(1.35)
        .group_opacity(0.8, 1.0)
        .group_motion(motion::soft(), motion::soft())
        .a11y_hidden();
    el().key(key)
        .role("link")
        .label(g.name.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(w, H)
        .radius(RADIUS)
        .clip_rounded(RADIUS)
        .fill(pane)
        .hover_group()
        .press_scale(0.97)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| s.open_genre(id.clone()))
        .child(light)
        .child(
            row()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(RADIUS)
                .fill(tint)
                .border_gradient(1.0, rim_top, rim_bottom)
                .px(16.0)
                .pb(12.0)
                .gap(8.0)
                .items_end()
                .justify_between()
                .child(
                    text(g.name.clone())
                        .font(TextStyle::new(16.0, 600.0))
                        .color(t.text)
                        .truncate(),
                )
                .child(el().mb(2.0).group_opacity(0.0, 1.0).child(icon(
                    Icon::ArrowUpRight,
                    16.0,
                    t.text2,
                ))),
        )
}

// ---------------------------------------------------------------- results

/// One source's part of the page, for the filter in force.
struct Part<'a, T> {
    items: &'a [T],
    pending: bool,
    failed: Option<&'a str>,
    stale: bool,
}

fn part<'a, T, D>(shown: Option<Shown<'a, D>>, pick: impl Fn(&'a D) -> &'a [T]) -> Part<'a, T> {
    match shown {
        Some(Shown::Ready { data, stale }) => Part {
            items: pick(data),
            pending: false,
            failed: None,
            stale,
        },
        Some(Shown::Pending) => Part {
            items: &[],
            pending: true,
            failed: None,
            stale: false,
        },
        Some(Shown::Failed(message)) => Part {
            items: &[],
            pending: false,
            failed: Some(message),
            stale: false,
        },
        None => Part {
            items: &[],
            pending: false,
            failed: None,
            stale: false,
        },
    }
}

fn results(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let se = &s.catalog.search;
    let q = se.committed.as_str();
    let f = se.filter;
    let tracks = f.wants_tracks().then(|| se.tracks.view(q));
    let artists_view = f.wants_tracks().then(|| se.tracks.view(q));
    let songs: Part<Track> = part(
        tracks,
        |d| {
            if f.shows_songs() { &d.results[..] } else { &[] }
        },
    );
    let artists: Part<ArtistCard> = part(artists_view, |d| {
        if f.shows_artists() {
            &d.artists[..]
        } else {
            &[]
        }
    });
    let playlists: Part<Collection> = part(
        f.wants_playlists().then(|| se.playlists.view(q)),
        |d| &d[..],
    );
    let albums: Part<Collection> = part(f.wants_albums().then(|| se.albums.view(q)), |d| &d[..]);

    let found = !(songs.items.is_empty()
        && artists.items.is_empty()
        && playlists.items.is_empty()
        && albums.items.is_empty());
    let pending = songs.pending || playlists.pending || albums.pending;
    let failed = songs.failed.or(playlists.failed).or(albums.failed);
    let stale = songs.stale || playlists.stale || albums.stale;

    if !found {
        return if pending {
            row_skeletons(8, t).key("search-loading")
        } else if let Some(message) = failed {
            error_notice(
                "search-error",
                "Không tìm kiếm được.",
                message,
                t,
                |s: &mut State| s.search_retry(),
            )
        } else {
            empty_state(
                "search-empty",
                &format!("Không thấy kết quả cho “{q}”"),
                "Thử từ khóa ngắn hơn, hoặc đổi loại kết quả.",
                t,
            )
        };
    }

    let mut out = col()
        .key("search-results")
        .w_full()
        .busy(stale)
        .opacity(if stale { 0.5 } else { 1.0 });
    if !artists.items.is_empty() {
        let size = chip_width(window_w);
        let chips: Vec<El> = artists
            .items
            .iter()
            .enumerate()
            .map(|(i, a)| artist_chip(s, a, size, format!("search-artist-{i}-{}", a.id)))
            .collect();
        let list = if f == Filter::Artists {
            let mut wrap = el().w_full().mt(12.0).flex_wrap().gap(16.0);
            for chip in chips {
                wrap = wrap.child(chip);
            }
            wrap
        } else {
            side_scroller("search-artists-scroll", 16.0, chips).mt(8.0)
        };
        out = out.child(
            col()
                .key("search-artists")
                .w_full()
                .mt(40.0)
                .child(section_title("Nghệ sĩ", t))
                .child(list),
        );
    }
    for (key, title, part) in [
        ("search-playlists", "Danh sách phát", &playlists),
        ("search-albums", "Album", &albums),
    ] {
        if !part.items.is_empty() {
            out = out.child(card_grid(s, key, title, part.items, f.preview(), window_w));
        }
    }
    if !songs.items.is_empty() {
        out = out.child(song_list(s, songs.items));
    }
    out
}

/// Cards in as many columns as the window takes (`grid-cols-2 sm:3 lg:5 2xl:7`).
fn card_grid(
    s: &State,
    key: &str,
    title: &str,
    items: &[Collection],
    preview: usize,
    window_w: f32,
) -> El {
    let t = &s.theme;
    let cols = columns(window_w, 2, &[(640.0, 3), (1024.0, 5), (1536.0, 7)]);
    let avail = (window_w - 2.0 * PAGE_PAD).max(320.0);
    let size = ((avail - 16.0 * (cols as f32 - 1.0)) / cols as f32).floor();
    let mut grid = el().w_full().mt(12.0).flex_wrap().gaps(24.0, 16.0);
    for (i, c) in items.iter().take(preview).enumerate() {
        grid = grid.child(collection_card(s, c, size, format!("{key}-{i}-{}", c.id)));
    }
    col()
        .key(key.to_owned())
        .w_full()
        .mt(40.0)
        .child(section_title(title, t))
        .child(grid)
}

/// "Bài hát", in as many columns as fit (`track-grid`), and more on request.
fn song_list(s: &State, songs: &[Track]) -> El {
    let t = &s.theme;
    let se = &s.catalog.search;
    let mut grid = el()
        .key("search-songs-list")
        .w_full()
        .mt(12.0)
        .auto_fill_columns(400.0)
        .gaps(0.0, 32.0);
    for i in 0..songs.len() {
        grid = grid.child(track_row(s, "search", songs, i, None));
    }
    let mut section = col()
        .key("search-songs")
        .w_full()
        .mt(40.0)
        .child(section_title("Bài hát", t))
        .child(grid);
    let has_more = matches!(
        se.tracks.view(&se.committed),
        Shown::Ready { data, stale: false } if data.has_more
    );
    if has_more {
        let busy = se.more_busy;
        let mut more = wash_button(
            "search-more",
            if busy {
                "Đang tải…"
            } else {
                "Xem thêm kết quả"
            },
            t,
        )
        .disabled(busy);
        if busy {
            more = more.opacity(0.6);
        } else {
            more = more.on_press(|s: &mut State| s.search_more());
        }
        section = section.child(row().mt(24.0).child(more));
    }
    section
}
