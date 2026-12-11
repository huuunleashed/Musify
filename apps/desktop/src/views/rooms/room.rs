//! Inside a room: what is on, what is next, who is here, and the conversation
//! (`RoomView.tsx`).

use rune::{Cursor, El, Tx, col, el, row, text};

use super::add_tracks::add_tracks;
use super::chat::chat;
use super::ui::{
    self, Glyph, base, base_medium, display, glyph, sm, sm_medium, sm_semibold, xs, xs_tabular,
};
use super::{PAGE_PAD, WIDE, mark, queue};
use crate::account::model::format_clock;
use crate::app::State;
use crate::glass::{Optics, Variant};
use crate::player::Sharing;
use crate::rooms::protocol::{
    MAX_ROOM_NAME_LENGTH, Member, SettingsPatch, Suggestion, from_room_track,
};
use crate::rooms::state::RoomState;
use crate::rooms::{self, Confirm, Tab};
use crate::theme::{font, motion};
use crate::ui::{cover, playing_bars};
use crate::views::glass_panel_with;

const HISTORY_SHOWN: usize = 12;
const MEMBERS_SHOWN: usize = 5;

/// `lg:grid-cols-[minmax(0,1fr)_22rem] xl:…26rem 2xl:…32rem`, with `gap-x-12` and `2xl:gap-x-16`.
fn aside(width: f32) -> (f32, f32) {
    if width >= 1536.0 {
        (512.0, 64.0)
    } else if width >= 1280.0 {
        (416.0, 48.0)
    } else {
        (352.0, 48.0)
    }
}

pub(super) fn room(s: &State, width: f32, height: f32) -> El {
    let Some(live) = &s.rooms.live else {
        return el().key("room-none");
    };
    let t = &s.theme;
    let avail = (width - 2.0 * PAGE_PAD).max(320.0);
    let wide = width >= WIDE;
    let (side_w, gap) = aside(width);
    let main_w = if wide { avail - side_w - gap } else { avail };
    let is_host = s.rooms.is_host();

    // The tabs the room has: the chat is one only where it does not stand beside the rest.
    let mut tabs: Vec<(Tab, String)> = vec![
        (
            Tab::Queue,
            format!(
                "Hàng chờ{}",
                if live.queue.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", live.queue.len())
                }
            ),
        ),
        (
            Tab::Suggestions,
            format!(
                "Đề xuất{}",
                if live.suggestions.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", live.suggestions.len())
                }
            ),
        ),
    ];
    if !wide {
        tabs.push((
            Tab::Chat,
            format!(
                "Trò chuyện{}",
                if s.rooms.unread > 0 {
                    format!(" · {} mới", s.rooms.unread)
                } else {
                    String::new()
                }
            ),
        ));
    }
    tabs.push((Tab::People, format!("Mọi người · {}", live.members.len())));
    if is_host {
        tabs.push((Tab::Settings, "Cài đặt".to_owned()));
    }
    // The chosen tab can disappear: the window widens, or the host role moves on.
    let tab = if tabs.iter().any(|(id, _)| *id == s.rooms.ui.tab) {
        s.rooms.ui.tab
    } else {
        Tab::Queue
    };

    let mut tab_row = row()
        .key("room-tabs")
        .role("group")
        .label("Nội dung của phòng")
        .w_full()
        .mt(40.0)
        .gap(4.0);
    for (id, label) in tabs {
        let on = tab == id;
        tab_row = tab_row.child(
            row()
                .key(format!("room-tab-{id:?}").to_lowercase())
                .role("button")
                .label(label.clone())
                .checked(on)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(36.0)
                .px(16.0)
                .center_y()
                .radius(18.0)
                .fill(if on { t.text } else { t.hover })
                .hover_group()
                .on_press(move |s: &mut State, tx: &mut Tx| show_tab(s, id, tx))
                .child(
                    text(label)
                        .font(sm_medium())
                        .color(if on { t.on_accent } else { t.text2 })
                        .group_color(if on { t.on_accent } else { t.text }),
                ),
        );
    }

    let body = match tab {
        Tab::Queue => col()
            .w_full()
            .child(add_tracks(s))
            .child(queue::room_queue(s, "room-queue").mt(24.0))
            .child(history(s, live)),
        Tab::Suggestions => suggestions(s, live),
        Tab::Chat => chat(s, (height - 264.0).max(256.0)),
        Tab::People => people(s, live),
        Tab::Settings => settings(s, live),
    };
    let main = col()
        .key("room-main")
        .w(main_w)
        .child(header(s, live, width))
        .child(now_in_room(s, live))
        .child(tab_row)
        .child(body.mt(24.0));
    if !wide {
        return col().key("room").w_full().child(main);
    }
    // Wide windows keep the conversation beside everything else, level with the title, so it
    // is whole without scrolling.
    let aside = col()
        .key("room-aside")
        .role("complementary")
        .label("Trò chuyện")
        .w(side_w)
        .sticky_top(crate::views::TITLEBAR + 20.0)
        .child(
            text("Trò chuyện")
                .font(sm_semibold())
                .color(t.text2)
                .role("heading")
                .level(2),
        )
        .child(chat(s, (height - 264.0).max(256.0)).mt(8.0));
    row()
        .key("room")
        .w_full()
        .gap(gap)
        .items_start()
        .child(main)
        .child(aside)
}

