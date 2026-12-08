//! The pixels and the timing constants of the Breakout game. The rules are in `breakout.rs`.

use crate::breakout::{BLOCK_ROWS, Breakout, BreakoutPhase, FIRST_BLOCK_ROW};
use crate::color::Rgb;
use crate::grid::COLS;

/// The time between two paddle moves while a hold is set, in milliseconds.
pub(crate) const PADDLE_STEP_MS: u64 = 120;
/// The number of cell colours. A cell index is one byte, thus it always fits.
pub(crate) const TABLE_LEN: usize = 256;

const PADDLE: Rgb = Rgb::new(0, 180, 255);
const BALL: Rgb = Rgb::new(255, 255, 255);
const LOST: Rgb = Rgb::new(220, 0, 0);
const WON: Rgb = Rgb::new(0, 220, 40);
/// The colour of each row of blocks, from the lowest row to the top row.
const ROW_COLORS: [Rgb; BLOCK_ROWS] = [
    Rgb::new(255, 40, 40),
    Rgb::new(255, 140, 0),
    Rgb::new(255, 230, 0),
    Rgb::new(60, 220, 60),
];

/// Return the colour of a block cell.
fn block_color(cell: u8) -> Rgb {
    let row = usize::from(cell) / COLS;
    ROW_COLORS[row
        .saturating_sub(FIRST_BLOCK_ROW)
        .min(ROW_COLORS.len() - 1)]
}

/// Return the colours of the paddle and the ball. A finished game changes them.
fn mover_colors(phase: BreakoutPhase) -> (Rgb, Rgb) {
    match phase {
        BreakoutPhase::Playing => (PADDLE, BALL),
        BreakoutPhase::Over => (LOST, LOST),
        BreakoutPhase::Won => (WON, WON),
    }
}

/// Return the colour of each cell of a Breakout game.
pub(crate) fn cell_colors(game: &Breakout) -> [Rgb; TABLE_LEN] {
    let (paddle, ball) = mover_colors(game.phase());
    let mut table = [Rgb::BLACK; TABLE_LEN];
    for cell in game.blocks().iter() {
        table[usize::from(cell)] = block_color(cell);
    }
    for cell in game.paddle_cells() {
        table[usize::from(cell)] = paddle;
    }
    table[usize::from(game.ball())] = ball;
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::ALL_CELLS;

    #[test]
    fn a_new_game_shows_four_block_rows_the_paddle_and_the_ball() {
        let game = Breakout::new(0, ALL_CELLS);
        let table = cell_colors(&game);
        for (n, color) in ROW_COLORS.iter().enumerate() {
            let cell = (FIRST_BLOCK_ROW + n) * COLS + 3;
            assert_eq!(table[cell], *color);
        }
        for cell in game.paddle_cells() {
            assert_eq!(table[usize::from(cell)], PADDLE);
        }
        assert_eq!(table[usize::from(game.ball())], BALL);
        assert_eq!(table[0], Rgb::BLACK);
    }

    #[test]
    fn a_finished_game_changes_the_paddle_and_the_ball() {
        assert_eq!(mover_colors(BreakoutPhase::Over), (LOST, LOST));
        assert_eq!(mover_colors(BreakoutPhase::Won), (WON, WON));
        assert_eq!(mover_colors(BreakoutPhase::Playing), (PADDLE, BALL));
    }

    #[test]
    fn a_cell_below_the_blocks_uses_the_first_colour() {
        assert_eq!(block_color(0), ROW_COLORS[0]);
    }
}
