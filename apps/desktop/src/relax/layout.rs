//! Relax mode's widget grid (`apps/web/src/features/relax/layout.ts`). Pure: the screen is a
//! fixed grid of cells whose count depends on its shape, and each widget takes a rectangle of
//! cells. A layout is kept per shape, so a tall window, a square one and a wide one each keep
//! their own arrangement.

use std::collections::BTreeMap;

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Clock,
    Player,
    Artwork,
    Waveform,
    Lyrics,
    Queue,
    Calendar,
    Notes,
    Focus,
    Breathe,
    Today,
}

impl Kind {
    /// The order the "Thêm tiện ích" list shows them in (`WIDGET_KINDS`).
    pub const ALL: [Kind; 11] = [
        Kind::Clock,
        Kind::Player,
        Kind::Artwork,
        Kind::Waveform,
        Kind::Lyrics,
        Kind::Queue,
        Kind::Calendar,
        Kind::Notes,
        Kind::Focus,
        Kind::Breathe,
        Kind::Today,
    ];

    /// The name the web stores a widget's kind under.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Clock => "clock",
            Kind::Player => "player",
            Kind::Artwork => "artwork",
            Kind::Waveform => "waveform",
            Kind::Lyrics => "lyrics",
            Kind::Queue => "queue",
            Kind::Calendar => "calendar",
            Kind::Notes => "notes",
            Kind::Focus => "focus",
            Kind::Breathe => "breathe",
            Kind::Today => "today",
        }
    }

    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == key)
    }

    pub fn spec(self) -> &'static WidgetSpec {
        &WIDGETS[Kind::ALL.iter().position(|k| *k == self).unwrap_or(0)]
    }
}

/// The shape of the window, which sets the grid and which layout is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Wide,
    Square,
    Tall,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Wide, Shape::Square, Shape::Tall];

    pub fn key(self) -> &'static str {
        match self {
            Shape::Wide => "wide",
            Shape::Square => "square",
            Shape::Tall => "tall",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Shape::Wide => 0,
            Shape::Square => 1,
            Shape::Tall => 2,
        }
    }

    /// `SHAPE_LABELS`.
    pub fn label(self) -> &'static str {
        match self {
            Shape::Wide => "màn hình ngang",
            Shape::Square => "màn hình vuông",
            Shape::Tall => "màn hình dọc",
        }
    }

    pub fn grid(self) -> Grid {
        match self {
            Shape::Wide => Grid { cols: 12, rows: 8 },
            Shape::Square => Grid { cols: 8, rows: 8 },
            Shape::Tall => Grid { cols: 4, rows: 8 },
        }
    }
}

/// Wider than 5:4 is wide, narrower than 4:5 is tall.
pub fn shape_of(width: f32, height: f32) -> Shape {
    let aspect = width / height.max(1.0);
    if aspect >= 1.25 {
        Shape::Wide
    } else if aspect >= 0.8 {
        Shape::Square
    } else {
        Shape::Tall
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub cols: i32,
    pub rows: i32,
}

/// A rectangle of cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub id: String,
    pub kind: Kind,
    pub cells: Cells,
    /// The widget's own choices (a clock's time zone, a waveform's style), by option key.
    pub options: BTreeMap<String, String>,
}

impl Placement {
    /// The choice made for an option, or the first the widget offers (`optionValue`).
    pub fn option(&self, key: &str) -> &'static str {
        let Some(option) = self.kind.spec().options.iter().find(|o| o.key == key) else {
            return "";
        };
        let chosen = self.options.get(key).map(String::as_str);
        option
            .choices
            .iter()
            .find(|c| Some(c.value) == chosen)
            .or(option.choices.first())
            .map_or("", |c| c.value)
    }

    /// Whether the widget sits on glass (every widget can, or sit bare on the backdrop).
    pub fn glass(&self) -> bool {
        self.kind.spec().options.iter().any(|o| o.key == "surface")
            && self.option("surface") == "glass"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: &'static str,
    pub label: &'static str,
}

const fn choice(value: &'static str, label: &'static str) -> Choice {
    Choice { value, label }
}

#[derive(Clone, Copy, Debug)]
pub struct WidgetOption {
    pub key: &'static str,
    pub label: &'static str,
    pub choices: &'static [Choice],
}

/// Every widget can sit on glass or straight on the backdrop.
const SURFACE: WidgetOption = WidgetOption {
    key: "surface",
    label: "Nền",
    choices: &[choice("glass", "Kính"), choice("none", "Không nền")],
};

