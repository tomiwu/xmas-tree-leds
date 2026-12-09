//! The games on the tree. A `Game` joins the rules (`Snake` or `Breakout`), the grid
//! and the pixels. The engine gives it the time. It reads no clock. One game runs at a time.

use core::fmt;

use crate::breakout::{Breakout, BreakoutPhase};
use crate::breakout_game::{self, PADDLE_STEP_MS};
use crate::color::Rgb;
use crate::frame::{Frame, PixelPos};
use crate::grid::Grid;
use crate::snake::{Dir, Snake};

/// The time between two steps of a short snake, in milliseconds.
const START_STEP_MS: u64 = 500;
/// The time that each food item takes from the step time.
const FASTER_MS: u64 = 25;
/// The shortest time between two steps.
const MIN_STEP_MS: u64 = 150;
/// The number of cell colours. A cell index is one byte, thus it always fits.
const TABLE_LEN: usize = breakout_game::TABLE_LEN;

const HEAD: Rgb = Rgb::new(255, 255, 255);
const BODY: Rgb = Rgb::new(0, 200, 40);
const FOOD: Rgb = Rgb::new(255, 120, 0);
const LOST: Rgb = Rgb::new(220, 0, 0);

/// The game that runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameKind {
    Snake,
    Breakout,
}

impl GameKind {
    /// Return the name in the command language and in the JSON state.
    pub fn name(self) -> &'static str {
        match self {
            Self::Snake => "snake",
            Self::Breakout => "breakout",
        }
    }
}

/// The state of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GamePhase {
    /// No game runs. The tree shows the effect.
    #[default]
    Off,
    Playing,
    /// The snake hit a wall or itself, or the player lost the last life of Breakout.
    /// The tree shows the game in red.
    Over,
    /// The player broke the last block of Breakout. The tree shows the game in green.
    Won,
}

impl fmt::Display for GamePhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Off => "off",
            Self::Playing => "playing",
            Self::Over => "over",
            Self::Won => "won",
        })
    }
}

impl From<BreakoutPhase> for GamePhase {
    fn from(phase: BreakoutPhase) -> Self {
        match phase {
            BreakoutPhase::Playing => Self::Playing,
            BreakoutPhase::Over => Self::Over,
            BreakoutPhase::Won => Self::Won,
        }
    }
}

/// Return the time between two steps for a snake of `len` cells. A long snake is faster.
pub fn step_ms(len: usize) -> u64 {
    let gain = FASTER_MS * len.saturating_sub(3) as u64;
    START_STEP_MS.saturating_sub(gain).max(MIN_STEP_MS)
}

/// The game state of the engine.
#[derive(Clone, Debug, Default)]
pub struct Game {
    grid: Grid,
    kind: Option<GameKind>,
    snake: Snake,
    breakout: Breakout,
    /// The Snake phase. The Breakout phase comes from the rules.
    snake_phase: GamePhase,
    /// The time of the last Snake step or of the last ball step.
    last_ms: u64,
    /// The time of the last paddle move.
    paddle_ms: u64,
}

impl Game {
    /// Start a new game of `kind` at `now_ms`. The grid uses the pixel `positions`.
    /// A game that runs ends. Thus the new game replaces it.
    pub fn start(&mut self, kind: GameKind, positions: &[PixelPos], now_ms: u64) {
        self.grid = Grid::from_positions(positions);
        let seed = now_ms as u32;
        match kind {
            GameKind::Snake => self.snake = Snake::new(seed, self.grid.lit_cells()),
            GameKind::Breakout => self.breakout = Breakout::new(seed, self.grid.lit_cells()),
        }
        self.kind = Some(kind);
        self.snake_phase = GamePhase::Playing;
        self.last_ms = now_ms;
        self.paddle_ms = now_ms;
    }

    /// End the game. The tree shows the effect again.
    pub fn stop(&mut self) {
        self.kind = None;
        self.snake_phase = GamePhase::Off;
    }

    /// Turn the snake. The turn works when a Snake game runs.
    pub fn turn(&mut self, dir: Dir) {
        if self.kind == Some(GameKind::Snake) && self.snake_phase == GamePhase::Playing {
            self.snake.turn(dir);
        }
    }

    /// Move the Breakout paddle one cell and hold it in the direction `dir`.
    /// The command works when a Breakout game runs.
    pub fn hold(&mut self, dir: Dir, now_ms: u64) {
        if self.kind == Some(GameKind::Breakout) {
            self.breakout.hold(dir);
            self.paddle_ms = now_ms;
        }
    }

    /// Stop the held paddle.
    pub fn release(&mut self) {
        self.breakout.release();
    }

