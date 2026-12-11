//! What relax mode looks like on this computer: a layout per screen shape and the backdrop
//! behind it (`apps/web/src/features/relax/store.ts`). Per device on purpose, so it is kept in
//! `%APPDATA%\Musify\relax.json` and not synced to the account.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::layout::{
    DEFAULT_PRESET, Placement, Shape, To, add_widget, change, layout_json, preset_layout,
    sanitize_layout,
};
use crate::library::disk::Disk;

const FILE: &str = "relax.json";

/// What shows behind the widgets: the colours of what plays (the player's own backdrop), or the
/// app's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    #[default]
    Player,
    App,
}

impl Backdrop {
    pub fn key(self) -> &'static str {
        match self {
            Backdrop::Player => "player",
            Backdrop::App => "app",
        }
    }

    pub fn toggled(self) -> Backdrop {
        match self {
            Backdrop::Player => Backdrop::App,
            Backdrop::App => Backdrop::Player,
        }
    }
}

#[derive(Default)]
pub struct Store {
    /// The listener's own layout for a shape, once they have made one.
    layouts: [Option<Vec<Placement>>; 3],
    pub backdrop: Backdrop,
    disk: Disk,
}

impl Store {
    /// What was kept: a damaged or missing file is the defaults.
    pub fn load() -> Self {
        let disk = Disk::open();
        let mut store = Store::from_json(disk.read(FILE).as_ref());
        store.disk = disk;
        store
    }

    /// The store a stored document makes (`load`).
    pub fn from_json(raw: Option<&Value>) -> Self {
        let mut store = Store::default();
        let Some(raw) = raw.and_then(Value::as_object) else {
            return store;
        };
        let layouts = raw.get("layouts").and_then(Value::as_object);
        for shape in Shape::ALL {
            if let Some(stored) = layouts.and_then(|l| l.get(shape.key())) {
                store.layouts[shape.index()] = Some(sanitize_layout(stored, shape));
            }
        }
        if raw.get("backdrop").and_then(Value::as_str) == Some("app") {
            store.backdrop = Backdrop::App;
        }
        store
    }

    pub fn to_json(&self) -> Value {
        let mut layouts = BTreeMap::new();
        for shape in Shape::ALL {
            if let Some(layout) = &self.layouts[shape.index()] {
                layouts.insert(shape.key(), layout_json(layout));
            }
        }
        json!({ "layouts": layouts, "backdrop": self.backdrop.key() })
    }

    fn save(&self) {
        self.disk.write(FILE, self.to_json().to_string());
    }

    /// The layout for a shape: the listener's own, or the default preset until they make one.
    pub fn layout(&self, shape: Shape) -> Vec<Placement> {
        self.layouts[shape.index()]
            .clone()
            .unwrap_or_else(|| preset_layout(DEFAULT_PRESET, shape))
    }

    pub fn set_layout(&mut self, shape: Shape, layout: Vec<Placement>) {
        self.layouts[shape.index()] = Some(layout);
        self.save();
    }

    pub fn apply_preset(&mut self, shape: Shape, preset: &str) {
        self.set_layout(shape, preset_layout(preset, shape));
    }

    /// Sets one choice of one widget (`setOption`).
    pub fn set_option(&mut self, shape: Shape, id: &str, key: &str, value: &str) {
        let mut layout = self.layout(shape);
        for item in layout.iter_mut().filter(|i| i.id == id) {
            item.options.insert(key.to_owned(), value.to_owned());
        }
        self.set_layout(shape, layout);
    }

    pub fn set_backdrop(&mut self, backdrop: Backdrop) {
        self.backdrop = backdrop;
        self.save();
    }

    /// The layout with `id` moved or resized, saved; false when it would not fit.
    pub fn change(&mut self, shape: Shape, id: &str, to: To) -> bool {
        let layout = self.layout(shape);
        match change(&layout, id, to, shape.grid()) {
            Some(next) => {
                self.set_layout(shape, next);
                true
            }
            None => false,
        }
    }

    /// A widget added where there is room, saved; false when there is none.
    pub fn add(&mut self, shape: Shape, kind: super::layout::Kind, id: &str) -> bool {
        match add_widget(&self.layout(shape), kind, shape, id) {
            Some(next) => {
                self.set_layout(shape, next);
                true
            }
            None => false,
        }
    }

