//! The notices' parts (`apps/web/src/features/notices/`): the bell in the nav and the list under
//! it (`NoticeBell`, `NoticeList`), the dialog a new announcement opens (`NoticeDialog`), the
//! page of them (`NoticesPage`) and the maintenance banner (`MaintenanceBanner`). The notices
//! themselves are `crate::notices`.

use rune::{
    Align, Color, Cursor, El, GridTrack, ScrollSpec, Side, Span, TextStyle, Transition, Tx, col,
    el, row, text,
};

use super::admin::ui::{Glyph, glyph, level_badge, sm, sm_semibold, xs};
use super::lucide::{Lucide, lucide};
use super::{PAGE_PAD, glass_panel};
use crate::app::{Route, State};
use crate::conclude::At;
use crate::glass::Variant;
use crate::notices::{self, Notice};
use crate::theme::{Theme, font, motion};

/// The glass the notices put over any page, in their block (`glass::mark`).
mod mark {
    pub const POPOVER: u32 = 410;
    pub const DIALOG: u32 = 411;
}

/// What the bell's list may be at its tallest (`max-h-[min(32rem,70dvh)]`).
const LIST_MOST: f32 = 512.0;
/// The list's width on a wide screen (`sm:w-[23rem]`).
const POPOVER_W: f32 = 368.0;
/// A dialog's width (`w-[min(100%-1.5rem,28rem)]`).
const DIALOG_W: f32 = 448.0;

// ---------------------------------------------------------------- the bell

/// The bell in the nav capsule, with the unread count on it. Signed in only.
pub fn bell(s: &State) -> Option<El> {
    s.account.user.as_ref()?;
    let t = &s.theme;
    let count = s.notices.unread.len();
    let open = s.notices.popover;
    let label = if count > 0 {
        format!("Thông báo, {count} chưa đọc")
    } else {
        "Thông báo".to_owned()
    };
    let mut button = el()
        .key("notice-bell")
        .role("button")
        .label(label.clone())
        .help("Thông báo")
        .expanded(open)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .fill(if open { t.press } else { Color::TRANSPARENT })
        .hover_fill(t.press)
        .press_scale(0.92)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(|s: &mut State| notices::toggle_popover(s))
        .child(lucide(
            Lucide::Bell,
            18.0,
            if open { t.text } else { t.text2 },
        ));
    if count > 0 {
        // `absolute right-1 top-1 min-w-4 rounded-full bg-accent px-1 text-[0.625rem] font-bold
        // leading-4`.
        button = button.child(
            row()
                .key("notice-bell-count")
                .pin(None, Some(4.0), Some(4.0), None)
                .min_w(16.0)
                .h(16.0)
                .px(4.0)
                .radius(8.0)
                .fill(t.accent)
                .center()
                .a11y_hidden()
                .child(
                    text(if count > 9 {
                        "9+".to_owned()
                    } else {
                        count.to_string()
                    })
                    .font(TextStyle::new(10.0, 700.0).lh(16.0).features("'tnum' 1"))
                    .color(t.on_accent),
                ),
        );
    }
    Some(button)
}

/// The list under the bell (`Popover` holding a `NoticeList`): hung under it, right edges
/// together, closed by a press anywhere else.
pub fn popover(s: &State, window: (f32, f32)) -> Option<El> {
    if !s.notices.popover || s.account.user.is_none() {
        return None;
    }
    let t = &s.theme;
    let most = (window.1 * 0.7).min(LIST_MOST);
    let body = col()
        .w_full()
        .padding(4.0)
        .child(
            text("Thông báo")
                .font(sm_semibold())
                .color(t.text)
                .px(8.0)
                .pt(4.0)
                .pb(8.0),
        )
        .child(list(s, false, 0.0));
    Some(
        glass_panel(mark::POPOVER, 24.0, Variant::Panel)
            .key("notice-popover")
            .role("dialog")
            .label("Thông báo")
            .w(POPOVER_W)
            .anchored_fit("notice-bell", Side::Bottom, Align::End, 8.0)
            .modal(true, |s: &mut State| s.notices.popover = false)
            .transition(Transition::opacity())
            .child(
                col()
                    .key("notice-popover-list")
                    .w_full()
                    .max_h(most)
                    .min_h(0.0)
                    .padding(8.0)
                    .scroll(ScrollSpec::default())
                    .child(body),
            ),
    )
}

// ---------------------------------------------------------------- the list

