//! The Lucide icons relax mode draws that the other pages' icon sets lack (Lucide's outlines,
//! as `lucide-react` draws them on the web). Generated from lucide-react 1.82's icon data.

use rune::{Color, El, LineCap, Shape, canvas};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Clock,
    CirclePlay,
    Image,
    AudioWaveform,
    MicVocal,
    ListMusic,
    CalendarDays,
    StickyNote,
    Timer,
    Wind,
    ChartColumn,
    LayoutDashboard,
    LayoutTemplate,
    Maximize2,
    Palette,
    Plus,
    Settings2,
    X,
    Check,
    ChevronLeft,
    ChevronRight,
    RotateCcw,
}

impl Glyph {
    fn path(self) -> &'static str {
        match self {
            Glyph::Clock => "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0M12 6v6l4 2",
            Glyph::CirclePlay => {
                "M9 9.003a1 1 0 0 1 1.517-.859l4.997 2.997a1 1 0 0 1 0 1.718l-4.997 2.997A1 1 0 0 1 9 14.996zM2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0"
            }
            Glyph::Image => {
                "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2zM7 9a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M21 15l-3.086-3.086a2 2 0 0 0-2.828 0L6 21"
            }
            Glyph::AudioWaveform => {
                "M2 13a2 2 0 0 0 2-2V7a2 2 0 0 1 4 0v13a2 2 0 0 0 4 0V4a2 2 0 0 1 4 0v13a2 2 0 0 0 4 0v-4a2 2 0 0 1 2-2"
            }
            Glyph::MicVocal => {
                "M11 7.601l-5.994 8.19a1 1 0 0 0 .1 1.298l.817.818a1 1 0 0 0 1.314.087L15.09 12M16.5 21.174C15.5 20.5 14.372 20 13 20c-2.058 0-3.928 2.356-6 2-2.072-.356-2.775-3.369-1.5-4.5M11 7a5 5 0 1 0 10 0a5 5 0 1 0 -10 0"
            }
            Glyph::ListMusic => {
                "M16 5H3M11 12H3M11 19H3M21 16V5M15 16a3 3 0 1 0 6 0a3 3 0 1 0 -6 0"
            }
            Glyph::CalendarDays => {
                "M8 2v3M16 2v3M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2zM3 9h18M8 13h.01M12 13h.01M16 13h.01M8 17h.01M12 17h.01M16 17h.01"
            }
            Glyph::StickyNote => {
                "M21 9a2.4 2.4 0 0 0-.706-1.706l-3.588-3.588A2.4 2.4 0 0 0 15 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2zM15 3v5a1 1 0 0 0 1 1h5"
            }
            Glyph::Timer => "M10 2L14 2M12 14L15 11M4 14a8 8 0 1 0 16 0a8 8 0 1 0 -16 0",
            Glyph::Wind => {
                "M12.8 19.6A2 2 0 1 0 14 16H2M17.5 8a2.5 2.5 0 1 1 2 4H2M9.8 4.4A2 2 0 1 1 11 8H2"
            }
            Glyph::ChartColumn => "M3 3v16a2 2 0 0 0 2 2h16M18 17V9M13 17V5M8 17v-3",
            Glyph::LayoutDashboard => {
                "M4 3h5a1 1 0 0 1 1 1v7a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-7a1 1 0 0 1 1 -1zM15 3h5a1 1 0 0 1 1 1v3a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1 -1zM15 12h5a1 1 0 0 1 1 1v7a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-7a1 1 0 0 1 1 -1zM4 16h5a1 1 0 0 1 1 1v3a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1 -1z"
            }
            Glyph::LayoutTemplate => {
                "M4 3h16a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-16a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1zM4 14h7a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-7a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1zM17 14h3a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1z"
            }
            Glyph::Maximize2 => "M15 3h6v6M21 3l-7 7M3 21l7-7M9 21H3v-6",
            Glyph::Palette => {
                "M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8zM13 6.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0 -1 0M17 10.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0 -1 0M6 12.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0 -1 0M8 7.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0 -1 0"
            }
            Glyph::Plus => "M5 12h14M12 5v14",
            Glyph::Settings2 => {
                "M14 17H5M19 7h-9M14 17a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M4 7a3 3 0 1 0 6 0a3 3 0 1 0 -6 0"
            }
            Glyph::X => "M18 6 6 18M6 6l12 12",
            Glyph::Check => "M20 6 9 17l-5-5",
            Glyph::ChevronLeft => "M15 18l-6-6 6-6",
            Glyph::ChevronRight => "M9 18l6-6-6-6",
            Glyph::RotateCcw => "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5",
        }
    }
}

/// An icon `size` points square, stroked as `lucide-react`'s are (2 on a 24 grid).
pub fn glyph(which: Glyph, size: f32, color: Color) -> El {
    canvas(Shape::new().view_box(24.0, 24.0).stroke_svg(
        which.path(),
        (size / 12.0).max(1.4),
        LineCap::Round,
        color,
    ))
    .size(size, size)
    .a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_has_an_outline() {
        let all = [
            Glyph::Clock,
            Glyph::CirclePlay,
            Glyph::Image,
            Glyph::AudioWaveform,
            Glyph::MicVocal,
            Glyph::ListMusic,
            Glyph::CalendarDays,
            Glyph::StickyNote,
            Glyph::Timer,
            Glyph::Wind,
            Glyph::ChartColumn,
            Glyph::LayoutDashboard,
            Glyph::LayoutTemplate,
            Glyph::Maximize2,
            Glyph::Palette,
            Glyph::Plus,
            Glyph::Settings2,
            Glyph::X,
            Glyph::Check,
            Glyph::ChevronLeft,
            Glyph::ChevronRight,
            Glyph::RotateCcw,
        ];
        for glyph in all {
            assert!(glyph.path().starts_with('M'), "{glyph:?}");
        }
    }
}