    /// A widget taken away, saved.
    pub fn remove(&mut self, shape: Shape, id: &str) {
        let layout: Vec<Placement> = self
            .layout(shape)
            .into_iter()
            .filter(|item| item.id != id)
            .collect();
        self.set_layout(shape, layout);
    }

    /// Whether the listener has made a layout for this shape.
    #[cfg(test)]
    fn has_own(&self, shape: Shape) -> bool {
        self.layouts[shape.index()].is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::Kind;
    use super::*;

    #[test]
    fn starts_from_the_desk_preset_until_the_listener_makes_a_layout() {
        let store = Store::default();
        assert!(!store.has_own(Shape::Wide));
        assert_eq!(store.layout(Shape::Wide)[0].id, "desk-clock-0");
        assert_eq!(store.backdrop, Backdrop::Player);
    }

    #[test]
    fn keeps_a_layout_per_shape() {
        let mut store = Store::default();
        store.apply_preset(Shape::Wide, "minimal");
        assert_eq!(store.layout(Shape::Wide).len(), 2);
        assert!(
            store.layout(Shape::Tall).len() > 2,
            "tall is still the desk"
        );
        assert!(store.has_own(Shape::Wide) && !store.has_own(Shape::Tall));
    }

    #[test]
    fn changes_one_widgets_choice_and_nothing_else() {
        let mut store = Store::default();
        let id = store.layout(Shape::Wide)[0].id.clone();
        store.set_option(Shape::Wide, &id, "face", "rings");
        let layout = store.layout(Shape::Wide);
        assert_eq!(layout[0].option("face"), "rings");
        assert_eq!(layout[1].option("face"), "");
        assert_eq!(layout.len(), 8);
    }

    #[test]
    fn adds_moves_and_removes() {
        let mut store = Store::default();
        store.apply_preset(Shape::Wide, "minimal");
        assert!(store.add(Shape::Wide, Kind::Breathe, "breathe-1"));
        assert_eq!(store.layout(Shape::Wide).len(), 3);
        // Onto the clock: refused, and nothing changed.
        let clock = store.layout(Shape::Wide)[0].id.clone();
        let onto = To {
            x: Some(3),
            y: Some(6),
            ..To::default()
        };
        assert!(!store.change(Shape::Wide, &clock, onto));
        store.remove(Shape::Wide, "breathe-1");
        assert_eq!(store.layout(Shape::Wide).len(), 2);
        // Taking away the last widgets leaves an empty screen, not the preset again.
        store.remove(Shape::Wide, "minimal-clock-0");
        store.remove(Shape::Wide, "minimal-player-1");
        assert!(store.layout(Shape::Wide).is_empty());
    }

    #[test]
    fn survives_a_trip_through_the_file() {
        let mut store = Store::default();
        store.apply_preset(Shape::Square, "calm");
        store.backdrop = Backdrop::App;
        let again = Store::from_json(Some(&store.to_json()));
        assert_eq!(again.layout(Shape::Square), store.layout(Shape::Square));
        assert_eq!(again.backdrop, Backdrop::App);
        assert!(!again.has_own(Shape::Tall));
    }

    #[test]
    fn reads_what_the_web_wrote() {
        let raw = json!({
            "layouts": {
                "wide": [{ "id": "a", "kind": "clock", "x": 0, "y": 0, "w": 3, "h": 2, "options": { "face": "thin" } }],
                "tall": "damaged",
            },
            "backdrop": "app",
        });
        let store = Store::from_json(Some(&raw));
        assert_eq!(store.layout(Shape::Wide)[0].option("face"), "thin");
        // A damaged layout is an empty one, as the web reads it, not a reason to lose the rest.
        assert!(store.layout(Shape::Tall).is_empty());
        assert_eq!(store.backdrop, Backdrop::App);
        // Anything else is the defaults.
        assert_eq!(Store::from_json(Some(&json!(7))).backdrop, Backdrop::Player);
        assert_eq!(Store::from_json(None).layout(Shape::Wide).len(), 8);
    }
}