#[derive(Clone, Copy, Debug)]
pub struct WidgetSpec {
    pub label: &'static str,
    pub hint: &'static str,
    pub min: (i32, i32),
    /// Size when added, per shape (wide, square, tall); shrunk towards `min` if the grid is full.
    size: [(i32, i32); 3],
    pub options: &'static [WidgetOption],
}

impl WidgetSpec {
    pub fn size(&self, shape: Shape) -> (i32, i32) {
        self.size[shape.index()]
    }
}

/// The time zones a clock offers: this device's, then eight cities.
pub const ZONES: &[Choice] = &[
    choice("local", "Giờ máy"),
    choice("Asia/Ho_Chi_Minh", "Việt Nam"),
    choice("Asia/Tokyo", "Tokyo"),
    choice("Asia/Seoul", "Seoul"),
    choice("Europe/London", "London"),
    choice("Europe/Paris", "Paris"),
    choice("America/New_York", "New York"),
    choice("America/Los_Angeles", "Los Angeles"),
    choice("Australia/Sydney", "Sydney"),
];

/// The lyric typefaces a lyrics widget offers beside "like the player" (`LYRIC_FONTS`).
const LYRIC_FACES: &[Choice] = &[
    choice("player", "Như trình phát"),
    choice("display", "Hiện đại"),
    choice("sans", "Gọn gàng"),
    choice("serif", "Cổ điển"),
    choice("rounded", "Mềm mại"),
    choice("script", "Viết tay"),
];

/// In the order of [`Kind::ALL`].
pub static WIDGETS: [WidgetSpec; 11] = [
    WidgetSpec {
        label: "Đồng hồ",
        hint: "Giờ, ngày và ngày âm lịch; chọn múi giờ khác để làm đồng hồ thế giới.",
        min: (2, 1),
        size: [(3, 2), (4, 2), (4, 1)],
        options: &[
            WidgetOption {
                key: "face",
                label: "Mặt đồng hồ",
                choices: &[
                    choice("digital", "Số"),
                    choice("thin", "Mảnh"),
                    choice("stacked", "Xếp chồng"),
                    choice("words", "Bằng chữ"),
                    choice("analog", "Kim"),
                    choice("rings", "Vòng"),
                ],
            },
            WidgetOption {
                key: "zone",
                label: "Múi giờ",
                choices: ZONES,
            },
            SURFACE,
        ],
    },
    WidgetSpec {
        label: "Trình phát",
        hint: "Bài đang phát, thanh thời gian và nút điều khiển; có kiểu gọn, ảnh bìa, đĩa than, chữ lớn.",
        min: (3, 2),
        size: [(6, 2), (6, 2), (4, 2)],
        options: &[
            WidgetOption {
                key: "look",
                label: "Kiểu",
                choices: &[
                    choice("full", "Đầy đủ"),
                    choice("compact", "Gọn"),
                    choice("cover", "Ảnh bìa"),
                    choice("vinyl", "Đĩa than"),
                    choice("type", "Chữ lớn"),
                ],
            },
            SURFACE,
        ],
    },
    WidgetSpec {
        label: "Ảnh bìa",
        hint: "Ảnh bìa bài đang phát, thật lớn.",
        min: (2, 2),
        size: [(4, 4), (4, 4), (4, 3)],
        options: &[],
    },
    WidgetSpec {
        label: "Sóng nhạc",
        // The web adds "Trên iPhone và iPad là nhịp mô phỏng, để nhạc vẫn phát khi khóa màn
        // hình": a browser limit this window does not have.
        hint: "Âm thanh đang phát, vẽ thành sóng, dải lụa, quả cầu hoặc cột.",
        min: (2, 1),
        size: [(6, 2), (8, 1), (4, 1)],
        options: &[
            WidgetOption {
                key: "style",
                label: "Kiểu",
                choices: &[
                    choice("wave", "Sóng"),
                    choice("silk", "Dải lụa"),
                    choice("orb", "Quả cầu"),
                    choice("bars", "Cột"),
                    choice("mirror", "Đối xứng"),
                ],
            },
            SURFACE,
        ],
    },
    WidgetSpec {
        label: "Lời bài hát",
        hint: "Lời chạy theo nhạc; chạm một dòng để tua tới đó.",
        min: (3, 2),
        size: [(6, 4), (5, 4), (4, 3)],
        options: &[
            WidgetOption {
                key: "font",
                label: "Phông chữ",
                choices: LYRIC_FACES,
            },
            SURFACE,
        ],
    },
    WidgetSpec {
        label: "Hàng chờ",
        hint: "Những bài sắp phát.",
        min: (2, 2),
        size: [(3, 5), (3, 4), (4, 3)],
        options: &[SURFACE],
    },
    WidgetSpec {
        label: "Lịch",
        hint: "Lịch tháng, có ngày âm lịch.",
        min: (2, 2),
        size: [(3, 3), (3, 4), (2, 2)],
        options: &[SURFACE],
    },
    WidgetSpec {
        label: "Ghi chú",
        hint: "Ghi nhanh vài dòng. Không lưu lại: đóng ứng dụng là mất.",
        min: (2, 2),
        size: [(3, 3), (3, 3), (2, 2)],
        options: &[SURFACE],
    },
    WidgetSpec {
        label: "Hẹn giờ tập trung",
        hint: "Làm việc rồi nghỉ, xen kẽ (Pomodoro).",
        min: (2, 2),
        size: [(3, 3), (4, 2), (2, 2)],
        options: &[
            WidgetOption {
                key: "length",
                label: "Thời lượng",
                choices: &[
                    choice("25", "25 / 5 phút"),
                    choice("50", "50 / 10 phút"),
                    choice("15", "15 / 3 phút"),
                ],
            },
            SURFACE,
        ],
    },
    WidgetSpec {
        label: "Hít thở",
        hint: "Một vòng tròn dẫn nhịp thở.",
        min: (2, 2),
        size: [(4, 4), (4, 4), (4, 3)],
        options: &[
            WidgetOption {
                key: "pattern",
                label: "Nhịp",
                choices: &[
                    choice("calm", "Thư thái 4–6"),
                    choice("box", "Hộp 4–4–4–4"),
                    choice("sleep", "Dễ ngủ 4–7–8"),
                ],
            },
            SURFACE,
        ],
    },
    WidgetSpec {
        label: "Hôm nay",
        hint: "Hôm nay bạn đã nghe bao lâu, bao nhiêu bài, nghe ai nhiều nhất.",
        min: (2, 2),
        size: [(3, 3), (3, 3), (2, 2)],
        options: &[SURFACE],
    },
];

