//! Trang chủ (`apps/web/src/features/home/HomePage.tsx` and `HomeExtras.tsx`):
//! greeting, the week strip, then the shelves in the web's order. Sections that
//! need the listener's library read `browse::taste`, which is empty until the
//! library port lands, so they stay hidden exactly as the web hides them with
//! no history.

use rune::{Color, Cursor, El, LocalTime, col, el, row, text};

use super::{glass_panel, glass_panel_with};
use crate::api::GenreChip;
use crate::app::{Load, Route, State};
use crate::browse::{self, MixCard, Taste};
use crate::glass::{Optics, Variant, mark};
use crate::theme::{font, motion};
use crate::ui::{Icon, collection_card, icon, mosaic, shelf, text_button, track_card};

/// The web's card widths by window size.
fn card_w(window_w: f32) -> f32 {
    crate::ui::card_width(window_w)
}

pub fn home(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let opened = s.browse.opened_at_ms;
    let local = LocalTime::at(opened);
    let taste = browse::taste(s);
    let seed = taste.recent.first().cloned();
    let hello = browse::greeting(local.hour);
    let title = if let Some(user) = &s.account.user {
        let last = user
            .display_name()
            .split_whitespace()
            .last()
            .unwrap_or_default()
            .to_owned();
        format!("{hello}, {last}")
    } else if seed.is_some() {
        hello.to_owned()
    } else {
        "Đang thịnh hành".to_owned()
    };
    let mut head = col().w_full().gap(4.0);
    if seed.is_some() {
        head = head.child(
            text("Nghe tiếp")
                .font(font::body())
                .color(t.text2)
                .role("status"),
        );
    }
    head = head.child(
        text(title)
            .font(font::display())
            .color(t.text)
            .role("heading")
            .level(1)
            .wrap(),
    );

    let mut page = col().key("home-page").w_full().gap(40.0).child(head);
    if let Some(week) = week_summary(s, &taste, window_w) {
        page = page.child(week);
    }
    if !taste.recent.is_empty() {
        let recent: Vec<_> = taste.recent.iter().take(12).cloned().collect();
        page = page.child(track_shelf(
            s,
            window_w,
            "home-recent",
            "Vừa nghe",
            None,
            None,
            "recent",
            &recent,
        ));
    }
    if let Some(period) = browse::conclude_season(local) {
        let tracks = browse::conclude_tracks(&taste.plays, period, 12);
        if tracks.len() >= 3 {
            page = page.child(track_shelf(
                s,
                window_w,
                "home-conclude",
                &format!("{} của bạn", period.label()),
                Some("Những bài bạn nghe nhiều nhất"),
                None,
                "conclude",
                &tracks,
            ));
        }
    }
    let seed_tracks: Vec<_> = taste
        .recent
        .iter()
        .filter(|track| taste.seeds.contains(&track.id))
        .cloned()
        .collect();
    let mixes = browse::mix_cards(&taste.favorites, &taste.stats, &seed_tracks, opened);
    if !mixes.is_empty() {
        page = page.child(mix_shelf(s, window_w, &mixes));
    }
    if taste.present() {
        match &s.browse.personal {
            Load::Ready(r) if !r.results.is_empty() => {
                page = page.child(track_shelf(
                    s,
                    window_w,
                    "home-personal",
                    "Gợi ý cho bạn",
                    Some(&format!(
                        "Dựa trên {}",
                        browse::describe_taste(&taste.artists, &taste.genres)
                    )),
                    Some(refresh_action(s)),
                    "personal",
                    &r.results,
                ));
            }
            Load::Loading | Load::Idle => {
                page = page.child(skeleton_shelf(s, "home-personal", window_w));
            }
            _ => {}
        }
    }
    if let (Some(seed_track), Load::Ready(r)) = (&seed, &s.browse.for_you) {
        if !r.results.is_empty() {
            page = page.child(track_shelf(
                s,
                window_w,
                "home-for-you",
                &format!("Vì bạn đã nghe {}", seed_track.title),
                None,
                None,
                "foryou",
                &r.results,
            ));
        }
    } else if seed.is_some() && matches!(s.browse.for_you, Load::Loading | Load::Idle) {
        page = page.child(skeleton_shelf(s, "home-for-you", window_w));
    }
    page = page.child(mood_shelf(s, window_w));
    page = page.child(trending_shelf(s, window_w, seed.is_some()));
    if let Load::Ready(albums) = &s.browse.new_releases
        && !albums.is_empty()
    {
        let mut strip = row().gap(16.0);
        for album in albums.iter().take(20) {
            strip = strip.child(collection_card(s, album, card_w(window_w)));
        }
        page = page.child(shelf(
            s,
            "home-new",
            "Mới phát hành",
            Some("Album và đĩa đơn vừa ra mắt"),
            None,
            strip,
        ));
    }
    for (i, (region, label)) in browse::MORE_REGIONS.iter().enumerate() {
        match &s.browse.more[i] {
            Load::Ready(chart) => {
                let top: Vec<_> = chart.results.iter().take(20).cloned().collect();
                if !top.is_empty() {
                    page = page.child(track_shelf(
                        s,
                        window_w,
                        &format!("home-{region}"),
                        label,
                        None,
                        None,
                        &format!("home-{region}"),
                        &top,
                    ));
                }
            }
            Load::Loading | Load::Idle => {
                page = page.child(skeleton_shelf(s, &format!("home-{region}"), window_w));
            }
            Load::Failed(_) => {}
        }
    }
    page
}

