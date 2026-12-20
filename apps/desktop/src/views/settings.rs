//! Cài đặt (`apps/web/src/features/settings/SettingsPage.tsx`, `Appearance.tsx`): how Musify
//! looks and moves, the glass, the way to the equalizer, the account and the keys. The
//! appearance section shows every choice as the app in miniature, in the scheme, accent and
//! backdrop it would give.

use std::cell::RefCell;
use std::collections::HashMap;

use rune::{Cursor, El, FileDialogOptions, Pixels, Shadow, Tx, col, el, oklcha, row, text};

use super::PAGE_PAD;
use super::backdrop_menu::{lyric_font_picker, player_backdrop_controls};
use super::controls::{
    Span, Sym, group, percent, pill_button, range, section_title, segmented, sm, sm_medium,
    sm_semibold, symbol, xs,
};
use super::mini_app::{self, Spec};
use super::settings_menu::glass_controls;
use crate::app::{Route, State};
use crate::art::Size;
use crate::settings::looks::{LOOKS, Look, active_look};
use crate::settings::motion::{BackdropMotion, ReduceMotion};
use crate::settings::scheme::{
    ACCENTS, Accent, AccentInfo, AuroraLevel, Mode, SCHEMES, Scheme, SchemeInfo,
};
use crate::settings::wallpaper::{self, CUSTOM, NONE, PRESETS, suggested_dim};
use crate::theme::{Theme, font, hsl};

/// `panel-grid`: `minmax(min(100%, 26rem), 1fr)` columns, `gap: 3rem 4rem`.
const MIN_COLUMN: f32 = 416.0;
const COLUMN_GAP: f32 = 64.0;
const ROW_GAP: f32 = 48.0;
/// The web's `lg` breakpoint: the window is the viewport.
const LG: f32 = 1024.0;
/// A card in a row of previews is at least this wide (`minmax(9.5rem, 1fr)`).
const CARD_MIN: f32 = 152.0;

// ---------------------------------------------------------------- layout

/// How many columns of at least `min` fit in `avail` with `gap` between, and how wide each is
/// (`repeat(auto-fill, minmax(min(100%, min), 1fr))`).
fn columns(avail: f32, min: f32, gap: f32) -> (usize, f32) {
    let n = (((avail + gap) / (min + gap)).floor() as usize).max(1);
    (n, ((avail - gap * (n as f32 - 1.0)) / n as f32).floor())
}

/// A card in a row of `n`: they share the width where they fit, and keep their least where they
/// do not, so the row scrolls sideways.
fn card_width(avail: f32, n: usize, gap: f32) -> f32 {
    let each = (avail - gap * (n as f32 - 1.0)) / n as f32;
    each.max(CARD_MIN).floor()
}

fn row_gap(window: f32) -> f32 {
    if window >= 640.0 { 16.0 } else { 12.0 }
}

pub fn settings(s: &State, width: f32) -> El {
    let t = &s.theme;
    let avail = (width - 2.0 * PAGE_PAD).max(320.0);
    let (n, column) = columns(avail, MIN_COLUMN, COLUMN_GAP);
    let sections = [
        glass_section(s, "Kính"),
        playback_section(s, "Phát nhạc"),
        library_section(s, "Thư viện"),
        app_section(s, "Ứng dụng"),
    ];
    // The grid places them row by row, each row as tall as its tallest.
    let mut rows = col().key("settings-grid").w_full().gap(ROW_GAP);
    rows = rows.child(appearance(s, width, avail));
    let mut sections = sections.into_iter().peekable();
    while sections.peek().is_some() {
        let mut line = row().w_full().gap(COLUMN_GAP).items_start();
        for section in sections.by_ref().take(n) {
            line = line.child(col().w(column).child(section));
        }
        rows = rows.child(line);
    }
    col()
        .w_full()
        .child(
            text("Cài đặt")
                .font(font::page_title(width))
                .color(t.text)
                .role("heading")
                .level(1),
        )
        .child(rows.mt(48.0))
}

/// `Section`: a title and its controls, `space-y-6` apart.
fn section(s: &State, key: &str, title: &str, body: Vec<El>) -> El {
    let t = &s.theme;
    let mut items = col().w_full().gap(24.0).mt(20.0);
    for item in body {
        items = items.child(item);
    }
    col()
        .key(key.to_owned())
        .w_full()
        .child(section_title(t, title))
        .child(items)
}

