//! "Nhập playlist" (`apps/web/src/features/library/ImportPlaylist.tsx`): the panel that opens
//! over the playlists, to bring one in from a link, a pasted list of songs or a CSV file. Its
//! state and what it does are `importing.rs`.

use rune::{
    Align, Cursor, El, Family, TextDecoration, TextStyle, Tx, col, el, row, text, text_input,
};

use super::controls::segmented;
use super::glass_panel;
use super::library::{Glyph, base, button_font, glyph, sm, wash_button};
use crate::app::State;
use crate::art::Size;
use crate::glass::{Variant, mark};
use crate::importing::model::Wanted;
use crate::importing::{self, Pending, Phase, Source};
use crate::theme::{Theme, font, motion};
use crate::ui::{self, Icon, icon};

/// The window's breakpoints the panel's lists follow (`sm:grid-cols-2 xl:grid-cols-3`).
const SM: f32 = 640.0;
const XL: f32 = 1280.0;
/// The panel's padding (`p-5 sm:p-6`) on a desktop window.
const PAD: f32 = 24.0;

/// The web's example under the empty list box.
const EXAMPLE: &str =
    "1. Lạc Trôi - Sơn Tùng M-TP\nĐi Về Nhà | Đen, JustaTee\nPayphone by Maroon 5";

/// `text-xs`
fn xs() -> TextStyle {
    font::small().lh(16.0)
}

/// The primary button of the panel: `rounded-full bg-ink px-5 py-3 font-semibold text-on-ink
/// disabled:opacity-40`.
fn primary(t: &Theme, key: &str, label: &str, lead: Option<Glyph>, enabled: bool) -> El {
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .disabled(!enabled)
        .h(48.0)
        .px(20.0)
        .gap(8.0)
        .radius(24.0)
        .center_y()
        .fill(t.text)
        .opacity(if enabled { 1.0 } else { 0.4 });
    if enabled {
        button = button
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .press_scale(0.96)
            .press_motion(motion::snappy(), motion::snappy());
    }
    if let Some(g) = lead {
        button = button.child(glyph(g, 16.0, t.on_accent));
    }
    button.child(
        text(label.to_owned())
            .font(button_font())
            .color(t.on_accent),
    )
}

/// `FIELD`: `rounded-full bg-wash px-5 py-3`.
fn field(t: &Theme, edit: &rune::TextEdit, key: &str, label: &str) -> El {
    text_input(edit, base())
        .single_line()
        .align_y(Align::Center)
        .key(key.to_owned())
        .label(label.to_owned())
        .color(t.text)
        .w_full()
        .min_w(0.0)
        .h(48.0)
        .px(20.0)
        .radius(24.0)
        .fill(t.hover)
}

pub(super) fn panel(s: &State, avail: f32) -> El {
    let t = &s.theme;
    let i = &s.importer;
    let window = avail + 2.0 * super::PAGE_PAD;
    let inner = avail - 2.0 * PAD;
    let mut body = col().w_full().child(
        row()
            .w_full()
            .gap(16.0)
            .items_start()
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .child(
                        text("Nhập playlist")
                            .font(font::display_face(20.0, 700.0).lh(28.0))
                            .color(t.text)
                            .role("heading")
                            .level(2),
                    )
                    .child(
                        text("Từ YouTube, YouTube Music hoặc Spotify; hoặc dán danh sách bài, hoặc chọn tệp CSV.")
                            .font(sm())
                            .color(t.text2)
                            .wrap()
                            .w_full()
                            .mt(4.0),
                    ),
            )
            .child(
                el().key("import-close")
                    .role("button")
                    .label("Đóng")
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .size(40.0, 40.0)
                    .radius(20.0)
                    .center()
                    .hover_fill(t.press)
                    .on_press(|s: &mut State| importing::close(s))
                    .child(icon(Icon::Close, 20.0, t.text2)),
            ),
    );
    body = body.child(match &i.phase {
        Phase::Input | Phase::Reading => input(s),
        Phase::Preview(list) => preview(s, list, window, inner),
        Phase::Importing(_) => importing_phase(s),
        Phase::Done(done) => finished(s, done, window, inner),
    });
    if let Some(error) = &i.error {
        body = body.child(
            text(error.clone())
                .key("import-error")
                .role("alert")
                .font(sm())
                .color(t.danger)
                .wrap()
                .w_full()
                .mt(16.0),
        );
    }
    glass_panel(mark::IMPORT_PANEL, 28.0, Variant::Panel)
        .key("import-panel")
        .role("region")
        .label("Nhập playlist")
        .w_full()
        .child(body.padding(PAD))
}

// ---------------------------------------------------------------- choosing the source

