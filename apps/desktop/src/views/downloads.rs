//! Đã tải (`apps/web/src/features/library/LibraryPage.tsx`: `Downloads`, `Transfers`,
//! `DownloadAll`): the tab of tracks kept on this computer, the downloads on their way, "Tải tất
//! cả" on a list, and the track menu's entry for keeping a track or letting it go
//! (`tracks/TrackMenu.tsx`: `DownloadItem`).

use rune::{Cursor, El, col, el, row, text};

use super::library::{
    Glyph, button_font, empty_state, menu_item, sm, track_list_view, wash_button,
};
use crate::app::State;
use crate::art::Size;
use crate::downloads::model::{Transfer, format_bytes};
use crate::downloads::{self, Mark};
use crate::library::List;
use crate::library::model::Saved;
use crate::theme::{Theme, font, motion};
use crate::ui::{self, Icon, icon};

/// `text-sm font-semibold`
fn sm_semibold() -> rune::TextStyle {
    font::strong().lh(20.0)
}

// ---------------------------------------------------------------- the tab

/// The "Đã tải" tab: what is on its way, what is kept, and the list of it.
pub(super) fn downloads(s: &State, avail: f32, width: f32) -> El {
    let t = &s.theme;
    let d = &s.downloads;
    if !d.supported() {
        return empty_state(
            t,
            "downloads-unsupported",
            "Không lưu được nhạc ở đây",
            "Musify không tìm thấy thư mục để lưu nhạc trên máy này, nên chưa tải được bài nào về.",
            None,
        );
    }
    if !d.ready {
        return ui::pulse(
            el().key("downloads-loading")
                .w_full()
                .h(64.0)
                .mt(8.0)
                .radius(16.0)
                .fill(t.hover)
                .a11y_hidden(),
        );
    }
    let rows = d.local().rows();
    if rows.is_empty() && !d.busy() {
        return empty_state(
            t,
            "downloads-empty",
            "Chưa có bài nào trên máy",
            "Mở menu của một bài hát và chọn “Tải về để nghe offline”. Bài đã tải phát được cả khi không có mạng.",
            None,
        );
    }
    let mut out = col().key("downloads").w_full();
    if d.busy() {
        out = out.child(transfers(s));
    }
    if rows.is_empty() {
        return out;
    }
    let total = d.local().total_size();
    let mut summary = format!("{} bài · {}", rows.len(), format_bytes(total as f64));
    if let Some(free) = d.free {
        summary.push_str(&format!(
            " · máy còn cho phép {}",
            format_bytes(free as f64)
        ));
    }
    out.child(
        text(summary)
            .key("downloads-summary")
            .font(sm())
            .color(t.text2)
            .mt(if d.busy() { 24.0 } else { 0.0 }),
    )
    .child(
        row()
            .mt(16.0)
            .flex_wrap()
            .gaps(12.0, 12.0)
            .center_y()
            .child(clear_all(s)),
    )
    .child(el().h(24.0))
    .child(track_list_view(s, List::Downloads, avail, width, None))
}

/// "Xóa tất cả", and its confirmation.
fn clear_all(s: &State) -> El {
    let t = &s.theme;
    if !s.library.page.confirming_clear {
        return wash_button(t, "downloads-clear", "Xóa tất cả", Some(Glyph::Trash))
            .on_press(|s: &mut State| s.library.page.confirming_clear = true);
    }
    row()
        .key("downloads-confirm-clear")
        .role("group")
        .label("Xác nhận xóa nhạc đã tải")
        .gap(8.0)
        .child(
            el().key("downloads-clear-yes")
                .role("button")
                .label("Xóa hết")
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
                .on_press(|s: &mut State| {
                    s.library.page.confirming_clear = false;
                    downloads::clear(s);
                    s.toast.show("Đã xóa toàn bộ nhạc đã tải");
                })
                .child(text("Xóa hết").font(button_font()).color(t.on_accent)),
        )
        .child(
            wash_button(t, "downloads-clear-no", "Giữ lại", None)
                .on_press(|s: &mut State| s.library.page.confirming_clear = false),
        )
}

// ---------------------------------------------------------------- on their way

/// `Transfers`: each download with its bar, and how many are waiting for a turn.
fn transfers(s: &State) -> El {
    let t = &s.theme;
    let d = &s.downloads;
    let running = d.transfers();
    let waiting = d.waiting();
    let mut list = el()
        .key("downloads-transfers")
        .w_full()
        .auto_fill_columns(400.0)
        .gaps(0.0, 32.0)
        .mt(8.0);
    for transfer in &running {
        list = list.child(transfer_row(s, transfer));
    }
    let mut section = col()
        .key("downloads-on-their-way")
        .role("group")
        .label("Đang tải về")
        .w_full()
        .mt(8.0)
        .child(
            text(format!("Đang tải {} bài", running.len() + waiting))
                .font(sm_semibold())
                .color(t.text2)
                .role("heading")
                .level(2),
        )
        .child(list);
    if waiting > 0 {
        section = section.child(
            text(format!("{waiting} bài nữa đang chờ lượt."))
                .font(sm())
                .color(t.text3)
                .px(8.0)
                .mt(4.0),
        );
    }
    section
}

