//! Thư viện (`apps/web/src/features/library/LibraryPage.tsx`): favourites, playlists and the
//! listening history, and a playlist opened in place (`PlaylistPage`). The lists look through
//! the web's `TrackListView` (`apps/web/src/tracks/TrackListView.tsx`): covers, a list or a
//! table, sorted and filtered. Also the track menu (`tracks/TrackMenu.tsx`), as far as the
//! library goes, hung from the "more" button of any track.

use rune::{
    Align, Color, Cursor, El, LineCap, PopupMenu, Shape, Side, TextEdit, TextStyle, Tx, canvas,
    col, el, row, text, text_input,
};

use super::{PAGE_PAD, glass_panel, glass_panel_with};
use crate::app::{Route, State};
use crate::art::Size;
use crate::glass::{Optics, Variant, mark};
use crate::library::model::{Playlist, Saved};
use crate::library::sorting::{Direction, ListView, SortKey};
use crate::library::{List, Tab, ViewChoice};
use crate::theme::{Theme, font, motion};
use crate::ui::{self, Icon, icon};

// ---------------------------------------------------------------- type and icons

/// `text-base font-medium`: a track's title.
fn title_font() -> TextStyle {
    TextStyle::new(16.0, 500.0).lh(24.0)
}
/// `font-semibold` at the base size: buttons.
pub(super) fn button_font() -> TextStyle {
    TextStyle::new(16.0, 600.0).lh(24.0)
}
/// `text-sm`
pub(super) fn sm() -> TextStyle {
    TextStyle::new(14.0, 400.0).lh(20.0)
}
/// `text-sm` with tabular figures, for times and counts.
fn sm_figures() -> TextStyle {
    sm().features("'tnum' 1")
}
pub(super) fn base() -> TextStyle {
    TextStyle::new(16.0, 400.0).lh(24.0)
}

/// Lucide's outlines for what only the library draws.
#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Plus,
    Trash,
    ListMusic,
    Grid,
    Rows,
    Table,
    SortUp,
    SortDown,
    Chevron,
    ListPlus,
    Back,
    Heart,
    HeartOff,
    UserRound,
    ListStart,
    ListEnd,
    ArrowDownToLine,
    CircleX,
    Import,
    FileUp,
    Link2,
    ChevronRight,
}

pub(super) fn glyph(which: Glyph, size: f32, color: Color) -> El {
    let d = match which {
        Glyph::Plus => "M5 12h14M12 5v14",
        Glyph::Trash => {
            "M3 6h18M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2M10 11v6M14 11v6"
        }
        Glyph::ListMusic => {
            "M21 15V6M18.5 18a2.5 2.5 0 1 0 0-5a2.5 2.5 0 0 0 0 5M12 12H3M16 6H3M12 18H3"
        }
        Glyph::Grid => {
            "M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1ZM15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1ZM15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1ZM4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1Z"
        }
        Glyph::Rows => "M3 12h.01M3 18h.01M3 6h.01M8 12h13M8 18h13M8 6h13",
        Glyph::Table => {
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM21 9H3M21 15H3"
        }
        Glyph::SortUp => "M3 8l4-4 4 4M7 4v16M11 12h4M11 16h7M11 20h10",
        Glyph::SortDown => "M3 16l4 4 4-4M7 20V4M11 4h4M11 8h7M11 12h10",
        Glyph::Chevron => "M6 9l6 6 6-6",
        Glyph::ChevronRight => "M9 18l6-6-6-6",
        Glyph::ListPlus => "M11 12H3M16 6H3M16 18H3M18 9v6M21 12h-6",
        Glyph::UserRound => "M12 13a5 5 0 1 0 0-10a5 5 0 1 0 0 10M20 21a8 8 0 0 0-16 0",
        Glyph::ListStart => "M16 12H3M16 18H3M10 6H3M21 18V8a2 2 0 0 0-2-2h-5M16 8l-2-2 2-2",
        Glyph::ListEnd => "M16 12H3M16 6H3M10 18H3M21 6v10a2 2 0 0 1-2 2h-5M16 16l-2 2 2 2",
        Glyph::Back => "M12 19l-7-7 7-7M19 12H5",
        Glyph::ArrowDownToLine => "M12 17V3M6 11l6 6 6-6M19 21H5",
        Glyph::CircleX => "M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20M15 9l-6 6M9 9l6 6",
        Glyph::Import => {
            "M12 3v12M8 11l4 4 4-4M8 5H4a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-4"
        }
        Glyph::FileUp => {
            "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7ZM14 2v4a2 2 0 0 0 2 2h4M12 12v6M15 15l-3-3-3 3"
        }
        Glyph::Link2 => "M9 17H7A5 5 0 0 1 7 7h2M15 7h2a5 5 0 1 1 0 10h-2M8 12h8",
        Glyph::Heart => {
            "M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"
        }
        Glyph::HeartOff => {
            "M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7ZM2 2l20 20"
        }
    };
    let width = (size / 12.0).max(1.4);
    canvas(
        Shape::new()
            .view_box(24.0, 24.0)
            .stroke_svg(d, width, LineCap::Round, color),
    )
    .size(size, size)
    .a11y_hidden()
}

/// Where the web's breakpoints fall: the window is the viewport here.
const LG: f32 = 1024.0;
const XL: f32 = 1280.0;
const XXL: f32 = 1536.0;

// ---------------------------------------------------------------- the page

pub fn library(s: &State, width: f32) -> El {
    if let Some(id) = s.library.page.playlist.clone() {
        return playlist_page(s, &id, width);
    }
    let avail = (width - 2.0 * PAGE_PAD).max(320.0);
    let body = match s.library.page.tab {
        Tab::Favorites => favorites(s, avail, width),
        Tab::Playlists => playlists(s, avail),
        Tab::Downloads => super::downloads::downloads(s, avail, width),
        Tab::History => history(s),
    };
    col()
        .w_full()
        .gap(24.0)
        .child(page_title(&s.theme, width))
        .child(row().child(tabs(s)))
        .child(body)
}

