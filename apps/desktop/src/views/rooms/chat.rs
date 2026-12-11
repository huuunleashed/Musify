//! The room's conversation, and the field to join it (`Chat.tsx`). Typing "@" offers the people
//! in the room.

use rune::{
    Align, Cursor, El, Key, KeyEvent, ScrollSpec, Shadow, TextStyle, Tx, col, el, oklcha, row,
    text, text_input,
};

use super::ui::{self, Glyph, base, glyph, sm, sm_medium, xs, xs_tabular};
use crate::account::model::format_clock;
use crate::app::State;
use crate::rooms::protocol::{Author, ChatMessage, MAX_CHAT_LENGTH};
use crate::rooms::state::without_blips;
use crate::rooms::{self};
use crate::theme::motion;

/// The room's conversation: its lines, following new ones unless the reader has scrolled back,
/// and the message field under them. `height` is the whole of it.
pub(super) fn chat(s: &State, height: f32) -> El {
    let Some(live) = &s.rooms.live else {
        return el().key("room-chat-none");
    };
    let user = s.rooms.user_id.as_deref();
    let mut lines = col().key("room-chat-lines").w_full();
    for message in without_blips(&live.messages) {
        let mine = message.user.as_ref().map(|u| u.person.id.as_str()) == user;
        let addressed = user.is_some_and(|id| message.mentions.iter().any(|m| m == id));
        lines = lines.child(line(s, message, mine, addressed));
    }
    let log = col()
        .key("room-chat-log")
        .role("log")
        .label("Trò chuyện trong phòng")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(16.0)
        .scroll(ScrollSpec::stick_bottom())
        .child(lines);
    col()
        .key("room-chat")
        .w_full()
        .h(height)
        .min_h(0.0)
        .child(log)
        .child(composer(s))
}

/// One line: what someone said, or what the server noted (`Line`).
fn line(s: &State, message: &ChatMessage, mine: bool, addressed: bool) -> El {
    let t = &s.theme;
    let key = format!("chat-{}", message.id);
    let Some(author) = message
        .user
        .as_ref()
        .filter(|_| message.kind == Author::User)
    else {
        return row().key(key).w_full().justify_center().py(6.0).child(
            text(message.text.clone())
                .font(xs())
                .color(t.text3)
                .wrap()
                .shrink()
                .min_w(0.0),
        );
    };
    let who = if mine {
        "Bạn"
    } else {
        author.person.name.as_str()
    };
    let mut head = row().w_full().child(
        text(who.to_owned())
            .font(TextStyle::new(12.0, 600.0).lh(16.0))
            .color(t.text)
            .truncate(),
    );
    if author.is_host {
        head = head.child(text(" · chủ phòng").font(xs()).color(t.text2));
    }
    head = head.child(
        text(format!(" · {}", format_clock(message.created_at as i64)))
            .font(xs_tabular())
            .color(t.text2),
    );
    row()
        .key(key)
        .w_full()
        .gap(10.0)
        .px(8.0)
        .py(6.0)
        .radius(16.0)
        .fill(if addressed {
            t.hover
        } else {
            rune::Color::TRANSPARENT
        })
        .child(
            ui::avatar_of(
                s,
                &author.person,
                32.0,
                TextStyle::new(11.0, 600.0).lh(16.0),
            )
            .mt(2.0),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(head)
                .child(text(message.text.clone()).font(sm()).color(t.text).wrap()),
        )
}

/// The message field. Typing "@" offers the people in the room.
fn composer(s: &State) -> El {
    let t = &s.theme;
    let ui = &s.rooms.ui;
    let blank = ui.draft.text.trim().is_empty();
    let mentions = rooms::mention_list(s);
    let input = text_input(&ui.draft, base())
        .single_line()
        .align_y(Align::Center)
        .key("room-chat-field")
        .label("Tin nhắn")
        .placeholder("Nhắn cho cả phòng, @ để gọi tên", t.text3)
        .max_len(MAX_CHAT_LENGTH)
        .color(t.text)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h(48.0)
        .px(20.0)
        .radius(24.0)
        .fill(t.hover)
        .focus_fill(t.press)
        .expanded(mentions.is_some())
        .on_edit(|s: &mut State| &mut s.rooms.ui.draft)
        .on_input_change(|s: &mut State, _: &mut Tx| s.rooms.ui.picked = 0)
        .on_submit(|s: &mut State, _: &mut Tx| rooms::send_chat(s))
        .on_input_key(|s: &mut State, ev: &KeyEvent, _: &mut Tx| {
            if rooms::mention_list(s).is_none() {
                return false;
            }
            match ev.key {
                Key::Down => rooms::move_mention(s, 1),
                Key::Up => rooms::move_mention(s, -1),
                Key::Enter | Key::Tab => rooms::pick_mention(s),
                // Only the list closes; the Escape must not reach the rest of the app.
                Key::Escape => rooms::close_mention(s),
                _ => return false,
            }
            true
        });
    let send = el()
        .key("room-chat-send")
        .role("button")
        .label("Gửi tin nhắn")
        .help("Gửi tin nhắn")
        .disabled(blank)
        .size(48.0, 48.0)
        .radius(24.0)
        .center()
        .fill(t.text)
        .child(glyph(Glyph::Send, 20.0, t.on_accent, false));
    let send = if blank {
        send.opacity(0.4)
    } else {
        send.focusable(true)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .hover_brightness(0.92)
            .press_scale(0.94)
            .press_motion(motion::snappy(), motion::snappy())
            .on_press(|s: &mut State, _: &mut Tx| rooms::send_chat(s))
    };
    let mut form = row()
        .key("room-chat-composer")
        .w_full()
        .h(48.0)
        .mt(12.0)
        .gap(8.0)
        .child(input)
        .child(send);
    if let Some(list) = mentions {
        let mut options = col()
            .key("room-chat-mentions")
            .role("listbox")
            .label("Người trong phòng")
            .pin(Some(0.0), None, Some(0.0), Some(48.0 + 8.0))
            .padding(4.0)
            .radius(16.0)
            .fill(t.surface)
            .box_shadow(Shadow {
                y: 18.0,
                blur: 40.0,
                spread: -18.0,
                color: oklcha(0.0, 0.0, 0.0, 0.7),
                ..Default::default()
            });
        for (index, member) in list.candidates.iter().enumerate() {
            let active = index == list.active;
            let name = member.name().to_owned();
            let mut item = row()
                .key(format!("room-mention-{}", member.id()))
                .role("option")
                .label(name.clone())
                .checked(active)
                .cursor(Cursor::Pointer)
                .w_full()
                .min_h(44.0)
                .px(10.0)
                .gap(10.0)
                .center_y()
                .radius(12.0)
                .fill(if active {
                    t.press
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover_fill(t.hover)
                .on_press(move |s: &mut State, _: &mut Tx| rooms::pick_mention_named(s, &name))
                .child(ui::avatar_of(
                    s,
                    &member.person,
                    28.0,
                    TextStyle::new(10.0, 600.0).lh(16.0),
                ))
                .child(
                    text(member.name().to_owned())
                        .font(sm_medium())
                        .color(t.text)
                        .truncate(),
                );
            if member.is_host {
                item = item.child(text("chủ phòng").font(xs()).color(t.text2));
            }
            options = options.child(item);
        }
        form = form.child(options);
    }
    form
}