/// A tab was pressed. The name field of "Cài đặt" starts from the room's own, as it does where
/// the web mounts it. The chat, a tab of its own on a narrow window, is brought to the middle of
/// the window, field and all, as the web scrolls the tabs up to it.
fn show_tab(s: &mut State, tab: Tab, tx: &mut Tx) {
    if tab == Tab::Chat {
        tx.scroll_center("room-chat");
    }
    if tab == Tab::Settings {
        let name = s
            .rooms
            .live
            .as_ref()
            .map(|l| l.room.settings.name.clone())
            .unwrap_or_default();
        s.rooms.ui.rename.replace_text(name);
    }
    s.rooms.ui.tab = tab;
}

// ---------------------------------------------------------------- the header

fn header(s: &State, live: &RoomState, width: f32) -> El {
    let t = &s.theme;
    let room = &live.room;
    let size = (width * 0.06).clamp(36.0, 68.0).round();
    let mut head = col()
        .key("room-header")
        .w_full()
        .child(
            text(format!(
                "Phòng {} · {}",
                room.code,
                if room.settings.is_public {
                    "công khai"
                } else {
                    "riêng tư"
                }
            ))
            .font(sm_medium().features("'tnum' 1"))
            .color(t.text2),
        )
        .child(
            text(room.settings.name.clone())
                .font(font::display_face(size, 800.0).lh((size * 0.95).round()))
                .color(t.text)
                .role("heading")
                .level(1)
                .wrap()
                .mt(4.0),
        );
    if s.rooms.connection == rooms::Connection::Reconnecting {
        head = head.child(
            text("Mất kết nối, đang nối lại với phòng…")
                .key("room-reconnecting")
                .role("status")
                .font(sm())
                .color(t.warn)
                .mt(12.0),
        );
    }
    // Up to five faces, overlapping, and how many are listening.
    let shown = live.members.len().min(MEMBERS_SHOWN);
    let mut faces = row().key("room-faces").h(36.0);
    for (i, member) in live.members.iter().take(shown).enumerate() {
        let last = i + 1 == shown;
        faces = faces.child(
            el().w(if last { 36.0 } else { 28.0 }).h(36.0).child(
                // `ring-2 ring-canvas`: a ring of the page's colour around each face.
                el().pin(Some(-2.0), Some(-2.0), None, None)
                    .size(40.0, 40.0)
                    .radius(20.0)
                    .fill(t.bg)
                    .center()
                    .a11y_hidden()
                    .child(ui::avatar_of(
                        s,
                        &member.person,
                        36.0,
                        font::tiny().tracking(0.0),
                    )),
            ),
        );
    }
    let who = row().gap(12.0).center_y().child(faces).child(
        text(format!("{} người đang nghe", live.members.len()))
            .font(sm())
            .color(t.text2),
    );
    let code = room.code.clone();
    let buttons = row()
        .gap(8.0)
        .flex_wrap()
        .child(ui::quiet(
            t,
            "room-invite",
            "Mời bạn bè",
            Some(Glyph::Link),
            move |s: &mut State, tx: &mut Tx| invite(s, tx, &code),
        ))
        .child(ui::quiet(
            t,
            "room-leave",
            "Rời phòng",
            Some(Glyph::LogOut),
            |s: &mut State, _: &mut Tx| rooms::leave(s),
        ));
    head.child(
        row()
            .w_full()
            .mt(20.0)
            .flex_wrap()
            .gaps(12.0, 16.0)
            .center_y()
            .child(who)
            .child(buttons),
    )
}