/// `PageTitle`: `text-[clamp(2.5rem,7vw,5rem)] font-extrabold leading-[0.95]`.
fn page_title(t: &Theme, width: f32) -> El {
    let size = (width * 0.07).clamp(40.0, 80.0);
    text("Thư viện")
        .font(font::display_face(size, 800.0).lh(size * 0.95))
        .color(t.text)
        .role("heading")
        .level(1)
}

/// The section switch: `rounded-full bg-wash p-1`, the chosen one in ink.
fn tabs(s: &State) -> El {
    let t = &s.theme;
    let mut group = row()
        .key("library-tabs")
        .role("group")
        .label("Mục thư viện")
        .gap(4.0)
        .padding(4.0)
        .radius(22.0)
        .fill(t.hover);
    for tab in Tab::ALL {
        let on = s.library.page.tab == tab;
        group = group.child(
            el().key(format!("library-tab-{}", tab.id()))
                .role("button")
                .label(tab.label())
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(16.0)
                .radius(18.0)
                .center()
                .fill(if on { t.text } else { Color::TRANSPARENT })
                .hover_group()
                .on_press(move |s: &mut State| s.library.show_tab(tab))
                .child(
                    text(tab.label())
                        .font(font::medium())
                        .color(if on { t.on_accent } else { t.text2 })
                        .group_color(if on { t.on_accent } else { t.text }),
                ),
        );
    }
    group
}

/// `EmptyState`: one line on what goes here, and how to fill it.
pub(super) fn empty_state(t: &Theme, key: &str, title: &str, hint: &str, action: Option<El>) -> El {
    let mut out = col()
        .key(key.to_owned())
        .w_full()
        .pt(16.0)
        .gap(8.0)
        .child(
            text(title.to_owned())
                .font(font::title().lh(32.0))
                .color(t.text),
        )
        .child(text(hint.to_owned()).font(base()).color(t.text2).wrap());
    if let Some(a) = action {
        out = out.child(row().pt(12.0).child(a));
    }
    out
}

/// An underlined link in the empty states ("Về Thư viện", "Tìm bài hát").
fn text_link(t: &Theme, key: &str, label: &str, go: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    text(label.to_owned())
        .key(key.to_owned())
        .role("link")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .font(button_font())
        .color(t.text)
        .text_decoration(rune::TextDecoration::underline(0..label.len()))
        .on_press(go)
}

/// "Phát tất cả": the one primary action of a list, on tinted glass (`LibraryPage`: optics
/// bezel 12, refraction 16).
fn play_all(s: &State, key: &str, list_key: &'static str) -> El {
    let t = &s.theme;
    glass_panel_with(
        mark::PLAY_ALL,
        24.0,
        Variant::Tinted,
        Optics::with(12.0, 16.0),
    )
    .key(key.to_owned())
    .role("button")
    .label("Phát tất cả")
    .focusable(true)
    .press_on_return()
    .cursor(Cursor::Pointer)
    .h(48.0)
    .press_scale(0.95)
    .press_motion(motion::snappy(), motion::snappy())
    .on_press(move |s: &mut State| s.play_from(list_key, 0))
    .child(
        row()
            .h_full()
            .px(24.0)
            .gap(8.0)
            .center_y()
            .hover_brightness(1.06)
            .child(icon(Icon::Play, 16.0, t.on_accent))
            .child(text("Phát tất cả").font(button_font()).color(t.on_accent)),
    )
}

/// A quiet pill (`rounded-full bg-wash px-5 py-3 font-semibold`), with an optional icon.
pub(super) fn wash_button(t: &Theme, key: &str, label: &str, lead: Option<Glyph>) -> El {
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(48.0)
        .px(20.0)
        .gap(8.0)
        .radius(24.0)
        .center_y()
        .fill(t.hover)
        .hover_fill(t.press)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy());
    if let Some(g) = lead {
        b = b.child(glyph(g, 16.0, t.text));
    }
    b.child(text(label.to_owned()).font(button_font()).color(t.text))
}

// ---------------------------------------------------------------- favourites

fn favorites(s: &State, avail: f32, width: f32) -> El {
    if s.library.synced().favorites.is_empty() {
        return empty_state(
            &s.theme,
            "favorites-empty",
            "Chưa có bài yêu thích",
            "Nhấn biểu tượng trái tim trên bất kỳ bài nào để lưu vào đây.",
            None,
        );
    }
    track_list_view(s, List::Favorites, avail, width, None)
}

// ---------------------------------------------------------------- the list views

/// `TrackListView`: the toolbar (play all, filter, sort, order, view), then the list as
/// covers, rows or a table. `playlist` is the playlist the list is, for its rows' menus.
pub(super) fn track_list_view(
    s: &State,
    list: List,
    avail: f32,
    width: f32,
    playlist: Option<&str>,
) -> El {
    let t = &s.theme;
    let shown = s.library.shown(list);
    let choice = s.library.choice(list);
    let body = if shown.is_empty() {
        text("Không có bài nào khớp bộ lọc.")
            .key(format!("{}-no-match", list.name()))
            .font(base())
            .color(t.text2)
            .pt(8.0)
    } else {
        match choice.view {
            ListView::Grid => grid(s, list, &shown, avail, width, playlist),
            ListView::List => rows(s, list, &shown, playlist),
            ListView::Detail => table(s, list, &shown, choice, width, playlist),
        }
    };
    col()
        .w_full()
        .gap(24.0)
        .child(toolbar(s, list, &shown, choice))
        .child(body)
}