// ---------------------------------------------------------------- Kính, Phát nhạc, Thư viện, Ứng dụng

fn glass_section(s: &State, title: &str) -> El {
    let (transparency, clarity, lens, note) = glass_controls(s, "settings");
    // The lens and the note under it belong together.
    let lens = col().w_full().child(lens).child(note.mt(8.0));
    section(
        s,
        "settings-glass",
        title,
        vec![transparency, clarity, lens],
    )
}

fn playback_section(s: &State, title: &str) -> El {
    let t = &s.theme;
    let on = s.playback.equalizer().settings.enabled;
    let label = if on {
        "Bộ chỉnh âm: đang bật"
    } else {
        "Mở bộ chỉnh âm"
    };
    let equalizer = col()
        .w_full()
        .child(text("Âm thanh").font(xs()).color(t.text2))
        .child(
            pill_button(
                t,
                "settings-equalizer",
                label,
                Some(Sym::SlidersVertical),
                |s: &mut State, _: &mut Tx| super::equalizer::open(s),
            )
            .mt(8.0),
        );
    let normalize = col()
        .w_full()
        .gap(8.0)
        .child(segmented(
            t,
            "settings-normalize",
            "Âm lượng cân bằng",
            s.playback.prefs().normalize,
            &[(true, "on", "Bật"), (false, "off", "Tắt")],
            |s, enabled| s.playback.set_normalization(enabled),
        ))
        .child(
            text("Giảm âm lượng của những bài có âm thanh quá lớn. Lần đầu nghe, có thể mất vài giây để cân bằng.")
                .font(xs())
                .color(t.text3)
                .wrap()
                .w_full(),
        );
    section(s, "settings-playback", title, vec![normalize, equalizer])
}

fn library_section(s: &State, title: &str) -> El {
    let t = &s.theme;
    let body = col()
        .w_full()
        .gap(24.0)
        .child(
            text(
                "Thư viện được lưu trên thiết bị này. Xuất ra tệp để sao lưu hoặc chuyển sang \
                 thiết bị khác; khi nhập, dữ liệu được gộp vào chứ không ghi đè.",
            )
            .font(sm())
            .color(t.text2)
            .wrap()
            .w_full(),
        )
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gaps(12.0, 12.0)
                .child(pill_button(
                    t,
                    "settings-export",
                    "Xuất thư viện",
                    Some(Sym::Download),
                    |_: &mut State, tx: &mut Tx| crate::library::transfer::export_to_file(tx),
                ))
                .child(pill_button(
                    t,
                    "settings-import",
                    "Nhập thư viện",
                    Some(Sym::Upload),
                    |_: &mut State, tx: &mut Tx| crate::library::transfer::import_from_file(tx),
                ))
                .child(pill_button(
                    t,
                    "settings-clear-history",
                    "Xóa lịch sử nghe",
                    Some(Sym::Trash),
                    |s: &mut State, _: &mut Tx| {
                        s.library.clear_history();
                        s.toast.show("Đã xóa lịch sử nghe");
                    },
                )),
        );
    section(s, "settings-library", title, vec![body])
}

/// `SHORTCUTS`, the ones this window has.
const SHORTCUTS: [(&str, &str); 8] = [
    ("Space hoặc K", "Phát / tạm dừng"),
    ("← →", "Tua 5 giây"),
    ("Shift + ← →", "Bài trước / bài tiếp"),
    ("↑ ↓", "Âm lượng"),
    ("M", "Tắt / bật tiếng"),
    ("/", "Tìm kiếm"),
    ("T", "Chế độ thư giãn"),
    ("Esc", "Đóng trình phát, thoát Chế độ thư giãn"),
];

/// The widest key combination ("Space hoặc K") with its padding.
const KEYS_WIDTH: f32 = 116.0;