/// At most this many widgets on one screen; beyond it nothing reads.
pub const MAX_WIDGETS: usize = 16;

pub fn overlaps(a: Cells, b: Cells) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

pub fn in_bounds(c: Cells, grid: Grid) -> bool {
    c.x >= 0 && c.y >= 0 && c.w >= 1 && c.h >= 1 && c.x + c.w <= grid.cols && c.y + c.h <= grid.rows
}

/// Whether `cells` can hold widget `id` (or a new one, with `None`) without covering another.
pub fn fits(layout: &[Placement], cells: Cells, grid: Grid, id: Option<&str>) -> bool {
    in_bounds(cells, grid)
        && layout
            .iter()
            .all(|other| Some(other.id.as_str()) == id || !overlaps(other.cells, cells))
}

/// A move or resize: whichever of these is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct To {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub w: Option<i32>,
    pub h: Option<i32>,
}

/// Moves or resizes one widget. The size never goes under the widget's minimum; `None` when
/// the new place is off the grid or taken.
pub fn change(layout: &[Placement], id: &str, to: To, grid: Grid) -> Option<Vec<Placement>> {
    let current = layout.iter().find(|item| item.id == id)?;
    let min = current.kind.spec().min;
    let c = current.cells;
    let next = Cells {
        x: to.x.unwrap_or(c.x),
        y: to.y.unwrap_or(c.y),
        w: to.w.unwrap_or(c.w).max(min.0),
        h: to.h.unwrap_or(c.h).max(min.1),
    };
    if !fits(layout, next, grid, Some(id)) {
        return None;
    }
    Some(
        layout
            .iter()
            .map(|item| {
                let mut item = item.clone();
                if item.id == id {
                    item.cells = next;
                }
                item
            })
            .collect(),
    )
}

/// The first free w×h rectangle, reading left to right, top to bottom.
pub fn find_space(layout: &[Placement], w: i32, h: i32, grid: Grid) -> Option<(i32, i32)> {
    for y in 0..=(grid.rows - h) {
        for x in 0..=(grid.cols - w) {
            if fits(layout, Cells { x, y, w, h }, grid, None) {
                return Some((x, y));
            }
        }
    }
    None
}