fn refresh_action(s: &State) -> El {
    let t = &s.theme;
    row()
        .key("home-personal-refresh")
        .role("button")
        .label("Làm mới")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .gap(6.0)
        .center_y()
        .press_scale(0.95)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(|s: &mut State| s.browse.refresh_personal())
        .child(icon(Icon::Retry, 16.0, t.text2))
        .child(text("Làm mới").font(font::strong()).color(t.text2))
}

#[allow(clippy::too_many_arguments)]
fn track_shelf(
    s: &State,
    window_w: f32,
    key: &str,
    title: &str,
    subtitle: Option<&str>,
    action: Option<El>,
    list_key: &str,
    tracks: &[crate::api::Track],
) -> El {
    let gap = if window_w >= 1280.0 { 20.0 } else { 16.0 };
    let mut strip = row().gap(gap);
    for (i, _) in tracks.iter().enumerate() {
        strip = strip.child(track_card(s, list_key, tracks, i, card_w(window_w)));
    }
    shelf(s, key, title, subtitle, action, strip)
}

/// Placeholder title and covers while a shelf loads (`ShelfSkeleton` on the web:
/// pulsing there, still here).
pub(crate) fn skeleton_shelf(s: &State, key: &str, window_w: f32) -> El {
    let t = &s.theme;
    let w = card_w(window_w);
    let mut strip = row().gap(16.0);
    for i in 0..6 {
        strip = strip.child(
            el().key(format!("{key}-sk{i}"))
                .size(w, w)
                .radius(16.0)
                .fill(t.hover),
        );
    }
    col()
        .key(format!("{key}-skeleton"))
        .w_full()
        .gap(12.0)
        .child(el().w(192.0).h(28.0).radius(14.0).fill(t.hover))
        .child(strip)
}

fn mix_shelf(s: &State, window_w: f32, mixes: &[MixCard]) -> El {
    let mut strip = row().gap(16.0);
    for mix in mixes {
        strip = strip.child(mix_tile(s, mix, card_w(window_w)));
    }
    shelf(
        s,
        "home-mixes",
        "Mix dành cho bạn",
        Some("Musify tạo từ những gì bạn nghe, làm mới mỗi ngày"),
        None,
        strip,
    )
}

fn mix_tile(s: &State, mix: &MixCard, width: f32) -> El {
    let t = &s.theme;
    let id = mix.id.clone();
    let scrim = el()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(76.0)
        .gradient(
            Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            },
            Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.75,
            },
        )
        .child(
            col()
                .w_full()
                .h_full()
                .px(12.0)
                .pb(10.0)
                .justify_end()
                .child(
                    text(mix.title.clone())
                        .font(font::brand())
                        .color(Color::WHITE)
                        .wrap(),
                ),
        );
    col()
        .key(format!("mix-{id}"))
        .role("button")
        .label(mix.title.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w(width)
        .gap(8.0)
        .hover_scale(1.03)
        .press_scale(0.98)
        .hover_motion(motion::snappy(), motion::snappy())
        .press_motion(motion::snappy(), motion::snappy())
        // The mix page belongs to the collection port; this is its hook.
        .on_press(move |s: &mut State| s.open_collection("mix", &id))
        .child(
            el().size(width, width)
                .radius(16.0)
                .clip_rounded(16.0)
                .child(mosaic(s, &mix.tracks, width))
                .child(scrim),
        )
        .child(
            text(mix.subtitle.clone())
                .font(font::small())
                .color(t.text2)
                .truncate(),
        )
}

fn mood_shelf(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let mut section = col().key("home-moods").w_full().gap(8.0).child(
        text("Tâm trạng hôm nay?")
            .font(font::title())
            .color(t.text)
            .role("heading")
            .level(2),
    );
    match &s.browse.genres {
        Load::Ready(genres) => {
            let moods: Vec<&GenreChip> = genres.moods.iter().take(12).collect();
            if let Some(tiles) = genre_tiles(s, "Tâm trạng", &moods, window_w, mark::GENRE_TILE)
            {
                section = section.child(tiles);
            }
        }
        Load::Loading | Load::Idle => {
            section = section.child(genre_skeleton(s, window_w));
        }
        Load::Failed(_) => {}
    }
    section
}

