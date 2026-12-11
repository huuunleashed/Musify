//! Xếp hạng (`apps/web/src/features/charts/ChartsPage.tsx` and
//! `ChartsByCountry.tsx`): the regional chart with its leader and ranked rows,
//! then YouTube Music's charts by country. The web's favourite button on the
//! leader needs the library, which is not ported yet, so it is left out.

use rune::{Color, Cursor, El, LocalTime, col, el, row, text, text_input};

use super::glass_panel_with;
use crate::api::GenreChip;
use crate::app::{Load, State};
use crate::art::Size;
use crate::browse;
use crate::glass::{Optics, Variant, mark};
use crate::theme::font;
use crate::ui::{
    Icon, artist_chip, collection_card, cover, icon, icon_button, shelf, track_card, track_row,
};

const SIZES: [(usize, &str); 3] = [(30, "Top 30"), (50, "Top 50"), (100, "Top 100")];

pub fn charts(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let (eyebrow, title) = match s.browse.chart.ready() {
        Some(chart) => {
            let updated = if chart.updated_at > 0.0 {
                format!(" · cập nhật {}", format_updated(chart.updated_at))
            } else {
                String::new()
            };
            (
                format!("Bảng xếp hạng{updated}"),
                if chart.meta.title.is_empty() {
                    "Top 100".to_owned()
                } else {
                    chart.meta.title.clone()
                },
            )
        }
        None => ("Bảng xếp hạng".to_owned(), "Top 100".to_owned()),
    };
    let mut page = col()
        .key("charts-page")
        .w_full()
        .gap(28.0)
        .child(
            col()
                .gap(4.0)
                .child(
                    text(eyebrow)
                        .font(font::body())
                        .color(t.text2)
                        .role("status"),
                )
                .child(
                    text(title)
                        .font(font::page_title(window_w))
                        .color(t.text)
                        .role("heading")
                        .level(1)
                        .wrap(),
                ),
        )
        .child(region_switch(s));
    page = page.child(main_chart(s, window_w));
    page = page.child(by_country(s, window_w));
    page
}

fn format_updated(epoch_ms: f64) -> String {
    let at = LocalTime::at(epoch_ms as i64);
    format!("{}/{}, {:02}:{:02}", at.day, at.month, at.hour, at.minute)
}

fn region_switch(s: &State) -> El {
    let t = &s.theme;
    let mut buttons = row().gap(2.0).center_y();
    for (id, label) in browse::CHART_REGIONS {
        let active = s.browse.chart_region == *id;
        let region = *id;
        buttons = buttons.child(
            el().key(format!("region-{id}"))
                .role("button")
                .label(label.to_owned())
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(40.0)
                .px(16.0)
                .radius(20.0)
                .center()
                .fill(if active { t.text } else { Color::TRANSPARENT })
                .hover_fill(if active { t.text } else { t.hover })
                .press_scale(0.95)
                .on_press(move |s: &mut State| {
                    let api = s.api.clone();
                    s.browse.set_chart_region(&api, region);
                })
                .child(
                    text(label.to_owned())
                        .font(font::medium())
                        .color(if active { t.on_accent } else { t.text2 }),
                ),
        );
    }
    // Shrink-wrapped in a row, as the web's inline-flex capsule is.
    row().child(
        glass_panel_with(
            mark::REGION_SWITCH,
            26.0,
            Variant::Regular,
            Optics::with(12.0, 18.0),
        )
        .key("charts-regions")
        .role("navigation")
        .label("Khu vực")
        .h(52.0)
        .child(row().h_full().padding(5.0).center_y().child(buttons)),
    )
}