/// Adds a widget at its usual size where there is room, smaller if the grid is crowded. `None`
/// when not even its smallest size fits.
pub fn add_widget(
    layout: &[Placement],
    kind: Kind,
    shape: Shape,
    id: &str,
) -> Option<Vec<Placement>> {
    if layout.len() >= MAX_WIDGETS {
        return None;
    }
    let grid = shape.grid();
    let spec = kind.spec();
    let wanted = spec.size(shape);
    for h in (spec.min.1..=wanted.1.min(grid.rows)).rev() {
        for w in (spec.min.0..=wanted.0.min(grid.cols)).rev() {
            if let Some((x, y)) = find_space(layout, w, h, grid) {
                let mut next = layout.to_vec();
                next.push(Placement {
                    id: id.to_owned(),
                    kind,
                    cells: Cells { x, y, w, h },
                    options: BTreeMap::new(),
                });
                return Some(next);
            }
        }
    }
    None
}

/// A whole number out of JSON, as `Number.isInteger` reads it (`3` and `3.0`, not `3.5`).
fn whole(value: &Value) -> Option<i32> {
    let n = value.as_f64()?;
    (n.fract() == 0.0 && n.abs() < 1e6).then_some(n as i32)
}

/// A layout read back from storage, cleaned: unknown widgets, bad numbers, widgets smaller than
/// they may be and ones that would overlap are dropped.
pub fn sanitize_layout(raw: &Value, shape: Shape) -> Vec<Placement> {
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    let grid = shape.grid();
    let mut kept: Vec<Placement> = Vec::new();
    for item in items {
        if kept.len() >= MAX_WIDGETS {
            break;
        }
        let Some(entry) = item.as_object() else {
            continue;
        };
        let id = entry.get("id").and_then(Value::as_str).unwrap_or("");
        let kind = entry
            .get("kind")
            .and_then(Value::as_str)
            .and_then(Kind::from_key);
        let Some(kind) = kind.filter(|_| !id.is_empty() && !kept.iter().any(|k| k.id == id)) else {
            continue;
        };
        let number = |key: &str| entry.get(key).and_then(whole);
        let (Some(x), Some(y), Some(w), Some(h)) =
            (number("x"), number("y"), number("w"), number("h"))
        else {
            continue;
        };
        let cells = Cells { x, y, w, h };
        let min = kind.spec().min;
        if w < min.0 || h < min.1 || !fits(&kept, cells, grid, None) {
            continue;
        }
        let options = entry
            .get("options")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        kept.push(Placement {
            id: id.to_owned(),
            kind,
            cells,
            options,
        });
    }
    kept
}

/// A layout as the web stores it.
pub fn layout_json(layout: &[Placement]) -> Value {
    Value::Array(
        layout
            .iter()
            .map(|item| {
                serde_json::json!({
                    "id": item.id,
                    "kind": item.kind.key(),
                    "x": item.cells.x,
                    "y": item.cells.y,
                    "w": item.cells.w,
                    "h": item.cells.h,
                    "options": item.options,
                })
            })
            .collect(),
    )
}

struct Spot(
    Kind,
    i32,
    i32,
    i32,
    i32,
    &'static [(&'static str, &'static str)],
);

pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    layouts: [&'static [Spot]; 3],
}

const BARE: &[(&str, &str)] = &[("surface", "none")];
const MIRROR: &[(&str, &str)] = &[("surface", "none"), ("style", "mirror")];
const NONE: &[(&str, &str)] = &[];

