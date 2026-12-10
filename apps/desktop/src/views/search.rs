//! Tìm kiếm: the floating glass search bar, and results as they arrive.

use rune::{El, col, el, row, text, text_input};

use super::glass_panel;
use crate::api::TopResult;
use crate::app::{Load, State};
use crate::art::Size;
use crate::glass::{Variant, mark};
use crate::theme::font;
use crate::ui::{Icon, cover, icon, icon_button, track_row};

/// The search field, a glass capsule at the head of the page, centred.
fn search_bar(s: &State) -> El {
    let t = &s.theme;
    let field = text_input(&s.query, font::body())
        .key("search-field")
        .label("Tìm bài hát, nghệ sĩ")
        .placeholder("Tìm bài hát, nghệ sĩ…", t.text3)
        .color(t.text)
        .grow(1.0)
        .shrink()
        .on_edit(|s: &mut State| &mut s.query)
        .on_input_change(|s: &mut State, _| s.query_changed())
        .on_submit(|s: &mut State, _| s.query_changed());
    let mut inner = row()
        .w_full()
        .h_full()
        .px(16.0)
        .gap(10.0)
        .center_y()
        .child(icon(Icon::Search, 18.0, t.text2))
        .child(field);
    if !s.query.text.is_empty() {
        inner = inner.child(
            icon_button("search-clear", "Xoá", Icon::Close, 30.0, t).on_press(|s: &mut State| {
                s.query.replace_text("");
                s.query_changed();
            }),
        );
    }
    el().key("search-bar-wrap").w_full().h(52.0).center().child(
        glass_panel(mark::SEARCH, 26.0, Variant::Regular)
            .key("search-bar")
            .w_full()
            .max_w(620.0)
            .h(52.0)
            .child(inner),
    )
}

pub fn search(s: &State, _window_w: f32) -> El {
    let t = &s.theme;
    let q = s.query.text.trim();
    let head = text(if q.is_empty() {
        "Tìm kiếm".to_owned()
    } else {
        format!("Kết quả cho “{q}”")
    })
    .font(font::display())
    .color(t.text)
    .role("heading")
    .level(1);
    let body = match &s.search {
        Load::Idle => text("Gõ tên bài hát hoặc nghệ sĩ vào ô phía trên.")
            .font(font::body())
            .color(t.text2)
            .key("search-hint"),
        Load::Loading => text("Đang tìm…")
            .font(font::body())
            .color(t.text3)
            .key("search-loading")
            .role("status"),
        Load::Failed(msg) => text(msg.clone())
            .font(font::body())
            .color(t.text2)
            .wrap()
            .key("search-error")
            .role("alert"),
        Load::Ready(page) if page.results.is_empty() => {
            text("Không tìm thấy bài nào. Thử từ khoá khác nhé.")
                .font(font::body())
                .color(t.text2)
                .key("search-empty")
        }
        Load::Ready(page) => {
            let mut list = col().key("search-list").w_full().gap(2.0);
            for i in 0..page.results.len() {
                list = list.child(track_row(s, "search", &page.results, i));
            }
            let mut out = col().w_full().gap(26.0);
            if let Some(top) = top_result(s, page.top_result.as_ref()) {
                out = out.child(top);
            }
            out.child(
                col()
                    .w_full()
                    .gap(10.0)
                    .child(
                        text("Bài hát")
                            .font(font::title())
                            .color(t.text)
                            .role("heading")
                            .level(2),
                    )
                    .child(list),
            )
        }
    };
    col()
        .w_full()
        .gap(24.0)
        .child(search_bar(s))
        .child(head)
        .child(body)
}

fn top_result(s: &State, top: Option<&TopResult>) -> Option<El> {
    let t = &s.theme;
    let (art, title, subtitle, playable) = match top? {
        TopResult::Artist { artist } => (
            artist.thumbnail.clone(),
            artist.name.clone(),
            artist
                .subtitle
                .clone()
                .or_else(|| artist.subscribers.clone())
                .unwrap_or_else(|| "Nghệ sĩ".into()),
            false,
        ),
        TopResult::Track { track } => (
            track.thumbnail.clone(),
            track.title.clone(),
            track.artist.clone(),
            true,
        ),
    };
    let mut card = glass_panel(mark::TOP_RESULT, 22.0, Variant::Panel)
        .key("top-result")
        .w_full()
        .max_w(560.0)
        .h(152.0)
        .child(
            row()
                .w_full()
                .h_full()
                .padding(18.0)
                .gap(18.0)
                .center_y()
                .child(cover(
                    s,
                    art.as_deref(),
                    116.0,
                    if playable { 14.0 } else { 58.0 },
                    Size::Cover,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .gap(6.0)
                        .child(text("Kết quả hàng đầu").font(font::tiny()).color(t.text3))
                        .child(text(title).font(font::title()).color(t.text).truncate())
                        .child(text(subtitle).font(font::body()).color(t.text2).truncate()),
                ),
        );
    if playable {
        card = card
            .role("button")
            .label("Phát kết quả hàng đầu")
            .focusable(true)
            .press_on_return()
            .cursor(rune::Cursor::Pointer)
            .press_scale(0.99)
            .on_press(|s: &mut State| s.play_from("top", 0));
    }
    Some(card)
}