fn toolbar(s: &State, list: List, shown: &[Saved], choice: ViewChoice) -> El {
    let t = &s.theme;
    let name = list.name();
    let mut bar = row()
        .key(format!("{name}-toolbar"))
        .w_full()
        .flex_wrap()
        .gaps(8.0, 8.0)
        .center_y();
    if !shown.is_empty() {
        bar = bar.child(play_all(s, &format!("{name}-play-all"), list.play_key()));
        // In a room, the whole list can go to its queue (`SendListToRoom`).
        if list == List::Favorites {
            bar = bar.children(super::rooms::send_list(
                s,
                "favorites-send-room",
                list.play_key(),
                "Yêu thích".to_owned(),
            ));
        }
    }
    if list == List::Favorites
        && let Some(button) = super::downloads::download_all(
            s,
            "favorites-download-all",
            &s.library.synced().favorites,
            super::downloads::Of::Favorites,
        )
    {
        bar = bar.child(button);
    }
    let filter = row()
        .key(format!("{name}-filter-box"))
        .h(40.0)
        .min_w(160.0)
        .max_w(320.0)
        .grow(1.0)
        .px(16.0)
        .gap(8.0)
        .radius(20.0)
        .center_y()
        .fill(t.hover)
        .child(icon(Icon::Search, 16.0, t.text3))
        .child(
            text_input(&s.library.page.filter, sm())
                .single_line()
                .key(format!("{name}-filter"))
                .label("Lọc danh sách")
                .placeholder("Lọc theo tên, nghệ sĩ", t.text3)
                .color(t.text)
                .grow(1.0)
                .shrink()
                .on_edit(|s: &mut State| &mut s.library.page.filter),
        );
    // `savedFilter`: pointless on the downloads list itself.
    let only_downloaded = (list != List::Downloads).then(|| {
        let on = s.library.page.only_downloaded;
        row()
            .key(format!("{name}-only-downloaded"))
            .role("button")
            .label("Đã tải về")
            .checked(on)
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .h(40.0)
            .px(16.0)
            .radius(20.0)
            .center()
            .fill(if on { t.text } else { t.hover })
            .hover_fill(if on { t.text } else { t.press })
            .on_press(|s: &mut State| {
                s.library.page.only_downloaded = !s.library.page.only_downloaded
            })
            .child(text("Đã tải về").font(font::medium()).color(if on {
                t.on_accent
            } else {
                t.text
            }))
    });
    let sort_key = format!("{name}-sort");
    let anchor = sort_key.clone();
    let sort = row()
        .key(sort_key)
        .role("button")
        .label(format!("Sắp xếp theo: {}", choice.sort.label()))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(40.0)
        .pl(16.0)
        .pr(12.0)
        .gap(8.0)
        .radius(20.0)
        .center_y()
        .fill(t.hover)
        .hover_fill(t.press)
        .on_press(move |_: &mut State, tx: &mut Tx| {
            // A `<select>` on the web; the native picker here.
            let menu =
                PopupMenu::picker(SortKey::ALL.map(|k| (k.id(), k.label())), choice.sort.id());
            tx.popup_menu(menu, &anchor, move |s: &mut State, picked, _| {
                if let Some(key) = picked.and_then(SortKey::from_id) {
                    s.library.choose(list, |c| {
                        c.sort = key;
                        c.direction = key.natural();
                    });
                }
            });
        })
        .child(text(choice.sort.label()).font(font::medium()).color(t.text))
        .child(glyph(Glyph::Chevron, 16.0, t.text2));
    let ascending = choice.direction == Direction::Asc;
    let direction = el()
        .key(format!("{name}-direction"))
        .role("button")
        .label(if ascending {
            "Đang xếp tăng dần; đổi sang giảm dần"
        } else {
            "Đang xếp giảm dần; đổi sang tăng dần"
        })
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .fill(t.hover)
        .hover_fill(t.press)
        .on_press(move |s: &mut State| {
            s.library
                .choose(list, |c| c.direction = c.direction.flipped())
        })
        .child(glyph(
            if ascending {
                Glyph::SortUp
            } else {
                Glyph::SortDown
            },
            16.0,
            t.text2,
        ));
    let mut views = row()
        .key(format!("{name}-views"))
        .role("group")
        .label("Kiểu hiển thị")
        .gap(2.0)
        .padding(4.0)
        .radius(20.0)
        .fill(t.hover);
    for (view, id, label, g) in [
        (ListView::Grid, "grid", "Lưới ảnh bìa", Glyph::Grid),
        (ListView::List, "list", "Danh sách", Glyph::Rows),
        (ListView::Detail, "detail", "Chi tiết", Glyph::Table),
    ] {
        let on = choice.view == view;
        views = views.child(
            el().key(format!("{name}-view-{id}"))
                .role("button")
                .label(label)
                .help(label)
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .size(32.0, 32.0)
                .radius(16.0)
                .center()
                .fill(if on { t.text } else { Color::TRANSPARENT })
                .on_press(move |s: &mut State| s.library.choose(list, |c| c.view = view))
                .child(glyph(g, 16.0, if on { t.on_accent } else { t.text2 })),
        );
    }
    bar = bar.child(el().grow(1.0)).child(filter);
    if let Some(button) = only_downloaded {
        bar = bar.child(button);
    }
    bar.child(sort).child(direction).child(views)
}

/// Which track plays now, if it is this one.
fn is_current(s: &State, id: &str) -> bool {
    s.playback.current().is_some_and(|c| c.id == id)
}

/// The web's moving bars while this one plays; a pause mark while it is paused on.
fn playing_mark(s: &State, size: f32) -> El {
    if s.playback.is_playing() {
        crate::ui::playing_bars(true, &s.theme)
    } else {
        icon(Icon::Pause, size, s.theme.accent)
    }
}

/// `track-grid` of `TrackRow`s: as many columns as fit at 25rem or more, 2rem apart.
fn rows(s: &State, list: List, shown: &[Saved], playlist: Option<&str>) -> El {
    let mut grid = el()
        .key(format!("{}-rows", list.name()))
        .w_full()
        .auto_fill_columns(400.0)
        .gaps(0.0, 32.0);
    for i in 0..shown.len() {
        grid = grid.child(track_row(s, list.play_key(), shown, i, playlist));
    }
    grid
}