fn input(s: &State) -> El {
    let t = &s.theme;
    let i = &s.importer;
    let reading = i.phase == Phase::Reading;
    let source = segmented(
        t,
        "import-source",
        "Nguồn",
        i.source,
        &[
            (Source::Link, "link", "Đường link"),
            (Source::Text, "text", "Danh sách bài"),
        ],
        importing::choose_source,
    );
    let form = match i.source {
        Source::Link => {
            let typed = !i.link.text.trim().is_empty();
            let enabled = typed && !reading;
            let mut read = primary(
                t,
                "import-read-link",
                if reading {
                    "Đang đọc…"
                } else {
                    "Đọc link"
                },
                Some(Glyph::Link2),
                enabled,
            );
            if enabled {
                read = read.on_press(|s: &mut State| importing::read_link(s));
            }
            row()
                .w_full()
                .gap(8.0)
                .child(
                    field(
                        t,
                        &i.link,
                        "import-link",
                        "Đường link playlist, album hoặc bài hát",
                    )
                    .placeholder(
                        "https://open.spotify.com/playlist/… hoặc youtube.com/playlist?list=…",
                        t.text3,
                    )
                    .max_len(2048)
                    .grow(1.0)
                    .shrink()
                    .on_edit(|s: &mut State| &mut s.importer.link)
                    .on_submit(|s: &mut State, _: &mut Tx| importing::read_link(s)),
                )
                .child(read)
        }
        Source::Text => {
            let typed = !i.text.text.trim().is_empty();
            let mono = TextStyle::new(14.0, 400.0).lh(20.0).family(Family::Mono);
            let area = el()
                .key("import-text-box")
                .w_full()
                .h(144.0)
                .px(20.0)
                .py(12.0)
                .radius(16.0)
                .fill(t.hover)
                .child(
                    rune::auto_grow(
                        text_input(&i.text, mono)
                            .return_inserts_newline(true)
                            .key("import-text")
                            .label("Mỗi dòng một bài")
                            .placeholder(EXAMPLE, t.text3)
                            .color(t.text)
                            .w_full()
                            .on_edit(|s: &mut State| &mut s.importer.text),
                        6,
                        6,
                    )
                    .min_h(120.0)
                    .max_h(120.0),
                );
            let mut read = primary(
                t,
                "import-read-text",
                "Đọc danh sách",
                Some(Glyph::ListPlus),
                typed,
            );
            if typed {
                read = read.on_press(|s: &mut State| importing::read_text(s));
            }
            col()
                .w_full()
                .gap(8.0)
                .child(text("Mỗi dòng một bài").font(xs()).color(t.text2))
                .child(area)
                .child(
                    row().flex_wrap().gaps(8.0, 8.0).child(read).child(
                        wash_button(t, "import-choose-csv", "Chọn tệp CSV", Some(Glyph::FileUp))
                            .on_press(|_: &mut State, tx: &mut Tx| importing::choose_csv(tx)),
                    ),
                )
        }
    };
    col()
        .w_full()
        .gap(16.0)
        .mt(20.0)
        .child(el().w(320.0).child(source))
        .child(form)
}

// ---------------------------------------------------------------- the list read

/// What a list says it holds, at most nine lines of it, in as many columns as the window has
/// room for (`grid gap-x-6 gap-y-1 text-sm text-ink-2 sm:grid-cols-2 xl:grid-cols-3`).
fn lines(t: &Theme, key: &str, items: Vec<String>, window: f32, inner: f32) -> El {
    let columns = if window >= XL {
        3
    } else if window >= SM {
        2
    } else {
        1
    };
    let cell = ((inner - 24.0 * (columns as f32 - 1.0)) / columns as f32).floor();
    let mut out = col().key(key.to_owned()).w_full().gap(4.0);
    for chunk in items.chunks(columns) {
        let mut line = row().w_full().gap(24.0);
        for item in chunk {
            line = line.child(
                text(item.clone())
                    .font(sm())
                    .color(t.text2)
                    .truncate()
                    .w(cell),
            );
        }
        out = out.child(line);
    }
    out
}

