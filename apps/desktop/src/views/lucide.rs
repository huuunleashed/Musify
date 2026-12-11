//! The icons Musify Conclude and the notices draw that the other pages' sets do not hold
//! (Lucide's outlines, as `lucide-react` draws them on the web).

use rune::{Color, El, LineCap, Shape, canvas};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lucide {
    Bell,
    ChevronLeft,
    ChevronRight,
    Download,
    Copy,
}

/// An icon `size` points square, stroked as `lucide-react`'s are (2 on a 24 grid).
pub fn lucide(which: Lucide, size: f32, color: Color) -> El {
    let d = match which {
        Lucide::Bell => {
            "M10.268 21a2 2 0 0 0 3.464 0M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326"
        }
        Lucide::ChevronLeft => "M15 18l-6-6l6-6",
        Lucide::ChevronRight => "M9 18l6-6l-6-6",
        Lucide::Download => "M12 15V3M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5l5-5",
        Lucide::Copy => {
            "M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2zM4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"
        }
    };
    canvas(Shape::new().view_box(24.0, 24.0).stroke_svg(
        d,
        (size / 12.0).max(1.4),
        LineCap::Round,
        color,
    ))
    .size(size, size)
    .a11y_hidden()
}