fn app_section(s: &State, title: &str) -> El {
    let t = &s.theme;
    let name = match &s.account.user {
        Some(user) => crate::account::model::display_name(user),
        None => "Đăng nhập hoặc đăng ký".to_owned(),
    };
    let account = pill_button(
        t,
        "settings-account",
        &name,
        Some(Sym::UserRound),
        |s: &mut State, tx: &mut Tx| s.go(Route::Account, tx),
    );
    // `grid-cols-[auto_1fr] gap-x-6 gap-y-2`: the keys in one column, what they do in the other.
    let mut keys = col().w_full().gap(8.0);
    for (combo, action) in SHORTCUTS {
        keys = keys.child(
            row()
                .w_full()
                .gap(24.0)
                .center_y()
                .child(
                    row().w(KEYS_WIDTH).child(
                        el().px(8.0)
                            .py(2.0)
                            .radius(6.0)
                            .fill(t.hover)
                            .child(text(combo).font(sm().features("'tnum' 1")).color(t.text)),
                    ),
                )
                .child(text(action).font(sm()).color(t.text2)),
        );
    }
    let shortcuts = col()
        .w_full()
        .child(text("Phím tắt").font(xs()).color(t.text2))
        .child(keys.mt(8.0));
    section(
        s,
        "settings-app",
        title,
        vec![account, crate::update::panel(s), shortcuts],
    )
}

// ---------------------------------------------------------------- Giao diện

thread_local! {
    /// The miniatures' aurora pictures, made once per scheme and set of lights.
    static MINI_AURORA: RefCell<HashMap<(Scheme, Accent, i32), Pixels>> = RefCell::new(HashMap::new());
}

/// The aurora of a miniature in `scheme` lit by `accent` (the artwork's colours for "theo ảnh bìa").
fn mini_aurora(s: &State, scheme: Scheme, accent: Accent) -> Pixels {
    let art = &s.appearance;
    let key = (
        scheme,
        accent,
        if accent == Accent::Artwork {
            art.art_hue().round() as i32
        } else {
            0
        },
    );
    MINI_AURORA.with(|cache| {
        cache
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                let lights = accent
                    .palette()
                    .map_or_else(|| art.art_lights(), |p| p.lights);
                let (w, h, rgba) = mini_app::mini_aurora(scheme, &lights);
                Pixels::from_rgba(w, h, rgba)
            })
            .clone()
    })
}

/// One miniature `width` points wide, for `scheme` and `accent`, over `picture` (an id) at
/// `dim`, or over the aurora.
fn mini(s: &State, width: f32, scheme: Scheme, accent: Accent, picture: &str, dim: f32) -> El {
    let aurora = mini_aurora(s, scheme, accent);
    let thumb = (picture != NONE)
        .then(|| s.appearance.backdrop.thumb(picture))
        .flatten();
    let art = crate::appearance::preview_art(s);
    let mut covers: [Option<&Pixels>; 5] = [None; 5];
    for (slot, url) in covers.iter_mut().zip(&art) {
        *slot = s.art.get(Some(url), Size::Thumb);
    }
    mini_app::mini_app(
        &Spec {
            scheme,
            accent,
            aurora: &aurora,
            picture: thumb.map(|p| (p, dim)),
            art_hue: s.appearance.art_hue(),
            art: covers,
        },
        width,
    )
}

/// One choice in a row of previews (`Choice`): the miniature in a ring, the check on the one
/// chosen, its name and what it is.
#[allow(clippy::too_many_arguments)]
fn choice(
    t: &Theme,
    key: &str,
    label: &str,
    hint: &str,
    selected: bool,
    width: f32,
    preview: El,
    footer: Option<El>,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let mut ring = col()
        .w_full()
        .padding(3.0)
        .radius(17.6)
        .border(
            if selected { 2.0 } else { 1.0 },
            if selected { t.text } else { t.line },
        )
        .child(
            el().w(width - 6.0)
                .radius(13.6)
                .clip_rounded(13.6)
                .child(preview),
        );
    if selected {
        ring = ring.child(
            el().pin(None, Some(10.0), Some(10.0), None)
                .size(24.0, 24.0)
                .radius(12.0)
                .center()
                .fill(t.text)
                .box_shadow(Shadow {
                    y: 4.0,
                    blur: 6.0,
                    spread: -1.0,
                    color: oklcha(0.0, 0.0, 0.0, 0.25),
                    ..Default::default()
                })
                .a11y_hidden()
                .child(symbol(Sym::Check, 14.0, t.on_accent)),
        );
    }
    let mut card = col().w(width).child(
        col()
            .key(key.to_owned())
            .role("button")
            .label(format!("{label}. {hint}"))
            .checked(selected)
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .w_full()
            .on_press(on_press)
            .child(ring)
            .child(
                text(label.to_owned())
                    .font(sm_semibold())
                    .color(t.text)
                    .truncate()
                    .w_full()
                    .mt(8.0),
            )
            .child(
                text(hint.to_owned())
                    .font(xs())
                    .color(t.text3)
                    .truncate()
                    .w_full(),
            ),
    );
    if let Some(footer) = footer {
        card = card.child(footer);
    }
    card
}

