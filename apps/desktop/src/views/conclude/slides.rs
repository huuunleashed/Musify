//! The pages of the story (`apps/web/src/features/conclude/Slides.tsx`). Each is drawn in the
//! card's own units, as the web's are in container-query units: `cw` is a share of the card's
//! width (`cqw`), `ch` of its height (`cqh`), each held between the rem limits the web writes
//! as `clamp(…)`. A page's figures count up and its bars grow from when it came to the front
//! (`since`); a page not yet seen shows them empty, one seen shows them whole.

use rune::{
    Align, Color, Cursor, El, GridTrack, LineCap, PointerEvent, ScrollSpec, Shape, SurfaceFit,
    TextStyle, Tx, canvas_with, col, el, row, text,
};

use crate::api::{Track, format_time};
use crate::app::{Route, State};
use crate::art::Size;
use crate::browse::parse_hex_color;
use crate::conclude::motion;
use crate::conclude::periods::{self, Period};
use crate::conclude::report::{PERSONA_MIN_PLAYS, Report, change_from, duration_words};
use crate::conclude::{Goal, Kind, Slide, Source, Story};
use crate::notices::{day_month, when};
use crate::theme::{Theme, font, motion as springs};
use crate::ui::{Icon, cover, icon};
use crate::views::lucide::{Lucide, lucide};

const WEEKDAYS: [&str; 7] = [
    "Thứ Hai",
    "Thứ Ba",
    "Thứ Tư",
    "Thứ Năm",
    "Thứ Sáu",
    "Thứ Bảy",
    "Chủ Nhật",
];
const WEEKDAYS_SHORT: [&str; 7] = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];

/// A page's measure: the card, and what it is about.
struct Ctx<'a> {
    s: &'a State,
    t: &'a Theme,
    story: &'a Story,
    report: &'a Report,
    w: f32,
    h: f32,
    /// Seconds since the page came to the front; infinity once seen, 0 while not yet.
    since: f32,
    active: bool,
    position: usize,
}

impl Ctx<'_> {
    /// `clamp(lo rem, pct cqw, hi rem)`.
    fn cw(&self, pct: f32, lo: f32, hi: f32) -> f32 {
        (pct * self.w / 100.0).clamp(lo * 16.0, hi * 16.0)
    }

    /// `clamp(lo rem, pct cqh, hi rem)`.
    fn ch(&self, pct: f32, lo: f32, hi: f32) -> f32 {
        (pct * self.h / 100.0).clamp(lo * 16.0, hi * 16.0)
    }

    /// `p-[clamp(1.5rem,5cqw,4rem)]`.
    fn pad(&self) -> f32 {
        self.cw(5.0, 1.5, 4.0)
    }

    /// The gap of a two-column page (`gap-[clamp(1rem,4cqw,3rem)]`).
    fn gap(&self) -> f32 {
        self.cw(4.0, 1.0, 3.0)
    }

    fn unit(&self) -> &'static str {
        periods::unit(self.report.period)
    }
}

/// `font-display font-extrabold` at `size`, its leading a share of it.
fn display(size: f32, leading: f32) -> TextStyle {
    font::display_face(size, 800.0).lh((size * leading).round().max(1.0))
}

fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

fn uppercase(label: &str) -> String {
    label.to_uppercase()
}

/// `.conclude-eyebrow`: 0.8 rem, bold, tracked, capitals, `ink-2`.
fn eyebrow(c: &Ctx, label: &str) -> El {
    text(uppercase(label))
        .font(TextStyle::new(12.8, 700.0).tracking(1.54))
        .color(c.t.text2)
}

/// A line of small capitals (`text-xs font-semibold uppercase tracking-wider text-ink-3`).
fn small_caps(c: &Ctx, label: &str) -> El {
    text(uppercase(label))
        .font(TextStyle::new(12.0, 600.0).tracking(0.6))
        .color(c.t.text3)
}

/// A figure that counts up to `value` once its page is in front (`CountUp`).
fn counted(value: u64, since: f32) -> String {
    crate::account::model::format_count(motion::counted(value, since))
}

/// The page as a column in the card: centred while it fits, scrolling when the card is too
/// short for it (`justify-center-safe`, and the card body's `overflow-y: auto`).
fn page(c: &Ctx, pad: f32, content: El) -> El {
    col()
        .w_full()
        .min_h(c.h)
        .padding(pad)
        .justify_center()
        .child(content)
}

/// Two columns as the web's grid (`@[40rem]:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]`),
/// their contents centred against each other.
fn columns(c: &Ctx, left: (f32, El), right: (f32, El)) -> El {
    el().w_full()
        .grid_columns(&[GridTrack::new(0.0, left.0), GridTrack::new(0.0, right.0)])
        .gaps(c.gap(), c.gap())
        .items_center()
        .child(left.1)
        .child(right.1)
}

/// Artwork lifted off the card by a deep shadow (`FloatingArt`: `rounded-[1.75rem] shadow-2xl`).
fn floating_art(c: &Ctx, url: Option<&str>, size: f32) -> El {
    cover(c.s, url, size, 28.0, Size::Cover).shadow(25.0, 50.0, Color::BLACK.alpha(0.25))
}

/// A headline's size by its length: YouTube titles run long.
fn title_size(title: &str, large: f32, small: f32) -> f32 {
    if title.chars().count() > 38 {
        small
    } else {
        large
    }
}

