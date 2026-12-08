//! The rules of Breakout on the tree grid. The code has no clock and no pixels.
//! The caller moves the ball with `step` and the paddle with `move_paddle`,
//! `hold`, `release` and `paddle_step`.

use crate::grid::{ALL_CELLS, CELLS, COLS, CellSet, ROWS};
use crate::snake::{Dir, wrap_col};

/// The width of the paddle in cells.
const PADDLE_WIDTH: usize = 3;
/// The number of rows of blocks. They are the top rows.
pub(crate) const BLOCK_ROWS: usize = 4;
/// The lowest row of blocks.
pub(crate) const FIRST_BLOCK_ROW: usize = ROWS - BLOCK_ROWS;
/// The number of lives of a new game.
const START_LIVES: u8 = 3;
/// The time between two steps at the start, in milliseconds.
const START_STEP_MS: u64 = 400;
/// The time that each group of blocks takes from the step time.
const FASTER_MS: u64 = 20;
/// The number of broken blocks in one group.
const BLOCKS_PER_GROUP: u64 = 4;
/// The shortest time between two steps.
const MIN_STEP_MS: u64 = 120;

/// The state of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakoutPhase {
    Playing,
    /// The player lost the last life.
    Over,
    /// No block remains.
    Won,
}

/// What the ball meets when it tries to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// A free cell. The values are the column and the row.
    Free(usize, usize),
    /// The wall above the top row.
    Top,
    /// The space below row 0.
    Floor,
    /// A paddle cell. The value is the place in the paddle, from 0 to 2.
    Paddle(usize),
    /// A block. The value is the cell.
    Block(u8),
}

/// The state of one game. Cells are numbered `row * COLS + col`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Breakout {
    /// The column of the left cell of the paddle.
    start: usize,
    col: usize,
    row: usize,
    dx: i8,
    dy: i8,
    blocks: CellSet,
    lives: u8,
    score: u16,
    phase: BreakoutPhase,
    held: Option<Dir>,
    seed: u32,
}

impl Default for Breakout {
    fn default() -> Self {
        Self::new(0, ALL_CELLS)
    }
}

/// Return the blocks of a new game: the lit cells in the top rows.
/// An empty `lit` set means all cells, the same as `Grid::lit_cells`.
fn start_blocks(lit: CellSet) -> CellSet {
    let lit = if lit.is_empty() { ALL_CELLS } else { lit };
    let mut blocks = CellSet::empty();
    for cell in (FIRST_BLOCK_ROW * COLS)..CELLS {
        if lit.contains(cell as u8) {
            blocks.insert(cell as u8);
        }
    }
    blocks
}

/// Return the column after one step to the side. The columns wrap around the tree.
fn side_col(col: usize, dx: i8) -> usize {
    (col + COLS).wrapping_add_signed(isize::from(dx)) % COLS
}

/// Return the cell of a column and a row.
fn cell_of(col: usize, row: usize) -> u8 {
    (row * COLS + col) as u8
}

impl Breakout {
    /// Start a game. The paddle is in the middle and the ball is above it.
    /// The blocks fill the top rows, on the cells in `lit` only.
    /// The `seed` decides the first side of the ball.
    pub fn new(seed: u32, lit: CellSet) -> Self {
        let blocks = start_blocks(lit);
        let mut game = Self {
            start: (COLS - PADDLE_WIDTH) / 2,
            col: 0,
            row: 1,
            dx: 1,
            dy: 1,
            blocks,
            lives: START_LIVES,
            score: 0,
            phase: BreakoutPhase::Playing,
            held: None,
            seed,
        };
        game.reset_ball();
        game.check_won();
        game
    }

    /// Put the ball above the centre of the paddle. It moves up and to one side.
    fn reset_ball(&mut self) {
        self.col = (self.start + PADDLE_WIDTH / 2) % COLS;
        self.row = 1;
        self.dx = self.side();
        self.dy = 1;
    }

    /// Return the side from the seed: -1 for left, 1 for right.
    fn side(&self) -> i8 {
        if self.seed.is_multiple_of(2) { 1 } else { -1 }
    }

    /// End the game with a win when no block remains.
    fn check_won(&mut self) {
        if self.blocks.is_empty() {
            self.phase = BreakoutPhase::Won;
        }
    }