/// A row of previews: one line, never wrapped. Where the cards fit they share the width, and
/// where they do not the row scrolls sideways.
fn choice_row(key: &str, label: &str, gap: f32, cards: Vec<El>) -> El {
    let mut strip = row()
        .key(key.to_owned())
        .role("group")
        .label(label.to_owned())
        .w_full()
        .gap(gap)
        .items_start()
        .scroll_x()
        .py(8.0);
    for card in cards {
        strip = strip.child(card);
    }
    strip
}

fn appearance(s: &State, window: f32, avail: f32) -> El {
    let t = &s.theme;
    let gap = row_gap(window);
    col()
        .key("settings-appearance")
        .w_full()
        .child(section_title(t, "Giao diện"))
        .child(
            col()
                .w_full()
                .gap(40.0)
                .mt(20.0)
                .child(looks(s, avail, gap))
                .child(schemes(s, avail, gap))
                .child(accents(s))
                .child(wallpapers(s, avail, gap))
                .child(motion(s, window, avail))
                .child(lyrics(s, avail))
                .child(relax(s)),
        )
}

// -- looks

fn looks(s: &State, avail: f32, gap: f32) -> El {
    let t = &s.theme;
    let settings = &s.settings;
    let active = active_look(
        settings.theme.mode,
        settings.theme.accent,
        &settings.wallpaper.id,
    );
    let w = card_width(avail, LOOKS.len(), gap);
    let cards = LOOKS
        .iter()
        .map(|look: &'static Look| {
            let dim = wallpaper::preset(look.wallpaper)
                .map_or(0.0, |p| suggested_dim(p.light, look.scheme.tone()));
            choice(
                t,
                &format!("look-{}", look.id),
                look.label,
                look.hint,
                active.is_some_and(|a| a.id == look.id),
                w,
                mini(s, w - 6.0, look.scheme, look.accent, look.wallpaper, dim),
                None,
                move |s: &mut State, _: &mut Tx| s.settings.apply_look(look),
            )
        })
        .collect();
    group(
        t,
        "settings-looks",
        "Bộ giao diện",
        Some("Một chạm đổi cả màu nền, màu nhấn và ảnh nền."),
        choice_row("settings-looks-row", "Bộ giao diện", gap, cards),
    )
}

// -- schemes

fn schemes(s: &State, avail: f32, gap: f32) -> El {
    let t = &s.theme;
    let st = &s.settings;
    let w = card_width(avail, SCHEMES.len() + 1, gap);
    let dim = st.dim(s.theme.tone);
    let picture = st.wallpaper.id.as_str();
    let mut cards = Vec::new();

    // "Hệ thống": dark and light, half and half where the web cuts on a slant.
    let half = |scheme: Scheme, left: bool| {
        let inner = mini(s, w - 6.0, scheme, st.theme.accent, picture, dim);
        let clip = el()
            .w((w - 6.0) / 2.0)
            .h((w - 6.0) * mini_app::ASPECT)
            .clip_rounded(0.0);
        if left {
            clip.child(inner)
        } else {
            clip.child(
                el().pin(Some(-(w - 6.0) / 2.0), Some(0.0), None, None)
                    .child(inner),
            )
        }
    };
    cards.push(choice(
        t,
        "scheme-system",
        "Hệ thống",
        "Sáng hay tối theo máy",
        st.theme.mode == Mode::System,
        w,
        row()
            .child(half(Scheme::Dark, true))
            .child(half(Scheme::Light, false)),
        None,
        |s: &mut State, _: &mut Tx| s.settings.set_mode(Mode::System),
    ));
    for info in SCHEMES.iter() {
        cards.push(scheme_card(s, info, w, picture, dim));
    }
    group(
        t,
        "settings-schemes",
        "Chế độ màu",
        None,
        choice_row("settings-schemes-row", "Chế độ màu", gap, cards),
    )
}