/// The primary button of a page: ink on the glass (`min-h-12 rounded-full bg-ink px-6`).
fn play_button(c: &Ctx, key: &str, label: String, tracks: Vec<Track>) -> El {
    let t = c.t;
    let button = row()
        .key(format!("{key}-{}", c.position))
        .role("button")
        .label(label.clone())
        .h(48.0)
        .px(24.0)
        .gap(8.0)
        .center()
        .radius(24.0)
        .fill(t.text)
        .child(icon(Icon::Play, 16.0, t.on_accent))
        .child(
            text(label)
                .font(TextStyle::new(16.0, 600.0))
                .color(t.on_accent),
        );
    if !c.active || tracks.is_empty() {
        return button;
    }
    button
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .hover_brightness(0.94)
        .press_scale(0.95)
        .press_motion(springs::snappy(), springs::snappy())
        .on_press(move |s: &mut State| crate::conclude::play(s, tracks.clone()))
}

/// What a page holds, in the card.
pub(super) fn body(
    s: &State,
    story: &Story,
    slide: &Slide,
    position: usize,
    (w, h): (f32, f32),
    active: bool,
    reduced: bool,
) -> El {
    let c = Ctx {
        s,
        t: &s.theme,
        story,
        report: &story.report,
        w,
        h,
        since: s.conclude.since(position, reduced),
        active,
        position,
    };
    let content = match slide.kind {
        Kind::Intro => intro(&c),
        Kind::Empty => empty(&c),
        Kind::Minutes => minutes(&c),
        Kind::Opener => opener(&c),
        Kind::TopTrack => top_track(&c),
        Kind::TopTracks => top_tracks(&c),
        Kind::Artists => artists(&c),
        Kind::Rhythm => rhythm(&c),
        Kind::Timeline => timeline(&c),
        Kind::Discover => discover(&c),
        Kind::Persona => persona(&c),
        Kind::Share => share(&c),
    };
    // A page taller than the card scrolls, never cut.
    col()
        .key(format!("conclude-body-{position}"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_rounded(40.0)
        .scroll(ScrollSpec::default())
        .child(content)
}

// ---------------------------------------------------------------- Mở đầu

fn intro(c: &Ctx) -> El {
    let t = c.t;
    let r = c.report;
    let (title, month_line) = match r.period {
        Period::Year(y) => (y.to_string(), None),
        Period::Month { year, month } => (format!("Tháng {month}"), Some(format!("năm {year}"))),
    };
    let owner = c.story.owner.as_deref();
    let mut out = col()
        .w_full()
        .child(eyebrow(
            c,
            &match owner {
                Some(name) => format!("Musify Conclude · {name}"),
                None => "Musify Conclude".to_owned(),
            },
        ))
        .child(
            text(title)
                .font(display(c.cw(19.0, 3.5, 12.0), 0.85))
                .color(t.text)
                .role("heading")
                .level(1)
                .mt(12.0),
        );
    if let Some(line) = month_line {
        out = out.child(
            text(line)
                .font(font::display_face(c.cw(5.0, 1.5, 3.0), 700.0))
                .color(t.text2)
                .mt(8.0),
        );
    }
    let first = if r.plays > 0 {
        format!("Một {} âm nhạc của bạn, gói gọn trong vài trang.", c.unit())
    } else {
        format!(
            "Chưa có lượt nghe nào trong {}.",
            periods::label(r.period).to_lowercase()
        )
    };
    let second = match c.story.source {
        Source::Server => "Tính từ mọi lượt nghe tài khoản ghi nhận, trên mọi thiết bị.".to_owned(),
        Source::Device => format!(
            "Tính từ những gì bạn nghe trên thiết bị này{}.",
            c.story
                .since
                .map(|at| format!(", ghi lại từ {}", day_month(at)))
                .unwrap_or_default()
        ),
    };
    out = out.child(
        text(format!("{first} {second}"))
            .font(TextStyle::new(c.cw(2.4, 1.0, 1.375), 400.0).lh(c.cw(2.4, 1.0, 1.375) * 1.5))
            .color(t.text2)
            .wrap()
            .max_w(576.0)
            .mt(24.0),
    );
    if r.plays > 0 {
        out = out.child(
            row()
                .mt(40.0)
                .gap(8.0)
                .center_y()
                .child(
                    text("Cuộn chuột hoặc nhấn phím mũi tên để xem tiếp")
                        .font(font::strong())
                        .color(t.text2),
                )
                .child(nudge(icon(Icon::ArrowRight, 16.0, t.text2))),
        );
    }
    page(c, c.pad(), out)
}

/// The arrow of the hint, nudging 6 pt to the right and back (`conclude-nudge`).
fn nudge(arrow: El) -> El {
    use rune::{Beat, Sequence};
    const NUDGE: &[Beat] = &[
        Beat::new(0.0),
        Beat::new(0.8).translate(6.0, 0.0),
        Beat::new(1.6),
    ];
    arrow.sequence(Sequence::new(NUDGE).repeating().fps(20.0))
}

// ---------------------------------------------------------------- Chưa có dữ liệu

fn empty(c: &Ctx) -> El {
    let t = c.t;
    let mut out = col()
        .w_full()
        .child(eyebrow(c, &periods::label(c.report.period)))
        .child(
            text("Chưa có gì để tổng kết.")
                .font(display(c.cw(6.0, 2.0, 3.5), 1.25))
                .color(t.text)
                .mt(12.0),
        )
        .child(
            text(format!(
                "Một bài được tính khi bạn nghe hơn 30 giây. Chọn {} khác ở trên, hoặc nghe thêm rồi quay lại.",
                c.unit()
            ))
            .font(TextStyle::new(16.0, 400.0).lh(24.0))
            .color(t.text2)
            .wrap()
            .max_w(512.0)
            .mt(16.0),
        );
    let link = text("Về Trang chủ")
        .role("link")
        .label("Về Trang chủ")
        .font(TextStyle::new(16.0, 600.0))
        .color(t.text)
        .text_decoration(rune::TextDecoration::underline(0.."Về Trang chủ".len()))
        .self_start()
        .mt(24.0);
    out = out.child(if c.active {
        link.key("conclude-home")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut State, tx: &mut Tx| s.go(Route::Home, tx))
    } else {
        link
    });
    page(c, c.pad(), out)
}

// ---------------------------------------------------------------- Số phút

/// A figure with its label under it (`Fact`).
fn fact(c: &Ctx, value: u64, label: &str) -> El {
    col()
        .child(
            text(counted(value, c.since))
                .font(display(c.cw(4.5, 1.5, 2.75), 1.0).features("'tnum' 1"))
                .color(c.t.text),
        )
        .child(
            text(label.to_owned())
                .font(font::body())
                .color(c.t.text2)
                .mt(4.0),
        )
}

fn minutes(c: &Ctx) -> El {
    let t = c.t;
    let r = c.report;
    let total = (r.seconds / 60.0).round().max(0.0) as u64;
    let change = change_from(r.seconds, r.previous.as_ref().map(|p| p.seconds));
    let mut out = col()
        .w_full()
        .child(eyebrow(c, "Bạn đã nghe"))
        .child(
            text(counted(total, c.since))
                .font(display(c.cw(20.0, 4.0, 13.0), 0.85).features("'tnum' 1"))
                .color(t.text)
                .mt(8.0),
        )
        .child(
            text(format!(
                "phút nhạc{}",
                if total >= 120 {
                    format!(", khoảng {}", duration_words(r.seconds))
                } else {
                    String::new()
                }
            ))
            .font(TextStyle::new(c.cw(3.4, 1.25, 2.0), 600.0))
            .color(t.text)
            .mt(8.0),
        );
    if let Some(change) = change {
        let words = if change == 0 {
            format!("Bằng {}", periods::previous_label(r.period))
        } else {
            format!(
                "{} {}% so với {}",
                if change > 0 {
                    "Nhiều hơn"
                } else {
                    "Ít hơn"
                },
                change.abs(),
                periods::previous_label(r.period)
            )
        };
        out = out.child(
            text(words)
                .font(font::strong())
                .color(t.text)
                .px(15.2)
                .py(6.4)
                .radius(20.0)
                .fill(alpha(t.accent, 0.24))
                .self_start()
                .mt(16.0),
        );
    }
    let facts = el()
        .w_full()
        .mt(c.ch(5.0, 1.5, 3.0))
        .grid_columns(&[GridTrack::new(0.0, 1.0); 4])
        .gaps(20.0, 32.0)
        .child(fact(c, r.plays, "lượt nghe"))
        .child(fact(c, r.tracks as u64, "bài khác nhau"))
        .child(fact(c, r.artists as u64, "nghệ sĩ"))
        .child(fact(c, r.active_days as u64, "ngày có nhạc"));
    page(c, c.pad(), out.child(facts))
}

// ---------------------------------------------------------------- Bài mở màn

fn opener(c: &Ctx) -> El {
    let t = c.t;
    let Some(opener) = &c.report.opener else {
        return el();
    };
    let track = &opener.track;
    let art = floating_art(
        c,
        track.thumbnail.as_deref(),
        c.ch(42.0, 0.0, 99.0).min(c.w * 0.4),
    );
    let mut right = col()
        .min_w(0.0)
        .child(eyebrow(c, "Bài mở màn"))
        .child(
            text(track.title.clone())
                .font(display(
                    title_size(&track.title, c.cw(5.5, 1.75, 3.75), c.cw(3.6, 1.4, 2.4)),
                    0.95,
                ))
                .color(t.text)
                .max_lines(3)
                .mt(8.0),
        )
        .child(
            text(track.artist.clone())
                .font(TextStyle::new(18.0, 400.0).lh(28.0))
                .color(t.text2)
                .mt(8.0),
        )
        .child(
            text(format!("lúc {}", when(opener.at)))
                .font(font::body())
                .color(t.text3)
                .mt(4.0),
        );
    if let Some(closer) = &c.report.closer {
        right = right.child(
            col()
                .w_full()
                .mt(c.ch(5.0, 1.0, 2.5))
                .child(el().w_full().h(1.0).fill(alpha(t.text3, 0.3)).a11y_hidden())
                .child(
                    row()
                        .w_full()
                        .pt(c.ch(4.0, 1.0, 2.0))
                        .gap(12.0)
                        .center_y()
                        .child(cover(
                            c.s,
                            closer.track.thumbnail.as_deref(),
                            56.0,
                            12.0,
                            Size::Thumb,
                        ))
                        .child(
                            col()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .child(small_caps(c, "Và khép lại bằng"))
                                .child(
                                    text(closer.track.title.clone())
                                        .font(TextStyle::new(16.0, 600.0))
                                        .color(t.text)
                                        .truncate(),
                                )
                                .child(
                                    text(format!("{} · {}", closer.track.artist, when(closer.at)))
                                        .font(font::body())
                                        .color(t.text2)
                                        .truncate(),
                                ),
                        ),
                ),
        );
    }
    page(
        c,
        c.pad(),
        columns(c, (1.0, el().w_full().center().child(art)), (1.1, right)),
    )
}

// ---------------------------------------------------------------- Bài hát hàng đầu

fn top_track(c: &Ctx) -> El {
    let t = c.t;
    let Some(top) = c.report.top_tracks.first() else {
        return el();
    };
    let track = &top.track;
    let art = floating_art(c, track.thumbnail.as_deref(), (c.h * 0.5).min(c.w * 0.4));
    let right = col()
        .min_w(0.0)
        .child(eyebrow(c, &format!("Bài hát của {}", c.unit())))
        .child(
            text(track.title.clone())
                .font(display(
                    title_size(&track.title, c.cw(6.5, 2.0, 4.5), c.cw(4.0, 1.5, 2.75)),
                    0.92,
                ))
                .color(t.text)
                .max_lines(3)
                .mt(8.0),
        )
        .child(
            text(track.artist.clone())
                .font(TextStyle::new(18.0, 400.0).lh(28.0))
                .color(t.text2)
                .mt(12.0),
        )
        .child(
            text(format!(
                "{} lượt · {}",
                crate::account::model::format_count(top.plays),
                duration_words(top.seconds)
            ))
            .font(TextStyle::new(16.0, 600.0))
            .color(t.text)
            .mt(16.0),
        )
        .child(row().mt(24.0).child(play_button(
            c,
            "conclude-replay",
            "Nghe lại".to_owned(),
            vec![track.clone()],
        )));
    page(
        c,
        c.pad(),
        columns(c, (1.1, el().w_full().center().child(art)), (1.0, right)),
    )
}

// ---------------------------------------------------------------- Nghe nhiều nhất

fn top_tracks(c: &Ctx) -> El {
    let t = c.t;
    let r = c.report;
    let most = r.top_tracks.first().map_or(1, |x| x.plays.max(1)) as f32;
    let tracks: Vec<Track> = r.top_tracks.iter().map(|x| x.track.clone()).collect();
    let mut list = col()
        .w_full()
        .mt(c.ch(3.0, 0.75, 2.0))
        .gap(c.ch(1.6, 0.25, 0.875));
    for (index, rank) in r.top_tracks.iter().enumerate() {
        let grown = motion::grow(c.since, index);
        list = list.child(
            el().w_full()
                .grid_columns(&[
                    GridTrack::fixed(24.0),
                    GridTrack::fixed(48.0),
                    GridTrack::new(0.0, 1.0),
                    GridTrack::new(0.0, 0.0),
                ])
                .gaps(0.0, 12.0)
                .items_center()
                .child(
                    text((index + 1).to_string())
                        .font(font::display_face(20.0, 800.0))
                        .color(t.text3),
                )
                .child(cover(
                    c.s,
                    rank.track.thumbnail.as_deref(),
                    48.0,
                    12.0,
                    Size::Thumb,
                ))
                .child(
                    col()
                        .min_w(0.0)
                        .child(
                            text(rank.track.title.clone())
                                .font(TextStyle::new(16.0, 600.0))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            text(rank.track.artist.clone())
                                .font(font::body())
                                .color(t.text2)
                                .truncate(),
                        )
                        .child(
                            el().w_full()
                                .h(4.0)
                                .mt(6.0)
                                .radius(2.0)
                                .fill(t.hover)
                                .clip_rounded(2.0)
                                .a11y_hidden()
                                .child(
                                    el().w_frac(rank.plays as f32 / most * grown)
                                        .h_full()
                                        .radius(2.0)
                                        .fill(t.accent),
                                ),
                        ),
                )
                .child(
                    text(crate::account::model::format_count(rank.plays))
                        .font(font::strong().features("'tnum' 1"))
                        .color(t.text2),
                ),
        );
    }
    let all = col()
        .w_full()
        .child(eyebrow(c, "Nghe nhiều nhất"))
        .child(
            text(format!("{} bài không rời", r.top_tracks.len()))
                .font(display(c.cw(5.0, 1.75, 3.25), 1.0))
                .color(t.text)
                .mt(4.0),
        )
        .child(list)
        .child(row().mt(16.0).child(play_button(
            c,
            "conclude-play-top",
            format!("Phát {} bài này", tracks.len()),
            tracks,
        )));
    page(c, c.cw(4.5, 1.25, 3.5), all)
}

// ---------------------------------------------------------------- Nghệ sĩ

fn artists(c: &Ctx) -> El {
    let t = c.t;
    let Some(top) = c.report.top_artists.first() else {
        return el();
    };
    let portrait = (c.h * 0.3).clamp(96.0, 240.0);
    let left = col()
        .min_w(0.0)
        .child(
            cover(
                c.s,
                top.thumbnail.as_deref(),
                portrait,
                portrait / 2.0,
                Size::Cover,
            )
            .shadow(25.0, 50.0, Color::BLACK.alpha(0.25)),
        )
        .child(eyebrow(c, &format!("Nghệ sĩ của {}", c.unit())).mt(16.0))
        .child(
            text(top.name.clone())
                .font(display(c.cw(6.0, 2.0, 4.0), 0.95))
                .color(t.text)
                .max_lines(2)
                .mt(4.0),
        )
        .child(
            text(format!(
                "{} lượt{}",
                crate::account::model::format_count(top.plays),
                top.top_track
                    .as_ref()
                    .map(|title| format!(" · nhiều nhất là “{title}”"))
                    .unwrap_or_default()
            ))
            .font(TextStyle::new(16.0, 400.0).lh(24.0))
            .color(t.text2)
            .wrap()
            .mt(8.0),
        );
    let mut rest = col().min_w(0.0).gap(12.0);
    for (index, artist) in c.report.top_artists.iter().skip(1).enumerate() {
        rest = rest.child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    text((index + 2).to_string())
                        .font(font::display_face(18.0, 800.0))
                        .color(t.text3)
                        .w(24.0),
                )
                .child(cover(
                    c.s,
                    artist.thumbnail.as_deref(),
                    48.0,
                    24.0,
                    Size::Thumb,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .child(
                            text(artist.name.clone())
                                .font(TextStyle::new(16.0, 600.0))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            text(format!(
                                "{} lượt",
                                crate::account::model::format_count(artist.plays)
                            ))
                            .font(font::body())
                            .color(t.text2),
                        ),
                ),
        );
    }
    let content = if c.report.top_artists.len() > 1 {
        columns(c, (1.0, left), (1.0, rest))
    } else {
        left
    };
    page(c, c.pad(), content)
}

