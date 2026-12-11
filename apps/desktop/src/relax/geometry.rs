//! Where the grid is in the window and where a widget's cells are
//! (`apps/web/src/features/relax/RelaxMode.tsx`: the grid sits `md:px-6 md:pb-6` in from the
//! window's edges and `3.5rem` under the toolbar, `GAP` apart), and what a drag over it means:
//! `cellAt` and `target`. Pure.

use super::layout::{Cells, Grid, Placement};

/// Between cells (`GAP`).
pub const GAP: f32 = 14.0;
/// Round the edges of the screen (`md:px-6`, `md:pb-6`).
pub const SIDE: f32 = 24.0;
pub const BOTTOM: f32 = 24.0;
/// The toolbar's band: `max(0.75rem, safe) + 3.5rem`.
pub const TOP: f32 = 68.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub grid: Grid,
}

/// The grid in a window of `window` points.
pub fn geometry(window: (f32, f32), grid: Grid) -> Geometry {
    Geometry {
        left: SIDE,
        top: TOP,
        width: (window.0 - 2.0 * SIDE).max(1.0),
        height: (window.1 - TOP - BOTTOM).max(1.0),
        grid,
    }
}

impl Geometry {
    /// One cell's size: the columns share what the gaps leave (`minmax(0, 1fr)`).
    pub fn cell(&self) -> (f32, f32) {
        (
            (self.width - GAP * (self.grid.cols - 1) as f32) / self.grid.cols as f32,
            (self.height - GAP * (self.grid.rows - 1) as f32) / self.grid.rows as f32,
        )
    }

    /// A widget's box in window points: x, y, width, height.
    pub fn rect(&self, c: Cells) -> [f32; 4] {
        let (cw, ch) = self.cell();
        [
            self.left + c.x as f32 * (cw + GAP),
            self.top + c.y as f32 * (ch + GAP),
            c.w as f32 * cw + (c.w - 1) as f32 * GAP,
            c.h as f32 * ch + (c.h - 1) as f32 * GAP,
        ]
    }

