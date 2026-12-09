//! The game grid. It cuts the tree into `COLS` columns around the trunk and `ROWS` rows
//! in height. The grid uses the pixel positions (the camera map, or the computed spiral
//! when no map is saved). It does not use the pixel index, thus the wiring does not
//! matter. Each pixel belongs to exactly one cell.

use crate::buf::{Bounded, Buf};
use crate::frame::{MAX_PIXELS, PixelPos};

/// The number of columns. A column is a sector of the tree, seen from above.
pub const COLS: usize = 22;
/// The number of rows (height steps). Row 0 is the base. The last row is the tip.
pub const ROWS: usize = 10;
/// The number of cells. It is below 256, thus a cell index fits in one byte.
pub const CELLS: usize = COLS * ROWS;
/// The size of a `CellSet` in bytes.
const SET_BYTES: usize = CELLS.div_ceil(8);
/// A cell set with all cells.
pub const ALL_CELLS: CellSet = CellSet::all();

/// A set of cells. Bit `n` is cell `n`. It uses 28 bytes and no heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSet([u8; SET_BYTES]);

impl Default for CellSet {
    fn default() -> Self {
        Self::empty()
    }
}

impl CellSet {
    /// Return a set without cells.
    pub const fn empty() -> Self {
        Self([0; SET_BYTES])
    }

    /// Return a set with all cells.
    pub const fn all() -> Self {
        let mut bytes = [0; SET_BYTES];
        let mut cell = 0;
        while cell < CELLS {
            bytes[cell / 8] |= 1 << (cell % 8);
            cell += 1;
        }
        Self(bytes)
    }

    /// Add a cell. A cell outside the grid does nothing.
    pub fn insert(&mut self, cell: u8) {
        if usize::from(cell) < CELLS {
            self.0[usize::from(cell / 8)] |= 1 << (cell % 8);
        }
    }

    /// Remove a cell. A cell outside the grid does nothing.
    pub fn remove(&mut self, cell: u8) {
        if usize::from(cell) < CELLS {
            self.0[usize::from(cell / 8)] &= !(1 << (cell % 8));
        }
    }

    /// Return `true` when the set has the cell.
    pub fn contains(&self, cell: u8) -> bool {
        let byte = self.0.get(usize::from(cell / 8)).copied().unwrap_or(0);
        byte & (1 << (cell % 8)) != 0
    }

    /// Return `true` when the set has no cell.
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|byte| *byte == 0)
    }

    /// Return the cells of the set in rising order.
    pub fn iter(&self) -> impl Iterator<Item = u8> + '_ {
        (0..CELLS as u8).filter(|cell| self.contains(*cell))
    }
}

/// The map from pixels to cells.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grid {
    cells: Buf<u8>,
}

/// Return the lowest and the highest height of `positions`. No position gives (0, 0).
fn height_range(positions: &[PixelPos]) -> (i16, i16) {
    let low = positions.iter().map(|pos| pos.z).min().unwrap_or(0);
    let high = positions.iter().map(|pos| pos.z).max().unwrap_or(0);
    (low, high)
}

/// Return the column of a position. Column 0 starts at the +X axis. The azimuth
/// rises counter-clockwise, seen from above. Thus, seen from the -Y side, the
/// columns rise to the right.
fn column(pos: PixelPos) -> usize {
    let turns = libm::atan2f(f32::from(pos.y), f32::from(pos.x)) / core::f32::consts::TAU;
    let part = turns - libm::floorf(turns);
    ((part * COLS as f32) as usize).min(COLS - 1)
}

/// Return the row of the height `z`. Row 0 holds the height `low`. The last row holds `high`.
fn row(z: i16, low: i16, high: i16) -> usize {
    let span = i32::from(high) - i32::from(low) + 1;
    let step = (i32::from(z) - i32::from(low)) * ROWS as i32 / span;
    usize::try_from(step).unwrap_or(0).min(ROWS - 1)
}

impl Grid {
    /// Map each pixel to a cell. Use at most `MAX_PIXELS` positions.
    /// The rows split the height from the lowest to the highest position in equal steps.
    pub fn from_positions(positions: &[PixelPos]) -> Self {
        let positions = positions.get(..MAX_PIXELS).unwrap_or(positions);
        let (low, high) = height_range(positions);
        let mut cells = Buf::default();
        for pos in positions {
            let cell = row(pos.z, low, high) * COLS + column(*pos);
            // The loop makes `MAX_PIXELS` cells at most, thus the push cannot fail.
            let _ = cells.push_bounded(cell as u8);
        }
        Self { cells }
    }

    /// Return the cell of each pixel, in pixel order.
    pub fn cells(&self) -> &[u8] {
        &self.cells
    }