// ---------------------------------------------------------------- Nhịp nghe

/// Twenty-four spokes, one per hour; a tap or hover names the hour in the middle (`HourDial`).
fn hour_dial(c: &Ctx, side: f32) -> El {
    let t = c.t;
    let hours = c.report.hours.clone();
    let most = hours.iter().copied().max().unwrap_or(0).max(1) as f32;
    let peak = hours
        .iter()
        .enumerate()
        .max_by_key(|(i, n)| (**n, std::cmp::Reverse(*i)))
        .map_or(0, |(i, _)| i);
    let shown = c.s.conclude.picked_hour.unwrap_or(peak);
    let (quiet, lit, ring) = (
        alpha(t.text3, t.text3.a * 0.6),
        t.accent,
        alpha(t.text3, t.text3.a * 0.3),
    );
    let spokes = hours.clone();
    let face = canvas_with(move |size, _| {
        let k = size[0] / 200.0;
        let mut others = String::new();
        let mut chosen = String::new();
        for (hour, count) in spokes.iter().enumerate() {
            let angle = hour as f32 / 24.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let length = 8.0 + *count as f32 / most * 46.0;
            let (cos, sin) = (angle.cos(), angle.sin());
            let line = format!(
                "M{:.2} {:.2}L{:.2} {:.2}",
                (100.0 + cos * 48.0) * k,
                (100.0 + sin * 48.0) * k,
                (100.0 + cos * (48.0 + length)) * k,
                (100.0 + sin * (48.0 + length)) * k
            );
            if hour == shown {
                &mut chosen
            } else {
                &mut others
            }
            .push_str(&line);
        }
        let r = 44.0 * k;
        let circle = format!(
            "M{:.2} {:.2}a{r:.2} {r:.2} 0 1 0 {:.2} 0a{r:.2} {r:.2} 0 1 0 {:.2} 0",
            100.0 * k + r,
            100.0 * k,
            -2.0 * r,
            2.0 * r
        );
        Shape::new()
            .view_box(size[0], size[1])
            .stroke_svg(&circle, 0.6 * k, LineCap::Round, ring)
            .stroke_svg(&others, 6.5 * k, LineCap::Round, quiet)
            .stroke_svg(&chosen, 6.5 * k, LineCap::Round, lit)
    })
    .size(side, side);

    let k = side / 200.0;
    let mut dial = el()
        .key(format!("conclude-dial-{}", c.position))
        .role("img")
        .label("Lượt nghe theo giờ trong ngày")
        .size(side, side)
        .child(face);
    for hour in [0usize, 6, 12, 18] {
        let angle = hour as f32 / 24.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let (x, y) = (
            (100.0 + angle.cos() * 34.0) * k,
            (100.0 + angle.sin() * 34.0 + 3.0) * k,
        );
        dial = dial.child(
            text(format!("{hour}h"))
                .font(TextStyle::new(8.0 * k, 600.0))
                .color(t.text3)
                .pin(Some(x - 20.0 * k), Some(y - 9.0 * k), None, None)
                .w(40.0 * k)
                .align(Align::Center)
                .a11y_hidden(),
        );
    }
    dial = dial.child(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .a11y_hidden()
            .child(
                text(format!("{shown}h"))
                    .font(display(c.ch(6.0, 1.5, 2.75), 1.0))
                    .color(t.text),
            )
            .child(
                text(format!(
                    "{} lượt",
                    crate::account::model::format_count(hours.get(shown).copied().unwrap_or(0))
                ))
                .font(TextStyle::new(12.0, 400.0))
                .color(t.text2),
            ),
    );
    if c.active {
        // Which hour the pointer is on: its angle round the middle, from the top.
        let pick = |s: &mut State, e: PointerEvent| {
            let (dx, dy) = (e.x - e.w / 2.0, e.y - e.h / 2.0);
            let near = (dx * dx + dy * dy).sqrt() / (e.w / 200.0);
            s.conclude.picked_hour = (near > 40.0 && near < 108.0).then(|| {
                let turn =
                    (dy.atan2(dx) + std::f32::consts::FRAC_PI_2).rem_euclid(std::f32::consts::TAU);
                ((turn / std::f32::consts::TAU * 24.0).round() as usize) % 24
            });
        };
        dial = dial
            .on_pointer_move_local(move |s: &mut State, e: PointerEvent, _: &mut Tx| pick(s, e))
            .on_hover_change(|s: &mut State, on: bool, _: &mut Tx| {
                if !on {
                    s.conclude.picked_hour = None;
                }
            });
    }
    dial
}