/// A capsule of the notice's actions (`min-h-9 rounded-full px-4 text-sm font-semibold`): ink
/// on the page for the one that goes on, a wash for the other.
fn capsule(
    t: &Theme,
    key: String,
    label: &str,
    icon: Glyph,
    primary: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let (fill, ink) = if primary {
        (t.text, t.on_accent)
    } else {
        (t.hover, t.text)
    };
    let button = row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(36.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .radius(18.0)
        .fill(fill)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(on_press)
        .child(glyph(icon, 16.0, ink))
        .child(text(label.to_owned()).font(sm_semibold()).color(ink));
    if primary {
        button.hover_brightness(0.94)
    } else {
        button.hover_fill(t.press)
    }
}

/// `NoticeItem`: how much it matters and when, its title and words, and what to do with it.
fn item(s: &State, notice: &Notice) -> El {
    let t = &s.theme;
    let mut head = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .center_y()
        .child(level_badge(t, notice.level));
    if let Some(at) = notice.created_at {
        head = head.child(text(notices::when(at)).font(xs()).color(t.text3));
    }
    let mut actions = row().w_full().mt(12.0).gap(8.0).flex_wrap();
    if let Some(period) = notice.conclude() {
        let id = notice.id.clone();
        actions = actions.child(capsule(
            t,
            format!("notice-open-{}", notice.id),
            "Xem Musify Conclude",
            Glyph::Gift,
            true,
            move |s: &mut State, tx: &mut Tx| {
                notices::mark_read(s, &id);
                s.notices.popover = false;
                // The page changes under the button: no ring left on the bell.
                tx.blur();
                crate::conclude::open(s, At::own(Some(period)));
            },
        ));
    }
    let id = notice.id.clone();
    actions = actions.child(capsule(
        t,
        format!("notice-read-{}", notice.id),
        "Đã đọc",
        Glyph::Check,
        false,
        move |s: &mut State, _: &mut Tx| notices::mark_read(s, &id),
    ));
    col()
        .key(format!("notice-{}", notice.id))
        .role("article")
        .label(notice.shown_title())
        .w_full()
        .padding(16.0)
        .radius(24.0)
        .fill(t.hover)
        .child(head)
        .child(
            text(notice.shown_title())
                .font(TextStyle::new(16.0, 600.0).lh(24.0))
                .color(t.text)
                .wrap_anywhere()
                .mt(8.0),
        )
        .child(
            text(notice.shown_message())
                .font(sm())
                .color(t.text2)
                .wrap_anywhere()
                .mt(4.0),
        )
        .child(actions)
}

/// `NoticeList`: every unread announcement, newest first, with a way to clear them all. On the
/// page (`columns`) the cards sit in as many columns as fit (`minmax(min(100%,22rem),1fr)`).
fn list(s: &State, columns: bool, width: f32) -> El {
    let t = &s.theme;
    let unread = &s.notices.unread;
    if unread.is_empty() {
        let empty = text("Không có thông báo mới.").key("notice-empty");
        return if columns {
            empty.font(TextStyle::new(16.0, 400.0)).color(t.text2)
        } else {
            empty
                .font(sm())
                .color(t.text2)
                .px(8.0)
                .py(24.0)
                .w_full()
                .align(Align::Center)
        };
    }
    let cards = if columns {
        let room = (width - 2.0 * PAGE_PAD).max(320.0);
        let across = (((room + 12.0) / (352.0 + 12.0)).floor() as usize).max(1);
        let mut grid = el()
            .key("notice-grid")
            .w_full()
            .grid_columns(&vec![GridTrack::new(0.0, 1.0); across])
            .gaps(12.0, 12.0);
        for notice in unread {
            grid = grid.child(item(s, notice));
        }
        grid
    } else {
        let mut stack = col().key("notice-stack").w_full().gap(8.0);
        for notice in unread {
            stack = stack.child(item(s, notice));
        }
        stack
    };
    let mut out = col().w_full().child(cards);
    if unread.len() > 1 {
        out = out.child(
            row()
                .key("notice-read-all")
                .role("button")
                .label("Đánh dấu tất cả là đã đọc")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w_full()
                .mt(12.0)
                .h(36.0)
                .px(16.0)
                .radius(18.0)
                .center()
                .hover_fill(t.press)
                .press_scale(0.98)
                .press_motion(motion::snappy(), motion::snappy())
                .on_press(|s: &mut State| notices::mark_all_read(s))
                .child(
                    text("Đánh dấu tất cả là đã đọc")
                        .font(sm_semibold())
                        .color(t.text2),
                ),
        );
    }
    out
}

// ---------------------------------------------------------------- the page

/// `NoticesPage`: the bell's list as a page. Under a phone's width the web's nav has no room
/// for a bell, and the settings panel links here; here the account menu does.
pub fn page(s: &State, width: f32) -> El {
    let t = &s.theme;
    let title = text("Thông báo")
        .font(font::page_title(width))
        .color(t.text)
        .role("heading")
        .level(1);
    let body = if s.account.user.is_some() {
        el().key("notices-list")
            .w_full()
            .mt(32.0)
            .child(list(s, true, width))
    } else {
        crate::ui::empty_state(
            "notices-signed-out",
            "Đăng nhập để nhận thông báo",
            "Thông báo từ quản trị viên được gửi tới tài khoản của bạn.",
            t,
        )
        .child(
            text("Đến trang Tài khoản")
                .key("notices-to-account")
                .role("link")
                .label("Đến trang Tài khoản")
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .font(TextStyle::new(16.0, 600.0))
                .color(t.text)
                .text_decoration(rune::TextDecoration::underline(
                    0.."Đến trang Tài khoản".len(),
                ))
                .self_start()
                .mt(12.0)
                .on_press(|s: &mut State, tx: &mut Tx| s.go(Route::Account, tx)),
        )
    };
    col().key("notices").w_full().child(title).child(body)
}

/// The settings popover's entry for the page, as the web's has on a phone: with the unread count
/// on it.
pub fn menu_link(s: &State) -> Option<El> {
    s.account.user.as_ref()?;
    let t = &s.theme;
    let count = s.notices.unread.len();
    let mut link = row()
        .key("settings-menu-notices")
        .role("link")
        .label(if count > 0 {
            format!("Thông báo, {count} chưa đọc")
        } else {
            "Thông báo".to_owned()
        })
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(16.0)
        .fill(t.hover)
        .hover_fill(t.press)
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.appearance.menu = false;
            s.go(Route::Notices, tx);
        })
        .child(lucide(Lucide::Bell, 16.0, t.text2))
        .child(
            text("Thông báo")
                .font(font::medium())
                .color(t.text)
                .truncate()
                .grow(1.0)
                .shrink(),
        );
    if count > 0 {
        link = link.child(
            text(count.to_string())
                .font(TextStyle::new(12.0, 700.0).lh(20.0).features("'tnum' 1"))
                .color(t.on_accent)
                .px(8.0)
                .radius(10.0)
                .fill(t.accent)
                .shrink_by(0.0),
        );
    }
    Some(link.child(glyph(Glyph::ChevronRight, 16.0, t.text3)))
}