/// `TrackRow` without a lead: tap to play the list from here, heart to favourite, menu for
/// the rest.
fn track_row(
    s: &State,
    play_key: &'static str,
    list: &[Saved],
    index: usize,
    playlist: Option<&str>,
) -> El {
    let t = &s.theme;
    let track = &list[index];
    let active = is_current(s, &track.id);
    let key = format!("{play_key}-{}", track.id);
    let as_played = track.to_track();
    crate::ui::rise_in(
        row()
            .key(key.clone())
            .w_full()
            .min_w(0.0)
            .gap(4.0)
            .radius(16.0)
            .center_y()
            .hover_fill(t.hover)
            .child(
                row()
                    .key(format!("{key}-play"))
                    .role("button")
                    .label(ui::track_label(s, &track.id, &track.title, &track.artist))
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .py(8.0)
                    .pl(12.0)
                    .gap(16.0)
                    .radius(16.0)
                    .center_y()
                    .on_press(move |s: &mut State| s.play_from(play_key, index))
                    .child(ui::cover(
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
                                    .font(title_font())
                                    .color(if active { t.accent } else { t.text })
                                    .truncate(),
                            )
                            .child(ui::artist_line(s, &track.id, &track.artist, sm(), t.text2)),
                    )
                    .child(text(duration(track)).font(sm_figures()).color(t.text3)),
            )
            .child(ui::favorite_button(s, &format!("{key}-heart"), &as_played))
            .child(ui::more_button(
                s,
                &format!("{key}-more"),
                &as_played,
                playlist,
            )),
        index,
    )
}

fn duration(track: &Saved) -> String {
    match track.duration {
        Some(d) if d > 0.0 => crate::api::format_time(d),
        _ => String::new(),
    }
}

/// The cover grid: two columns on a phone up to eight on a wide screen, as the web's.
fn grid(
    s: &State,
    list: List,
    shown: &[Saved],
    avail: f32,
    width: f32,
    playlist: Option<&str>,
) -> El {
    let cols = if width >= XXL {
        8.0
    } else if width >= XL {
        6.0
    } else if width >= LG {
        5.0
    } else {
        4.0
    };
    let (gap_x, gap_y) = (16.0, 24.0);
    let size = ((avail - gap_x * (cols - 1.0)) / cols).floor();
    let mut grid = el()
        .key(format!("{}-grid", list.name()))
        .w_full()
        .flex_wrap()
        .gaps(gap_y, gap_x);
    for i in 0..shown.len() {
        grid = grid.child(grid_tile(s, list.play_key(), shown, i, size, playlist));
    }
    grid
}

fn grid_tile(
    s: &State,
    play_key: &'static str,
    list: &[Saved],
    index: usize,
    size: f32,
    playlist: Option<&str>,
) -> El {
    let t = &s.theme;
    let track = &list[index];
    let active = is_current(s, &track.id);
    let key = format!("{play_key}-tile-{}", track.id);
    let menu_key = format!("{key}-more");
    let menu_open = s
        .library
        .menu
        .as_ref()
        .is_some_and(|m| m.anchor == menu_key);
    let mut title = row().w(size).gap(6.0).center_y();
    if active {
        title = title.child(playing_mark(s, 14.0));
    }
    title = title.child(
        text(track.title.clone())
            .font(font::medium())
            .color(if active { t.accent } else { t.text })
            .truncate(),
    );
    col()
        .key(key.clone())
        .w(size)
        .gap(2.0)
        .hover_group()
        .child(
            el().size(size, size)
                .mb(6.0)
                .child(
                    el().key(format!("{key}-play"))
                        .role("button")
                        .label(format!("Phát {}", track.title))
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .size(size, size)
                        .group_scale(1.03)
                        .on_press(move |s: &mut State| s.play_from(play_key, index))
                        .child(ui::cover(
                            s,
                            track.thumbnail.as_deref(),
                            size,
                            16.0,
                            Size::Tile,
                        )),
                )
                .child(
                    el().pin(None, Some(6.0), Some(6.0), None)
                        .radius(20.0)
                        .fill(Color { a: 0.7, ..t.bg })
                        .group_opacity(if menu_open { 1.0 } else { 0.0 }, 1.0)
                        .child(ui::more_button(s, &menu_key, &track.to_track(), playlist)),
                ),
        )
        .child(title)
        .child(ui::artist_line(s, &track.id, &track.artist, font::small(), t.text2).w(size))
}

