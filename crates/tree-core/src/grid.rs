//! The game grid. It wraps around the tree. A column is an angle around the
//! trunk. A row is a height. Each pixel belongs to exactly one cell.

use core::f32::consts::PI;

use crate::buf::{Bounded, Buf};
use crate::frame::{MAX_PIXELS, PixelPos};

/// The number of columns (angle steps around the trunk).
pub const COLS: usize = 12;
/// The number of rows (height steps).
pub const ROWS: usize = 6;
/// The number of cells. It is below 256, thus a cell index fits in one byte.
pub const CELLS: usize = COLS * ROWS;
/// A cell set with all cells. Bit `n` is cell `n`.
pub const ALL_CELLS: u128 = (1 << CELLS) - 1;

/// The map from pixels to cells.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grid {
    cells: Buf<u8>,
}

/// Return the column of a pixel. The angle -PI is column 0. The angle PI is the last column.
fn column(pos: &PixelPos) -> usize {
    let turn = (libm::atan2f(f32::from(pos.y), f32::from(pos.x)) + PI) / (2.0 * PI);
    ((turn * COLS as f32) as usize).min(COLS - 1)
}

/// Return the lowest and the highest height of the pixels.
fn height_range(positions: &[PixelPos]) -> (i32, i32) {
    let low = positions.iter().map(|p| i32::from(p.z)).min();
    let high = positions.iter().map(|p| i32::from(p.z)).max();
    (low.unwrap_or(0), high.unwrap_or(0))
}

/// Return the row of a height between `low` and `high`.
fn row(z: i16, low: i32, high: i32) -> usize {
    let part = i64::from(i32::from(z) - low) * ROWS as i64;
    (part / i64::from(high - low + 1)) as usize
}

impl Grid {
    /// Map each pixel to a cell. Use at most `MAX_PIXELS` positions.
    pub fn new(positions: &[PixelPos]) -> Self {
        let positions = &positions[..positions.len().min(MAX_PIXELS)];
        let (low, high) = height_range(positions);
        let mut cells = Buf::default();
        for pos in positions {
            let cell = row(pos.z, low, high) * COLS + column(pos);
            // The loop is at most `MAX_PIXELS` long, thus the push cannot fail.
            let _ = cells.push_bounded(cell as u8);
        }
        Self { cells }
    }

    /// Return the cell of each pixel, in pixel order.
    pub fn cells(&self) -> &[u8] {
        &self.cells
    }

    /// Return the set of cells that have one or more pixels. Bit `n` is cell `n`.
    /// A grid without pixels gives all cells.
    pub fn lit_cells(&self) -> u128 {
        let lit = self.cells.iter().fold(0, |set, c| set | 1u128 << c);
        if lit == 0 { ALL_CELLS } else { lit }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spiral::{SpiralParams, spiral_positions};

    fn spiral(count: usize) -> std::vec::Vec<PixelPos> {
        let params = SpiralParams {
            count,
            height: 2000.0,
            base_diameter: 1200.0,
            top_diameter: 0.0,
            turn_spacing: 250.0,
        };
        spiral_positions(&params).unwrap().to_vec()
    }

    #[test]
    fn every_pixel_has_one_cell_inside_the_grid() {
        let positions = spiral(500);
        let grid = Grid::new(&positions);
        assert_eq!(grid.cells().len(), 500);
        assert!(grid.cells().iter().all(|c| usize::from(*c) < CELLS));
    }

    #[test]
    fn the_spiral_fills_every_cell() {
        let grid = Grid::new(&spiral(500));
        for cell in 0..CELLS {
            assert!(grid.cells().contains(&(cell as u8)), "cell {cell} is empty");
        }
    }

    #[test]
    fn height_gives_the_row_and_angle_gives_the_column() {
        let positions = [
            PixelPos::new(100, 0, 0),
            PixelPos::new(0, 100, 0),
            PixelPos::new(-100, 0, 0),
            PixelPos::new(0, -100, 1000),
        ];
        let cells = Grid::new(&positions).cells().to_vec();
        assert_eq!(cells[0], (COLS / 2) as u8);
        assert_eq!(cells[1], (COLS * 3 / 4) as u8);
        assert_eq!(cells[2], (COLS - 1) as u8);
        assert_eq!(cells[3], ((ROWS - 1) * COLS + COLS / 4) as u8);
    }

    #[test]
    fn a_flat_or_empty_tree_gives_row_zero() {
        let flat = [PixelPos::new(50, 50, 300), PixelPos::new(-50, 50, 300)];
        assert!(
            Grid::new(&flat)
                .cells()
                .iter()
                .all(|c| usize::from(*c) < COLS)
        );
        assert!(Grid::new(&[]).cells().is_empty());
    }

    #[test]
    fn lit_cells_are_the_cells_with_pixels() {
        let positions = [PixelPos::new(100, 0, 0), PixelPos::new(0, -100, 1000)];
        let lit = Grid::new(&positions).lit_cells();
        let expected = 1u128 << (COLS / 2) | 1u128 << ((ROWS - 1) * COLS + COLS / 4);
        assert_eq!(lit, expected);
        assert_eq!(Grid::new(&spiral(500)).lit_cells(), ALL_CELLS);
        assert_eq!(Grid::new(&[]).lit_cells(), ALL_CELLS);
    }

    #[test]
    fn the_pixel_on_the_trunk_has_a_cell() {
        let grid = Grid::new(&[PixelPos::new(0, 0, 0)]);
        assert_eq!(grid.cells().len(), 1);
    }

    #[test]
    fn extra_positions_are_ignored() {
        let positions = std::vec![PixelPos::new(1, 1, 1); MAX_PIXELS + 5];
        assert_eq!(Grid::new(&positions).cells().len(), MAX_PIXELS);
    }
}