    /// Where the pointer is on the grid, in cells (`cellAt`).
    pub fn cell_at(&self, x: f32, y: f32) -> (i32, i32) {
        let pitch_x = (self.width + GAP) / self.grid.cols as f32;
        let pitch_y = (self.height + GAP) / self.grid.rows as f32;
        let col = ((x - self.left + GAP / 2.0) / pitch_x).floor() as i32;
        let row = ((y - self.top + GAP / 2.0) / pitch_y).floor() as i32;
        (
            col.clamp(0, self.grid.cols - 1),
            row.clamp(0, self.grid.rows - 1),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Move,
    Resize,
}

/// What a drag asks for with the pointer at (`x`, `y`): a move keeps the grab point's place in
/// the widget; a resize stretches from the widget's corner to the pointer's cell, never under
/// the minimum (`target`). `grab` is the cell offset of the grab point inside the widget.
pub fn drag_target(
    geometry: &Geometry,
    item: &Placement,
    mode: Mode,
    grab: (i32, i32),
    pointer: (f32, f32),
) -> Cells {
    let grid = geometry.grid;
    let (col, row) = geometry.cell_at(pointer.0, pointer.1);
    let c = item.cells;
    match mode {
        Mode::Move => Cells {
            x: (col - grab.0).clamp(0, (grid.cols - c.w).max(0)),
            y: (row - grab.1).clamp(0, (grid.rows - c.h).max(0)),
            w: c.w,
            h: c.h,
        },
        Mode::Resize => {
            let min = item.kind.spec().min;
            Cells {
                x: c.x,
                y: c.y,
                w: (col - c.x + 1).max(min.0).min(grid.cols - c.x),
                h: (row - c.y + 1).max(min.1).min(grid.rows - c.y),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::{Kind, Shape, preset_layout};
    use super::*;

    fn wide() -> Geometry {
        geometry((1280.0, 820.0), Shape::Wide.grid())
    }

    #[test]
    fn the_grid_sits_in_from_the_edges_and_under_the_toolbar() {
        let g = wide();
        assert_eq!((g.left, g.top), (24.0, 68.0));
        assert_eq!((g.width, g.height), (1232.0, 728.0));
    }

    #[test]
    fn the_cells_share_what_the_gaps_leave() {
        let g = wide();
        let (w, h) = g.cell();
        assert!((w * 12.0 + GAP * 11.0 - g.width).abs() < 1e-3);
        assert!((h * 8.0 + GAP * 7.0 - g.height).abs() < 1e-3);
        // The whole grid is the one rectangle that spans every cell.
        let all = g.rect(Cells {
            x: 0,
            y: 0,
            w: 12,
            h: 8,
        });
        assert!((all[2] - g.width).abs() < 1e-3 && (all[3] - g.height).abs() < 1e-3);
        assert_eq!((all[0], all[1]), (24.0, 68.0));
        // The next cell starts a cell and a gap on.
        let second = g.rect(Cells {
            x: 1,
            y: 1,
            w: 1,
            h: 1,
        });
        assert!((second[0] - (24.0 + w + GAP)).abs() < 1e-3);
        assert!((second[2] - w).abs() < 1e-3);
    }

    #[test]
    fn finds_the_cell_under_the_pointer_and_keeps_to_the_grid() {
        let g = wide();
        assert_eq!(g.cell_at(30.0, 80.0), (0, 0));
        assert_eq!(g.cell_at(-100.0, -100.0), (0, 0));
        assert_eq!(g.cell_at(5000.0, 5000.0), (11, 7));
        // The middle of cell (3, 2).
        let r = g.rect(Cells {
            x: 3,
            y: 2,
            w: 1,
            h: 1,
        });
        assert_eq!(g.cell_at(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0), (3, 2));
        // The gap between two cells belongs to the nearer one.
        assert_eq!(g.cell_at(r[0] - 8.0, r[1] + 5.0), (2, 2));
        assert_eq!(g.cell_at(r[0] - 6.0, r[1] + 5.0), (3, 2));
    }

    #[test]
    fn a_move_keeps_the_grab_point_and_stays_on_the_grid() {
        let g = wide();
        let layout = preset_layout("desk", Shape::Wide);
        let player = layout.iter().find(|i| i.kind == Kind::Player).unwrap();
        // Grabbed in its second cell: dropping at column 5 puts its left edge at column 4.
        let at = g.rect(Cells {
            x: 5,
            y: 3,
            w: 1,
            h: 1,
        });
        let pointer = (at[0] + 3.0, at[1] + 3.0);
        let c = drag_target(&g, player, Mode::Move, (1, 0), pointer);
        assert_eq!((c.x, c.y, c.w, c.h), (4, 3, 6, 2));
        // Dragged past the right edge: it stops where it still fits.
        let c = drag_target(&g, player, Mode::Move, (0, 0), (5000.0, 5000.0));
        assert_eq!((c.x, c.y), (6, 6));
        let c = drag_target(&g, player, Mode::Move, (3, 1), (0.0, 0.0));
        assert_eq!((c.x, c.y), (0, 0));
    }

    #[test]
    fn a_resize_runs_from_the_corner_to_the_pointer_never_under_the_minimum() {
        let g = wide();
        let layout = preset_layout("desk", Shape::Wide);
        let player = layout.iter().find(|i| i.kind == Kind::Player).unwrap();
        // Its corner is at column 3, row 0: the pointer in column 10, row 4 makes it 8 × 5.
        let at = g.rect(Cells {
            x: 10,
            y: 4,
            w: 1,
            h: 1,
        });
        let c = drag_target(&g, player, Mode::Resize, (0, 0), (at[0] + 2.0, at[1] + 2.0));
        assert_eq!((c.x, c.y, c.w, c.h), (3, 0, 8, 5));
        // Back over its own corner: the least it may be (3 × 2 for a player).
        let c = drag_target(&g, player, Mode::Resize, (0, 0), (0.0, 0.0));
        assert_eq!((c.w, c.h), (3, 2));
        // Off the far corner: as much as the grid has left of it.
        let c = drag_target(&g, player, Mode::Resize, (0, 0), (5000.0, 5000.0));
        assert_eq!((c.w, c.h), (9, 8));
    }
}