fn rhythm(c: &Ctx) -> El {
    let t = c.t;
    let r = c.report;
    let side = (c.h * 0.52).min(c.w * 0.4).max(120.0);
    let dial = el().w_full().center().child(hour_dial(c, side));
    let mut right = col().min_w(0.0).child(eyebrow(c, "Nhịp nghe"));
    if let Some(part) = &r.peak_part {
        right = right
            .child(
                text(format!("{} là giờ của bạn", part.label))
                    .font(display(c.cw(5.0, 1.75, 3.25), 0.95))
                    .color(t.text)
                    .mt(4.0),
            )
            .child(
                text(format!("{}% lượt nghe rơi vào {}.", part.share, part.range))
                    .font(TextStyle::new(16.0, 400.0).lh(24.0))
                    .color(t.text2)
                    .wrap()
                    .mt(8.0),
            );
    }
    if let Some(days) = &r.weekdays {
        let busiest = days
            .iter()
            .enumerate()
            .max_by_key(|(i, n)| (**n, std::cmp::Reverse(*i)))
            .map_or(0, |(i, _)| i);
        let most = days.iter().copied().max().unwrap_or(0).max(1);
        let tall = c.ch(18.0, 4.0, 8.0);
        let since = c.since;
        let counts = days.clone();
        let (quiet, lit) = (alpha(t.text3, t.text3.a * 0.4), t.accent);
        let columns = canvas_with(move |size, _| {
            let slot = size[0] / 7.0;
            let gap = 8.0;
            let mut shape = Shape::new().view_box(size[0], size[1]);
            let (mut rest, mut best) = (String::new(), String::new());
            for (day, count) in counts.iter().enumerate() {
                let v = (*count as f32 / most as f32).max(0.04) * motion::rise(since, day);
                let height = (size[1] - 20.0) * v;
                let (x, y) = (day as f32 * slot, size[1] - 20.0 - height);
                let path = rounded_top(x, y, slot - gap, height, 6.0);
                if day == busiest { &mut best } else { &mut rest }.push_str(&path);
            }
            shape = shape.fill_svg(&rest, quiet).fill_svg(&best, lit);
            shape
        })
        .w_full()
        .h(tall + 20.0);
        let mut labels = row().w_full().gap(0.0);
        for label in WEEKDAYS_SHORT {
            labels = labels.child(
                text(label)
                    .font(TextStyle::new(11.0, 600.0))
                    .color(t.text3)
                    .grow(1.0)
                    .align(Align::Center),
            );
        }
        right = right
            .child(
                el().w_full()
                    .mt(c.ch(5.0, 1.0, 2.5))
                    .a11y_hidden()
                    .child(columns)
                    .child(labels.pin(Some(0.0), None, Some(0.0), Some(0.0))),
            )
            .child(
                text(format!(
                    "{} là ngày trong tuần bạn nghe nhiều nhất.",
                    WEEKDAYS[busiest]
                ))
                .font(font::body())
                .color(t.text2)
                .wrap()
                .mt(12.0),
            );
    }
    page(c, c.pad(), columns(c, (1.0, dial), (1.0, right)))
}