/// Mood and genre tiles in a grid (`GenreChips` on the web): glass panes with
/// each colour lit behind the top corner. `mark_base` keeps every tile's glass
/// slot unique on screen.
pub(crate) fn genre_tiles(
    s: &State,
    title: &str,
    chips: &[&GenreChip],
    window_w: f32,
    mark_base: u32,
) -> Option<El> {
    if chips.is_empty() {
        return None;
    }
    let t = &s.theme;
    let cols = if window_w >= 1280.0 {
        6.0
    } else if window_w >= 1024.0 {
        4.0
    } else if window_w >= 640.0 {
        3.0
    } else {
        2.0
    };
    let avail = (window_w - 80.0).max(320.0);
    let tile_w = ((avail - 12.0 * (cols - 1.0)) / cols).floor();
    let mut grid = el().key("genre-grid").w_full().flex_wrap().gap(12.0);
    for (i, chip) in chips.iter().enumerate() {
        grid = grid.child(genre_tile(s, chip, tile_w, mark_base + i as u32));
    }
    Some(
        col()
            .w_full()
            .gap(12.0)
            .child(
                text(title.to_owned())
                    .font(font::strong())
                    .color(t.text2)
                    .role("heading")
                    .level(3),
            )
            .child(grid),
    )
}

fn genre_tile(s: &State, chip: &GenreChip, width: f32, mark_id: u32) -> El {
    let t = &s.theme;
    let glow_color = browse::parse_hex_color(&chip.color);
    let glow = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radial_gradient(
            [0.95, 0.05],
            [width * 0.8, 60.0],
            [
                (0.0, browse::with_alpha(glow_color, 0.85)),
                (0.5, browse::with_alpha(glow_color, 0.47)),
                (1.0, Color::TRANSPARENT),
            ],
        );
    let id = chip.id.clone();
    el().key(format!("genre-{}", chip.id))
        .role("button")
        .label(chip.name.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w(width)
        .h(72.0)
        .radius(22.0)
        .clip_rounded(22.0)
        .hover_scale(1.02)
        .press_scale(0.97)
        .hover_motion(motion::snappy(), motion::snappy())
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(move |s: &mut State| s.open_genre(&id))
        .child(glow)
        .child(
            // `GenreChips`: optics={{ bezel: 16, refraction: 28, dispersion: 0 }}.
            glass_panel_with(
                mark_id,
                22.0,
                Variant::Regular,
                Optics {
                    bezel: 16.0,
                    refraction: 28.0,
                    dispersion: 0.0,
                },
            )
            .w_full()
            .h_full()
            .child(
                col()
                    .w_full()
                    .h_full()
                    .px(16.0)
                    .pb(12.0)
                    .justify_end()
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .center_y()
                            .child(
                                text(chip.name.clone())
                                    .font(font::strong())
                                    .color(t.text)
                                    .truncate()
                                    .grow(1.0),
                            )
                            .child(icon(Icon::ArrowRight, 16.0, t.text2)),
                    ),
            ),
        )
}

/// Six quiet tiles while the genre list loads.
pub(crate) fn genre_skeleton(s: &State, window_w: f32) -> El {
    let t = &s.theme;
    let cols = if window_w >= 1280.0 {
        6.0
    } else if window_w >= 1024.0 {
        4.0
    } else if window_w >= 640.0 {
        3.0
    } else {
        2.0
    };
    let avail = (window_w - 80.0).max(320.0);
    let tile_w = ((avail - 12.0 * (cols - 1.0)) / cols).floor();
    let mut grid = el().key("genre-skeleton").w_full().flex_wrap().gap(12.0);
    for i in 0..6 {
        grid = grid.child(
            el().key(format!("genre-skeleton-{i}"))
                .w(tile_w)
                .h(72.0)
                .radius(22.0)
                .fill(t.hover),
        );
    }
    grid
}

fn trending_shelf(s: &State, window_w: f32, has_seed: bool) -> El {
    let t = &s.theme;
    match &s.chart {
        Load::Ready(chart) => {
            let top: Vec<_> = chart.results.iter().take(20).cloned().collect();
            if top.is_empty() {
                return el().key("home-trending-empty");
            }
            let title = if has_seed {
                "Đang thịnh hành ở Việt Nam"
            } else {
                "Top Việt Nam hôm nay"
            };
            let action = row()
                .key("home-to-charts")
                .role("button")
                .label("Bảng xếp hạng")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .gap(4.0)
                .center_y()
                .on_press(|s: &mut State, tx: &mut rune::Tx| s.go(Route::Charts, tx))
                .child(text("Bảng xếp hạng").font(font::strong()).color(t.text2))
                .child(icon(Icon::ArrowRight, 16.0, t.text2));
            track_shelf(
                s,
                window_w,
                "home-trending",
                title,
                None,
                Some(action),
                "chart",
                &top,
            )
        }
        Load::Failed(msg) => error_notice(
            s,
            "home-trending-error",
            "Không tải được bảng xếp hạng.",
            msg,
            |s: &mut State| s.load_chart(),
        ),
        Load::Idle | Load::Loading => skeleton_shelf(s, "home-trending", window_w),
    }
}