    /// Move the paddle one column. It wraps around the tree.
    /// Up and down do nothing. A finished game does nothing.
    pub fn move_paddle(&mut self, dir: Dir) {
        if self.phase == BreakoutPhase::Playing {
            self.start = wrap_col(self.start, dir);
        }
    }

    /// Hold the paddle to the left or to the right. It moves one column at once.
    /// Up and down do nothing.
    pub fn hold(&mut self, dir: Dir) {
        if matches!(dir, Dir::Left | Dir::Right) {
            self.held = Some(dir);
            self.move_paddle(dir);
        }
    }

    /// Stop the held paddle.
    pub fn release(&mut self) {
        self.held = None;
    }

    /// Move the paddle one column in the held direction. No hold does nothing.
    pub fn paddle_step(&mut self) {
        if let Some(dir) = self.held {
            self.move_paddle(dir);
        }
    }

    /// Move the ball one cell and apply the collisions. A finished game does nothing.
    pub fn step(&mut self) {
        if self.phase == BreakoutPhase::Playing {
            self.advance();
        }
    }

    fn advance(&mut self) {
        match self.probe() {
            Next::Free(col, row) => (self.col, self.row) = (col, row),
            Next::Top => self.dy = -self.dy,
            Next::Floor => self.lose_life(),
            Next::Paddle(place) => self.hit_paddle(place),
            Next::Block(cell) => self.hit_block(cell),
        }
    }

    /// Find what is in the next cell of the ball.
    fn probe(&self) -> Next {
        let col = side_col(self.col, self.dx);
        match self.row.checked_add_signed(isize::from(self.dy)) {
            None => Next::Floor,
            Some(row) if row >= ROWS => Next::Top,
            Some(row) => self.probe_cell(col, row),
        }
    }

    fn probe_cell(&self, col: usize, row: usize) -> Next {
        match self.paddle_place(col) {
            Some(place) if row == 0 => Next::Paddle(place),
            _ if self.has_block(col, row) => Next::Block(cell_of(col, row)),
            _ => Next::Free(col, row),
        }
    }

    /// Return the place of a column in the paddle, from 0 to 2. Return `None` outside it.
    fn paddle_place(&self, col: usize) -> Option<usize> {
        Some((col + COLS - self.start) % COLS).filter(|place| *place < PADDLE_WIDTH)
    }

    fn has_block(&self, col: usize, row: usize) -> bool {
        self.blocks.contains(cell_of(col, row))
    }

    /// The ball falls below row 0. The player loses one life.
    fn lose_life(&mut self) {
        self.lives -= 1;
        if self.lives == 0 {
            self.phase = BreakoutPhase::Over;
        } else {
            self.reset_ball();
        }
    }

    /// The ball hits the paddle. It does not enter the paddle. It goes up.
    /// The left cell sends it left. The right cell sends it right.
    fn hit_paddle(&mut self, place: usize) {
        self.dx = match place {
            0 => -1,
            2 => 1,
            _ if self.dx == 0 => self.side(),
            _ => self.dx,
        };
        self.dy = -self.dy;
    }

    /// The ball hits a block. The block breaks. The ball does not enter the cell.
    fn hit_block(&mut self, cell: u8) {
        self.blocks.remove(cell);
        self.score += 1;
        if self.side_entry(cell) {
            self.dx = -self.dx;
        } else {
            self.dy = -self.dy;
        }
        self.check_won();
    }

    /// Return `true` when the ball entered the block `cell` from the side. This is the
    /// case when the cell at the side of the ball has a block and the cell above or
    /// below the ball has none.
    fn side_entry(&self, cell: u8) -> bool {
        let (col, row) = (usize::from(cell) % COLS, usize::from(cell) / COLS);
        self.dx != 0 && self.has_block(col, self.row) && !self.has_block(self.col, row)
    }

    /// Return the three cells of the paddle. They are on row 0.
    pub fn paddle_cells(&self) -> [u8; PADDLE_WIDTH] {
        core::array::from_fn(|n| cell_of((self.start + n) % COLS, 0))
    }

    /// Return the cell of the ball.
    pub fn ball(&self) -> u8 {
        cell_of(self.col, self.row)
    }

    /// Return the speed of the ball as `(dx, dy)`. `dy` is never 0 while the ball moves.
    pub fn velocity(&self) -> (i8, i8) {
        (self.dx, self.dy)
    }

    /// Return the cells that have a block.
    pub fn blocks(&self) -> CellSet {
        self.blocks
    }