/// The detailed table: number, title, artist, plays, last heard, length, actions. The artist
/// gets its own column from `lg` up, as on the web.
fn table(
    s: &State,
    list: List,
    shown: &[Saved],
    choice: ViewChoice,
    width: f32,
    playlist: Option<&str>,
) -> El {
    let t = &s.theme;
    let wide = width >= LG;
    let name = list.name();
    let header = |key: SortKey, label: &'static str, cell: El| -> El {
        let on = choice.sort == key;
        let mut button = row()
            .key(format!("{name}-head-{}", key.id()))
            .role("button")
            .label(label)
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .gap(4.0)
            .center_y()
            .hover_group()
            .on_press(move |s: &mut State| {
                s.library.choose(list, |c| {
                    c.direction = if c.sort == key {
                        c.direction.flipped()
                    } else {
                        key.natural()
                    };
                    c.sort = key;
                })
            })
            .child(
                text(label)
                    .font(TextStyle::new(12.0, 600.0).lh(16.0))
                    .color(t.text2)
                    .group_color(t.text),
            );
        if on {
            button = button
                .sorted(Some(choice.direction == Direction::Asc))
                .child(glyph(
                    if choice.direction == Direction::Asc {
                        Glyph::SortUp
                    } else {
                        Glyph::SortDown
                    },
                    14.0,
                    t.text2,
                ));
        }
        cell.py(8.0).pr(16.0).child(button)
    };
    let mut head = row()
        .key(format!("{name}-table-head"))
        .w_full()
        .center_y()
        .child(
            el().w(40.0).center().child(
                text("#")
                    .font(TextStyle::new(12.0, 600.0).lh(16.0))
                    .color(t.text3),
            ),
        )
        .child(header(
            SortKey::Title,
            "Tiêu đề",
            el().grow(1.0).shrink().min_w(0.0).pl(12.0),
        ));
    if wide {
        head = head.child(header(
            SortKey::Artist,
            "Nghệ sĩ",
            el().grow(1.0).shrink().min_w(0.0),
        ));
    }
    head = head
        .child(header(
            SortKey::Plays,
            "Lượt nghe",
            el().w(96.0).justify_end(),
        ))
        .child(header(SortKey::Recent, "Nghe gần nhất", el().w(144.0)))
        .child(header(SortKey::Length, "Thời lượng", el().w(96.0)))
        .child(el().w(96.0));
    let stats = s.library.stat_map();
    let mut body = col().key(format!("{name}-table")).w_full();
    for (index, track) in shown.iter().enumerate() {
        let active = is_current(s, &track.id);
        let play_key = list.play_key();
        let key = format!("{play_key}-detail-{}", track.id);
        let stat = stats.get(&track.id);
        let as_played = track.to_track();
        let lead = if active {
            playing_mark(s, 16.0)
        } else {
            text(format!("{}", index + 1))
                .font(sm_figures())
                .color(t.text3)
        };
        let mut names = col().grow(1.0).shrink().min_w(0.0).child(
            text(track.title.clone())
                .font(title_font())
                .color(if active { t.accent } else { t.text })
                .truncate(),
        );
        if !wide {
            names = names.child(ui::artist_line(
                s,
                &track.id,
                &track.artist,
                font::small(),
                t.text2,
            ));
        }
        let mut line = row()
            .key(key.clone())
            .w_full()
            .h(52.0)
            .radius(16.0)
            .center_y()
            .hover_fill(t.hover)
            .child(el().w(40.0).center().child(lead))
            .child(
                row()
                    .key(format!("{key}-play"))
                    .role("button")
                    .label(ui::track_label(s, &track.id, &track.title, &track.artist))
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .h_full()
                    .pl(12.0)
                    .pr(16.0)
                    .gap(12.0)
                    .center_y()
                    .on_press(move |s: &mut State| s.play_from(play_key, index))
                    .child(ui::cover(
                        s,
                        track.thumbnail.as_deref(),
                        40.0,
                        10.0,
                        Size::Thumb,
                    ))
                    .child(names),
            );
        if wide {
            line = line.child(
                el().grow(1.0).shrink().min_w(0.0).pr(16.0).child(
                    text(track.artist.clone())
                        .font(sm())
                        .color(t.text2)
                        .truncate(),
                ),
            );
        }
        line = line
            .child(
                el().w(96.0).pr(16.0).justify_end().child(
                    text(stat.map_or(0, |s| s.count).to_string())
                        .font(sm_figures())
                        .color(t.text2),
                ),
            )
            .child(
                el().w(144.0).pr(16.0).child(
                    text(stat.map_or_else(|| "—".to_owned(), |s| short_date(s.last_played_at)))
                        .font(sm_figures())
                        .color(t.text2),
                ),
            )
            .child(
                el().w(96.0)
                    .pr(8.0)
                    .justify_end()
                    .child(text(duration(track)).font(sm_figures()).color(t.text3)),
            )
            .child(
                row()
                    .w(96.0)
                    .pr(4.0)
                    .justify_end()
                    .child(ui::favorite_button(s, &format!("{key}-heart"), &as_played))
                    .child(ui::more_button(
                        s,
                        &format!("{key}-more"),
                        &as_played,
                        playlist,
                    )),
            );
        body = body.child(line);
    }
    col().w_full().child(head).child(body)
}

// ---------------------------------------------------------------- playlists

fn playlists(s: &State, avail: f32) -> El {
    let t = &s.theme;
    let typed = !s.library.page.new_name.text.trim().is_empty();
    let field = text_input(&s.library.page.new_name, base())
        .single_line()
        .align_y(Align::Center)
        .key("playlist-new-name")
        .label("Tên playlist mới")
        .placeholder("Tên playlist mới", t.text3)
        .max_len(80)
        .color(t.text)
        .grow(1.0)
        .shrink()
        .h(48.0)
        .px(20.0)
        .radius(24.0)
        .fill(t.hover)
        .on_edit(|s: &mut State| &mut s.library.page.new_name)
        .on_submit(|s: &mut State, tx: &mut Tx| create_playlist(s, tx));
    let mut create = row()
        .key("playlist-create")
        .role("button")
        .label("Tạo")
        .disabled(!typed)
        .h(48.0)
        .px(20.0)
        .gap(8.0)
        .radius(24.0)
        .center_y()
        .fill(t.text)
        .opacity(if typed { 1.0 } else { 0.4 })
        .child(glyph(Glyph::Plus, 16.0, t.on_accent))
        .child(text("Tạo").font(button_font()).color(t.on_accent));
    if typed {
        create = create
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .press_scale(0.96)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(|s: &mut State, tx: &mut Tx| create_playlist(s, tx));
    }
    // `lg:max-w-xl`: from the web's `lg` up the form stops growing and the import button follows it.
    let mut form = row()
        .key("playlist-form")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(8.0)
        .child(field)
        .child(create);
    if avail + 2.0 * PAGE_PAD >= LG {
        form = form.max_w(576.0);
    }
    let mut head = row().w_full().gap(8.0).center_y().child(form);
    if !s.importer.open {
        head = head.child(
            wash_button(t, "playlist-import", "Nhập playlist", Some(Glyph::Import))
                .on_press(|s: &mut State| crate::importing::open(s)),
        );
    }
    let all = &s.library.synced().playlists;
    let list = if all.is_empty() {
        empty_state(
            t,
            "playlists-empty",
            "Chưa có playlist",
            "Đặt tên ở trên để tạo, nhập từ YouTube hay Spotify, hoặc chọn “Thêm vào playlist” từ menu của một bài hát.",
            None,
        )
    } else {
        // `card-grid`: columns of at least 10.5rem, 1.25rem apart, 2rem between rows.
        let (min, gap) = (168.0, 20.0);
        let cols = ((avail + gap) / (min + gap)).floor().max(1.0);
        let w = ((avail - gap * (cols - 1.0)) / cols).floor();
        let mut cards = el()
            .key("playlist-cards")
            .w_full()
            .flex_wrap()
            .gaps(32.0, gap)
            .pt(8.0);
        for p in all {
            cards = cards.child(playlist_card(s, p, w));
        }
        cards
    };
    let mut out = col().w_full().gap(24.0).child(head);
    if s.importer.open {
        out = out.child(super::import::panel(s, avail));
    }
    out.child(list)
}

fn create_playlist(s: &mut State, tx: &mut Tx) {
    let name = s.library.page.new_name.text.clone();
    if let Some(id) = s.library.create_playlist(&name, None) {
        s.library.page.new_name = TextEdit::default();
        s.open_library_playlist(&id, tx);
    }
}

