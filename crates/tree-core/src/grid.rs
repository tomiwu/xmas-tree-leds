//! The game grid. It models an ideal tree: a perfect cone with `RUNS` vertical runs
//! of lights. The runs are serpentine: up, down, up, and so on. The grid uses only
//! the pixel count and the pixel index. It does not use the camera map or the
//! computed spiral. Each pixel belongs to exactly one cell.

use crate::buf::{Bounded, Buf};
use crate::frame::MAX_PIXELS;

/// The number of columns. One column is one run of lights.
pub const COLS: usize = 22;
/// The number of vertical runs. It is equal to `COLS`.
pub const RUNS: usize = COLS;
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

/// Return the number of pixels of a run. The first `count % RUNS` runs have one extra pixel.
fn run_len(count: usize, run: usize) -> usize {
    count / RUNS + usize::from(run < count % RUNS)
}

/// Return the cell of the pixel `index` in the run `run`. The run has `len` pixels.
/// An even run goes up. An odd run goes down. Thus the height flips on an odd run.
fn run_cell(run: usize, index: usize, len: usize) -> u8 {
    let height = if run.is_multiple_of(2) {
        index
    } else {
        len - 1 - index
    };
    let row = (height * ROWS / len).min(ROWS - 1);
    (row * COLS + run) as u8
}

impl Grid {
    /// Map each pixel to a cell for a tree with `count` pixels. Use at most `MAX_PIXELS`.
    /// The grid depends only on `count` and on the pixel index.
    pub fn from_pixel_count(count: usize) -> Self {
        let count = count.min(MAX_PIXELS);
        let mut cells = Buf::default();
        for run in 0..RUNS {
            let len = run_len(count, run);
            for index in 0..len {
                // The loops make `count` cells at most, thus the push cannot fail.
                let _ = cells.push_bounded(run_cell(run, index, len));
            }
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

    fn runs_of(grid: &Grid) -> std::vec::Vec<usize> {
        let mut sizes = std::vec![0; RUNS];
        for cell in grid.cells() {
            sizes[usize::from(*cell) % COLS] += 1;
        }
        sizes
    }

    fn pixels_in(grid: &Grid, cell: usize) -> usize {
        grid.cells()
            .iter()
            .filter(|c| usize::from(**c) == cell)
            .count()
    }

    #[test]
    fn the_grid_has_22_columns_and_10_rows() {
        assert_eq!((COLS, ROWS, CELLS, RUNS), (22, 10, 220, 22));
    }

    #[test]
    fn every_pixel_has_one_cell_inside_the_grid() {
        for count in [1, 23, 220, 500, 750, MAX_PIXELS] {
            let grid = Grid::from_pixel_count(count);
            assert_eq!(grid.cells().len(), count);
            assert!(grid.cells().iter().all(|c| usize::from(*c) < CELLS));
        }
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
        assert_eq!(set.iter().collect::<std::vec::Vec<u8>>(), [0, 127, 219]);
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

    #[test]
    fn a_count_of_zero_gives_no_cells_and_all_lit_cells() {
        let grid = Grid::from_pixel_count(0);
        assert!(grid.cells().is_empty());
        assert_eq!(grid.lit_cells(), ALL_CELLS);
    }

    #[test]
    fn a_count_above_the_maximum_is_capped() {
        let grid = Grid::from_pixel_count(MAX_PIXELS + 5);
        assert_eq!(grid.cells().len(), MAX_PIXELS);
    }

    #[test]
    fn a_count_of_750_gives_two_long_runs_and_no_empty_cell() {
        let grid = Grid::from_pixel_count(750);
        assert_eq!(grid.cells().len(), 750);
        let sizes = runs_of(&grid);
        assert_eq!(sizes[..2], [35, 35]);
        assert!(sizes[2..].iter().all(|size| *size == 34));
        assert_eq!(grid.lit_cells(), ALL_CELLS);
        for cell in 0..CELLS {
            assert!(pixels_in(&grid, cell) >= 1, "cell {cell} is empty");
        }
    }

    #[test]
    fn the_runs_are_serpentine() {
        let grid = Grid::from_pixel_count(750);
        let cell = |col: usize, row: usize| (row * COLS + col) as u8;
        let cells = grid.cells();
        assert_eq!(cells[0], cell(0, 0));
        assert_eq!(cells[34], cell(0, ROWS - 1));
        assert_eq!(cells[35], cell(1, ROWS - 1));
        assert_eq!(cells[69], cell(1, 0));
        assert_eq!(cells[70], cell(2, 0));
    }

    #[test]
    fn a_count_of_220_gives_one_pixel_in_each_cell() {
        let grid = Grid::from_pixel_count(220);
        assert!(runs_of(&grid).iter().all(|size| *size == 10));
        for cell in 0..CELLS {
            assert_eq!(pixels_in(&grid, cell), 1, "cell {cell}");
        }
    }

    #[test]
    fn a_remainder_gives_the_first_runs_one_extra_pixel() {
        let sizes = runs_of(&Grid::from_pixel_count(23));
        assert_eq!(sizes[..2], [2, 1]);
        assert!(sizes[2..].iter().all(|size| *size == 1));
    }

    #[test]
    fn a_small_tree_has_empty_cells_and_they_are_not_lit() {
        let grid = Grid::from_pixel_count(30);
        let lit = grid.lit_cells();
        assert!(lit.iter().count() <= 30);
        assert!(
            lit.iter()
                .all(|cell| pixels_in(&grid, usize::from(cell)) > 0)
        );
        assert!(lit.iter().count() < CELLS);
    }
}