fn transfer_row(s: &State, transfer: &Transfer) -> El {
    let t = &s.theme;
    let track = &transfer.track;
    let key = format!("download-{}", track.id);
    let bar = el().w_full().h(4.0).radius(2.0).fill(t.hover).a11y_hidden();
    let bar = match transfer.fraction() {
        Some(done) => bar.child(el().h_full().w_frac(done as f32).radius(2.0).fill(t.accent)),
        // The size is not known yet: the whole bar breathes.
        None => bar.child(ui::pulse(el().h_full().w_full().radius(2.0).fill(t.accent))),
    };
    let id = track.id.clone();
    let label = transfer.label();
    row()
        .key(key.clone())
        .w_full()
        .min_w(0.0)
        .px(8.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .child(ui::cover(
            s,
            track.thumbnail.as_deref(),
            44.0,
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
                        .font(font::medium())
                        .color(t.text)
                        .truncate(),
                )
                .child(bar.mt(8.0)),
        )
        .child(
            el().w(56.0).justify_end().child(
                text(if label.is_empty() {
                    "…".to_owned()
                } else {
                    label
                })
                .font(font::small().features("'tnum' 1"))
                .color(t.text2),
            ),
        )
        .child(
            el().key(format!("{key}-cancel"))
                .role("button")
                .label(format!("Hủy tải {}", track.title))
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .size(40.0, 40.0)
                .radius(20.0)
                .center()
                .hover_fill(t.press)
                .on_press(move |s: &mut State| downloads::cancel(s, &id))
                .child(icon(Icon::Close, 16.0, t.text3)),
        )
}

// ---------------------------------------------------------------- Tải tất cả

/// Which list "Tải tất cả" takes the tracks of when it is pressed.
#[derive(Clone)]
pub(super) enum Of {
    Favorites,
    Playlist(String),
}

/// `DownloadAll`: queues every track of a list that is not on this computer yet. Nothing at all
/// once they all are.
pub(super) fn download_all(s: &State, key: &str, tracks: &[Saved], of: Of) -> Option<El> {
    let missing = s.downloads.missing(tracks);
    if missing == 0 {
        return None;
    }
    let label = if missing == tracks.len() {
        "Tải tất cả".to_owned()
    } else {
        format!("Tải {missing} bài còn lại")
    };
    Some(
        wash_button(&s.theme, key, &label, Some(Glyph::ArrowDownToLine)).on_press(
            move |s: &mut State| {
                let tracks: Vec<crate::api::Track> = match &of {
                    Of::Favorites => &s.library.synced().favorites,
                    Of::Playlist(id) => match s.library.playlist(id) {
                        Some(p) => &p.tracks,
                        None => return,
                    },
                }
                .iter()
                .map(Saved::to_track)
                .collect();
                let queued = downloads::download_all(s, &tracks);
                if queued > 0 {
                    s.toast.show(format!("Đang tải {queued} bài về máy"));
                }
            },
        ),
    )
}

// ---------------------------------------------------------------- the track menu

/// `DownloadItem`: keep this track on the computer, stop doing so, or remove the copy.
pub(super) fn menu_entry(s: &State, t: &Theme, track: &Saved) -> El {
    let id = track.id.clone();
    let d = &s.downloads;
    if d.mark(&id) == Some(Mark::Saved) {
        return menu_item(
            t,
            "track-menu-download",
            Glyph::Trash,
            "Xóa bản đã tải",
            false,
        )
        .on_press(move |s: &mut State| {
            downloads::remove(s, &id);
            s.library.menu = None;
            s.toast.show("Đã xóa bản tải về");
        });
    }
    if d.mark(&id) == Some(Mark::Loading) {
        let label = match d.transfer(&id) {
            Some(transfer) => format!(
                "Hủy tải ({})",
                match transfer.label() {
                    l if l.is_empty() => "đang bắt đầu".to_owned(),
                    l => l,
                }
            ),
            None => "Hủy tải (đang chờ)".to_owned(),
        };
        return menu_item(t, "track-menu-download", Glyph::CircleX, &label, false).on_press(
            move |s: &mut State| {
                downloads::cancel(s, &id);
                s.library.menu = None;
                s.toast.show("Đã hủy tải");
            },
        );
    }
    let track = track.to_track();
    menu_item(
        t,
        "track-menu-download",
        Glyph::ArrowDownToLine,
        "Tải về để nghe offline",
        false,
    )
    .on_press(move |s: &mut State| {
        downloads::download(s, &track);
        s.library.menu = None;
    })
}