/// "Mời bạn bè": the link to the room goes to the clipboard, and if that cannot be done the
/// code is shown (`invite`). The link is the server's own address, which serves the web app.
fn invite(s: &mut State, tx: &mut Tx, code: &str) {
    let link = format!("{}/rooms/{code}", s.api.origin());
    let code = code.to_owned();
    tx.copy_then(link, move |s: &mut State, result, _: &mut Tx| {
        if result.is_ok() {
            s.toast.show("Đã sao chép link mời");
        } else {
            s.toast.show(format!("Mã phòng: {code}"));
        }
    });
}

// ---------------------------------------------------------------- what is on

/// What the room is listening to, and whether this listener is with it (`NowInRoom`).
fn now_in_room(s: &State, live: &RoomState) -> El {
    let t = &s.theme;
    let leads = s.rooms.sharing() == Sharing::Leading;
    let Some(track) = &live.playback.track else {
        return col()
            .key("room-now")
            .role("region")
            .label("Đang phát trong phòng")
            .w_full()
            .mt(40.0)
            .child(
                text("Phòng chưa phát bài nào")
                    .font(display(24.0, 32.0))
                    .color(t.text),
            )
            .child(
                text(if leads {
                    "Phát một bài bất kỳ trong Musify, cả phòng sẽ nghe cùng bạn."
                } else {
                    "Chờ chủ phòng chọn bài, hoặc tìm một bài bên dưới để gửi cho phòng."
                })
                .font(base())
                .color(t.text2)
                .wrap()
                .mt(8.0),
            );
    };
    let room_plays = live.playback.is_playing;
    let hearing = s.playback.is_playing() && s.playback.current().is_some_and(|c| c.id == track.id);
    let thumb = (!track.thumbnail.is_empty()).then_some(track.thumbnail.as_str());
    let art = row()
        .key("room-now-cover")
        .role("button")
        .label(format!("Mở trình phát: {}", track.title))
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .hover_group()
        .on_press(crate::now_playing::open)
        .child(
            cover(s, thumb, 128.0, 16.0, crate::art::Size::Tile)
                .group_scale(1.03)
                .group_motion(motion::grow(), motion::grow()),
        );
    let status = if room_plays && !hearing {
        glass_panel_with(
            mark::PRIMARY,
            20.0,
            Variant::Tinted,
            Optics::with(12.0, 16.0),
        )
        .key("room-resync")
        .role("button")
        .label("Nghe cùng phòng")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .self_start()
        .h(40.0)
        .press_scale(0.95)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(rooms::resync)
        .child(
            row().h_full().px(20.0).center_y().child(
                text("Nghe cùng phòng")
                    .font(sm_semibold())
                    .color(t.on_accent),
            ),
        )
    } else if room_plays {
        row()
            .key("room-status")
            .role("status")
            .gap(10.0)
            .center_y()
            .h(40.0)
            .child(playing_bars(true, t))
            .child(
                text(if leads {
                    "Cả phòng đang nghe theo bạn"
                } else {
                    "Bạn đang nghe cùng phòng"
                })
                .font(sm())
                .color(t.text2),
            )
    } else {
        row()
            .key("room-status")
            .role("status")
            .h(40.0)
            .center_y()
            .child(
                text(if leads {
                    "Đang tạm dừng. Nhấn phát để cả phòng nghe tiếp."
                } else {
                    "Phòng đang tạm dừng."
                })
                .font(sm())
                .color(t.text2),
            )
    };
    row()
        .key("room-now")
        .role("region")
        .label("Đang phát trong phòng")
        .w_full()
        .mt(40.0)
        .gap(20.0)
        .center_y()
        .child(art)
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    text(track.title.clone())
                        .font(display(30.0, 36.0))
                        .color(t.text)
                        .wrap(),
                )
                .child(
                    text(track.artist.clone())
                        .font(base())
                        .color(t.text2)
                        .truncate()
                        .mt(4.0),
                )
                .child(el().h(12.0))
                .child(status),
        )
}