pub static PRESETS: [Preset; 4] = [
    Preset {
        id: "desk",
        label: "Bàn làm việc",
        hint: "Đồng hồ, lịch, lời bài hát, hàng chờ và hẹn giờ tập trung.",
        layouts: [
            &[
                Spot(Kind::Clock, 0, 0, 3, 2, NONE),
                Spot(Kind::Calendar, 0, 2, 3, 3, NONE),
                Spot(Kind::Notes, 0, 5, 3, 3, NONE),
                Spot(Kind::Player, 3, 0, 6, 2, NONE),
                Spot(Kind::Lyrics, 3, 2, 6, 4, NONE),
                Spot(Kind::Waveform, 3, 6, 6, 2, NONE),
                Spot(Kind::Focus, 9, 0, 3, 3, NONE),
                Spot(Kind::Queue, 9, 3, 3, 5, NONE),
            ],
            &[
                Spot(Kind::Clock, 0, 0, 4, 2, NONE),
                Spot(Kind::Focus, 4, 0, 4, 2, NONE),
                Spot(Kind::Player, 0, 2, 8, 2, NONE),
                Spot(Kind::Lyrics, 0, 4, 5, 4, NONE),
                Spot(Kind::Calendar, 5, 4, 3, 4, NONE),
            ],
            &[
                Spot(Kind::Clock, 0, 0, 4, 1, NONE),
                Spot(Kind::Player, 0, 1, 4, 2, NONE),
                Spot(Kind::Lyrics, 0, 3, 4, 3, NONE),
                Spot(Kind::Focus, 0, 6, 2, 2, NONE),
                Spot(Kind::Calendar, 2, 6, 2, 2, NONE),
            ],
        ],
    },
    Preset {
        id: "focus",
        label: "Chỉ có nhạc",
        hint: "Ảnh bìa lớn ở giữa, trình phát và sóng nhạc bên dưới.",
        layouts: [
            &[
                Spot(Kind::Clock, 0, 0, 3, 2, BARE),
                Spot(Kind::Artwork, 4, 0, 4, 5, NONE),
                Spot(Kind::Player, 3, 5, 6, 2, NONE),
                Spot(Kind::Waveform, 3, 7, 6, 1, BARE),
            ],
            &[
                Spot(Kind::Clock, 2, 0, 4, 1, BARE),
                Spot(Kind::Artwork, 2, 1, 4, 4, NONE),
                Spot(Kind::Player, 1, 5, 6, 2, NONE),
                Spot(Kind::Waveform, 1, 7, 6, 1, BARE),
            ],
            &[
                Spot(Kind::Clock, 0, 0, 4, 1, BARE),
                Spot(Kind::Artwork, 0, 1, 4, 3, NONE),
                Spot(Kind::Player, 0, 4, 4, 2, NONE),
                Spot(Kind::Waveform, 0, 6, 4, 2, BARE),
            ],
        ],
    },
    Preset {
        id: "calm",
        label: "Hít thở",
        hint: "Vòng tròn dẫn nhịp thở giữa màn hình, nhạc chạy êm phía dưới.",
        layouts: [
            &[
                Spot(Kind::Clock, 0, 0, 3, 2, BARE),
                Spot(Kind::Breathe, 4, 1, 4, 4, BARE),
                Spot(Kind::Player, 9, 0, 3, 2, NONE),
                Spot(Kind::Waveform, 0, 6, 12, 2, MIRROR),
            ],
            &[
                Spot(Kind::Clock, 0, 0, 8, 1, BARE),
                Spot(Kind::Breathe, 2, 1, 4, 4, BARE),
                Spot(Kind::Player, 1, 5, 6, 2, NONE),
                Spot(Kind::Waveform, 0, 7, 8, 1, MIRROR),
            ],
            &[
                Spot(Kind::Clock, 0, 0, 4, 1, BARE),
                Spot(Kind::Breathe, 0, 1, 4, 4, BARE),
                Spot(Kind::Player, 0, 5, 4, 2, NONE),
                Spot(Kind::Waveform, 0, 7, 4, 1, MIRROR),
            ],
        ],
    },
    Preset {
        id: "minimal",
        label: "Tối giản",
        hint: "Một chiếc đồng hồ lớn và trình phát.",
        layouts: [
            &[
                Spot(Kind::Clock, 2, 1, 8, 4, BARE),
                Spot(Kind::Player, 3, 6, 6, 2, NONE),
            ],
            &[
                Spot(Kind::Clock, 1, 1, 6, 4, BARE),
                Spot(Kind::Player, 1, 6, 6, 2, NONE),
            ],
            &[
                Spot(Kind::Clock, 0, 1, 4, 3, BARE),
                Spot(Kind::Player, 0, 5, 4, 2, NONE),
            ],
        ],
    },
];

pub const DEFAULT_PRESET: &str = "desk";

