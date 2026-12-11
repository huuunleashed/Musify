//! The typeface lyrics are set in, the listener's choice (`apps/web/src/player/lyricFont.ts`).
//! The player's lyrics follow it. Every face has Vietnamese glyphs.

use rune::{Family, TextStyle};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LyricFont {
    #[default]
    Display,
    Sans,
    Serif,
    Rounded,
    Script,
}

pub struct Face {
    pub value: LyricFont,
    pub key: &'static str,
    pub label: &'static str,
    family: &'static str,
    /// The weight lines are set in: each face looks its best at a different one.
    pub weight: f32,
    /// A script face has small letters for its size; this evens them out.
    pub size_adjust: f32,
}

pub const FACES: [Face; 5] = [
    Face {
        value: LyricFont::Display,
        key: "display",
        label: "Hiện đại",
        family: "Bricolage Grotesque",
        weight: 700.0,
        size_adjust: 1.0,
    },
    Face {
        value: LyricFont::Sans,
        key: "sans",
        label: "Gọn gàng",
        family: "Be Vietnam Pro",
        weight: 600.0,
        size_adjust: 1.0,
    },
    Face {
        value: LyricFont::Serif,
        key: "serif",
        label: "Cổ điển",
        family: "Lora",
        weight: 600.0,
        size_adjust: 1.0,
    },
    Face {
        value: LyricFont::Rounded,
        key: "rounded",
        label: "Mềm mại",
        family: "Nunito",
        weight: 800.0,
        size_adjust: 1.0,
    },
    Face {
        value: LyricFont::Script,
        key: "script",
        label: "Viết tay",
        family: "Dancing Script",
        weight: 700.0,
        size_adjust: 1.22,
    },
];

impl LyricFont {
    pub fn face(self) -> &'static Face {
        FACES.iter().find(|f| f.value == self).unwrap_or(&FACES[0])
    }

    pub fn key(self) -> &'static str {
        self.face().key
    }

    /// `parseLyricFont`: anything unknown is the default.
    pub fn parse(key: &str) -> LyricFont {
        FACES
            .iter()
            .find(|f| f.key == key)
            .map_or(LyricFont::default(), |f| f.value)
    }
}

impl Face {
    /// The face at `size` points and `weight`, with this face's own size correction.
    pub fn style(&self, size: f32, weight: f32) -> TextStyle {
        TextStyle::new(size * self.size_adjust, weight).family(Family::Named(self.family))
    }

    /// A synced line: `text-[1.875em]` in the face's own weight, `leading-snug`.
    pub fn line(&self) -> TextStyle {
        self.style(30.0, self.weight).lh(self.line_height())
    }

    pub fn line_height(&self) -> f32 {
        30.0 * self.size_adjust * 1.375
    }

    /// Plain, unsynced lyrics: the face at the page's weight, `text-lg leading-relaxed`.
    pub fn plain(&self) -> TextStyle {
        TextStyle::new(18.0, 400.0)
            .family(Family::Named(self.family))
            .lh(29.25)
    }

    /// "Aa" in the picker: `text-2xl` in the face's weight.
    pub fn sample(&self) -> TextStyle {
        self.style(24.0, self.weight)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_faces_are_the_webs_in_order() {
        let keys: Vec<_> = FACES.iter().map(|f| f.key).collect();
        assert_eq!(keys, ["display", "sans", "serif", "rounded", "script"]);
        assert_eq!(LyricFont::parse("serif"), LyricFont::Serif);
        assert_eq!(LyricFont::parse("comic"), LyricFont::Display);
        for f in FACES.iter() {
            assert_eq!(LyricFont::parse(f.key), f.value);
        }
    }

    #[test]
    fn the_script_face_is_set_larger_to_even_out_its_small_letters() {
        assert!(
            (LyricFont::Script.face().line_height() - 30.0 * 1.22 * 1.375).abs() < 1e-3,
            "{}",
            LyricFont::Script.face().line_height()
        );
        assert!(LyricFont::Script.face().line_height() > LyricFont::Serif.face().line_height());
        assert_eq!(LyricFont::Display.face().line_height(), 41.25);
    }
}