/// What has played before (`History`): whoever leads the room can bring a track back.
fn history(s: &State, live: &RoomState) -> El {
    let t = &s.theme;
    let current = live.playback.track.as_ref().map(|t| t.id.as_str());
    // The newest entry is the track that is on now.
    let played: Vec<_> = live
        .history
        .iter()
        .enumerate()
        .filter(|(i, entry)| !(*i == 0 && Some(entry.track.id.as_str()) == current))
        .map(|(_, entry)| entry)
        .collect();
    if played.is_empty() {
        return el().key("room-history-none");
    }
    let leads = s.rooms.sharing() == Sharing::Leading;
    let mut list = el()
        .key("room-history-list")
        .w_full()
        .mt(8.0)
        .auto_fill_columns(400.0)
        .gaps(0.0, 32.0);
    for entry in played.into_iter().take(HISTORY_SHOWN) {
        let by = entry
            .played_by
            .as_ref()
            .map(|p| format!(" · {} phát", p.name))
            .unwrap_or_default();
        let content = row()
            .w_full()
            .min_w(0.0)
            .px(8.0)
            .py(6.0)
            .gap(12.0)
            .center_y()
            .child(ui::track_cell(
                s,
                &entry.track,
                format!("{}{by}", entry.track.artist),
                None,
            ))
            .child(
                text(format_clock(entry.played_at as i64))
                    .font(xs_tabular())
                    .color(t.text3),
            );
        let key = format!("room-history-{}", entry.id);
        list = list.child(if leads {
            let track = from_room_track(&entry.track);
            let label = format!("Phát lại {} cho cả phòng", entry.track.title);
            content
                .key(key)
                .role("button")
                .label(label)
                .focusable(true)
                .press_on_return()
                .cursor(Cursor::Pointer)
                .radius(12.0)
                .hover_fill(t.hover)
                .on_press(move |s: &mut State| play_here(s, &track))
        } else {
            content.key(key).radius(12.0)
        });
    }
    col()
        .key("room-history")
        .w_full()
        .mt(40.0)
        .child(
            text("Đã phát")
                .font(sm_semibold())
                .color(t.text2)
                .role("heading")
                .level(2),
        )
        .child(list)
}

/// Brings a track back for the whole room: it plays next to what is playing, in the listener's
/// own queue (`play(track)`).
fn play_here(s: &mut State, track: &crate::api::Track) {
    let api = s.api.clone();
    s.playback.play_next(&api, track.clone());
    if let Some(at) = s.playback.queue.iter().position(|q| q.id == track.id) {
        s.want_cover(track);
        s.playback.play_at(&api, at);
    }
}

// ---------------------------------------------------------------- suggestions

fn suggestions(s: &State, live: &RoomState) -> El {
    let t = &s.theme;
    if live.suggestions.is_empty() {
        return text(if live.room.settings.require_approval_for_requests {
            "Chưa có đề xuất nào. Bài khách gửi sẽ chờ ở đây cho tới khi chủ phòng đồng ý."
        } else {
            "Phòng này không duyệt bài: bài mọi người gửi vào thẳng hàng chờ."
        })
        .key("room-suggestions-none")
        .font(base())
        .color(t.text2)
        .wrap();
    }
    let user = s.rooms.user_id.as_deref();
    let is_host = s.rooms.is_host();
    let mut list = el()
        .key("room-suggestions")
        .w_full()
        .auto_fill_columns(400.0)
        .gaps(0.0, 32.0);
    for suggestion in &live.suggestions {
        list = list.child(suggestion_row(s, suggestion, user, is_host));
    }
    list
}