/// A column with its top corners rounded, as a path from `(x, y)` and `width` × `height`.
fn rounded_top(x: f32, y: f32, width: f32, height: f32, radius: f32) -> String {
    if height <= 0.0 || width <= 0.0 {
        return String::new();
    }
    let r = radius.min(width / 2.0).min(height);
    format!(
        "M{:.2} {:.2}v{:.2}a{r:.2} {r:.2} 0 0 1 {r:.2} {:.2}h{:.2}a{r:.2} {r:.2} 0 0 1 {r:.2} {r:.2}v{:.2}z",
        x,
        y + height,
        -(height - r),
        -r,
        width - 2.0 * r,
        height - r,
    )
}

// ---------------------------------------------------------------- Theo thời gian

fn timeline(c: &Ctx) -> El {
    let t = c.t;
    let r = c.report;
    let month_year = matches!(r.period, Period::Year(_));
    let most = r.timeline.iter().copied().max().unwrap_or(0).max(1);
    let peak = r.timeline.iter().position(|n| *n == most).unwrap_or(0);
    let shown =
        c.s.conclude
            .picked_bar
            .unwrap_or(peak)
            .min(r.timeline.len().saturating_sub(1));
    let label = |index: usize| {
        if month_year {
            format!("Tháng {}", index + 1)
        } else {
            format!("Ngày {}", index + 1)
        }
    };
    let headline = if month_year {
        match r.peak_month {
            Some((month, _)) => format!("Tháng {month} rộn ràng nhất"),
            None => "Cả năm của bạn".to_owned(),
        }
    } else {
        match &r.peak_day {
            Some((date, _)) => format!("{} là ngày đỉnh", day_of(date)),
            None => "Cả tháng của bạn".to_owned(),
        }
    };
    let head_size = c.cw(5.0, 1.75, 3.25);
    let pad = c.pad();
    let streak = if r.longest_streak > 1 {
        format!(" · chuỗi dài nhất {} ngày liền", r.longest_streak)
    } else {
        String::new()
    };
    let count = r.timeline.get(shown).copied().unwrap_or(0);
    // What is left of the card for the bars once the words above them have theirs.
    let above = 16.0 + 4.0 + (head_size * 0.95).round() + 8.0 + 24.0 + c.ch(4.0, 1.0, 2.0);
    let room = (c.h - 2.0 * pad - above).max(120.0);

    let since = c.since;
    let values = r.timeline.clone();
    let (quiet, lit) = (alpha(t.text3, t.text3.a * 0.4), t.accent);
    let gap = (0.006 * c.w).clamp(2.0, 8.0);
    let bars = canvas_with(move |size, _| {
        let slot = size[0] / values.len().max(1) as f32;
        let (mut rest, mut best) = (String::new(), String::new());
        for (index, count) in values.iter().enumerate() {
            let v = (*count as f32 / most as f32).max(0.02) * motion::rise(since, index);
            let height = (size[1] - 16.0) * v;
            let x = index as f32 * slot + gap / 2.0;
            let path = rounded_top(x, size[1] - 16.0 - height, slot - gap, height, 6.0);
            if index == shown { &mut best } else { &mut rest }.push_str(&path);
        }
        Shape::new()
            .view_box(size[0], size[1])
            .fill_svg(&rest, quiet)
            .fill_svg(&best, lit)
    })
    .w_full()
    .h(room);

    let mut hits = row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let mut labels = row().pin(Some(0.0), None, Some(0.0), Some(0.0)).w_full();
    for index in 0..r.timeline.len() {
        // A year names every month; a month every fifth day, from the first.
        let shown_label = if month_year || (index + 1) % 5 == 1 {
            (index + 1).to_string()
        } else {
            String::new()
        };
        labels = labels.child(
            text(shown_label)
                .font(TextStyle::new(10.0, 600.0))
                .color(t.text3)
                .grow(1.0)
                .align(Align::Center),
        );
        let cell = el().key(format!("conclude-bar-{index}")).grow(1.0).h_full();
        hits = hits.child(if c.active {
            cell.role("button")
                .label(format!(
                    "{}: {} lượt",
                    label(index),
                    r.timeline.get(index).copied().unwrap_or(0)
                ))
                .focusable(true)
                .cursor(Cursor::Pointer)
                .on_hover(move |s: &mut State| s.conclude.picked_bar = Some(index))
                .on_press(move |s: &mut State| s.conclude.picked_bar = Some(index))
        } else {
            cell
        });
    }
    let stack = el()
        .key(format!("conclude-bars-{}", c.position))
        .role("group")
        .label("Lượt nghe theo thời gian")
        .w_full()
        .h(room)
        .mt(c.ch(4.0, 1.0, 2.0))
        .child(bars)
        .child(hits)
        .child(labels);
    let out = col()
        .w_full()
        .child(eyebrow(
            c,
            if month_year {
                "Từng tháng"
            } else {
                "Từng ngày"
            },
        ))
        .child(
            text(headline)
                .font(display(head_size, 0.95))
                .color(t.text)
                .mt(4.0),
        )
        .child(
            text(format!(
                "{}: {} lượt{streak}",
                label(shown),
                crate::account::model::format_count(count)
            ))
            .font(TextStyle::new(16.0, 400.0).lh(24.0))
            .color(t.text2)
            .wrap()
            .mt(8.0),
        )
        .child(stack);
    page(c, pad, out)
}