fn main_chart(s: &State, window_w: f32) -> El {
    match &s.browse.chart {
        Load::Ready(chart) => {
            let limit = s.browse.chart_limit;
            let tracks: Vec<crate::api::Track> =
                chart.results.iter().take(limit).cloned().collect();
            if tracks.is_empty() {
                return el().key("charts-empty");
            }
            let filter = s.browse.chart_filter.text.trim().to_owned();
            let filtering = !filter.is_empty();
            let mut out = col().key("charts-main").w_full().gap(10.0);
            if !filtering {
                out = out.child(lead_track(s, &tracks[0], window_w));
            }
            out = out.child(controls(s));
            // Rows, with their place in the sliced chart.
            let mut rows: Vec<(usize, usize)> = Vec::new();
            for (i, track) in tracks.iter().enumerate() {
                if filtering {
                    if browse::matches_text(&format!("{} {}", track.title, track.artist), &filter) {
                        rows.push((
                            i,
                            track
                                .rank
                                .filter(|r| *r > 0)
                                .map(|r| r as usize)
                                .unwrap_or(i + 1),
                        ));
                    }
                } else if i >= 1 {
                    rows.push((
                        i,
                        track
                            .rank
                            .filter(|r| *r > 0)
                            .map(|r| r as usize)
                            .unwrap_or(i + 1),
                    ));
                }
            }
            if rows.is_empty() {
                if filtering {
                    out = out.child(
                        text(format!("Không có bài nào khớp “{filter}”."))
                            .font(font::body())
                            .color(t_color(s))
                            .key("charts-filter-empty"),
                    );
                }
            } else {
                out = out.child(ranked_rows(s, "charts", &tracks, &rows, window_w));
            }
            out
        }
        Load::Failed(msg) => super::home::error_notice(
            s,
            "charts-error",
            "Không tải được bảng xếp hạng.",
            msg,
            |s: &mut State| {
                let api = s.api.clone();
                s.browse.load_chart(&api);
            },
        ),
        Load::Idle | Load::Loading => {
            let t = &s.theme;
            let mut rows = col().key("charts-skeleton").w_full().gap(8.0);
            for i in 0..8 {
                rows = rows.child(
                    el().key(format!("charts-skeleton-{i}"))
                        .w_full()
                        .h(64.0)
                        .radius(16.0)
                        .fill(t.hover),
                );
            }
            crate::ui::pulse(rows.a11y_hidden())
        }
    }
}

fn t_color(s: &State) -> Color {
    s.theme.text2
}

fn lead_track(s: &State, track: &crate::api::Track, window_w: f32) -> El {
    let t = &s.theme;
    let avail = (window_w - 80.0).max(320.0);
    let art = (avail * 0.32).clamp(196.0, 288.0);
    // The view's one primary action: accent-tinted glass, as on the web.
    let play = glass_panel_with(
        mark::CHARTS_PLAY,
        24.0,
        Variant::Tinted,
        Optics::with(12.0, 16.0),
    )
    .key("charts-play-lead")
    .role("button")
    .label("Phát từ đầu bảng")
    .focusable(true)
    .press_on_return()
    .cursor(Cursor::Pointer)
    .h(48.0)
    .press_scale(0.95)
    .on_press(|s: &mut State| s.play_from("charts", 0))
    .child(
        row()
            .h_full()
            .px(24.0)
            .gap(8.0)
            .center_y()
            .child(icon(Icon::Play, 16.0, t.on_accent))
            .child(
                text("Phát từ đầu bảng")
                    .font(font::strong())
                    .color(t.on_accent),
            ),
    );
    let shuffle = row()
        .key("charts-shuffle-lead")
        .role("button")
        .label("Trộn bài")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(48.0)
        .px(20.0)
        .gap(8.0)
        .center_y()
        .radius(24.0)
        .center()
        .fill(t.hover)
        .press_scale(0.95)
        .on_press(|s: &mut State| {
            let Some(tracks) = crate::browse::list_for(s, "charts") else {
                return;
            };
            let shuffled = browse::shuffle_upcoming(&tracks, browse::now_ms() as u64);
            s.play_tracks(shuffled, 0);
        })
        .child(icon(Icon::Shuffle, 16.0, t.text))
        .child(text("Trộn bài").font(font::strong()).color(t.text));
    row()
        .key("charts-lead")
        .role("region")
        .label("Dẫn đầu bảng xếp hạng")
        .w_full()
        .gap(40.0)
        .center_y()
        .child(
            cover(s, track.thumbnail.as_deref(), art, 24.0, Size::Cover)
                .shadow(10.0, 30.0, t.shadow),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(10.0)
                .child(
                    text("1")
                        .font(font::display_face(72.0, 800.0).lh(72.0))
                        .color(t.accent)
                        .role("heading")
                        .level(2),
                )
                .child(
                    text(track.title.clone())
                        .font(font::display_face(48.0, 700.0).lh(50.4))
                        .color(t.text)
                        .role("heading")
                        .level(2)
                        .wrap(),
                )
                .child(
                    text(track.artist.clone())
                        .font(rune::TextStyle::new(18.0, 400.0))
                        .color(t.text2)
                        .truncate(),
                )
                .child(row().gap(12.0).pt(8.0).child(play).child(shuffle)),
        )
}