    /// Return the number of lives that remain.
    pub fn lives(&self) -> u8 {
        self.lives
    }

    /// Return the number of broken blocks.
    pub fn score(&self) -> u16 {
        self.score
    }

    /// Return the state of the game: playing, over or won.
    pub fn phase(&self) -> BreakoutPhase {
        self.phase
    }

    /// Return the time between two steps in milliseconds. It falls with the score.
    pub fn step_ms(&self) -> u64 {
        let gain = FASTER_MS * (u64::from(self.score) / BLOCKS_PER_GROUP);
        START_STEP_MS.saturating_sub(gain).max(MIN_STEP_MS)
    }
}

#[cfg(test)]
impl Breakout {
    /// Test helper: keep one block, and set the lives. The paddle and the ball stay.
    pub(crate) fn keep_one_block(&mut self, col: usize, row: usize, lives: u8) {
        self.blocks = CellSet::empty();
        self.blocks.insert(cell_of(col, row));
        self.lives = lives;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::vec::Vec;

    fn game() -> Breakout {
        Breakout::new(0, ALL_CELLS)
    }

    /// Put the ball at a place with a speed.
    fn ball_at(game: &mut Breakout, col: usize, row: usize, dx: i8, dy: i8) {
        (game.col, game.row, game.dx, game.dy) = (col, row, dx, dy);
    }

    fn only_blocks(game: &mut Breakout, cells: &[(usize, usize)]) {
        game.blocks = CellSet::empty();
        for (col, row) in cells {
            game.blocks.insert(cell_of(*col, *row));
        }
    }

    #[test]
    fn a_new_game_has_a_paddle_a_ball_lives_and_blocks() {
        let game = game();
        assert_eq!(game.paddle_cells(), [9, 10, 11]);
        assert_eq!(game.ball(), (COLS + 10) as u8);
        assert_eq!(game.velocity(), (1, 1));
        assert_eq!((game.lives(), game.score()), (3, 0));
        assert_eq!(game.phase(), BreakoutPhase::Playing);
        let expected: Vec<u8> = (132..220).collect();
        assert_eq!(game.blocks().iter().collect::<Vec<u8>>(), expected);
        assert_eq!(Breakout::default(), game);
    }

    #[test]
    fn the_seed_picks_the_first_side() {
        assert_eq!(Breakout::new(2, ALL_CELLS).velocity(), (1, 1));
        assert_eq!(Breakout::new(3, ALL_CELLS).velocity(), (-1, 1));
    }

    #[test]
    fn the_paddle_moves_one_column_and_wraps() {
        let mut game = game();
        game.move_paddle(Dir::Left);
        assert_eq!(game.paddle_cells(), [8, 9, 10]);
        game.move_paddle(Dir::Right);
        game.move_paddle(Dir::Right);
        assert_eq!(game.paddle_cells(), [10, 11, 12]);
        game.start = 0;
        game.move_paddle(Dir::Left);
        assert_eq!(game.paddle_cells(), [21, 0, 1]);
        game.move_paddle(Dir::Right);
        assert_eq!(game.paddle_cells(), [0, 1, 2]);
        game.start = 20;
        game.move_paddle(Dir::Right);
        assert_eq!(game.paddle_cells(), [21, 0, 1]);
        game.move_paddle(Dir::Right);
        assert_eq!(game.paddle_cells(), [0, 1, 2]);
    }

    #[test]
    fn up_and_down_do_not_move_the_paddle() {
        let mut game = game();
        game.move_paddle(Dir::Up);
        game.move_paddle(Dir::Down);
        game.hold(Dir::Up);
        game.paddle_step();
        assert_eq!(game.paddle_cells(), [9, 10, 11]);
    }

    #[test]
    fn a_hold_moves_at_once_and_on_each_paddle_step_until_release() {
        let mut game = game();
        game.hold(Dir::Left);
        assert_eq!(game.start, 8);
        game.paddle_step();
        game.paddle_step();
        assert_eq!(game.start, 6);
        game.hold(Dir::Right);
        game.paddle_step();
        assert_eq!(game.start, 8);
        game.release();
        game.paddle_step();
        assert_eq!(game.start, 8);
    }

    #[test]
    fn a_hold_does_not_move_the_paddle_after_over_or_won() {
        for phase in [BreakoutPhase::Over, BreakoutPhase::Won] {
            let mut game = game();
            game.hold(Dir::Left);
            game.phase = phase;
            game.paddle_step();
            game.hold(Dir::Right);
            game.move_paddle(Dir::Left);
            assert_eq!(game.start, 8);
        }
    }

    #[test]
    fn the_ball_moves_one_cell_and_wraps_in_the_column() {
        let mut game = game();
        ball_at(&mut game, 21, 2, 1, 1);
        game.step();
        assert_eq!(game.ball(), cell_of(0, 3));
        ball_at(&mut game, 0, 3, -1, -1);
        game.step();
        assert_eq!(game.ball(), cell_of(21, 2));
    }

    #[test]
    fn the_ball_bounces_from_the_top_row() {
        let mut game = game();
        game.blocks = CellSet::empty();
        game.blocks.insert(0);
        ball_at(&mut game, 4, ROWS - 1, 1, 1);
        game.step();
        assert_eq!(game.velocity(), (1, -1));
        assert_eq!(game.ball(), cell_of(4, ROWS - 1));
        game.step();
        assert_eq!(game.ball(), cell_of(5, ROWS - 2));
    }

    #[test]
    fn the_ball_bounces_from_the_paddle_by_the_hit_point() {
        let cases = [(9, 0, -1), (10, 0, 1), (11, 0, 1), (9, 1, 1), (12, -1, 1)];
        for (col, dx, expected) in cases {
            let mut game = game();
            ball_at(&mut game, col, 1, dx, -1);
            game.step();
            let (new_dx, new_dy) = game.velocity();
            assert_eq!(new_dy, 1, "col {col} dx {dx}");
            assert_eq!(game.ball(), cell_of(col, 1), "the ball stays above");
            assert_eq!(new_dx, expected, "col {col} dx {dx}");
        }
    }

    #[test]
    fn the_left_hit_goes_left_and_the_centre_hit_keeps_the_side() {
        let mut game = game();
        ball_at(&mut game, 9, 1, 0, -1);
        game.step();
        assert_eq!(game.velocity(), (-1, 1));
        ball_at(&mut game, 9, 1, 1, -1);
        game.step();
        assert_eq!(game.velocity(), (1, 1));
        ball_at(&mut game, 11, 1, -1, -1);
        game.step();
        assert_eq!(game.velocity(), (-1, 1));
    }

    #[test]
    fn a_centre_hit_without_a_side_takes_the_side_from_the_seed() {
        let mut game = Breakout::new(1, ALL_CELLS);
        ball_at(&mut game, 10, 1, 0, -1);
        game.step();
        assert_eq!(game.velocity(), (-1, 1));
    }

    #[test]
    fn a_paddle_that_wraps_catches_the_ball() {
        let mut game = game();
        game.start = 21;
        ball_at(&mut game, 1, 1, 0, -1);
        game.step();
        assert_eq!(game.velocity(), (1, 1));
        ball_at(&mut game, 21, 1, 0, -1);
        game.step();
        assert_eq!(game.velocity(), (-1, 1));
    }

    #[test]
    fn a_block_hit_clears_the_block_and_bounces_down() {
        let mut game = game();
        ball_at(&mut game, 3, ROWS - BLOCK_ROWS - 1, 1, 1);
        game.step();
        assert!(!game.blocks().contains(cell_of(4, 6)));
        assert!(game.blocks().contains(cell_of(3, 6)));
        assert_eq!(game.score(), 1);
        assert_eq!(game.velocity(), (1, -1));
        assert_eq!(game.ball(), cell_of(3, 5));
        assert_eq!(game.phase(), BreakoutPhase::Playing);
    }

    #[test]
    fn a_block_hit_from_the_side_reverses_dx() {
        let mut game = game();
        only_blocks(&mut game, &[(4, 7), (4, 8)]);
        ball_at(&mut game, 3, 7, 1, 1);
        game.step();
        assert!(!game.blocks().contains(cell_of(4, 8)));
        assert_eq!(game.velocity(), (-1, 1));
        assert_eq!(game.ball(), cell_of(3, 7));
    }

    #[test]
    fn a_corner_hit_reverses_dy() {
        let mut game = game();
        only_blocks(&mut game, &[(4, 8), (0, 6)]);
        ball_at(&mut game, 3, 7, 1, 1);
        game.step();
        assert_eq!(game.velocity(), (1, -1));
    }

    #[test]
    fn a_hit_with_blocks_at_the_side_and_above_reverses_dy() {
        let mut game = game();
        only_blocks(&mut game, &[(4, 7), (3, 8), (4, 8)]);
        ball_at(&mut game, 3, 7, 1, 1);
        game.step();
        assert!(!game.blocks().contains(cell_of(4, 8)));
        assert_eq!(game.velocity(), (1, -1));
        assert_eq!(game.ball(), cell_of(3, 7));
    }

    #[test]
    fn a_straight_hit_reverses_dy() {
        let mut game = game();
        only_blocks(&mut game, &[(3, 8), (0, 6)]);
        ball_at(&mut game, 3, 7, 0, 1);
        game.step();
        assert_eq!(game.velocity(), (0, -1));
    }

    #[test]
    fn the_ball_passes_a_hole_in_the_blocks() {
        let mut game = game();
        game.blocks.remove(cell_of(3, 6));
        ball_at(&mut game, 3, 5, 0, 1);
        game.step();
        assert_eq!(game.ball(), cell_of(3, 6));
        assert_eq!(game.score(), 0);
    }

    #[test]
    fn a_ball_that_passes_the_paddle_costs_a_life_and_resets() {
        let mut game = game();
        game.move_paddle(Dir::Right);
        ball_at(&mut game, 2, 0, -1, -1);
        game.step();
        assert_eq!((game.lives(), game.phase()), (2, BreakoutPhase::Playing));
        assert_eq!(game.ball(), cell_of(11, 1));
        assert_eq!(game.velocity(), (1, 1));
        assert_eq!(game.blocks().iter().count(), 88);
    }

    #[test]
    fn the_ball_can_reach_row_zero_beside_the_paddle() {
        let mut game = game();
        ball_at(&mut game, 5, 1, 0, -1);
        game.step();
        assert_eq!(game.ball(), cell_of(5, 0));
        game.step();
        assert_eq!(game.lives(), 2);
    }

    #[test]
    fn the_last_life_ends_the_game_and_a_step_changes_nothing() {
        let mut game = game();
        game.lives = 1;
        ball_at(&mut game, 2, 0, 1, -1);
        game.step();
        assert_eq!((game.lives(), game.phase()), (0, BreakoutPhase::Over));
        let before = game.clone();
        game.step();
        assert_eq!(game, before);
    }

    #[test]
    fn the_last_block_wins_the_game_and_a_step_changes_nothing() {
        let mut game = game();
        only_blocks(&mut game, &[(4, 6)]);
        ball_at(&mut game, 3, 5, 1, 1);
        game.step();
        assert_eq!(game.phase(), BreakoutPhase::Won);
        assert_eq!(game.score(), 1);
        let before = game.clone();
        game.step();
        assert_eq!(game, before);
    }

    #[test]
    fn the_step_time_falls_with_the_score_down_to_the_minimum() {
        let mut game = game();
        let cases = [
            (0, 400),
            (3, 400),
            (4, 380),
            (8, 360),
            (56, 120),
            (500, 120),
        ];
        for (score, expected) in cases {
            game.score = score;
            assert_eq!(game.step_ms(), expected, "score {score}");
        }
    }

    #[test]
    fn blocks_exist_only_on_lit_cells() {
        let mut lit = CellSet::empty();
        for cell in [0u8, 5, 61, 132, 133, 219] {
            lit.insert(cell);
        }
        let game = Breakout::new(0, lit);
        assert_eq!(game.blocks().iter().collect::<Vec<u8>>(), [132, 133, 219]);
    }

    #[test]
    fn a_win_counts_only_the_lit_blocks() {
        let mut lit = CellSet::empty();
        lit.insert(cell_of(4, 6));
        let mut game = Breakout::new(0, lit);
        assert_eq!(game.phase(), BreakoutPhase::Playing);
        ball_at(&mut game, 3, 5, 1, 1);
        game.step();
        assert_eq!(game.phase(), BreakoutPhase::Won);
    }

    #[test]
    fn an_empty_lit_set_means_all_cells() {
        let game = Breakout::new(0, CellSet::empty());
        assert_eq!(game.blocks().iter().count(), BLOCK_ROWS * COLS);
    }

    #[test]
    fn a_lit_set_without_cells_in_the_block_rows_gives_a_won_game() {
        let mut lit = CellSet::empty();
        lit.insert(3);
        assert_eq!(Breakout::new(0, lit).phase(), BreakoutPhase::Won);
    }
}