fn suggestion_row(s: &State, suggestion: &Suggestion, user: Option<&str>, is_host: bool) -> El {
    let t = &s.theme;
    let id = suggestion.id.clone();
    let title = suggestion.track.title.clone();
    let voted = user.is_some_and(|u| suggestion.votes.iter().any(|v| v == u));
    let by = suggestion
        .by
        .as_ref()
        .map(|p| format!(" · {} đề xuất", p.name))
        .unwrap_or_default();
    let mut line = row()
        .key(format!("room-suggestion-{id}"))
        .w_full()
        .min_w(0.0)
        .gap(4.0)
        .center_y()
        .radius(12.0)
        .child(
            row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .px(8.0)
                .py(6.0)
                .child(ui::track_cell(
                    s,
                    &suggestion.track,
                    format!("{}{by}", suggestion.track.artist),
                    Some(&suggestion.note),
                )),
        );
    let vote_id = id.clone();
    line = line.child(
        row()
            .key(format!("room-vote-{id}"))
            .role("button")
            .label(format!(
                "Bình chọn cho {title}, hiện có {} phiếu",
                suggestion.votes.len()
            ))
            .checked(voted)
            .focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .h(40.0)
            .px(12.0)
            .gap(6.0)
            .center_y()
            .radius(20.0)
            .hover_fill(t.press)
            .press_scale(0.94)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(move |s: &mut State| rooms::vote(s, &vote_id))
            .child(glyph(
                Glyph::ThumbsUp,
                16.0,
                if voted { t.accent } else { t.text2 },
                voted,
            ))
            .child(
                text(suggestion.votes.len().to_string())
                    .font(sm_semibold().features("'tnum' 1"))
                    .color(if voted { t.accent } else { t.text2 }),
            ),
    );
    if is_host {
        let approve = id.clone();
        line = line.child(ui::icon_button(
            t,
            &format!("room-approve-{id}"),
            &format!("Đồng ý cho {title} vào hàng chờ"),
            Glyph::Check,
            move |s: &mut State, _: &mut Tx| rooms::approve(s, &approve),
        ));
    }
    if is_host || suggestion.by.as_ref().map(|p| p.id.as_str()) == user {
        let dismiss = id.clone();
        line = line.child(ui::icon_button(
            t,
            &format!("room-dismiss-{id}"),
            &if is_host {
                format!("Từ chối {title}")
            } else {
                format!("Rút đề xuất {title}")
            },
            Glyph::Close,
            move |s: &mut State, _: &mut Tx| rooms::dismiss(s, &dismiss),
        ));
    }
    line
}

// ---------------------------------------------------------------- people

fn people(s: &State, live: &RoomState) -> El {
    let user = s.rooms.user_id.as_deref();
    let is_host = s.rooms.is_host();
    let mut list = el()
        .key("room-people")
        .w_full()
        .auto_fill_columns(352.0)
        .gaps(0.0, 32.0);
    for member in &live.members {
        list = list.child(person_row(s, member, user, is_host));
    }
    list
}

fn person_row(s: &State, member: &Member, user: Option<&str>, is_host: bool) -> El {
    let t = &s.theme;
    let me = user == Some(member.id());
    let mut name = row().child(
        text(member.name().to_owned())
            .font(base_medium())
            .color(t.text)
            .truncate(),
    );
    if me {
        name = name.child(text(" (bạn)").font(base_medium()).color(t.text2));
    }
    let mut col_name = col().grow(1.0).shrink().min_w(0.0).child(name);
    if member.is_host {
        col_name = col_name.child(text("Chủ phòng").font(xs()).color(t.text2));
    }
    let mut line = row()
        .key(format!("room-person-{}", member.id()))
        .w_full()
        .min_h(56.0)
        .px(8.0)
        .py(6.0)
        .gap(12.0)
        .center_y()
        .child(ui::avatar_of(s, &member.person, 40.0, sm_medium()))
        .child(col_name);
    if is_host && !me {
        let id = member.id().to_owned();
        let armed =
            s.rooms.ui.armed.as_ref().map(|(c, _)| c) == Some(&Confirm::Transfer(id.clone()));
        line = line.child(confirm_button(
            &format!("room-transfer-{id}"),
            "Trao quyền chủ phòng",
            "Nhấn lần nữa để trao",
            armed,
            (t.hover, t.press, t.text),
            14.0,
            8.0,
            move |s: &mut State, _: &mut Tx| {
                if rooms::confirm(s, Confirm::Transfer(id.clone())) {
                    rooms::transfer_host(s, &id);
                }
            },
        ));
    }
    line
}