    /// Return the set of cells that have one or more pixels.
    /// A grid without pixels gives all cells.
    pub fn lit_cells(&self) -> CellSet {
        let mut lit = CellSet::empty();
        for cell in self.cells.iter() {
            lit.insert(*cell);
        }
        if lit.is_empty() { ALL_CELLS } else { lit }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// The position in the middle of column `col` and at the height `z`. Radius 500 mm.
    fn at(col: usize, z: i16) -> PixelPos {
        let turns = (col as f32 + 0.5) / COLS as f32;
        let angle = turns * core::f32::consts::TAU;
        let (x, y) = (500.0 * libm::cosf(angle), 500.0 * libm::sinf(angle));
        PixelPos::new(x as i16, y as i16, z)
    }

    /// A position for each cell, in a reversed order that is not the order of the cells.
    fn full_tree() -> Vec<PixelPos> {
        let mut out = Vec::new();
        for row in (0..ROWS).rev() {
            for col in (0..COLS).rev() {
                out.push(at(col, (row * 100) as i16));
            }
        }
        out
    }

    fn cell(col: usize, row: usize) -> u8 {
        (row * COLS + col) as u8
    }

    #[test]
    fn the_grid_has_22_columns_and_10_rows() {
        assert_eq!((COLS, ROWS, CELLS), (22, 10, 220));
    }

    #[test]
    fn every_pixel_has_one_cell_inside_the_grid() {
        let grid = Grid::from_positions(&full_tree());
        assert_eq!(grid.cells().len(), CELLS);
        assert!(grid.cells().iter().all(|c| usize::from(*c) < CELLS));
    }

    #[test]
    fn a_tree_with_a_pixel_for_each_cell_has_no_dark_cell() {
        let grid = Grid::from_positions(&full_tree());
        assert_eq!(grid.lit_cells(), ALL_CELLS);
    }

    #[test]
    fn the_cell_does_not_depend_on_the_pixel_index() {
        let tree = full_tree();
        let reversed: Vec<PixelPos> = tree.iter().rev().copied().collect();
        let grid = Grid::from_positions(&tree);
        let other = Grid::from_positions(&reversed);
        let mut cells: Vec<u8> = other.cells().to_vec();
        cells.reverse();
        assert_eq!(grid.cells(), cells.as_slice());
    }

    #[test]
    fn the_rows_follow_the_height() {
        let tree: Vec<PixelPos> = (0..ROWS).map(|r| at(3, (r * 100) as i16 + 50)).collect();
        let cells = Grid::from_positions(&tree);
        let expected: Vec<u8> = (0..ROWS).map(|r| cell(3, r)).collect();
        assert_eq!(cells.cells(), expected.as_slice());
    }

    #[test]
    fn the_columns_follow_the_azimuth_and_start_at_the_x_axis() {
        let tree: Vec<PixelPos> = (0..COLS).map(|c| at(c, 0)).collect();
        let grid = Grid::from_positions(&tree);
        let expected: Vec<u8> = (0..COLS).map(|c| cell(c, 0)).collect();
        assert_eq!(grid.cells(), expected.as_slice());
    }

    #[test]
    fn a_pixel_just_below_the_x_axis_is_in_the_last_column() {
        let grid = Grid::from_positions(&[PixelPos::new(500, -5, 0), PixelPos::new(500, 5, 0)]);
        assert_eq!(grid.cells(), [cell(COLS - 1, 0), cell(0, 0)]);
    }

    #[test]
    fn a_pixel_on_the_trunk_axis_has_a_cell() {
        let grid = Grid::from_positions(&[PixelPos::new(0, 0, 0), PixelPos::new(0, 0, 900)]);
        assert_eq!(grid.cells(), [cell(0, 0), cell(0, ROWS - 1)]);
    }

    #[test]
    fn the_rows_use_the_range_of_the_map_not_the_range_from_zero() {
        let grid = Grid::from_positions(&[at(0, 1000), at(0, 2000)]);
        assert_eq!(grid.cells(), [cell(0, 0), cell(0, ROWS - 1)]);
    }

    #[test]
    fn a_flat_tree_has_only_row_0() {
        let grid = Grid::from_positions(&[at(0, 7), at(5, 7)]);
        assert!(grid.cells().iter().all(|c| usize::from(*c) < COLS));
    }

    #[test]
    fn extreme_heights_stay_inside_the_grid() {
        let grid = Grid::from_positions(&[at(0, i16::MIN), at(0, i16::MAX)]);
        assert_eq!(grid.cells(), [cell(0, 0), cell(0, ROWS - 1)]);
    }

    #[test]
    fn a_tree_without_positions_has_no_cells_and_all_lit_cells() {
        let grid = Grid::from_positions(&[]);
        assert!(grid.cells().is_empty());
        assert_eq!(grid.lit_cells(), ALL_CELLS);
    }

    #[test]
    fn more_positions_than_the_maximum_are_cut() {
        let grid = Grid::from_positions(&std::vec![at(0, 0); MAX_PIXELS + 5]);
        assert_eq!(grid.cells().len(), MAX_PIXELS);
    }

    #[test]
    fn a_small_tree_has_dark_cells_and_they_are_not_lit() {
        let grid = Grid::from_positions(&[at(0, 0), at(7, 500), at(7, 600)]);
        let lit: Vec<u8> = grid.lit_cells().iter().collect();
        assert_eq!(lit.len(), 3);
        assert!(lit.len() < CELLS);
    }

    #[test]
    fn a_cell_set_inserts_contains_and_iterates() {
        let mut set = CellSet::default();
        assert!(set.is_empty());
        for cell in [0u8, 127, 219] {
            assert!(!set.contains(cell));
            set.insert(cell);
            assert!(set.contains(cell));
        }
        assert!(!set.is_empty());
        assert!(!set.contains(1) && !set.contains(128) && !set.contains(218));
        assert_eq!(set.iter().collect::<Vec<u8>>(), [0, 127, 219]);
    }

    #[test]
    fn a_cell_set_removes_a_cell_and_keeps_the_others() {
        let mut set = ALL_CELLS;
        set.remove(5);
        set.remove(CELLS as u8);
        set.remove(255);
        assert!(!set.contains(5));
        assert_eq!(set.iter().count(), CELLS - 1);
    }

    #[test]
    fn a_cell_outside_the_grid_is_not_in_a_set() {
        let mut set = CellSet::empty();
        set.insert(CELLS as u8);
        set.insert(255);
        assert!(set.is_empty());
        assert!(!set.contains(CELLS as u8));
        assert!(!set.contains(255));
        assert_eq!(CellSet::all(), ALL_CELLS);
        assert_eq!(ALL_CELLS.iter().count(), CELLS);
        assert!(!ALL_CELLS.contains(CELLS as u8));
    }
}