    /// Move the game when the step time is over at `now_ms`. `walls` is the
    /// Snake walls setting. The setting applies at each move.
    pub fn tick(&mut self, now_ms: u64, walls: bool) {
        match self.kind {
            Some(GameKind::Snake) => self.tick_snake(now_ms, walls),
            Some(GameKind::Breakout) => self.tick_breakout(now_ms),
            None => {}
        }
    }

    fn tick_snake(&mut self, now_ms: u64, walls: bool) {
        let due = now_ms.saturating_sub(self.last_ms) >= step_ms(self.snake.len());
        if self.snake_phase != GamePhase::Playing || !due {
            return;
        }
        self.snake.step(walls);
        self.last_ms = now_ms;
        if self.snake.is_over() {
            self.snake_phase = GamePhase::Over;
        }
    }

    /// Move the paddle and the ball when their step time is over.
    fn tick_breakout(&mut self, now_ms: u64) {
        if now_ms.saturating_sub(self.paddle_ms) >= PADDLE_STEP_MS {
            self.breakout.paddle_step();
            self.paddle_ms = now_ms;
        }
        if now_ms.saturating_sub(self.last_ms) >= self.breakout.step_ms() {
            self.breakout.step();
            self.last_ms = now_ms;
        }
    }

    /// Return the game that runs, or `None`.
    pub fn kind(&self) -> Option<GameKind> {
        self.kind
    }

    pub fn phase(&self) -> GamePhase {
        match self.kind {
            Some(GameKind::Breakout) => self.breakout.phase().into(),
            _ => self.snake_phase,
        }
    }

    /// Return the score of the game that runs: the food items eaten or the
    /// blocks broken. It is 0 when no game runs.
    pub fn score(&self) -> u16 {
        match self.kind {
            Some(GameKind::Snake) => self.snake.score(),
            Some(GameKind::Breakout) => self.breakout.score(),
            None => 0,
        }
    }

    /// Return the lives of the Breakout game. It is 0 when Breakout does not run.
    pub fn lives(&self) -> u8 {
        match self.kind {
            Some(GameKind::Breakout) => self.breakout.lives(),
            _ => 0,
        }
    }

    /// Return the colour of each cell of the Snake game.
    fn snake_colors(&self) -> [Rgb; TABLE_LEN] {
        let (head, body) = if self.snake_phase == GamePhase::Over {
            (LOST, LOST)
        } else {
            (HEAD, BODY)
        };
        let mut table = [Rgb::BLACK; TABLE_LEN];
        table[usize::from(self.snake.food())] = FOOD;
        for cell in self.snake.body() {
            table[usize::from(cell)] = body;
        }
        table[usize::from(self.snake.head())] = head;
        table
    }

    /// Return the colour of each cell.
    fn cell_colors(&self) -> [Rgb; TABLE_LEN] {
        match self.kind {
            Some(GameKind::Breakout) => breakout_game::cell_colors(&self.breakout),
            _ => self.snake_colors(),
        }
    }

    /// Draw the game in the frame. A pixel has the colour of its cell.
    pub fn draw(&self, frame: &mut Frame) {
        let table = self.cell_colors();
        frame.fill(Rgb::BLACK);
        for (pixel, cell) in frame.pixels_mut().iter_mut().zip(self.grid.cells()) {
            *pixel = table[usize::from(*cell)];
        }
    }
}

