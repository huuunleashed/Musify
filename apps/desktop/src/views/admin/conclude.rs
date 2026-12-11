//! Conclude (`apps/web/src/features/admin/ConcludeAdmin.tsx`): sending Musify Conclude, a
//! summary of the year, to everyone or to one account. The confirmation is a dialog
//! (`dialogs.rs`). The web's "Xem trước" opens the Conclude page, which this client does not
//! have, so it is not here.

use rune::{El, GridTrack, Tx, col, el, row, text};

use super::XL;
use super::ui::{Glyph, base, primary, section, select_field};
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
        .child(row().w_full().gap(8.0).flex_wrap().pt(8.0).child(primary(
            t,
            "admin-conclude-send",
            "Gửi",
            Some(Glyph::Send),
            ready,
            |s: &mut State, _: &mut Tx| admin::open_conclude(s),
        )));
    // What the recipients get: the web's first two paragraphs. Its third describes the preview.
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