fn preview(s: &State, list: &Pending, window: f32, inner: f32) -> El {
    let t = &s.theme;
    let i = &s.importer;
    let total = list.ready.len() + list.wanted.len();
    let mut count = format!("{total} bài từ {}", list.origin);
    if !list.wanted.is_empty() {
        if list.ready.is_empty() {
            count.push_str(" · sẽ được tìm trên YouTube");
        } else {
            count.push_str(&format!(
                " · {} bài sẽ được tìm trên YouTube",
                list.wanted.len()
            ));
        }
    }
    let side = if window >= SM { 96.0 } else { 80.0 };
    let named = !i.name.text.trim().is_empty();
    let mut out = col().w_full().mt(20.0).child(
        row()
            .w_full()
            .gap(16.0)
            .center_y()
            .child(ui::cover(s, list.cover.as_deref(), side, 10.0, Size::Tile))
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .child(text("Tên playlist").font(xs()).color(t.text2))
                    .child(
                        field(t, &i.name, "import-name", "Tên playlist")
                            .max_len(80)
                            .mt(4.0)
                            .on_edit(|s: &mut State| &mut s.importer.name)
                            .on_submit(|s: &mut State, _: &mut Tx| importing::start(s)),
                    )
                    .child(text(count).font(sm()).color(t.text2).mt(8.0).truncate()),
            ),
    );
    if let Some(note) = &list.note {
        let mut line = col()
            .key("import-note")
            .w_full()
            .padding(16.0)
            .py(12.0)
            .radius(16.0)
            .fill(t.hover)
            .mt(16.0)
            .child(text(note.clone()).font(sm()).color(t.text).wrap().w_full());
        if let Some(url) = list.convert_url.clone() {
            line = line.child(
                text("Chuyển playlist sang YouTube")
                    .key("import-convert")
                    .role("link")
                    .label("Chuyển playlist sang YouTube")
                    .focusable(true)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .font(font::medium())
                    .color(t.text)
                    .text_decoration(TextDecoration::underline(
                        0.."Chuyển playlist sang YouTube".len(),
                    ))
                    .mt(4.0)
                    .on_press(move |_: &mut State, tx: &mut Tx| {
                        if let Err(e) = tx.open_url(&url) {
                            eprintln!("musify: could not open the link: {e}");
                        }
                    }),
            );
        }
        out = out.child(line);
    }
    let described: Vec<String> = list
        .ready
        .iter()
        .map(|t| format!("{} — {}", t.title, t.artist))
        .chain(list.wanted.iter().map(Wanted::describe))
        .take(9)
        .collect();
    out = out.child(lines(t, "import-lines", described, window, inner).mt(16.0));
    let mut start = primary(t, "import-start", "Nhập vào playlist mới", None, named);
    if named {
        start = start.on_press(|s: &mut State| importing::start(s));
    }
    out.child(
        row()
            .flex_wrap()
            .gaps(8.0, 8.0)
            .mt(20.0)
            .child(start)
            .child(
                wash_button(t, "import-another-source", "Chọn nguồn khác", None)
                    .on_press(|s: &mut State| importing::reset(s)),
            ),
    )
}

// ---------------------------------------------------------------- while it searches

fn importing_phase(s: &State) -> El {
    let t = &s.theme;
    let progress = s.importer.progress();
    let share = if progress.total == 0 {
        0.0
    } else {
        progress.done as f32 / progress.total as f32
    };
    col()
        .key("import-progress")
        .role("status")
        .w_full()
        .mt(20.0)
        .child(
            row()
                .child(
                    text(format!(
                        "Đang tìm trên YouTube: {}/{} bài",
                        progress.done, progress.total
                    ))
                    .font(TextStyle::new(16.0, 500.0).lh(24.0))
                    .color(t.text),
                )
                .child(
                    text(format!(" · đã thấy {}", progress.found))
                        .font(base())
                        .color(t.text2),
                ),
        )
        .child(
            el().w_full()
                .h(6.0)
                .radius(3.0)
                .fill(t.hover)
                .mt(12.0)
                .a11y_hidden()
                .child(el().h_full().w_frac(share).radius(3.0).fill(t.accent)),
        )
        .child(
            wash_button(t, "import-stop", "Dừng và giữ các bài đã tìm thấy", None)
                .self_start()
                .mt(16.0)
                .on_press(|s: &mut State| importing::stop(s)),
        )
}

// ---------------------------------------------------------------- when it is done

fn finished(s: &State, done: &importing::Done, window: f32, inner: f32) -> El {
    let t = &s.theme;
    let head = format!(
        "{}Đã thêm {}/{} bài vào “{}”.",
        if done.stopped { "Đã dừng. " } else { "" },
        done.added,
        done.total,
        done.name
    );
    let mut out = col()
        .key("import-done")
        .role("status")
        .w_full()
        .mt(20.0)
        .child(
            text(head)
                .font(TextStyle::new(16.0, 500.0).lh(24.0))
                .color(t.text)
                .wrap()
                .w_full(),
        );
    if !done.missing.is_empty() {
        let open = done.missing_open;
        out = out.child(
            row()
                .key("import-missing-toggle")
                .role("button")
                .label(format!("Không tìm thấy {} bài", done.missing.len()))
                .expanded(open)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .self_start()
                .gap(6.0)
                .center_y()
                .mt(12.0)
                .on_press(|s: &mut State| {
                    if let Phase::Done(done) = &mut s.importer.phase {
                        done.missing_open = !done.missing_open;
                    }
                })
                .child(glyph(
                    if open {
                        Glyph::Chevron
                    } else {
                        Glyph::ChevronRight
                    },
                    14.0,
                    t.text2,
                ))
                .child(
                    text(format!("Không tìm thấy {} bài", done.missing.len()))
                        .font(sm())
                        .color(t.text2),
                ),
        );
        if open {
            let items: Vec<String> = done.missing.iter().map(Wanted::describe).collect();
            out = out.child(lines(t, "import-missing", items, window, inner).mt(8.0));
        }
    }
    let id = done.playlist.clone();
    out.child(
        row()
            .flex_wrap()
            .gaps(8.0, 8.0)
            .mt(20.0)
            .child(
                primary(t, "import-open", "Mở playlist", None, true)
                    .role("link")
                    .on_press(move |s: &mut State, tx: &mut Tx| s.open_library_playlist(&id, tx)),
            )
            .child(
                wash_button(t, "import-again", "Nhập danh sách khác", None)
                    .on_press(|s: &mut State| importing::reset(s)),
            ),
    )
}