fn controls(s: &State) -> El {
    let t = &s.theme;
    let mut sizes = row().gap(4.0).center_y();
    for (limit, label) in SIZES {
        let active = s.browse.chart_limit == limit;
        sizes = sizes.child(
            el().key(format!("chart-size-{limit}"))
                .role("button")
                .label(label.to_owned())
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(14.0)
                .radius(18.0)
                .center()
                .fill(if active { t.text } else { Color::TRANSPARENT })
                .hover_fill(if active { t.text } else { t.press })
                .on_press(move |s: &mut State| s.browse.chart_limit = limit)
                .child(
                    text(label.to_owned())
                        .font(font::medium())
                        .color(if active { t.on_accent } else { t.text2 }),
                ),
        );
    }
    let segmented = el()
        .key("charts-sizes")
        .role("group")
        .label("Số bài hiển thị")
        .radius(22.0)
        .fill(t.hover)
        .padding(4.0)
        .child(sizes);
    let field = text_input(&s.browse.chart_filter, font::body())
        .key("charts-filter")
        .label("Lọc bài hát trong bảng xếp hạng")
        .placeholder("Lọc trong bảng", t.text3)
        .color(t.text)
        .grow(1.0)
        .shrink()
        .on_edit(|s: &mut State| &mut s.browse.chart_filter);
    let filter = row()
        .key("charts-filter-wrap")
        .grow(1.0)
        .shrink()
        .h(44.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .radius(22.0)
        .fill(t.hover)
        .child(icon(Icon::Search, 16.0, t.text3))
        .child(field);
    row()
        .key("charts-controls")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(segmented)
        .child(filter)
        .child(
            icon_button(
                "charts-refresh",
                "Tải lại bảng xếp hạng",
                Icon::Retry,
                40.0,
                t,
            )
            .on_press(|s: &mut State| {
                let api = s.api.clone();
                s.browse.load_chart(&api);
            }),
        )
}

/// Ranked rows in one column, two where the window is wide (the web's track grid).
fn ranked_rows(
    s: &State,
    list_key: &str,
    list: &[crate::api::Track],
    rows: &[(usize, usize)],
    window_w: f32,
) -> El {
    let avail = (window_w - 80.0).max(320.0);
    let cols = if avail >= 900.0 { 2.0 } else { 1.0 };
    let col_w = ((avail - 24.0 * (cols - 1.0)) / cols).floor();
    let mut grid = el()
        .key(format!("{list_key}-rows"))
        .w_full()
        .flex_wrap()
        .gap(24.0);
    for &(index, number) in rows {
        grid = grid.child(
            el().w(col_w)
                .child(track_row(s, list_key, list, index, Some(number))),
        );
    }
    grid
}

fn by_country(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let country_label = browse::country_name(&s.browse.country);
    let toggle = row()
        .key("charts-country")
        .role("button")
        .label(format!("Quốc gia: {country_label}"))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(44.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .radius(22.0)
        .center()
        .fill(t.hover)
        .hover_fill(t.press)
        .press_scale(0.97)
        .on_press(|s: &mut State| s.browse.country_open = !s.browse.country_open)
        .child(
            text(country_label.clone())
                .font(font::strong())
                .color(t.text),
        )
        .child(icon(Icon::ChevronDown, 16.0, t.text2));
    let mut out = col().key("charts-by-country").w_full().gap(24.0).child(
        row()
            .w_full()
            .gap(16.0)
            .justify_between()
            .items_end()
            .child(
                col()
                    .gap(4.0)
                    .child(text("YouTube Music").font(font::body()).color(t.text2))
                    .child(
                        text("Theo quốc gia")
                            .font(font::display_face(36.0, 700.0))
                            .color(t.text)
                            .role("heading")
                            .level(2),
                    ),
            )
            .child(toggle),
    );
    if s.browse.country_open {
        out = out.child(country_picker(s));
    }
    match &s.browse.overview {
        Load::Ready(data) => {
            let card_w = crate::ui::card_width(window_w);
            if !data.trending.is_empty() {
                let top: Vec<_> = data.trending.iter().take(20).cloned().collect();
                let mut strip = row().gap(16.0);
                for (i, _) in top.iter().enumerate() {
                    strip = strip.child(track_card(s, "overview-trending", &top, i, card_w));
                }
                out = out.child(shelf(
                    s,
                    "overview-trending-shelf",
                    "Đang lên",
                    Some(&format!(
                        "Những bài tăng nhanh nhất ở {}",
                        browse::country_name(&data.country)
                    )),
                    None,
                    strip,
                ));
            }
            if !data.artists.is_empty() {
                let w = if window_w >= 1280.0 { 160.0 } else { 128.0 };
                let mut strip = row().gap(16.0);
                for artist in data.artists.iter().take(20) {
                    strip = strip.child(artist_chip(s, artist, w));
                }
                out = out.child(
                    col()
                        .key("overview-artists")
                        .w_full()
                        .gap(8.0)
                        .child(
                            text("Nghệ sĩ hàng đầu")
                                .font(font::display())
                                .color(t.text)
                                .role("heading")
                                .level(3),
                        )
                        .child(
                            strip
                                .key("overview-artists-strip")
                                .w_full()
                                .scroll_x()
                                .py(6.0),
                        ),
                );
            }
            if !data.top.is_empty() {
                let top: Vec<_> = data.top.iter().take(20).cloned().collect();
                let rows: Vec<(usize, usize)> =
                    top.iter().enumerate().map(|(i, _)| (i, i + 1)).collect();
                out = out.child(
                    col()
                        .key("overview-top-section")
                        .w_full()
                        .gap(10.0)
                        .child(
                            text("Top bài hát")
                                .font(font::display())
                                .color(t.text)
                                .role("heading")
                                .level(3),
                        )
                        .child(ranked_rows(s, "overview-top", &top, &rows, window_w)),
                );
            }
            if !data.playlists.is_empty() {
                let mut strip = row().gap(16.0);
                for playlist in &data.playlists {
                    strip = strip.child(collection_card(
                        s,
                        playlist,
                        card_w,
                        format!("collection-{}-{}", playlist.kind.path(), playlist.id),
                    ));
                }
                out = out.child(shelf(
                    s,
                    "overview-playlists",
                    "Bảng xếp hạng theo thể loại",
                    None,
                    None,
                    strip,
                ));
            }
        }
        Load::Failed(msg) => {
            out = out.child(super::home::error_notice(
                s,
                "overview-error",
                "Không tải được bảng xếp hạng của YouTube Music.",
                msg,
                |s: &mut State| {
                    let api = s.api.clone();
                    s.browse.load_overview(&api);
                },
            ));
        }
        Load::Idle | Load::Loading => {
            out = out.child(
                el().key("charts-overview-loading")
                    .w_full()
                    .h(224.0)
                    .radius(24.0)
                    .fill(t.hover)
                    .a11y_hidden(),
            );
        }
    }
    out = out.child(genre_explore(s, window_w));
    out
}

fn country_picker(s: &State) -> El {
    let t = &s.theme;
    let codes: Vec<String> = match s.browse.overview.ready() {
        Some(data) if !data.countries.is_empty() => browse::sorted_countries(&data.countries),
        _ => vec![s.browse.country.clone()],
    };
    let mut chips = el()
        .key("charts-country-list")
        .w_full()
        .flex_wrap()
        .gap(8.0);
    for code in &codes {
        let active = *code == s.browse.country;
        let code_owned = code.clone();
        chips = chips.child(
            el().key(format!("country-{code}"))
                .role("button")
                .label(browse::country_name(code))
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(14.0)
                .radius(18.0)
                .center()
                .fill(if active { t.text } else { t.press })
                .hover_brightness(1.1)
                .on_press(move |s: &mut State| {
                    let api = s.api.clone();
                    s.browse.set_country(&api, &code_owned);
                })
                .child(
                    text(browse::country_name(code))
                        .font(font::medium())
                        .color(if active { t.on_accent } else { t.text }),
                ),
        );
    }
    col()
        .key("charts-country-picker")
        .w_full()
        .radius(20.0)
        .fill(t.hover)
        .padding(16.0)
        .child(chips)
}

fn genre_explore(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let mut out = col().key("charts-genres").w_full().gap(16.0).child(
        text("Khám phá theo thể loại")
            .font(font::display())
            .color(t.text)
            .role("heading")
            .level(2),
    );
    match &s.browse.genres {
        Load::Ready(genres) => {
            let moods: Vec<&GenreChip> = genres.moods.iter().collect();
            if let Some(tiles) =
                super::home::genre_tiles(s, "Tâm trạng", &moods, window_w, mark::GENRE_TILE + 100)
            {
                out = out.child(tiles);
            }
            let genre_list: Vec<&GenreChip> = genres.genres.iter().collect();
            if let Some(tiles) = super::home::genre_tiles(
                s,
                "Thể loại",
                &genre_list,
                window_w,
                mark::GENRE_TILE + 200,
            ) {
                out = out.child(tiles);
            }
        }
        Load::Loading | Load::Idle => {
            out = out.child(super::home::genre_skeleton(s, window_w));
        }
        Load::Failed(_) => {}
    }
    out
}