#[cfg(test)]
impl Game {
    /// Test helper: keep one Breakout block and set the lives.
    pub(crate) fn keep_one_block(&mut self, col: usize, row: usize, lives: u8) {
        self.breakout.keep_one_block(col, row, lives);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::{CELLS, COLS};

    const PIXELS: usize = 300;

    /// A tree with `PIXELS` pixels. Each cell has at least one pixel.
    fn tree() -> std::vec::Vec<PixelPos> {
        cell_tree(PIXELS)
    }

    /// A tree with `count` pixels. The pixel `i` is in the middle of cell `i % CELLS`.
    fn cell_tree(count: usize) -> std::vec::Vec<PixelPos> {
        (0..count)
            .map(|i| {
                let (col, row) = ((i % CELLS) % COLS, (i % CELLS) / COLS);
                let turns = (col as f32 + 0.5) / COLS as f32;
                let angle = turns * core::f32::consts::TAU;
                let (x, y) = (500.0 * libm::cosf(angle), 500.0 * libm::sinf(angle));
                PixelPos::new(x as i16, y as i16, (row * 100) as i16)
            })
            .collect()
    }

    fn started() -> Game {
        let mut game = Game::default();
        game.start(GameKind::Snake, &tree(), 1000);
        game
    }

    /// Run the game until it ends. The columns wrap, thus the test turns the snake up
    /// into the top wall.
    fn run_into_the_wall(game: &mut Game) {
        game.turn(Dir::Up);
        let mut now = 1000;
        while game.phase() == GamePhase::Playing {
            now += 500;
            game.tick(now, false);
        }
    }

    #[test]
    fn a_new_game_is_off_and_shows_nothing() {
        let game = Game::default();
        assert_eq!(game.phase(), GamePhase::Off);
        assert_eq!(game.score(), 0);
    }

    #[test]
    fn step_time_falls_with_the_length_to_a_minimum() {
        assert_eq!(step_ms(3), START_STEP_MS);
        assert_eq!(step_ms(0), START_STEP_MS);
        assert_eq!(step_ms(4), START_STEP_MS - FASTER_MS);
        assert_eq!(step_ms(1000), MIN_STEP_MS);
    }

    #[test]
    fn the_snake_waits_for_the_step_time() {
        let mut game = started();
        let before = game.snake.head();
        game.tick(1000 + START_STEP_MS - 1, false);
        assert_eq!(game.snake.head(), before);
        game.tick(1000 + START_STEP_MS, false);
        assert_ne!(game.snake.head(), before);
    }

    #[test]
    fn the_game_ends_at_a_wall_and_restarts() {
        let mut game = started();
        run_into_the_wall(&mut game);
        assert_eq!(game.phase(), GamePhase::Over);
        let head = game.snake.head();
        game.tick(1_000_000, false);
        assert_eq!(game.snake.head(), head);
        game.start(GameKind::Snake, &tree(), 2_000_000);
        assert_eq!(game.phase(), GamePhase::Playing);
        assert_eq!(game.score(), 0);
    }

    #[test]
    fn turns_work_only_in_a_running_game() {
        let mut game = started();
        game.stop();
        game.turn(Dir::Up);
        assert_eq!(game.snake.next, Dir::Right);
        game.start(GameKind::Snake, &tree(), 0);
        game.turn(Dir::Up);
        assert_eq!(game.snake.next, Dir::Up);
    }

    #[test]
    fn stop_ends_the_game() {
        let mut game = started();
        game.stop();
        assert_eq!(game.phase(), GamePhase::Off);
        game.tick(1_000_000, false);
        assert_eq!(game.snake.len(), 3);
    }

    #[test]
    fn the_frame_shows_head_body_and_food() {
        let game = started();
        let mut frame = Frame::new(300).unwrap();
        game.draw(&mut frame);
        let colors = frame.pixels();
        assert!(colors.contains(&HEAD));
        assert!(colors.contains(&BODY));
        assert!(colors.contains(&FOOD));
        let lit = colors.iter().filter(|c| **c != Rgb::BLACK).count();
        assert!(lit < 300 / 4);
    }

    #[test]
    fn the_food_is_visible_on_a_small_tree() {
        for now in 0..30 {
            let mut game = Game::default();
            game.start(GameKind::Snake, &cell_tree(60), now);
            let mut frame = Frame::new(60).unwrap();
            game.draw(&mut frame);
            assert!(frame.pixels().contains(&FOOD), "start at {now}");
        }
    }

    #[test]
    fn a_lost_game_shows_the_snake_in_red() {
        let mut game = started();
        run_into_the_wall(&mut game);
        let mut frame = Frame::new(300).unwrap();
        game.draw(&mut frame);
        assert!(frame.pixels().contains(&LOST));
        assert!(!frame.pixels().contains(&HEAD));
        assert!(!frame.pixels().contains(&BODY));
    }

    #[test]
    fn pixels_without_a_position_stay_black() {
        let game = started();
        let mut frame = Frame::new(400).unwrap();
        frame.fill(Rgb::WHITE);
        game.draw(&mut frame);
        assert!(frame.pixels()[300..].iter().all(|c| *c == Rgb::BLACK));
    }

    #[test]
    fn phase_names() {
        assert_eq!(std::format!("{}", GamePhase::Off), "off");
        assert_eq!(std::format!("{}", GamePhase::Playing), "playing");
        assert_eq!(std::format!("{}", GamePhase::Over), "over");
        assert_eq!(std::format!("{}", GamePhase::Won), "won");
    }

    #[test]
    fn eating_food_raises_the_score_and_speed() {
        let mut game = started();
        let food = usize::from(game.snake.food());
        let (col, row) = (food % COLS, food / COLS);
        let mut now = 1000;
        for _ in 0..(COLS * 2) {
            if game.score() > 0 || game.phase() != GamePhase::Playing {
                break;
            }
            steer_to(&mut game, col, row);
            now += 500;
            game.tick(now, false);
        }
        assert_eq!(game.score(), 1);
        assert!(step_ms(game.snake.len()) < START_STEP_MS);
    }

    /// Turn the snake towards the cell (`col`, `row`). Move in a row first.
    fn steer_to(game: &mut Game, col: usize, row: usize) {
        let head = usize::from(game.snake.head());
        let dir = if head / COLS < row {
            Dir::Up
        } else if head / COLS > row {
            Dir::Down
        } else if head % COLS != col {
            Dir::Right
        } else {
            return;
        };
        game.turn(dir);
    }

    /// Start Breakout at an even time. Then the ball goes to the right.
    fn breakout() -> Game {
        let mut game = Game::default();
        game.start(GameKind::Breakout, &tree(), 1000);
        game
    }

    fn colors_of(game: &Game) -> std::vec::Vec<Rgb> {
        let mut frame = Frame::new(PIXELS).unwrap();
        game.draw(&mut frame);
        frame.pixels().to_vec()
    }

    #[test]
    fn a_breakout_game_runs_and_has_lives() {
        let game = breakout();
        assert_eq!(game.kind(), Some(GameKind::Breakout));
        assert_eq!(game.phase(), GamePhase::Playing);
        assert_eq!((game.lives(), game.score()), (3, 0));
        assert_eq!(GameKind::Breakout.name(), "breakout");
        assert_eq!(GameKind::Snake.name(), "snake");
    }

    #[test]
    fn lives_are_zero_when_breakout_does_not_run() {
        assert_eq!(Game::default().lives(), 0);
        assert_eq!(started().lives(), 0);
        let mut game = breakout();
        game.stop();
        assert_eq!((game.lives(), game.kind()), (0, None));
        assert_eq!(game.score(), 0);
    }

    #[test]
    fn the_ball_waits_for_the_step_time() {
        let mut game = breakout();
        let before = game.breakout.ball();
        game.tick(1000 + 399, false);
        assert_eq!(game.breakout.ball(), before);
        game.tick(1000 + 400, false);
        assert_ne!(game.breakout.ball(), before);
    }

    #[test]
    fn a_hold_moves_the_paddle_each_120_ms_until_release() {
        let mut game = breakout();
        let start = game.breakout.paddle_cells()[0];
        game.hold(Dir::Right, 1000);
        assert_eq!(game.breakout.paddle_cells()[0], start + 1);
        game.tick(1000 + 119, false);
        assert_eq!(game.breakout.paddle_cells()[0], start + 1);
        game.tick(1000 + 120, false);
        assert_eq!(game.breakout.paddle_cells()[0], start + 2);
        game.release();
        game.tick(1000 + 240, false);
        assert_eq!(game.breakout.paddle_cells()[0], start + 2);
    }

    #[test]
    fn a_hold_works_only_in_a_breakout_game() {
        let mut game = started();
        game.hold(Dir::Right, 1000);
        game.tick(1000 + 120, false);
        assert_eq!(game.breakout.paddle_cells()[0], 9);
    }

    #[test]
    fn a_snake_turn_does_not_work_in_a_breakout_game() {
        let mut game = breakout();
        game.turn(Dir::Up);
        assert_eq!(game.snake.next, Dir::Right);
    }

    #[test]
    fn the_breakout_frame_shows_blocks_paddle_and_ball() {
        let colors = colors_of(&breakout());
        assert!(colors.contains(&Rgb::new(0, 180, 255)));
        assert!(colors.contains(&Rgb::WHITE));
        assert!(colors.contains(&Rgb::new(255, 40, 40)));
        assert!(colors.contains(&Rgb::new(60, 220, 60)));
    }

    #[test]
    fn a_lost_breakout_game_is_red_and_a_won_game_is_green() {
        let mut game = breakout();
        game.keep_one_block(0, 9, 1);
        for step in 1..=40 {
            game.tick(1000 + step * 400, false);
        }
        assert_eq!(game.phase(), GamePhase::Over);
        let colors = colors_of(&game);
        assert!(colors.contains(&LOST));
        assert!(!colors.contains(&Rgb::new(0, 180, 255)));

        let mut game = breakout();
        game.keep_one_block(15, 6, 3);
        for step in 1..=5 {
            game.tick(1000 + step * 400, false);
        }
        assert_eq!((game.phase(), game.score()), (GamePhase::Won, 1));
        let colors = colors_of(&game);
        assert!(colors.contains(&Rgb::new(0, 220, 40)));
        assert!(!colors.contains(&Rgb::WHITE));
    }

    #[test]
    fn a_new_game_replaces_the_running_game() {
        let mut game = started();
        game.start(GameKind::Breakout, &tree(), 2000);
        assert_eq!(game.kind(), Some(GameKind::Breakout));
        game.start(GameKind::Snake, &tree(), 3000);
        assert_eq!(game.kind(), Some(GameKind::Snake));
        assert_eq!(game.lives(), 0);
    }

    #[test]
    fn breakout_pixels_without_a_position_stay_black() {
        let game = breakout();
        let mut frame = Frame::new(400).unwrap();
        frame.fill(Rgb::WHITE);
        game.draw(&mut frame);
        assert!(frame.pixels()[300..].iter().all(|c| *c == Rgb::BLACK));
    }
}