/// A button for something that cannot be taken back: the first press only arms it
/// (`ConfirmButton`).
#[allow(clippy::too_many_arguments)]
fn confirm_button(
    key: &str,
    label: &str,
    armed_label: &str,
    armed: bool,
    (fill, hover, ink): (rune::Color, rune::Color, rune::Color),
    px: f32,
    py: f32,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let shown = if armed { armed_label } else { label };
    row()
        .key(key.to_owned())
        .role("button")
        .label(shown.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .self_start()
        .px(px)
        .py(py)
        .center_y()
        .radius(20.0)
        .fill(fill)
        .hover_fill(hover)
        .press_scale(0.96)
        .press_motion(motion::snappy(), motion::snappy())
        .on_press(on_press)
        .child(
            text(shown.to_owned())
                .font(if px > 16.0 {
                    sm_semibold()
                } else {
                    sm_medium()
                })
                .color(ink),
        )
}

// ---------------------------------------------------------------- settings

fn settings(s: &State, live: &RoomState) -> El {
    let t = &s.theme;
    let room = &live.room;
    let name = s.rooms.ui.rename.text.trim();
    let changed = !name.is_empty() && name != room.settings.name;
    let rename = row()
        .key("room-rename")
        .w_full()
        .gap(8.0)
        .child(
            ui::field(t, &s.rooms.ui.rename, "room-rename-field", "Tên phòng", "")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .max_len(MAX_ROOM_NAME_LENGTH)
                .on_edit(|s: &mut State| &mut s.rooms.ui.rename)
                .on_submit(|s: &mut State, _: &mut Tx| rename(s)),
        )
        .child(ui::ink_button(
            t,
            "room-rename-go",
            "Đổi tên",
            changed,
            None,
            |s: &mut State, _: &mut Tx| rename(s),
        ));
    let armed = s.rooms.ui.armed.as_ref().map(|(c, _)| c) == Some(&Confirm::End);
    let danger = {
        confirm_button(
            "room-end",
            "Kết thúc phòng",
            "Nhấn lần nữa: phòng sẽ đóng với mọi người",
            armed,
            (t.hover, t.press, t.danger),
            20.0,
            10.0,
            |s: &mut State, _: &mut Tx| {
                if rooms::confirm(s, Confirm::End) {
                    rooms::end(s);
                }
            },
        )
    };
    let settings = &room.settings;
    col()
        .key("room-settings")
        .w_full()
        .gap(16.0)
        .child(rename)
        .child(ui::switch(
            t,
            "room-set-public",
            "Công khai",
            "Ai cũng thấy phòng trong danh sách. Tắt đi thì chỉ vào được bằng mã.",
            settings.is_public,
            move |s: &mut State| {
                rooms::update_settings(
                    s,
                    SettingsPatch {
                        is_public: Some(!settings_of(s).is_public),
                        ..SettingsPatch::default()
                    },
                )
            },
        ))
        .child(ui::switch(
            t,
            "room-set-guests",
            "Khách được điều khiển",
            "Mọi người đều phát, dừng, tua và chuyển bài được.",
            settings.allow_guest_control,
            |s: &mut State| {
                rooms::update_settings(
                    s,
                    SettingsPatch {
                        allow_guest_control: Some(!settings_of(s).allow_guest_control),
                        ..SettingsPatch::default()
                    },
                )
            },
        ))
        .child(ui::switch(
            t,
            "room-set-approval",
            "Duyệt bài của khách",
            "Bài khách gửi nằm ở mục Đề xuất cho tới khi bạn đồng ý.",
            settings.require_approval_for_requests,
            |s: &mut State| {
                rooms::update_settings(
                    s,
                    SettingsPatch {
                        require_approval_for_requests: Some(
                            !settings_of(s).require_approval_for_requests,
                        ),
                        ..SettingsPatch::default()
                    },
                )
            },
        ))
        .child(danger)
}

/// The room's settings as they are when a switch is pressed.
fn settings_of(s: &State) -> crate::rooms::protocol::RoomSettings {
    s.rooms
        .live
        .as_ref()
        .map(|l| l.room.settings.clone())
        .unwrap_or_default()
}

fn rename(s: &mut State) {
    let name = s.rooms.ui.rename.text.trim().to_owned();
    let current = settings_of(s).name;
    if !name.is_empty() && name != current {
        rooms::update_settings(
            s,
            SettingsPatch {
                name: Some(name),
                ..SettingsPatch::default()
            },
        );
    }
}