fn scheme_card(s: &State, info: &'static SchemeInfo, w: f32, picture: &str, dim: f32) -> El {
    let t = &s.theme;
    let id = info.id;
    choice(
        t,
        &format!("scheme-{}", info.key),
        info.label,
        info.hint,
        s.settings.theme.mode == Mode::Scheme(id),
        w,
        mini(s, w - 6.0, id, s.settings.theme.accent, picture, dim),
        None,
        move |s: &mut State, _: &mut Tx| s.settings.set_mode(Mode::Scheme(id)),
    )
}

// -- accents

/// A swatch for each accent: graphite is grey; following the artwork is every colour.
fn swatch(info: &AccentInfo) -> El {
    let dot = el().size(24.0, 24.0).radius(12.0).a11y_hidden();
    match (info.id, info.hue) {
        (Accent::Artwork, _) => dot.conic_gradient(
            [0.5, 0.5],
            210.0 * std::f32::consts::PI / 180.0,
            [
                (0.0, hsl(165.0, 0.70, 0.55)),
                (0.25, hsl(215.0, 0.75, 0.60)),
                (0.5, hsl(285.0, 0.65, 0.62)),
                (0.75, hsl(340.0, 0.75, 0.60)),
                (1.0, hsl(165.0, 0.70, 0.55)),
            ],
        ),
        (Accent::Graphite, _) => dot.fill(hsl(240.0, 0.04, 0.58)),
        (_, Some(hue)) => dot.fill(hsl(hue, 0.78, 0.58)),
        (_, None) => dot,
    }
}

fn accents(s: &State) -> El {
    let t = &s.theme;
    let chosen = s.settings.theme.accent;
    let mut chips = row()
        .key("settings-accent-row")
        .role("group")
        .label("Màu nhấn")
        .w_full()
        .flex_wrap()
        .gap(8.0);
    for info in ACCENTS.iter() {
        let on = chosen == info.id;
        let id = info.id;
        chips = chips.child(
            row()
                .key(format!("accent-{}", info.key))
                .role("button")
                .label(info.label)
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .pl(6.0)
                .pr(14.0)
                .gap(8.0)
                .center_y()
                .radius(18.0)
                .fill(if on { t.text } else { t.hover })
                .hover_fill(if on { t.text } else { t.press })
                .hover_group()
                .on_press(move |s: &mut State, _: &mut Tx| s.settings.set_accent(id))
                .child(swatch(info))
                .child(
                    text(info.label)
                        .font(sm_medium())
                        .color(if on { t.on_accent } else { t.text2 })
                        .group_color(if on { t.on_accent } else { t.text }),
                ),
        );
    }
    group(
        t,
        "settings-accents",
        "Màu nhấn",
        Some("Tô nút phát, thanh tiến trình, bài đang nghe và ánh sáng sau trang."),
        chips,
    )
}

// -- wallpapers

