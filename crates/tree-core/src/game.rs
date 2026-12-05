//! The Snake game on the tree. A `Game` joins the rules (`Snake`), the grid
//! and the pixels. The engine gives it the time. It reads no clock.

use core::fmt;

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
const TABLE_LEN: usize = 256;

const HEAD: Rgb = Rgb::new(255, 255, 255);
const BODY: Rgb = Rgb::new(0, 200, 40);
const FOOD: Rgb = Rgb::new(255, 120, 0);
const LOST: Rgb = Rgb::new(220, 0, 0);

/// The state of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GamePhase {
    /// No game runs. The tree shows the effect.
    #[default]
    Off,
    Playing,
    /// The snake hit a wall or itself. The tree shows the snake in red.
    Over,
}

impl fmt::Display for GamePhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Off => "off",
            Self::Playing => "playing",
            Self::Over => "over",
        })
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
    snake: Snake,
    phase: GamePhase,
    last_ms: u64,
}

impl Game {
    /// Start a new game at `now_ms`. The grid uses `positions`. A game that runs restarts.
    pub fn start(&mut self, positions: &[PixelPos], now_ms: u64) {
        self.grid = Grid::new(positions);
        self.snake = Snake::new(now_ms as u32, self.grid.lit_cells());
        self.phase = GamePhase::Playing;
        self.last_ms = now_ms;
    }

    /// End the game. The tree shows the effect again.
    pub fn stop(&mut self) {
        self.phase = GamePhase::Off;
    }

    /// Turn the snake. The turn works when a game runs.
    pub fn turn(&mut self, dir: Dir) {
        if self.phase == GamePhase::Playing {
            self.snake.turn(dir);
        }
    }

    /// Move the snake when the step time is over at `now_ms`.
    pub fn tick(&mut self, now_ms: u64) {
        let due = now_ms.saturating_sub(self.last_ms) >= step_ms(self.snake.len());
        if self.phase != GamePhase::Playing || !due {
            return;
        }
        self.snake.step();
        self.last_ms = now_ms;
        if self.snake.is_over() {
            self.phase = GamePhase::Over;
        }
    }

    pub fn phase(&self) -> GamePhase {
        self.phase
    }

    /// Return the number of food items eaten.
    pub fn score(&self) -> u16 {
        self.snake.score()
    }

    /// Return the colour of each cell.
    fn cell_colors(&self) -> [Rgb; TABLE_LEN] {
        let (head, body) = if self.phase == GamePhase::Over {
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
mod tests {
    use super::*;
    use crate::grid::COLS;
    use crate::spiral::{SpiralParams, spiral_positions};

    fn positions() -> std::vec::Vec<PixelPos> {
        let params = SpiralParams {
            count: 300,
            height: 2000.0,
            base_diameter: 1200.0,
            top_diameter: 0.0,
            turn_spacing: 250.0,
        };
        spiral_positions(&params).unwrap().to_vec()
    }

    fn started() -> Game {
        let mut game = Game::default();
        game.start(&positions(), 1000);
        game
    }

    /// Run the game until it ends. The columns wrap, thus the test turns the snake up
    /// into the top wall.
    fn run_into_the_wall(game: &mut Game) {
        game.turn(Dir::Up);
        let mut now = 1000;
        while game.phase() == GamePhase::Playing {
            now += 500;
            game.tick(now);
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
        game.tick(1000 + START_STEP_MS - 1);
        assert_eq!(game.snake.head(), before);
        game.tick(1000 + START_STEP_MS);
        assert_ne!(game.snake.head(), before);
    }

    #[test]
    fn the_game_ends_at_a_wall_and_restarts() {
        let mut game = started();
        run_into_the_wall(&mut game);
        assert_eq!(game.phase(), GamePhase::Over);
        let head = game.snake.head();
        game.tick(1_000_000);
        assert_eq!(game.snake.head(), head);
        game.start(&positions(), 2_000_000);
        assert_eq!(game.phase(), GamePhase::Playing);
        assert_eq!(game.score(), 0);
    }

    #[test]
    fn turns_work_only_in_a_running_game() {
        let mut game = started();
        game.stop();
        game.turn(Dir::Up);
        assert_eq!(game.snake.next, Dir::Right);
        game.start(&positions(), 0);
        game.turn(Dir::Up);
        assert_eq!(game.snake.next, Dir::Up);
    }

    #[test]
    fn stop_ends_the_game() {
        let mut game = started();
        game.stop();
        assert_eq!(game.phase(), GamePhase::Off);
        game.tick(1_000_000);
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
        let positions = crate::map::default_positions(60);
        for now in 0..30 {
            let mut game = Game::default();
            game.start(&positions, now);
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
            game.tick(now);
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
}