fn playlist_card(s: &State, p: &Playlist, w: f32) -> El {
    let t = &s.theme;
    let id = p.id.clone();
    col()
        .key(format!("playlist-card-{}", p.id))
        .role("link")
        .label(p.name.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w(w)
        .hover_group()
        .on_press(move |s: &mut State, tx: &mut Tx| s.open_library_playlist(&id, tx))
        .child(
            el().group_scale(1.03)
                .hover_motion(motion::snappy(), motion::snappy())
                .child(playlist_cover(s, p, w, Size::Tile)),
        )
        .child(
            text(p.name.clone())
                .w(w)
                .pt(8.0)
                .font(title_font())
                .color(t.text)
                .truncate(),
        )
        .child(
            text(format!("{} bài", p.tracks.len()))
                .font(sm())
                .color(t.text2),
        )
}

/// `PlaylistCover`: four covers in a square once there are four tracks, else the first cover,
/// else a quiet tile with a list icon.
fn playlist_cover(s: &State, p: &Playlist, size: f32, which: Size) -> El {
    let t = &s.theme;
    if p.tracks.len() >= 4 {
        let half = size / 2.0;
        let mut mosaic = el()
            .size(size, size)
            .radius(16.0)
            .clip_rounded(16.0)
            .flex_wrap();
        for track in &p.tracks[..4] {
            mosaic = mosaic.child(ui::cover(
                s,
                track.thumbnail.as_deref(),
                half,
                0.0,
                Size::Quarter,
            ));
        }
        return mosaic;
    }
    match p.tracks.first() {
        Some(first) => ui::cover(s, first.thumbnail.as_deref(), size, 16.0, which),
        None => el()
            .size(size, size)
            .radius(16.0)
            .center()
            .fill(t.hover)
            .child(glyph(Glyph::ListMusic, 40.0, t.text3)),
    }
}

/// `PlaylistPage`: what the playlist is on the left (on wide windows, staying put while the
/// tracks scroll), its tracks on the right.
fn playlist_page(s: &State, id: &str, width: f32) -> El {
    let t = &s.theme;
    let avail = (width - 2.0 * PAGE_PAD).max(320.0);
    let Some(p) = s.library.playlist(id) else {
        return col().w_full().child(empty_state(
            t,
            "playlist-missing",
            "Không tìm thấy playlist",
            "Playlist này có thể đã bị xóa.",
            Some(text_link(
                t,
                "playlist-missing-back",
                "Về Thư viện",
                |s, _| s.library.show_tab(Tab::Playlists),
            )),
        ));
    };
    let wide = width >= LG;
    let side_w = if width >= XXL { 384.0 } else { 288.0 };
    let name_size = if width >= XXL {
        48.0
    } else if wide {
        36.0
    } else {
        (width * 0.06).clamp(36.0, 72.0)
    };
    // Back to the playlists is the titlebar's back (`State::back` closes the playlist first).
    let eyebrow = text(format!("Playlist · {} bài", p.tracks.len()))
        .font(font::medium())
        .color(t.text2);
    let name = el().w_full().role("heading").level(1).child(
        text_input(&s.library.page.rename, {
            font::display_face(name_size, 800.0).lh(name_size * 1.05)
        })
        .single_line()
        .key("playlist-name")
        .label("Tên playlist")
        .max_len(80)
        .color(t.text)
        .w_full()
        .px(4.0)
        .radius(16.0)
        .hover_fill(t.hover)
        .focus_fill(t.hover)
        .on_edit(|s: &mut State| &mut s.library.page.rename)
        .on_submit(|s: &mut State, tx: &mut Tx| {
            s.library.commit_rename();
            tx.blur();
        })
        .on_focus_change(|s: &mut State, focused, _: &mut Tx| {
            if !focused {
                s.library.commit_rename();
            }
        }),
    );
    let mut actions = row().flex_wrap().gaps(12.0, 12.0).center_y();
    if !p.tracks.is_empty() {
        actions = actions.child(play_all(s, "playlist-play-all", "lib:playlist-all"));
        actions = actions.children(super::rooms::send_list(
            s,
            "playlist-send-room",
            "lib:playlist-all",
            p.name.clone(),
        ));
    }
    if let Some(button) = super::downloads::download_all(
        s,
        "playlist-download-all",
        &p.tracks,
        super::downloads::Of::Playlist(p.id.clone()),
    ) {
        actions = actions.child(button);
    }
    let (doomed, doomed_name) = (p.id.clone(), p.name.clone());
    actions = if s.library.page.confirming {
        actions.child(
            row()
                .key("playlist-confirm-delete")
                .role("group")
                .label("Xác nhận xóa playlist")
                .gap(8.0)
                .child(
                    el().key("playlist-delete-yes")
                        .role("button")
                        .label("Xóa hẳn")
                        .focusable(true)
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .h(48.0)
                        .px(20.0)
                        .radius(24.0)
                        .center()
                        .fill(t.danger)
                        .press_scale(0.96)
                        .press_motion(motion::snappy(), motion::snappy())
                        .on_press(move |s: &mut State| {
                            s.library.delete_playlist(&doomed);
                            s.library.show_tab(Tab::Playlists);
                            s.toast.show(format!("Đã xóa “{doomed_name}”"));
                        })
                        .child(text("Xóa hẳn").font(button_font()).color(t.on_accent)),
                )
                .child(
                    wash_button(t, "playlist-delete-no", "Giữ lại", None)
                        .on_press(|s: &mut State| s.library.page.confirming = false),
                ),
        )
    } else {
        actions.child(
            wash_button(t, "playlist-delete", "Xóa playlist", Some(Glyph::Trash))
                .on_press(|s: &mut State| s.library.page.confirming = true),
        )
    };
    let main_w = if wide { avail - side_w - 48.0 } else { avail };
    let tracks = if p.tracks.is_empty() {
        // `mt-10` on the web, where the list's toolbar would have sat.
        col().w_full().pt(24.0).child(empty_state(
            t,
            "playlist-empty",
            "Playlist còn trống",
            "Mở menu của một bài hát và chọn “Thêm vào playlist”.",
            Some(text_link(t, "playlist-find", "Tìm bài hát", |s, tx| {
                s.go(Route::Search, tx)
            })),
        ))
    } else {
        track_list_view(s, List::Playlist, main_w, width, Some(&p.id))
    };
    let mut side = col().gap(4.0);
    if wide {
        side = side
            .w(side_w)
            .sticky_top(96.0)
            .child(
                el().mb(20.0)
                    .child(playlist_cover(s, p, side_w, Size::Cover)),
            );
    } else {
        side = side.w_full();
    }
    side = side
        .child(eyebrow)
        .child(name)
        .child(el().h(20.0))
        .child(actions);
    if wide {
        row()
            .key("playlist-page")
            .w_full()
            .gap(48.0)
            .items_start()
            .child(side)
            .child(col().grow(1.0).shrink().min_w(0.0).child(tracks))
    } else {
        col()
            .key("playlist-page")
            .w_full()
            .gap(24.0)
            .child(side)
            .child(tracks)
    }
}

// ---------------------------------------------------------------- history

fn history(s: &State) -> El {
    let t = &s.theme;
    let entries = &s.library.synced().history;
    if entries.is_empty() {
        return empty_state(
            t,
            "history-empty",
            "Chưa có lịch sử nghe",
            "Những bài bạn phát sẽ xuất hiện ở đây.",
            None,
        );
    }
    let clear = row()
        .key("history-clear")
        .role("button")
        .label("Xóa lịch sử")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(36.0)
        .px(16.0)
        .gap(8.0)
        .radius(18.0)
        .center_y()
        .fill(t.hover)
        .hover_fill(t.press)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(|s: &mut State| {
            s.library.clear_history();
            s.toast.show("Đã xóa lịch sử nghe");
        })
        .child(glyph(Glyph::Trash, 16.0, t.text))
        .child(text("Xóa lịch sử").font(font::strong()).color(t.text));
    let tracks: Vec<Saved> = entries.iter().map(|e| e.track.clone()).collect();
    let mut out = col().w_full().gap(32.0).child(row().child(clear));
    // Consecutive plays, grouped by the day they were heard.
    let mut i = 0;
    while i < entries.len() {
        let label = day_label(entries[i].played_at);
        let mut group = el().w_full().auto_fill_columns(400.0).gaps(0.0, 32.0);
        let start = i;
        while i < entries.len() && day_label(entries[i].played_at) == label {
            group = group.child(track_row(s, "lib:history", &tracks, i, None));
            i += 1;
        }
        out = out.child(
            col()
                .key(format!("history-day-{start}"))
                .w_full()
                .gap(8.0)
                .child(
                    text(label)
                        .font(font::strong())
                        .color(t.text2)
                        .role("heading")
                        .level(2),
                )
                .child(group),
        );
    }
    out
}

const WEEKDAYS: [&str; 7] = [
    "Chủ Nhật",
    "Thứ Hai",
    "Thứ Ba",
    "Thứ Tư",
    "Thứ Năm",
    "Thứ Sáu",
    "Thứ Bảy",
];

/// "Thứ Năm, 10 tháng 12", as `Intl.DateTimeFormat('vi-VN', { weekday: 'long', day:
/// 'numeric', month: 'long' })` writes it, on this computer's clock.
fn day_label(ms: f64) -> String {
    let at = rune::time::LocalTime::at(ms as i64);
    day_label_at(ms, at.offset)
}

fn day_label_at(ms: f64, offset: i32) -> String {
    let at = rune::time::LocalTime::at_offset(ms as i64, offset);
    let days = ((ms as i64).div_euclid(1000) + i64::from(offset)).div_euclid(86_400);
    // 1 January 1970 was a Thursday.
    let weekday = WEEKDAYS[(days + 4).rem_euclid(7) as usize];
    format!("{weekday}, {} tháng {}", at.day, at.month)
}

/// "05/01/2026": the detailed view's last-heard date.
fn short_date(ms: f64) -> String {
    let at = rune::time::LocalTime::at(ms as i64);
    format!("{:02}/{:02}/{}", at.day, at.month, at.year)
}

// ---------------------------------------------------------------- the track menu

/// The open track menu, hung under its button: a glass panel (`Popover`, `variant="panel"`,
/// `rounded-3xl p-2 w-64`) at the window's root so nothing clips it.
pub fn track_menu(s: &State) -> Option<El> {
    let m = s.library.menu.as_ref()?;
    let t = &s.theme;
    let track = m.track.clone();
    let mut items = col().w_full();
    if m.picking {
        items = items.child(
            menu_item(t, "track-menu-back", Glyph::Back, "Quay lại", false).on_press(
                |s: &mut State| {
                    if let Some(m) = s.library.menu.as_mut() {
                        m.picking = false;
                    }
                },
            ),
        );
        let mut lists = col()
            .key("track-menu-playlists")
            .w_full()
            .max_h(208.0)
            .min_h(0.0)
            .shrink()
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            });
        for p in &s.library.synced().playlists {
            let (id, name, track) = (p.id.clone(), p.name.clone(), track.clone());
            lists = lists.child(
                menu_item(
                    t,
                    &format!("track-menu-add-{}", p.id),
                    Glyph::ListPlus,
                    &p.name,
                    false,
                )
                .on_press(move |s: &mut State| {
                    s.library.add_to_playlist(&id, &track);
                    s.library.menu = None;
                    s.toast.show(format!("Đã thêm vào “{name}”"));
                }),
            );
        }
        let typed = !m.name.text.trim().is_empty();
        let name = text_input(&m.name, sm())
            .single_line()
            .align_y(Align::Center)
            .key("track-menu-new-name")
            .label("Tên playlist mới")
            .placeholder("Playlist mới", t.text3)
            .max_len(80)
            .autofocus()
            .color(t.text)
            .grow(1.0)
            .shrink()
            .h(40.0)
            .px(16.0)
            .radius(20.0)
            .fill(t.hover)
            .on_edit_opt(|s: &mut State| s.library.menu.as_mut().map(|m| &mut m.name))
            .on_submit(|s: &mut State, _: &mut Tx| create_with_track(s));
        let mut make = el()
            .key("track-menu-create")
            .role("button")
            .label("Tạo playlist")
            .disabled(!typed)
            .size(40.0, 40.0)
            .radius(20.0)
            .center()
            .fill(t.text)
            .opacity(if typed { 1.0 } else { 0.4 })
            .child(glyph(Glyph::Plus, 16.0, t.on_accent));
        if typed {
            make = make
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut State| create_with_track(s));
        }
        items = items.child(lists).child(
            row()
                .w_full()
                .padding(4.0)
                .pt(8.0)
                .gap(8.0)
                .center_y()
                .child(name)
                .child(make),
        );
    } else {
        let favorite = s.library.is_favorite(&track.id);
        let faved = track.clone();
        let (next, last) = (track.to_track(), track.to_track());
        // In a room: send it there (or suggest it); while following one, the listener's own queue
        // is not what plays next, so its entries are not offered.
        items = items.children(super::rooms::track_menu_item(s, &track.to_track()));
        if s.playback.sharing() != crate::player::Sharing::Following {
            items = items
                .child(
                    menu_item(
                        t,
                        "track-menu-next",
                        Glyph::ListStart,
                        "Phát tiếp theo",
                        false,
                    )
                    .on_press(move |s: &mut State| {
                        let api = s.api.clone();
                        s.playback.play_next(&api, next.clone());
                        s.library.menu = None;
                        s.toast.show("Sẽ phát tiếp theo");
                    }),
                )
                .child(
                    menu_item(
                        t,
                        "track-menu-queue",
                        Glyph::ListEnd,
                        "Thêm vào hàng chờ",
                        false,
                    )
                    .on_press(move |s: &mut State| {
                        let api = s.api.clone();
                        s.playback.enqueue(&api, last.clone());
                        s.library.menu = None;
                        s.toast.show("Đã thêm vào hàng chờ");
                    }),
                );
        }
        items = items
            .child(
                menu_item(
                    t,
                    "track-menu-favorite",
                    if favorite {
                        Glyph::HeartOff
                    } else {
                        Glyph::Heart
                    },
                    if favorite {
                        "Bỏ yêu thích"
                    } else {
                        "Yêu thích"
                    },
                    false,
                )
                .on_press(move |s: &mut State| {
                    s.library.toggle_favorite(&faved);
                    s.library.menu = None;
                    s.toast.show(if favorite {
                        "Đã bỏ khỏi Yêu thích"
                    } else {
                        "Đã thêm vào Yêu thích"
                    });
                }),
            )
            .child(
                menu_item(
                    t,
                    "track-menu-add",
                    Glyph::ListPlus,
                    "Thêm vào playlist…",
                    false,
                )
                .on_press(|s: &mut State| {
                    if let Some(m) = s.library.menu.as_mut() {
                        m.picking = true;
                    }
                }),
            );
        items = items.child(super::downloads::menu_entry(s, t, &track));
        let artist = crate::catalog::lead_artist(&track.artist);
        if !artist.is_empty() {
            let label = format!("Đến nghệ sĩ {artist}");
            items = items.child(
                menu_item(t, "track-menu-artist", Glyph::UserRound, &label, false).on_press(
                    move |s: &mut State| {
                        s.library.menu = None;
                        crate::now_playing::close(s);
                        s.open_artist_named(artist.clone());
                    },
                ),
            );
        }
        if let Some(pid) = m.playlist.clone() {
            let id = track.id.clone();
            items = items.child(
                menu_item(
                    t,
                    "track-menu-remove",
                    Glyph::Trash,
                    "Xóa khỏi playlist này",
                    true,
                )
                .on_press(move |s: &mut State| {
                    s.library.remove_from_playlist(&pid, &id);
                    s.library.menu = None;
                    s.toast.show("Đã xóa khỏi playlist");
                }),
            );
        }
    }
    Some(
        glass_panel(mark::TRACK_MENU, 24.0, Variant::Panel)
            .key("track-menu")
            .role(if m.picking { "dialog" } else { "menu" })
            .label(format!("Tùy chọn cho {}", m.track.title))
            .w(256.0)
            .anchored_fit(m.anchor.clone(), Side::Bottom, Align::End, 8.0)
            .modal(true, |s: &mut State| s.library.menu = None)
            .transition(rune::Transition::opacity())
            .child(col().w_full().min_h(0.0).padding(8.0).child(items)),
    )
}