/// What failed and the one thing that might fix it (`ErrorNotice` on the web).
pub(crate) fn error_notice<F>(s: &State, key: &str, title: &str, message: &str, retry: F) -> El
where
    F: Fn(&mut State) + 'static,
{
    let t = &s.theme;
    col()
        .key(key)
        .role("alert")
        .w_full()
        .radius(24.0)
        .fill(t.hover)
        .padding(24.0)
        .gap(8.0)
        .child(text(title.to_owned()).font(font::strong()).color(t.text))
        .child(
            text(message.to_owned())
                .font(font::body())
                .color(t.text2)
                .wrap(),
        )
        .child(
            row()
                .gap(10.0)
                .child(text_button("error-retry", "Thử lại", true, t).on_press(retry)),
        )
}

fn week_summary(s: &State, taste: &Taste, window_w: f32) -> Option<El> {
    let week = browse::week_stats(&taste.plays, s.browse.opened_at_ms);
    if week.plays == 0 {
        return None;
    }
    let t = &s.theme;
    let change_detail = match week.change {
        Some(change) => {
            let up = change >= 0.0;
            row()
                .gap(4.0)
                .center_y()
                .child(icon(
                    if up {
                        Icon::ArrowRight
                    } else {
                        Icon::ChevronDown
                    },
                    16.0,
                    if up { t.accent } else { t.text3 },
                ))
                .child(
                    text(format!(
                        "{}% so với tuần trước",
                        (change.abs() * 100.0).round() as i64
                    ))
                    .font(font::small())
                    .color(t.text2)
                    .truncate(),
                )
        }
        None => text(format!("{} lượt nghe", week.plays))
            .font(font::small())
            .color(t.text2)
            .truncate(),
    };
    let plain =
        |value: String| row().child(text(value).font(font::small()).color(t.text2).truncate());
    let top_track = week.top_track.clone();
    let cards: Vec<El> = vec![
        stat_card(
            s,
            0,
            Icon::Headphones,
            "7 ngày qua",
            browse::format_listening(week.seconds),
            change_detail,
        ),
        stat_card(
            s,
            1,
            Icon::Note,
            "Bài nghe nhiều nhất",
            top_track
                .as_ref()
                .map(|track| track.title.clone())
                .unwrap_or_else(|| "—".into()),
            plain(
                top_track
                    .as_ref()
                    .map(|track| track.artist.clone())
                    .unwrap_or_default(),
            ),
        ),
        stat_card(
            s,
            2,
            Icon::Mic,
            "Nghệ sĩ của tuần",
            week.top_artist.clone().unwrap_or_else(|| "—".into()),
            plain(format!("{} lượt nghe trong tuần", week.plays)),
        ),
        stat_card(
            s,
            3,
            Icon::Flame,
            "Chuỗi ngày nghe",
            format!("{} ngày", week.streak),
            plain(if week.streak >= 3 {
                "Giữ lửa nhé!".into()
            } else {
                "Nghe mỗi ngày để nối dài".into()
            }),
        ),
    ];
    let cols = if window_w >= 1024.0 { 4 } else { 2 };
    let mut out = col()
        .key("home-week")
        .role("region")
        .label("Tuần này của bạn")
        .w_full()
        .gap(12.0);
    for chunk in cards.chunks(cols) {
        let mut row_cards = row().w_full().gap(12.0);
        for card in chunk {
            row_cards = row_cards.child(el().grow(1.0).shrink().child(card.clone()));
        }
        out = out.child(row_cards);
    }
    Some(out)
}

fn stat_card(s: &State, index: u32, which: Icon, label: &str, value: String, detail: El) -> El {
    let t = &s.theme;
    glass_panel(mark::STAT_CARD + index, 24.0, Variant::Regular)
        .key(format!("home-week-stat-{index}"))
        .w_full()
        .child(
            col()
                .w_full()
                .padding(18.0)
                .gap(8.0)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(icon(which, 16.0, t.accent))
                        .child(
                            text(label.to_uppercase())
                                .font(font::tiny())
                                .color(t.text2)
                                .truncate(),
                        ),
                )
                .child(text(value).font(font::display()).color(t.text).truncate())
                .child(detail),
        )
}
