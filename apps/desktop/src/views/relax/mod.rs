//! Relax mode's screen (`apps/web/src/features/relax/RelaxMode.tsx`): a grid of widgets over
//! the colours of what plays, a toolbar to arrange them and to leave, and, while arranging, a
//! frame on each widget to move, resize, set and remove it. State and rules are in
//! `crate::relax`.
//!
//! The web fixes the screen over the app; here it is a scene of its own (`views::view`), drawn
//! alone while it is on and over or under the page while the circle that opens and closes it
//! runs.

pub(super) mod icons;
mod menus;
mod music;
mod time;
mod toolbar;

use rune::{
    Color, Cursor, Drag, El, GridTrack, KeyEvent, LineCap, Phase, Shadow, Shape, SurfaceFit,
    TextStyle, Transition, Tx, el, row, text,
};

use super::glass_panel_with;
use crate::app::State;
use crate::glass::{Optics, Variant};
use crate::relax::geometry::{self, GAP, Geometry, Mode};
use crate::relax::layout::{Kind, Placement};
use crate::theme::Theme;

use icons::{Glyph, glyph};

/// The toolbar's glass, the menus under it, and the widgets' (`WIDGET` + 0 to 7, shared past
/// eight): marks 430–439 are relax mode's.
const TOOLBAR_MARK: u32 = 430;
const MENU_MARK: u32 = 431;
const WIDGET_MARK: u32 = 432;
/// A widget's corners (`rounded-[1.75rem]`).
const RADIUS: f32 = 28.0;

/// What a widget is drawn from: the state, its place, and the room it has (`WidgetProps`).
pub(super) struct Wx<'a> {
    pub s: &'a State,
    pub item: &'a Placement,
    pub w: f32,
    pub h: f32,
}

impl Wx<'_> {
    pub fn t(&self) -> &Theme {
        &self.s.theme
    }

    /// Straight on the backdrop, with no glass to keep the text legible.
    pub fn bare(&self) -> bool {
        !self.item.glass()
    }

    pub fn key(&self, part: &str) -> String {
        format!("rx-{}-{part}", self.item.id)
    }
}

/// A font size that grows with the widget, between two bounds (`fluid`).
pub(super) fn fluid(w: f32, h: f32, per_width: f32, per_height: f32, low: f32, high: f32) -> f32 {
    (w * per_width).min(h * per_height).clamp(low, high)
}

/// The pointer a control shows; none while the screen is idle (the web hides it with
/// `cursor: none !important`).
pub(super) fn pointer(s: &State) -> Cursor {
    if s.relax.idle {
        Cursor::Hidden
    } else {
        Cursor::Pointer
    }
}

/// A widget's empty state: one quiet line in the middle (`Quiet`).
pub(super) fn quiet(w: &Wx, words: &str) -> El {
    el().w_full().h_full().center().px(16.0).child(
        text(words.to_owned())
            .font(TextStyle::new(14.0, 400.0).lh(20.0))
            .color(w.t().text2)
            .wrap()
            .w_full()
            .align(rune::Align::Center),
    )
}

/// What a bare widget's text carries to stay legible over the backdrop: a soft shadow of the
/// canvas colour (`.relax-bare`).
pub(super) fn shade(w: &Wx, label: El) -> El {
    if w.bare() {
        label.text_shadow(0.0, 1.0, 14.0, w.t().bg.alpha(0.75))
    } else {
        label
    }
}