/// "2026-01-02" as "2 tháng 1".
fn day_of(date: &str) -> String {
    let mut parts = date
        .split('-')
        .skip(1)
        .map(|p| p.parse::<u32>().unwrap_or(0));
    let (month, day) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    format!("{day} tháng {month}")
}

// ---------------------------------------------------------------- Khám phá

fn discover(c: &Ctx) -> El {
    let t = c.t;
    let r = c.report;
    let mut left = None;
    if let Some(found) = &r.discoveries {
        let share = if r.tracks > 0 {
            (found.tracks as f32 / r.tracks as f32 * 100.0).round() as i64
        } else {
            0
        };
        left = Some(
            col()
                .min_w(0.0)
                .child(eyebrow(c, "Khám phá"))
                .child(
                    text(counted(found.tracks as u64, c.since))
                        .font(display(c.cw(15.0, 3.5, 9.0), 0.85).features("'tnum' 1"))
                        .color(t.text)
                        .mt(4.0),
                )
                .child(
                    text("bài bạn nghe lần đầu")
                        .font(TextStyle::new(c.cw(3.0, 1.1, 1.6), 600.0))
                        .color(t.text)
                        .mt(8.0),
                )
                .child(
                    text(format!(
                        "{share}% những gì bạn nghe {} này là mới, cùng {} nghệ sĩ mới.",
                        c.unit(),
                        crate::account::model::format_count(found.artists as u64)
                    ))
                    .font(TextStyle::new(16.0, 400.0).lh(24.0))
                    .color(t.text2)
                    .wrap()
                    .mt(8.0),
                ),
        );
    }
    let mut tiles = col().min_w(0.0).gap(16.0);
    if let Some(session) = &r.longest_session {
        tiles = tiles.child(
            col()
                .w_full()
                .padding(20.0)
                .py(16.0)
                .radius(24.0)
                .fill(t.hover)
                .child(small_caps(c, "Phiên nghe dài nhất"))
                .child(
                    text(duration_words(session.seconds))
                        .font(font::display_face(24.0, 800.0))
                        .color(t.text)
                        .mt(4.0),
                )
                .child(
                    text(format!(
                        "{} bài liền, bắt đầu lúc {}",
                        session.plays,
                        when(session.start)
                    ))
                    .font(font::body())
                    .color(t.text2)
                    .wrap(),
                ),
        );
    }
    if let Some(repeat) = &r.on_repeat {
        tiles = tiles.child(
            row()
                .w_full()
                .padding(20.0)
                .py(16.0)
                .gap(12.0)
                .center_y()
                .radius(24.0)
                .fill(t.hover)
                .child(cover(
                    c.s,
                    repeat.track.thumbnail.as_deref(),
                    56.0,
                    12.0,
                    Size::Thumb,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .child(small_caps(c, "Nghe đi nghe lại"))
                        .child(
                            text(repeat.track.title.clone())
                                .font(TextStyle::new(16.0, 600.0))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            text(format!(
                                "{} lần trong ngày {}",
                                repeat.plays,
                                day_of(&repeat.date)
                            ))
                            .font(font::body())
                            .color(t.text2)
                            .wrap(),
                        ),
                ),
        );
    }
    let content = match left {
        Some(left) => columns(c, (1.2, left), (1.0, tiles)),
        None => tiles,
    };
    page(c, c.pad(), content)
}

// ---------------------------------------------------------------- Bạn là

fn persona(c: &Ctx) -> El {
    let t = c.t;
    if c.report.plays < PERSONA_MIN_PLAYS {
        return el();
    }
    let p = &c.report.persona;
    let [one, two] = p.colors.map(parse_hex_color);
    let left = col()
        .min_w(0.0)
        .child(eyebrow(c, "Bạn là"))
        .child(
            text(p.name)
                .font(display(c.cw(7.0, 2.25, 4.75), 0.92))
                .color(t.text)
                .mt(4.0),
        )
        .child(
            text(p.subtitle)
                .font(TextStyle::new(c.cw(2.4, 1.0, 1.3), 500.0).lh(c.cw(2.4, 1.0, 1.3) * 1.5))
                .color(t.text)
                .wrap()
                .mt(12.0),
        )
        .child(
            text(p.description)
                .font(TextStyle::new(16.0, 400.0).lh(24.0))
                .color(t.text2)
                .wrap()
                .mt(8.0),
        );
    let mut traits = col().min_w(0.0).gap(16.0);
    for (index, trait_) in p.traits.iter().enumerate() {
        let grown = motion::grow(c.since, index);
        let fill = trait_.value as f32 / 100.0 * grown;
        traits = traits.child(
            col()
                .w_full()
                .child(
                    row()
                        .w_full()
                        .gap(16.0)
                        .center_y()
                        .child(
                            text(trait_.label)
                                .font(TextStyle::new(16.0, 600.0))
                                .color(t.text)
                                .grow(1.0)
                                .shrink(),
                        )
                        .child(
                            text(counted(u64::from(trait_.value), c.since))
                                .font(font::display_face(24.0, 700.0).features("'tnum' 1"))
                                .color(t.text),
                        ),
                )
                .child(
                    el().w_full()
                        .h(8.0)
                        .mt(6.0)
                        .radius(4.0)
                        .clip_rounded(4.0)
                        .fill(t.press)
                        .a11y_hidden()
                        .child(
                            el().w_frac(fill)
                                .h_full()
                                .radius(4.0)
                                .linear_gradient(90.0, [(0.0, one), (1.0, two)]),
                        ),
                ),
        );
    }
    page(c, c.pad(), columns(c, (1.3, left), (1.0, traits)))
}

// ---------------------------------------------------------------- Chia sẻ

fn share(c: &Ctx) -> El {
    let t = c.t;
    let r = c.report;
    let tracks: Vec<Track> = r.top_tracks.iter().map(|x| x.track.clone()).collect();
    let busy = c.s.conclude.making_poster();
    let mut actions = row()
        .w_full()
        .mt(32.0)
        .gap(12.0)
        .flex_wrap()
        .child(play_button(
            c,
            "conclude-play-all",
            format!("Phát {} bài hàng đầu", tracks.len()),
            tracks,
        ));
    let quiet = |key: &str, label: &str, which: Lucide, goal: Goal| {
        let button = row()
            .key(format!("{key}-{}", c.position))
            .role("button")
            .label(label.to_owned())
            .h(48.0)
            .px(24.0)
            .gap(8.0)
            .center()
            .radius(24.0)
            .fill(t.press)
            .child(lucide(which, 16.0, t.text))
            .child(
                text(label.to_owned())
                    .font(TextStyle::new(16.0, 600.0))
                    .color(t.text),
            );
        if !c.active || busy {
            return if busy { button.opacity(0.6) } else { button };
        }
        button
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .hover_fill(t.hover)
            .press_scale(0.96)
            .press_motion(springs::snappy(), springs::snappy())
            .on_press(move |s: &mut State, tx: &mut Tx| crate::conclude::make_poster(s, goal, tx))
    };
    actions = actions.child(quiet(
        "conclude-save",
        if busy {
            "Đang tạo ảnh…"
        } else {
            "Lưu ảnh"
        },
        Lucide::Download,
        Goal::Save,
    ));
    actions = actions.child(quiet(
        "conclude-copy",
        "Sao chép ảnh",
        Lucide::Copy,
        Goal::Copy,
    ));
    let mut out = col()
        .w_full()
        .child(eyebrow(c, &periods::label(r.period)))
        .child(
            text(format!("Mang {} nhạc này theo", c.unit()))
                .font(display(c.cw(6.5, 2.0, 4.5), 0.92))
                .color(t.text)
                .mt(4.0),
        )
        .child(
            text("Một tấm ảnh dọc với số phút, những bài và nghệ sĩ bạn nghe nhiều nhất, để lưu lại hay gửi cho bạn bè.")
                .font(TextStyle::new(16.0, 400.0).lh(24.0))
                .color(t.text2)
                .wrap()
                .max_w(576.0)
                .mt(16.0),
        )
        .child(actions);
    if c.story.can_pick() {
        let other = periods::other_level(r.period, crate::browse::now_ms(), periods::Zone::Local);
        let words = format!("Xem Conclude {}", periods::label(other).to_lowercase());
        let link = row()
            .self_start()
            .mt(32.0)
            .gap(8.0)
            .center_y()
            .child(
                text(words.clone())
                    .font(TextStyle::new(16.0, 600.0))
                    .color(t.text)
                    .text_decoration(rune::TextDecoration::underline(0..words.len())),
            )
            .child(icon(Icon::ArrowRight, 16.0, t.text));
        out = out.child(if c.active {
            link.key("conclude-other")
                .role("link")
                .label(words)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut State| crate::conclude::pick(s, other))
        } else {
            link
        });
    }
    let _ = format_time;
    let _ = SurfaceFit::Fill;
    page(c, c.pad(), out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_of_a_report_reads_as_the_web_says_it() {
        assert_eq!(day_of("2026-01-02"), "2 tháng 1");
        assert_eq!(day_of("2026-11-30"), "30 tháng 11");
    }

    #[test]
    fn a_long_title_is_set_smaller() {
        assert_eq!(title_size("Ngắn", 60.0, 40.0), 60.0);
        let long = "Một cái tên rất dài của một bài hát trên YouTube, dài quá";
        assert!(long.chars().count() > 38);
        assert_eq!(title_size(long, 60.0, 40.0), 40.0);
    }

    #[test]
    fn a_column_is_drawn_from_its_foot_and_nothing_when_empty() {
        assert!(rounded_top(0.0, 0.0, 10.0, 0.0, 6.0).is_empty());
        let path = rounded_top(2.0, 10.0, 20.0, 30.0, 6.0);
        assert!(path.starts_with("M2.00 40.00v-24.00"));
        assert!(path.ends_with('z'));
    }
}