// ---------------------------------------------------------------- the dialog

/// What a new announcement opens, one at a time: "Để sau" keeps it in the bell's list without
/// showing it again this session; "Đã hiểu" (or "Xem Musify Conclude") marks it read.
pub fn dialog(s: &State, window: (f32, f32)) -> Option<El> {
    let notice = s.notices.dialog()?;
    let t = &s.theme;
    let waiting = s.notices.waiting().len();
    let width = DIALOG_W.min(window.0 - 24.0);
    let (title_key, description_key) = ("notice-dialog-title", "notice-dialog-description");
    let id = notice.id.clone();

    let mut about = row()
        .gap(8.0)
        .flex_wrap()
        .center_y()
        .child(level_badge(t, notice.level));
    if waiting > 1 {
        about = about.child(
            text(format!("1 / {waiting} thông báo mới"))
                .font(sm())
                .color(t.text2),
        );
    }
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(
            text(notice.shown_title())
                .key(title_key)
                .font(font::title().lh(32.0))
                .color(t.text)
                .role("heading")
                .level(2)
                .wrap(),
        )
        .child(about.key(description_key).mt(4.0));
    let snooze = {
        let id = id.clone();
        move |s: &mut State| s.notices.snooze(&id)
    };
    let head = row().w_full().gap(16.0).items_start().child(words).child(
        el().key("notice-dialog-close")
            .role("button")
            .label("Đóng")
            .help("Đóng")
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .mr(-8.0)
            .mt(-4.0)
            .size(40.0, 40.0)
            .radius(20.0)
            .center()
            .hover_fill(t.press)
            .press_scale(0.92)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(snooze.clone())
            .child(glyph(Glyph::Close, 20.0, t.text2)),
    );

    let later = text_capsule(t, "notice-later", "Để sau", false, {
        let id = id.clone();
        move |s: &mut State, _: &mut Tx| s.notices.snooze(&id)
    });
    let go = match notice.conclude() {
        Some(period) => {
            let id = id.clone();
            capsule_with_icon(t, "notice-go", "Xem Musify Conclude", Some(Glyph::Gift), {
                move |s: &mut State, tx: &mut Tx| {
                    notices::mark_read(s, &id);
                    tx.blur();
                    crate::conclude::open(s, At::own(Some(period)));
                }
            })
        }
        None => capsule_with_icon(t, "notice-understood", "Đã hiểu", None, {
            move |s: &mut State, _: &mut Tx| notices::mark_read(s, &id)
        }),
    };
    let body = col()
        .w_full()
        .padding(28.0)
        .child(head)
        .child(
            text(notice.shown_message())
                .key(description_key.to_owned() + "-text")
                .font(TextStyle::new(16.0, 400.0).lh(24.0))
                .color(t.text2)
                .wrap_anywhere()
                .mt(20.0),
        )
        .child(
            row()
                .w_full()
                .mt(24.0)
                .gap(8.0)
                .flex_wrap()
                .justify_end()
                .child(later)
                .child(go),
        );
    let panel = glass_panel(mark::DIALOG, 28.0, Variant::Panel)
        .key(format!("notice-dialog-{}", notice.id))
        .role("dialog")
        .labelled_by(title_key)
        .w(width)
        .clip_rounded(28.0)
        .modal(true, snooze)
        // Movement only: fading the dialog would fade the glass panel inside it.
        .transition(Transition::offset(0.0, 24.0).combined(Transition::scale(0.94)))
        .child(
            col()
                .key("notice-dialog-body")
                .w_full()
                .max_h(window.1 - 32.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(body),
        );
    Some(
        // A new key per notice: each one springs in on its own.
        crate::glass::host(el())
            .key(format!("notice-dialog-layer-{}", notice.id))
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .child(
                el().key("notice-dialog-backdrop")
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .fill(Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.45,
                    })
                    .a11y_hidden()
                    .transition(Transition::opacity()),
            )
            .child(panel),
    )
}