/// The first letter capital (`first-letter:uppercase`).
pub(super) fn capitalise(words: &str) -> String {
    let mut chars = words.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The screen as a scene of its own: the backdrop, the widgets, the toolbar and what opens from
/// it.
pub fn screen(s: &State, window: (f32, f32)) -> El {
    let r = &s.relax;
    let g = r.geometry(window);
    let mut root = el()
        .key("relax")
        .role("region")
        .label("Chế độ thư giãn")
        .w_full()
        .h_full()
        .fill(s.theme.bg)
        // The screen lands whole, never fading as a group: an element that fades in is an
        // isolated layer, and the glass inside it would see only that layer (black) until the
        // fade ended. The glass surfaces carry their own entrances, and the widgets and
        // backdrop mount whole below; the toolbar, which is glass itself, moves in.
        .transition(Transition::none())
        .cursor(if r.idle {
            Cursor::Hidden
        } else {
            Cursor::Default
        })
        .child(backdrop(s))
        .child(grid(s, &g))
        .child(toolbar::band(s, window.0));
    if let Some(menu) = menus::menu(s, window) {
        root = root.child(menu);
    }
    root
}

/// What shows behind the widgets: the colours of what plays, drifting or following the music
/// (the player's own backdrop), or the app's own field.
fn backdrop(s: &State) -> El {
    if s.relax.store.backdrop == crate::relax::store::Backdrop::App {
        // The app's aurora or wallpaper shows through; the page is gone, so the wallpaper's
        // scrim is lighter (`html[data-relax] .wallpaper-scrim`).
        return super::aurora(s, true).key("rx-field").instant_entrances();
    }
    el().key("rx-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(s.theme.bg)
        .a11y_hidden()
        .instant_entrances()
        .child(
            el().w_full()
                .h_full()
                .pixels_fit(&s.relax.painter.pixels, SurfaceFit::Fill),
        )
        .child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .pixels_tile(
                    &s.aurora.grain,
                    [crate::aurora::GRAIN as f32, crate::aurora::GRAIN as f32],
                )
                .opacity(0.035),
        )
}

/// The grid the widgets sit on: `repeat(cols, minmax(0, 1fr))` by `rows`, `GAP` apart. While
/// arranging, the cells show as dashed boxes and the place a dragged widget would land as a
/// frame.
fn grid(s: &State, g: &Geometry) -> El {
    let r = &s.relax;
    let t = &s.theme;
    let cols = vec![GridTrack::new(0.0, 1.0); g.grid.cols as usize];
    let rows = vec![GridTrack::new(0.0, 1.0); g.grid.rows as usize];
    let mut grid = el()
        .key("rx-grid")
        .pin(
            Some(geometry::SIDE),
            Some(geometry::TOP),
            Some(geometry::SIDE),
            Some(geometry::BOTTOM),
        )
        .grid_columns(&cols)
        .grid_rows(&rows)
        .gaps(GAP, GAP)
        .instant_entrances();
    if r.editing {
        for y in 0..g.grid.rows {
            for x in 0..g.grid.cols {
                grid = grid.child(
                    el().key(format!("rx-cell-{x}-{y}"))
                        .grid_place(x as usize, 1, y as usize, 1)
                        .radius(16.0)
                        .border(1.0, t.text.alpha(0.18))
                        .border_dash(4.0, 4.0)
                        .a11y_hidden(),
                );
            }
        }
    }
    if let Some(drag) = &r.drag {
        let colour = if drag.fits { t.accent } else { t.danger };
        let c = drag.target;
        grid = grid.child(
            el().key("rx-ghost")
                .grid_place(c.x as usize, c.w as usize, c.y as usize, c.h as usize)
                .radius(RADIUS)
                .border(2.0, colour)
                .fill(colour.alpha(if drag.fits { 0.18 } else { 0.16 }))
                .a11y_hidden(),
        );
    }
    for (index, item) in r.layout.iter().enumerate() {
        grid = grid.child(frame(s, g, item, index));
    }
    grid
}

/// One widget in its place: on glass or bare, with what it draws inside, and while arranging
/// the controls over it.
fn frame(s: &State, g: &Geometry, item: &Placement, index: usize) -> El {
    let r = &s.relax;
    let c = item.cells;
    let [_, _, w, h] = g.rect(c);
    let wx = Wx { s, item, w, h };
    let lifted = r
        .drag
        .as_ref()
        .filter(|d| d.id == item.id && d.mode == Mode::Move);
    let mut frame = if item.glass() {
        glass_panel_with(
            WIDGET_MARK + (index % 8) as u32,
            RADIUS,
            Variant::Regular,
            Optics {
                bezel: 22.0,
                refraction: 36.0,
                dispersion: 0.0,
            },
        )
    } else {
        // While arranging, a bare widget gets a faint wash so its place can be seen.
        let bare = el().radius(RADIUS);
        if r.editing {
            bare.fill(s.theme.bg.alpha(0.22))
        } else {
            bare
        }
    };
    frame = frame
        .key(format!("rx-{}", item.id))
        .grid_place(c.x as usize, c.w as usize, c.y as usize, c.h as usize)
        .min_w(0.0)
        .min_h(0.0);
    if let Some(d) = lifted {
        // Carried by the pointer, above the others, with a long shadow.
        frame = frame
            .offset(d.travel.0, d.travel.1)
            .offset_motion(rune::Anim::INSTANT)
            .raise()
            .box_shadow(Shadow {
                y: 28.0,
                blur: 70.0,
                spread: -24.0,
                color: rune::oklcha(0.0, 0.0, 0.0, 0.55),
                ..Shadow::default()
            });
    }
    let mut body = el()
        .key(wx.key("body"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(RADIUS)
        .clip_rounded(RADIUS)
        .child(widget(&wx));
    if r.editing {
        body = body.inert();
    }
    frame = frame.child(body);
    if r.editing {
        frame = frame.child(edit_controls(&wx));
    }
    frame
}

/// What a widget shows.
fn widget(w: &Wx) -> El {
    match w.item.kind {
        Kind::Clock => time::clock(w),
        Kind::Player => music::player(w),
        Kind::Artwork => music::artwork(w),
        Kind::Waveform => music::waveform(w),
        Kind::Lyrics => music::lyrics(w),
        Kind::Queue => music::queue(w),
        Kind::Calendar => time::calendar(w),
        Kind::Notes => time::notes(w),
        Kind::Focus => time::focus(w),
        Kind::Breathe => time::breathe(w),
        Kind::Today => music::today(w),
    }
}

// ---------------------------------------------------------------- arranging

/// The corner's grip, `size-8` at `bottom-1 right-1`.
const GRIP: f32 = 32.0;
const GRIP_INSET: f32 = 4.0;

/// Over a widget while arranging: the body to take it by, its name, the way into its options,
/// the way to remove it, and the corner to stretch it by.
fn edit_controls(w: &Wx) -> El {
    let t = w.t();
    let s = w.s;
    let item = w.item;
    let spec = item.kind.spec();
    let c = item.cells;
    let id = item.id.clone();
    let grabbed = s.relax.drag.as_ref().is_some_and(|d| d.id == id);
    let rect = s.relax.geometry(s.appearance.window()).rect(c);

    let move_id = id.clone();
    let key_id = id.clone();
    let body = el()
        .key(w.key("move"))
        .role("button")
        .label(format!(
            "{}: cột {}, hàng {}, rộng {}, cao {}",
            spec.label,
            c.x + 1,
            c.y + 1,
            c.w,
            c.h
        ))
        .help("Mũi tên để di chuyển, Shift và mũi tên để đổi cỡ, Delete để gỡ.")
        .focusable(true)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(RADIUS)
        .cursor(if grabbed {
            Cursor::Grabbing
        } else {
            Cursor::Grab
        })
        .on_key(move |s: &mut State, ev: &KeyEvent, tx: &mut Tx| arrange_key(s, &key_id, ev, tx))
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
            drag(s, &move_id, Mode::Move, (rect[0], rect[1]), d, tx);
        });
    let name = el()
        .pin(Some(12.0), Some(12.0), None, None)
        .px(12.0)
        .py(4.0)
        .radius(14.0)
        .fill(t.bg.alpha(0.8))
        .shadow(1.0, 3.0, Color::BLACK.alpha(0.2))
        .a11y_hidden()
        .child(
            text(spec.label)
                .font(TextStyle::new(12.0, 600.0).lh(16.0))
                .color(t.text),
        );
    let mut buttons = row().pin(None, Some(8.0), Some(8.0), None).gap(6.0);
    if !spec.options.is_empty() {
        let open = matches!(&s.relax.menu, crate::relax::Menu::Options(o) if *o == id);
        let option_id = id.clone();
        buttons = buttons.child(
            round_button(
                t,
                format!("rx-options-{id}"),
                format!("Tùy chỉnh {}", spec.label),
                Glyph::Settings2,
                false,
            )
            .expanded(open)
            .on_press(move |s: &mut State| {
                let open =
                    matches!(&s.relax.menu, crate::relax::Menu::Options(o) if *o == option_id);
                s.relax.menu = if open {
                    crate::relax::Menu::Closed
                } else {
                    crate::relax::Menu::Options(option_id.clone())
                };
            }),
        );
    }
    let remove_id = id.clone();
    buttons = buttons.child(
        round_button(
            t,
            format!("rx-remove-{id}"),
            format!("Gỡ {}", spec.label),
            Glyph::X,
            true,
        )
        .on_press(move |s: &mut State| s.relax.remove(&remove_id)),
    );
    let grip_id = id.clone();
    let grip = el()
        .key(w.key("grip"))
        .role("button")
        .label(format!("Đổi cỡ {}", spec.label))
        .pin(None, None, Some(GRIP_INSET), Some(GRIP_INSET))
        .size(GRIP, GRIP)
        .cursor(Cursor::ResizeNwse)
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
            let origin = (
                rect[0] + rect[2] - GRIP_INSET - GRIP,
                rect[1] + rect[3] - GRIP_INSET - GRIP,
            );
            drag(s, &grip_id, Mode::Resize, origin, d, tx);
        })
        .child(
            // An L in the corner, like a window's: the right and bottom edges of a 12 pt box,
            // the corner between them rounded.
            el().pin(None, None, Some(9.0), Some(9.0)).child(
                rune::canvas(Shape::new().view_box(12.0, 12.0).stroke_svg(
                    "M10.5 0V5.5a5 5 0 0 1-5 5H0",
                    3.0,
                    LineCap::Butt,
                    t.text.alpha(0.75),
                ))
                .size(12.0, 12.0)
                .a11y_hidden(),
            ),
        );
    el().key(w.key("edit"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(RADIUS)
        .border(2.0, t.text.alpha(0.42))
        .border_dash(8.0, 6.0)
        .child(body)
        .child(name)
        .child(buttons)
        .child(grip)
}

/// A 36 pt round button over a widget (`size-9 rounded-full bg-canvas/80`); the removing one
/// goes red under the pointer.
fn round_button(t: &Theme, key: String, label: String, which: Glyph, danger: bool) -> El {
    el().key(key)
        .role("button")
        .label(label.clone())
        .help(label)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(36.0, 36.0)
        .radius(18.0)
        .center()
        .fill(t.bg.alpha(0.8))
        .hover_fill(if danger { t.danger } else { t.bg })
        .shadow(1.0, 3.0, Color::BLACK.alpha(0.2))
        .child(glyph(which, 16.0, t.text))
}

/// A drag of a widget's body (`Move`) or its corner (`Resize`); `origin` is where the element
/// that took it stood, so the pointer can be put on the window.
fn drag(s: &mut State, id: &str, mode: Mode, origin: (f32, f32), d: &mut Drag, tx: &mut Tx) {
    let window = s.appearance.window();
    match d.phase {
        Phase::Down => {
            s.relax
                .begin_drag(id, mode, (origin.0 + d.x, origin.1 + d.y), window);
        }
        Phase::Move => {
            s.relax.drag_to((d.dx, d.dy), window);
            // The widget follows the pointer exactly.
            tx.instant();
        }
        Phase::Up => {
            tx.instant();
            s.relax.end_drag(d.cancelled());
        }
    }
}

/// The keys of a widget being arranged (`onKey`): the arrows move it, with Shift they resize
/// it, Delete or Backspace takes it away.
fn arrange_key(s: &mut State, id: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use rune::Key;
    let label = s
        .relax
        .layout
        .iter()
        .find(|i| i.id == id)
        .map_or("", |i| i.kind.spec().label);
    let step = match ev.key {
        Key::Left => (-1, 0),
        Key::Right => (1, 0),
        Key::Up => (0, -1),
        Key::Down => (0, 1),
        Key::Delete | Key::Backspace => {
            let _ = label;
            s.relax.remove(id);
            return true;
        }
        _ => return false,
    };
    if let Err(words) = s.relax.nudge(id, step.0, step.1, ev.mods.shift) {
        s.toast.show(words);
    }
    // The moved widget is a new element in a new place: keep the keys going.
    tx.focus(format!("rx-{id}-move"), true);
    true
}