/// A preset's arrangement for one shape, with fresh ids.
pub fn preset_layout(preset_id: &str, shape: Shape) -> Vec<Placement> {
    let preset = PRESETS
        .iter()
        .find(|p| p.id == preset_id)
        .unwrap_or(&PRESETS[0]);
    preset.layouts[shape.index()]
        .iter()
        .enumerate()
        .map(|(index, Spot(kind, x, y, w, h, options))| Placement {
            id: format!("{}-{}-{index}", preset.id, kind.key()),
            kind: *kind,
            cells: Cells {
                x: *x,
                y: *y,
                w: *w,
                h: *h,
            },
            options: options
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cells(x: i32, y: i32, w: i32, h: i32) -> Cells {
        Cells { x, y, w, h }
    }

    #[test]
    fn reads_the_screen_shape_from_its_proportions() {
        assert_eq!(shape_of(1440.0, 900.0), Shape::Wide);
        assert_eq!(shape_of(1024.0, 900.0), Shape::Square);
        assert_eq!(shape_of(390.0, 844.0), Shape::Tall);
        // The edges: 5:4 is wide, 4:5 is square.
        assert_eq!(shape_of(1250.0, 1000.0), Shape::Wide);
        assert_eq!(shape_of(800.0, 1000.0), Shape::Square);
    }

    #[test]
    fn the_grids_are_the_webs() {
        assert_eq!(Shape::Wide.grid(), Grid { cols: 12, rows: 8 });
        assert_eq!(Shape::Square.grid(), Grid { cols: 8, rows: 8 });
        assert_eq!(Shape::Tall.grid(), Grid { cols: 4, rows: 8 });
    }

    #[test]
    fn ships_presets_that_fit_every_shape_without_overlaps_or_undersized_widgets() {
        for preset in &PRESETS {
            for shape in Shape::ALL {
                let layout = preset_layout(preset.id, shape);
                assert!(!layout.is_empty());
                for (index, item) in layout.iter().enumerate() {
                    let min = item.kind.spec().min;
                    let name = format!("{}/{}/{}", preset.id, shape.key(), item.kind.key());
                    assert!(item.cells.w >= min.0, "{name}");
                    assert!(item.cells.h >= min.1, "{name}");
                    assert!(
                        fits(&layout, item.cells, shape.grid(), Some(&item.id)),
                        "{name}"
                    );
                    for other in &layout[index + 1..] {
                        assert!(!overlaps(item.cells, other.cells), "{name}");
                    }
                }
            }
        }
    }

    #[test]
    fn preset_ids_are_the_webs_and_options_carry_over() {
        let layout = preset_layout("calm", Shape::Wide);
        assert_eq!(layout[0].id, "calm-clock-0");
        assert_eq!(layout[3].id, "calm-waveform-3");
        assert_eq!(layout[3].option("style"), "mirror");
        assert_eq!(layout[3].option("surface"), "none");
        assert!(!layout[3].glass());
        // An unknown preset is the first.
        assert_eq!(preset_layout("nope", Shape::Tall)[0].id, "desk-clock-0");
    }

    #[test]
    fn moves_and_resizes_only_into_free_cells_never_under_the_minimum() {
        let layout = preset_layout("minimal", Shape::Wide);
        let grid = Shape::Wide.grid();
        let clock = layout.iter().find(|i| i.kind == Kind::Clock).unwrap();
        let to = |x, y| To {
            x: Some(x),
            y: Some(y),
            ..To::default()
        };
        // Onto the player.
        assert!(change(&layout, &clock.id, to(3, 4), grid).is_none());
        // Off the edge.
        assert!(
            change(
                &layout,
                &clock.id,
                To {
                    x: Some(9),
                    ..To::default()
                },
                grid
            )
            .is_none()
        );
        let moved = change(&layout, &clock.id, to(0, 0), grid).unwrap();
        let at = moved.iter().find(|i| i.id == clock.id).unwrap().cells;
        assert_eq!((at.x, at.y), (0, 0));
        let shrunk = change(
            &layout,
            &clock.id,
            To {
                w: Some(1),
                h: Some(0),
                ..To::default()
            },
            grid,
        )
        .unwrap();
        let at = shrunk.iter().find(|i| i.id == clock.id).unwrap().cells;
        assert_eq!((at.w, at.h), (2, 1));
    }

    #[test]
    fn adds_a_widget_where_there_is_room_smaller_when_crowded_not_at_all_when_full() {
        let mut layout = Vec::new();
        layout = add_widget(&layout, Kind::Lyrics, Shape::Tall, "a").unwrap();
        assert_eq!(layout[0].cells, cells(0, 0, 4, 3));
        for id in ["b", "c"] {
            let before = layout.len();
            layout = add_widget(&layout, Kind::Lyrics, Shape::Tall, id).unwrap_or(layout);
            assert_eq!(layout.len(), before + 1);
        }
        // Two rows left: a third lyrics widget comes in at its smallest height.
        let last = layout.last().unwrap().cells;
        assert_eq!((last.y, last.h), (6, 2));
        assert!(add_widget(&layout, Kind::Player, Shape::Tall, "d").is_none());
    }

    #[test]
    fn stops_at_sixteen_widgets_though_the_grid_has_room() {
        let mut layout: Vec<Placement> = (0..MAX_WIDGETS as i32)
            .map(|i| Placement {
                id: format!("n{i}"),
                kind: Kind::Notes,
                cells: cells(i % 6 * 2, i / 6 * 2, 2, 2),
                options: BTreeMap::new(),
            })
            .collect();
        assert!(find_space(&layout, 2, 2, Shape::Wide.grid()).is_some());
        assert!(add_widget(&layout, Kind::Notes, Shape::Wide, "more").is_none());
        layout.pop();
        assert!(add_widget(&layout, Kind::Notes, Shape::Wide, "more").is_some());
    }

    #[test]
    fn cleans_stored_layouts() {
        let stored = json!([
            { "id": "a", "kind": "clock", "x": 0, "y": 0, "w": 3, "h": 2, "options": { "face": "analog", "bad": 4 } },
            { "id": "b", "kind": "clock", "x": 1, "y": 1, "w": 3, "h": 2 },
            { "id": "c", "kind": "radio", "x": 6, "y": 0, "w": 3, "h": 2 },
            { "id": "d", "kind": "player", "x": 6, "y": 0, "w": 1, "h": 1 },
            { "id": "a", "kind": "notes", "x": 6, "y": 4, "w": 3, "h": 3 },
            { "id": "e", "kind": "notes", "x": 6, "y": 4, "w": 3, "h": 3 },
            { "id": "f", "kind": "notes", "x": 9.5, "y": 0, "w": 2, "h": 2 },
            { "id": "g", "kind": "notes", "x": -1, "y": 0, "w": 2, "h": 2 },
            "nope",
        ]);
        let clean = sanitize_layout(&stored, Shape::Wide);
        assert_eq!(clean.len(), 2);
        assert_eq!(clean[0].id, "a");
        assert_eq!(clean[0].cells, cells(0, 0, 3, 2));
        // An option that is not text goes; text stays.
        assert_eq!(
            clean[0].options.get("face").map(String::as_str),
            Some("analog")
        );
        assert!(!clean[0].options.contains_key("bad"));
        assert_eq!(clean[1].id, "e");
        assert!(clean[1].options.is_empty());
        assert!(sanitize_layout(&json!("nope"), Shape::Wide).is_empty());
    }

    #[test]
    fn a_layout_survives_the_trip_to_storage_and_back() {
        for shape in Shape::ALL {
            let layout = preset_layout("calm", shape);
            assert_eq!(sanitize_layout(&layout_json(&layout), shape), layout);
        }
    }

    #[test]
    fn an_option_that_is_not_one_of_the_choices_is_the_first() {
        let mut item = preset_layout("desk", Shape::Wide).remove(0);
        assert_eq!(item.option("face"), "digital");
        assert_eq!(item.option("zone"), "local");
        item.options.insert("face".into(), "rings".into());
        assert_eq!(item.option("face"), "rings");
        item.options.insert("face".into(), "sundial".into());
        assert_eq!(item.option("face"), "digital");
        assert_eq!(item.option("no-such-option"), "");
        assert!(item.glass());
    }

    #[test]
    fn the_lyrics_widget_offers_the_players_faces() {
        let font = &Kind::Lyrics.spec().options[0];
        assert_eq!(font.choices[0].value, "player");
        let faces: Vec<_> = crate::settings::lyric_font::FACES
            .iter()
            .map(|f| (f.key, f.label))
            .collect();
        let offered: Vec<_> = font.choices[1..]
            .iter()
            .map(|c| (c.value, c.label))
            .collect();
        assert_eq!(offered, faces);
    }

    #[test]
    fn every_kind_has_its_own_spec_and_a_name_that_round_trips() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_key(kind.key()), Some(kind));
            assert!(!kind.spec().label.is_empty() && !kind.spec().hint.is_empty());
        }
        assert_eq!(Kind::Clock.spec().label, "Đồng hồ");
        assert_eq!(Kind::Today.spec().label, "Hôm nay");
        assert_eq!(Kind::from_key("radio"), None);
    }
}