/// The dialog's quiet capsule (`min-h-10 rounded-full bg-wash px-5`).
fn text_capsule(
    t: &Theme,
    key: &str,
    label: &str,
    primary: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let (fill, ink) = if primary {
        (t.text, t.on_accent)
    } else {
        (t.hover, t.text)
    };
    let button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(40.0)
        .px(20.0)
        .radius(20.0)
        .center()
        .fill(fill)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(on_press)
        .child(text(label.to_owned()).font(sm_semibold()).color(ink));
    if primary {
        button.hover_brightness(0.94)
    } else {
        button.hover_fill(t.press)
    }
}

/// The dialog's capsule in ink, with its icon where it has one.
fn capsule_with_icon(
    t: &Theme,
    key: &str,
    label: &str,
    icon: Option<Glyph>,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(40.0)
        .px(20.0)
        .gap(8.0)
        .radius(20.0)
        .center()
        .fill(t.text)
        .hover_brightness(0.94)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(on_press);
    if let Some(icon) = icon {
        button = button.child(glyph(icon, 16.0, t.on_accent));
    }
    button.child(
        text(label.to_owned())
            .font(sm_semibold())
            .color(t.on_accent),
    )
}

// ---------------------------------------------------------------- the banner

/// `MaintenanceBanner`: a maintenance notice for everyone, across the top of the page until the
/// admin turns it off (or the listener hides it for this session).
pub fn banner(s: &State) -> Option<El> {
    let notice = s.notices.banner()?;
    let t = &s.theme;
    let title = notice.shown_title();
    let message = notice.shown_message();
    let line = if message.is_empty() {
        title.clone()
    } else {
        format!("{title} — {message}")
    };
    let mut spans = vec![Span::new(0, title.len()).weight(600.0).color(t.text)];
    if line.len() > title.len() {
        spans.push(Span::new(title.len(), line.len()).color(t.text2));
    }
    let id = notice.id.clone();
    Some(
        row()
            .key("maintenance-banner")
            .role("status")
            .w_full()
            .px(16.0)
            .py(12.0)
            .gap(12.0)
            .items_start()
            .radius(24.0)
            .fill(Color { a: 0.15, ..t.warn })
            .child(glyph(Glyph::Wrench, 16.0, t.warn).mt(2.0))
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .child(
                        text(line)
                            .font(sm())
                            .color(t.text)
                            .spans(spans)
                            .wrap_anywhere(),
                    )
                    .child(
                        text("Nhạc đã tải về vẫn phát được khi máy chủ tạm dừng.")
                            .font(sm())
                            .color(t.text3)
                            .wrap_anywhere(),
                    ),
            )
            .child(
                el().key("maintenance-banner-hide")
                    .role("button")
                    .label("Ẩn thông báo bảo trì")
                    .help("Ẩn thông báo bảo trì")
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .mt(-4.0)
                    .mr(-4.0)
                    .mb(-4.0)
                    .ml(-4.0)
                    .size(32.0, 32.0)
                    .radius(16.0)
                    .center()
                    .hover_fill(t.press)
                    .press_scale(0.92)
                    .press_motion(motion::snappy(), motion::snappy())
                    .on_press(move |s: &mut State| s.notices.hide(&id))
                    .child(glyph(Glyph::Close, 16.0, t.text2)),
            ),
    )
}

/// What goes over the page and the nav: the bell's list and the dialog.
pub fn overlays(s: &State, window: (f32, f32)) -> Vec<El> {
    let mut layers = Vec::new();
    layers.extend(popover(s, window));
    layers.extend(dialog(s, window));
    layers
}
