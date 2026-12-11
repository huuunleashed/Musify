//! Conclude (`apps/web/src/features/admin/ConcludeAdmin.tsx`): sending Musify Conclude, a
//! summary of the year, to everyone or to one account. The confirmation is a dialog
//! (`dialogs.rs`). "Xem trước" opens the Conclude page on the server's own summary of the
//! account chosen, as it will go out.

use rune::{El, GridTrack, Tx, col, el, row, text};

use super::XL;
use super::ui::{Glyph, base, button, primary, section, select_field};
use crate::admin::{self, Pick, Tab};
use crate::app::State;

pub fn conclude(s: &State, width: f32) -> El {
    let t = &s.theme;
    let query = &s.admin.recipients;
    if let Some(error) = &query.error {
        return crate::ui::error_notice(
            "admin-conclude-error",
            "Không tải được danh sách người nhận",
            error,
            t,
            |s: &mut State| admin::retry(s, Tab::Conclude),
        );
    }
    let loading = query.pending();
    let forms = &s.admin.forms;
    let shown = |pick: Pick| {
        admin::select_options(s, pick)
            .into_iter()
            .find(|(value, _)| *value == admin::select_value(s, pick))
            .map(|(_, label)| label)
            .unwrap_or_default()
    };
    let ready = !loading && !s.admin.recipients().is_empty();
    // The preview is of the account chosen, else of the first there is: the list of recipients
    // does not depend on the year, the preview does.
    let chosen = s
        .admin
        .recipients()
        .iter()
        .find(|r| r.id == forms.conclude.target);
    let first = s.admin.recipients().first();
    let previewing = chosen.or(first).map(|r| r.id.clone());
    let preview_label = format!(
        "Xem trước{}",
        match (chosen, first) {
            (None, Some(who)) => format!(
                " ({})",
                if who.full_name.is_empty() {
                    "người đầu tiên"
                } else {
                    who.full_name.as_str()
                }
            ),
            _ => String::new(),
        }
    );
    let year = forms.conclude.year;
    let form = col()
        .key("admin-conclude-form")
        .w_full()
        .padding(24.0)
        .gap(16.0)
        .radius(24.0)
        .fill(t.hover)
        .child(select_field(
            t,
            Pick::ConcludeYear,
            &shown(Pick::ConcludeYear),
            forms.select == Some(Pick::ConcludeYear),
            true,
        ))
        .child(select_field(
            t,
            Pick::ConcludeTarget,
            &shown(Pick::ConcludeTarget),
            forms.select == Some(Pick::ConcludeTarget),
            !loading,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .pt(8.0)
                .child(button(
                    t,
                    "admin-conclude-preview",
                    &preview_label,
                    Some(Glyph::Eye),
                    previewing.is_some(),
                    move |s: &mut State, _: &mut Tx| {
                        if let Some(user) = previewing.clone() {
                            crate::conclude::open(s, crate::conclude::At::preview(user, year));
                        }
                    },
                ))
                .child(primary(
                    t,
                    "admin-conclude-send",
                    "Gửi",
                    Some(Glyph::Send),
                    ready,
                    |s: &mut State, _: &mut Tx| admin::open_conclude(s),
                )),
        );
    // What the recipients get, and what "Xem trước" shows.
    let says = col()
        .key("admin-conclude-says")
        .w_full()
        .gap(12.0)
        .child(
            text(
                "Mỗi người nhận một thông báo riêng tóm tắt năm đã chọn: số lượt nghe, thời gian \
                 nghe, bài và nghệ sĩ nghe nhiều nhất. Thông báo có nút mở Musify Conclude của \
                 năm đó.",
            )
            .font(base())
            .color(t.text2)
            .wrap(),
        )
        .child(
            text(
                "Cả bản tóm tắt lẫn trang Musify Conclude đều tính từ lượt nghe máy chủ ghi nhận \
                 khi họ đã đăng nhập, trên mọi thiết bị. Người nghe còn xem được Conclude từng \
                 tháng.",
            )
            .font(base())
            .color(t.text2)
            .wrap(),
        )
        .child(
            text(
                "“Xem trước” mở Conclude của năm đó dựng từ bản tóm tắt của máy chủ cho người \
                 được chọn, đúng như khi gửi.",
            )
            .font(base())
            .color(t.text2)
            .wrap(),
        );
    let columns = if width >= XL {
        vec![GridTrack::fixed(448.0), GridTrack::new(0.0, 1.0)]
    } else {
        vec![GridTrack::new(0.0, 1.0)]
    };
    el().key("admin-conclude")
        .w_full()
        .grid_columns(&columns)
        .gaps(40.0, 48.0)
        .child(section(
            t,
            "admin-conclude-section",
            "Gửi Musify Conclude năm",
            form,
        ))
        .child(section(
            t,
            "admin-conclude-says-section",
            "Người nhận thấy gì",
            says,
        ))
}