fn small_action(
    t: &Theme,
    key: &str,
    label: &str,
    which: Sym,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(enabled)
        .disabled(!enabled)
        .press_on_return()
        .h(36.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(18.0)
        .child(symbol(which, 14.0, t.text2))
        .child(
            text(label.to_owned())
                .font(super::controls::xs_medium())
                .color(t.text2),
        );
    if enabled {
        button = button
            .cursor(Cursor::Pointer)
            .hover_fill(t.hover)
            .on_press(on_press);
    } else {
        button = button.opacity(0.5);
    }
    button
}

/// The Open dialog for the listener's own picture.
fn choose_picture(s: &mut State, tx: &mut Tx) {
    if s.appearance.backdrop.preparing {
        return;
    }
    let options = FileDialogOptions {
        title: "Chọn ảnh làm ảnh nền".into(),
        ..FileDialogOptions::default()
    }
    .filter("Ảnh", &wallpaper::EXTENSIONS);
    tx.open_file(options, |s: &mut State, result, _: &mut Tx| match result {
        Ok(Some(path)) => s.appearance.backdrop.add_custom(path),
        Ok(None) => {}
        Err(e) => {
            eprintln!("musify: no file dialog: {e}");
            s.toast.show("Không mở được hộp chọn tệp.");
        }
    });
}

fn wallpapers(s: &State, avail: f32, gap: f32) -> El {
    let t = &s.theme;
    let st = &s.settings;
    let tone = s.theme.tone;
    let scheme = s.appearance.scheme;
    let accent = st.theme.accent;
    let chosen = st.wallpaper.id.as_str();
    let current_dim = st.dim(tone);
    let custom = st.custom;
    let preparing = s.appearance.backdrop.preparing;
    let n = 2 + PRESETS.len();
    let w = card_width(avail, n, gap);

    // A card's miniature: the picture at its suggested cover, or at the listener's own if it is
    // the one showing.
    let preview = |id: &str| {
        let dim = if id == chosen {
            current_dim
        } else {
            wallpaper::effective_dim(
                None,
                if id == CUSTOM {
                    custom
                } else {
                    wallpaper::preset(id).map(|p| p.light)
                },
                tone,
            )
        };
        mini(
            s,
            w - 6.0,
            scheme,
            accent,
            id,
            if id == NONE { 0.0 } else { dim },
        )
    };

    let mut cards = vec![choice(
        t,
        "wallpaper-none",
        "Cực quang",
        "Ánh sáng theo màu nhấn",
        chosen == NONE,
        w,
        preview(NONE),
        None,
        |s: &mut State, _: &mut Tx| s.settings.choose_wallpaper(NONE),
    )];
    for p in PRESETS.iter() {
        let id = p.id;
        cards.push(choice(
            t,
            &format!("wallpaper-{id}"),
            p.label,
            p.hint,
            chosen == id,
            w,
            preview(id),
            None,
            move |s: &mut State, _: &mut Tx| s.settings.choose_wallpaper(id),
        ));
    }
    if custom.is_some() {
        let footer = row()
            .w_full()
            .flex_wrap()
            .mt(4.0)
            .child(small_action(
                t,
                "wallpaper-change",
                if preparing {
                    "Đang xử lý ảnh…"
                } else {
                    "Đổi ảnh"
                },
                Sym::RefreshCw,
                !preparing,
                choose_picture,
            ))
            .child(small_action(
                t,
                "wallpaper-remove",
                "Xóa ảnh",
                Sym::Trash,
                true,
                |s: &mut State, _: &mut Tx| {
                    s.appearance.backdrop.remove_custom();
                    s.settings.forget_custom();
                    s.toast.show("Đã xóa ảnh của bạn khỏi máy này");
                },
            ));
        cards.push(choice(
            t,
            "wallpaper-custom",
            "Ảnh của bạn",
            "Lưu trên máy này",
            chosen == CUSTOM,
            w,
            preview(CUSTOM),
            Some(footer),
            |s: &mut State, _: &mut Tx| s.settings.choose_wallpaper(CUSTOM),
        ));
    } else {
        cards.push(upload_card(t, w, preparing));
    }

    let controls: Vec<El> = if st.wallpaper.is_picture() {
        vec![
            range(
                t,
                "wallpaper-blur",
                "Làm mờ ảnh",
                ("Rõ nét", "Mờ"),
                st.wallpaper.blur as f32,
                Span {
                    min: 0.0,
                    max: wallpaper::MAX_BLUR as f32,
                    step: 1.0,
                },
                format!("{} px", st.wallpaper.blur),
                true,
                |s: &mut State, v: f32| s.settings.set_blur(v.round() as u32),
            ),
            range(
                t,
                "wallpaper-dim",
                "Phủ màu nền lên ảnh",
                ("Ảnh rõ", "Chữ dễ đọc"),
                current_dim,
                Span {
                    min: 0.0,
                    max: wallpaper::MAX_DIM,
                    step: 0.05,
                },
                // Until the listener moves it, the cover follows the picture and the scheme.
                match st.wallpaper.dim {
                    None => format!("Tự động · {}", percent(current_dim)),
                    Some(_) => percent(current_dim),
                },
                true,
                |s: &mut State, v: f32| s.settings.set_dim(v),
            ),
        ]
    } else {
        vec![segmented(
            t,
            "settings-aurora",
            "Ánh sáng nền",
            st.theme.aurora,
            &[
                (AuroraLevel::Full, "full", "Đầy đủ"),
                (AuroraLevel::Subtle, "subtle", "Nhẹ, đứng yên"),
                (AuroraLevel::Off, "off", "Tắt"),
            ],
            |s: &mut State, v: AuroraLevel| s.settings.set_aurora(v),
        )]
    };
    // `grid-cols-[repeat(auto-fill,minmax(min(100%,17rem),1fr))] gap-x-10 gap-y-6`.
    let (per_line, each) = columns(avail, 272.0, 40.0);
    let mut sliders = col().w_full().gap(24.0).mt(24.0);
    let mut controls = controls.into_iter().peekable();
    while controls.peek().is_some() {
        let mut line = row().w_full().gap(40.0).items_start();
        for control in controls.by_ref().take(per_line) {
            line = line.child(col().w(each).child(control));
        }
        sliders = sliders.child(line);
    }
    group(
        t,
        "settings-wallpapers",
        "Ảnh nền",
        Some("Thay ánh sáng cực quang bằng một bức ảnh. Ảnh của bạn chỉ lưu trên máy này."),
        col()
            .w_full()
            .child(choice_row("settings-wallpapers-row", "Ảnh nền", gap, cards))
            .child(sliders),
    )
}

/// "Ảnh của bạn": a dashed well to add one.
fn upload_card(t: &Theme, width: f32, preparing: bool) -> El {
    let label = if preparing {
        "Đang xử lý ảnh…"
    } else {
        "Ảnh của bạn"
    };
    let well = el()
        .w(width - 6.0)
        .h((width - 6.0) * mini_app::ASPECT)
        .radius(13.6)
        .center()
        .fill(t.hover)
        .border(1.0, t.text3)
        .border_dash(4.0, 4.0)
        .child(symbol(
            if preparing {
                Sym::RefreshCw
            } else {
                Sym::ImagePlus
            },
            24.0,
            t.text2,
        ));
    let mut card = col()
        .key("wallpaper-upload")
        .role("button")
        .label(label)
        .focusable(!preparing)
        .disabled(preparing)
        .press_on_return()
        .w(width)
        .child(
            col()
                .w_full()
                .padding(3.0)
                .radius(17.6)
                .border(1.0, t.line)
                .child(well),
        )
        .child(
            text(label)
                .font(sm_semibold())
                .color(t.text)
                .truncate()
                .w_full()
                .mt(8.0),
        )
        .child(
            text("JPG, PNG, WebP")
                .font(xs())
                .color(t.text3)
                .truncate()
                .w_full(),
        );
    if !preparing {
        card = card.cursor(Cursor::Pointer).on_press(choose_picture);
    }
    card
}

// -- motion

fn motion(s: &State, window: f32, avail: f32) -> El {
    let t = &s.theme;
    let m = &s.settings.motion;
    let reduced = s.appearance.reduced;
    let two = window >= LG;
    // `gap-6`, two columns from `lg`.
    let column = if two {
        ((avail - 24.0) / 2.0).floor()
    } else {
        avail
    };
    let app = col()
        .w(column)
        .gap(16.0)
        .child(segmented(
            t,
            "settings-reduce",
            "Giảm chuyển động",
            m.reduce,
            &[
                (ReduceMotion::System, "system", "Theo hệ thống"),
                (ReduceMotion::On, "on", "Bật"),
                (ReduceMotion::Off, "off", "Tắt"),
            ],
            |s: &mut State, v: ReduceMotion| s.settings.set_reduce_motion(v),
        ))
        .child(segmented(
            t,
            "settings-backdrop",
            "Nền ứng dụng",
            if reduced {
                BackdropMotion::Still
            } else {
                m.backdrop
            },
            &[
                (BackdropMotion::Still, "still", "Tĩnh"),
                (BackdropMotion::Breathe, "breathe", "Thở"),
                (BackdropMotion::Flow, "flow", "Trôi"),
            ],
            |s: &mut State, v: BackdropMotion| s.settings.set_backdrop(v),
        ));
    let player = col()
        .w(column)
        .child(player_backdrop_controls(s, "settings", column));
    let body = if two {
        row()
            .w_full()
            .gap(24.0)
            .items_start()
            .child(app)
            .child(player)
    } else {
        col().w_full().gap(24.0).child(app).child(player)
    };
    group(
        t,
        "settings-motion",
        "Chuyển động",
        Some(
            "Nền của ứng dụng và của trình phát. Giảm chuyển động giữ mọi thứ đứng yên và tắt các hiệu ứng chuyển cảnh.",
        ),
        body,
    )
}

// -- lyrics

fn lyrics(s: &State, avail: f32) -> El {
    let t = &s.theme;
    // `max-w-xl`.
    let width = avail.min(576.0);
    group(
        t,
        "settings-lyrics",
        "Lời bài hát",
        Some(
            "Phông chữ của lời trong trình phát. Ô lời bài hát ở Chế độ thư giãn theo phông này, hoặc chọn phông riêng.",
        ),
        col()
            .w(width)
            .child(lyric_font_picker(s, "settings", width)),
    )
}

// -- relax mode

/// "Chế độ thư giãn": what it is, and the way in.
fn relax(s: &State) -> El {
    let t = &s.theme;
    group(
        t,
        "settings-relax",
        "Chế độ thư giãn",
        Some(
            "Một màn hình tiện ích trên nền chuyển động: đồng hồ, sóng nhạc, lời bài hát, lịch, ghi chú, hẹn giờ tập trung và nhiều hơn. Tự sắp xếp trên lưới, mỗi kiểu màn hình một bố cục. Phím T để mở, Esc để quay lại.",
        ),
        pill_button(
            t,
            "settings-relax-open",
            "Mở Chế độ thư giãn",
            Some(Sym::Sofa),
            |s: &mut State, _: &mut Tx| {
                let origin = s.relax.origin();
                crate::relax::enter(s, origin);
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_adds_columns_as_room_allows() {
        // 26 rem columns with 4 rem between: two from 416 + 64 + 416.
        assert_eq!(columns(300.0, MIN_COLUMN, COLUMN_GAP).0, 1);
        assert_eq!(columns(895.0, MIN_COLUMN, COLUMN_GAP).0, 1);
        assert_eq!(columns(896.0, MIN_COLUMN, COLUMN_GAP).0, 2);
        assert_eq!(columns(1200.0, MIN_COLUMN, COLUMN_GAP).0, 2);
        assert_eq!(columns(1840.0, MIN_COLUMN, COLUMN_GAP).0, 3);
        let (n, each) = columns(1200.0, MIN_COLUMN, COLUMN_GAP);
        assert!(each * n as f32 + COLUMN_GAP * (n as f32 - 1.0) <= 1200.0);
        // A single column takes the whole width, even a narrow one.
        assert_eq!(columns(300.0, MIN_COLUMN, COLUMN_GAP), (1, 300.0));
    }

    #[test]
    fn previews_share_the_row_where_they_fit_and_scroll_where_they_do_not() {
        // Eight looks in 1200: 16 between, so each is (1200 − 112) / 8 = 136 < 152: they scroll.
        assert_eq!(card_width(1200.0, 8, 16.0), CARD_MIN);
        // Three of them fit with room to spare, and share it.
        assert_eq!(card_width(1200.0, 3, 16.0), 389.0);
        // Seven in a wide window: wider than the least.
        assert!(card_width(1920.0, 7, 16.0) > CARD_MIN);
    }

    #[test]
    fn the_gap_between_cards_tightens_on_a_narrow_window() {
        assert_eq!(row_gap(1280.0), 16.0);
        assert_eq!(row_gap(500.0), 12.0);
    }

    #[test]
    fn the_shortcuts_are_the_webs_eight() {
        assert_eq!(SHORTCUTS.len(), 8);
        assert_eq!(SHORTCUTS[6], ("T", "Chế độ thư giãn"));
        assert_eq!(
            SHORTCUTS[7],
            ("Esc", "Đóng trình phát, thoát Chế độ thư giãn")
        );
    }
}