/// A new playlist from the menu's field, with the menu's track in it.
fn create_with_track(s: &mut State) {
    let Some(m) = s.library.menu.as_ref() else {
        return;
    };
    let (name, track) = (m.name.text.clone(), m.track.clone());
    if s.library.create_playlist(&name, Some(&track)).is_some() {
        s.library.menu = None;
        s.toast
            .show(format!("Đã tạo playlist và thêm “{}”", track.title));
    }
}

/// `MenuItem`: `min-h-11 rounded-2xl px-3 gap-3 text-sm font-medium`, an icon in a 20 pt slot.
pub(super) fn menu_item(t: &Theme, key: &str, which: Glyph, label: &str, danger: bool) -> El {
    row()
        .key(key.to_owned())
        .role("menuitem")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .gap(12.0)
        .radius(16.0)
        .center_y()
        .hover_fill(t.press)
        .child(
            el().size(20.0, 20.0)
                .center()
                .child(glyph(which, 16.0, t.text2)),
        )
        .child(
            text(label.to_owned())
                .font(font::medium())
                .color(if danger { t.danger } else { t.text })
                .truncate(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_read_as_the_web_writes_them() {
        // 10 December 2026, 09:00 in Hà Nội (UTC+7): a Thursday.
        let ms = 1_796_868_000_000.0;
        assert_eq!(day_label_at(ms, 7 * 3600), "Thứ Năm, 10 tháng 12");
        // The same instant is still Wednesday the 9th west of Greenwich.
        assert_eq!(day_label_at(ms, -5 * 3600), "Thứ Tư, 9 tháng 12");
        assert_eq!(
            day_label_at(ms + 3.0 * 86_400_000.0, 7 * 3600),
            "Chủ Nhật, 13 tháng 12"
        );
    }
}
