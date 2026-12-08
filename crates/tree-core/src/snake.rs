//! The rules of Snake on the tree grid. The code has no clock and no pixels.
//! The caller moves the snake with `step` and turns it with `turn`.

use crate::grid::{ALL_CELLS, CELLS, COLS, CellSet, ROWS};

/// The number of cells of a new snake.
const START_LEN: usize = 3;

/// A direction on the grid. `Up` is a higher row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    /// Return the direction for a command word, for example `left`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            _ => None,
        }
    }

    fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }
}

/// Return the column after one step. The columns wrap around the tree.
pub(crate) fn wrap_col(col: usize, dir: Dir) -> usize {
    match dir {
        Dir::Left => (col + COLS - 1) % COLS,
        Dir::Right => (col + 1) % COLS,
        _ => col,
    }
}

/// Return the column after one step. The first and the last column are walls.
fn wall_col(col: usize, dir: Dir) -> Option<usize> {
    match dir {
        Dir::Left => col.checked_sub(1),
        Dir::Right => Some(col + 1).filter(|c| *c < COLS),
        _ => Some(col),
    }
}

/// Return the column after one step. With `walls` the columns do not wrap.
fn next_col(col: usize, dir: Dir, walls: bool) -> Option<usize> {
    if walls {
        wall_col(col, dir)
    } else {
        Some(wrap_col(col, dir))
    }
}

/// Return the row after one step. The top and the bottom are walls.
fn next_row(row: usize, dir: Dir) -> Option<usize> {
    match dir {
        Dir::Up => Some(row + 1).filter(|r| *r < ROWS),
        Dir::Down => row.checked_sub(1),
        _ => Some(row),
    }
}

/// Return the cell next to `cell` in the direction `dir`. A wall gives `None`.
/// The top and the bottom are always walls. The side walls need `walls`.
fn neighbour(cell: u8, dir: Dir, walls: bool) -> Option<u8> {
    let (col, row) = (usize::from(cell) % COLS, usize::from(cell) / COLS);
    let row = next_row(row, dir)?;
    Some((row * COLS + next_col(col, dir, walls)?) as u8)
}

/// One step of the xorshift random number generator.
fn xorshift(mut x: u32) -> u32 {
    x ^= x << 13;
    x ^= x >> 17;
    x ^ (x << 5)
}

/// The state of one game. Cells are numbered `row * COLS + col`.
#[derive(Clone, Debug)]
pub struct Snake {
    /// The head is at the front.
    body: heapless::Deque<u8, CELLS>,
    dir: Dir,
    pub(crate) next: Dir,
    food: u8,
    score: u16,
    over: bool,
    rng: u32,
    /// The cells that can get food.
    lit: CellSet,
}

impl Default for Snake {
    fn default() -> Self {
        Self::new(0, ALL_CELLS)
    }
}

impl Snake {
    /// Make a snake in the middle of the grid. It moves to the right.
    /// The `seed` decides where the food goes. The food goes only on the cells in
    /// `lit`. Thus the player can see it.
    pub fn new(seed: u32, lit: CellSet) -> Self {
        let mut body = heapless::Deque::new();
        let head = (ROWS / 2) * COLS + START_LEN;
        for cell in (head - START_LEN + 1..=head).rev() {
            // The start length is far below `CELLS`, thus the push cannot fail.
            let _ = body.push_back(cell as u8);
        }
        let mut snake = Self {
            body,
            dir: Dir::Right,
            next: Dir::Right,
            food: 0,
            score: 0,
            over: false,
            rng: seed | 1,
            lit,
        };
        snake.place_food();
        snake
    }

    /// Turn the snake at the next step. A turn back into the body is ignored.
    pub fn turn(&mut self, dir: Dir) {
        if dir != self.dir.opposite() {
            self.next = dir;
        }
    }

    /// Move the snake one cell. The snake grows on food. A wall or the body ends the game.
    /// With `walls` the left and the right edge are walls. Without it, the columns wrap.
    pub fn step(&mut self, walls: bool) {
        if self.over {
            return;
        }
        self.dir = self.next;
        let Some(head) = neighbour(self.head(), self.dir, walls) else {
            self.over = true;
            return;
        };
        let grows = head == self.food;
        if !grows {
            self.body.pop_back();
        }
        if self.body.iter().any(|c| *c == head) {
            self.over = true;
            return;
        }
        // The body has a free place here, thus the push cannot fail.
        let _ = self.body.push_front(head);
        if grows {
            self.score += 1;
            self.place_food();
        }
    }

    /// Put the food on a random free lit cell. No free lit cell ends the game.
    fn place_food(&mut self) {
        let free = self.free_cells().count();
        if free == 0 {
            self.over = true;
            return;
        }
        self.rng = xorshift(self.rng);
        let pick = self.rng as usize % free;
        let food = self.free_cells().nth(pick);
        self.food = food.unwrap_or(self.food);
    }

    /// Return the lit cells that the snake does not use.
    fn free_cells(&self) -> impl Iterator<Item = u8> + '_ {
        (0..CELLS as u8)
            .filter(|c| self.lit.contains(*c))
            .filter(|c| !self.body.iter().any(|b| b == c))
    }

    /// Return the cell of the head.
    pub fn head(&self) -> u8 {
        self.body.front().copied().unwrap_or(0)
    }

    /// Return the cells of the snake. The head is first.
    pub fn body(&self) -> impl Iterator<Item = u8> + '_ {
        self.body.iter().copied()
    }

    /// Return the cell of the food.
    pub fn food(&self) -> u8 {
        self.food
    }

    /// Return the number of cells of the snake.
    pub fn len(&self) -> usize {
        self.body.len()
    }

    /// Return `true` when the snake has no cell. This does not happen.
    pub fn is_empty(&self) -> bool {
        self.body.is_empty()
    }

    /// Return the number of food items eaten.
    pub fn score(&self) -> u16 {
        self.score
    }

    /// Return `true` after the snake hit a wall or itself.
    pub fn is_over(&self) -> bool {
        self.over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MID: u8 = (ROWS / 2 * COLS) as u8;

    fn cell(col: usize, row: usize) -> u8 {
        (row * COLS + col) as u8
    }

    /// A snake with the given cells (head first) and food.
    fn snake_at(cells: &[u8], dir: Dir, food: u8) -> Snake {
        let mut snake = Snake::new(1, ALL_CELLS);
        snake.body.clear();
        for c in cells {
            snake.body.push_back(*c).unwrap();
        }
        snake.dir = dir;
        snake.next = dir;
        snake.food = food;
        snake
    }

    #[test]
    fn a_new_snake_has_three_cells_and_food_outside_it() {
        let snake = Snake::new(7, ALL_CELLS);
        assert_eq!(snake.len(), START_LEN);
        assert_eq!(snake.head(), MID + START_LEN as u8);
        assert!(snake.body().all(|c| c != snake.food()));
        assert!(!snake.is_over() && !snake.is_empty());
        assert_eq!(snake.score(), 0);
    }

    #[test]
    fn the_snake_moves_one_cell() {
        let mut snake = Snake::new(1, ALL_CELLS);
        let head = snake.head();
        snake.step(false);
        assert_eq!(snake.head(), head + 1);
        assert_eq!(snake.len(), START_LEN);
    }

    #[test]
    fn a_turn_changes_the_direction_at_the_next_step() {
        let mut snake = snake_at(&[cell(5, 3), cell(4, 3)], Dir::Right, 0);
        snake.turn(Dir::Up);
        snake.step(false);
        assert_eq!(snake.head(), cell(5, 4));
        snake.turn(Dir::Down);
        snake.turn(Dir::Left);
        snake.step(false);
        assert_eq!(snake.head(), cell(4, 4));
    }

    #[test]
    fn a_turn_back_is_ignored() {
        let mut snake = snake_at(&[cell(5, 3), cell(4, 3)], Dir::Right, 0);
        snake.turn(Dir::Left);
        snake.step(false);
        assert_eq!(snake.head(), cell(6, 3));
        assert!(!snake.is_over());
    }

    #[test]
    fn the_columns_wrap_around_the_tree() {
        let mut right = snake_at(&[cell(COLS - 1, 2)], Dir::Right, 0);
        right.step(false);
        assert_eq!(right.head(), cell(0, 2));
        let mut left = snake_at(&[cell(0, 2)], Dir::Left, 1);
        left.step(false);
        assert_eq!(left.head(), cell(COLS - 1, 2));
        assert!(!right.is_over() && !left.is_over());
    }

    #[test]
    fn with_walls_the_side_edges_end_the_game() {
        let mut right = snake_at(&[cell(COLS - 1, 2)], Dir::Right, 0);
        right.step(true);
        assert!(right.is_over());
        assert_eq!(right.head(), cell(COLS - 1, 2));
        let mut left = snake_at(&[cell(0, 2)], Dir::Left, 1);
        left.step(true);
        assert!(left.is_over());
        assert_eq!(left.head(), cell(0, 2));
    }

    #[test]
    fn with_walls_the_snake_moves_inside_the_grid() {
        let mut right = snake_at(&[cell(COLS - 2, 2)], Dir::Right, 0);
        right.step(true);
        assert_eq!(right.head(), cell(COLS - 1, 2));
        let mut left = snake_at(&[cell(1, 2)], Dir::Left, 0);
        left.step(true);
        assert_eq!(left.head(), cell(0, 2));
        assert!(!right.is_over() && !left.is_over());
    }

    #[test]
    fn the_top_and_the_bottom_are_walls_in_both_modes() {
        for walls in [false, true] {
            let mut up = snake_at(&[cell(3, ROWS - 1)], Dir::Up, 0);
            up.step(walls);
            assert!(up.is_over());
            assert_eq!(up.head(), cell(3, ROWS - 1));
            let mut down = snake_at(&[cell(3, 0)], Dir::Down, 1);
            down.step(walls);
            assert!(down.is_over());
            assert_eq!(down.head(), cell(3, 0));
        }
    }

    #[test]
    fn the_snake_grows_on_food_and_the_score_rises() {
        let mut snake = snake_at(&[cell(5, 3), cell(4, 3)], Dir::Right, cell(6, 3));
        snake.step(false);
        assert_eq!((snake.len(), snake.score()), (3, 1));
        assert_eq!(snake.head(), cell(6, 3));
        assert!(snake.body().all(|c| c != snake.food()));
    }

    #[test]
    fn the_snake_hits_itself() {
        let ring = [cell(5, 3), cell(5, 2), cell(4, 2), cell(4, 3), cell(4, 4)];
        let mut snake = snake_at(&ring, Dir::Up, 0);
        snake.turn(Dir::Left);
        snake.step(false);
        assert!(snake.is_over());
    }

    #[test]
    fn the_head_may_enter_the_cell_that_the_tail_leaves() {
        let ring = [cell(5, 3), cell(5, 2), cell(4, 2), cell(4, 3)];
        let mut snake = snake_at(&ring, Dir::Up, 0);
        snake.turn(Dir::Left);
        snake.step(false);
        assert!(!snake.is_over());
        assert_eq!(snake.head(), cell(4, 3));
    }

    #[test]
    fn a_game_over_stays_over() {
        let cases = [
            (cell(3, 0), Dir::Down, false),
            (cell(3, 0), Dir::Down, true),
            (cell(COLS - 1, 2), Dir::Right, true),
        ];
        for (start, dir, walls) in cases {
            let mut snake = snake_at(&[start], dir, 1);
            snake.step(walls);
            let body: std::vec::Vec<u8> = snake.body().collect();
            snake.step(walls);
            assert!(snake.is_over());
            assert_eq!(snake.body().collect::<std::vec::Vec<u8>>(), body);
        }
    }

    #[test]
    fn food_is_always_on_a_free_cell() {
        for seed in 0..50 {
            let snake = Snake::new(seed, ALL_CELLS);
            assert!(snake.body().all(|c| c != snake.food()));
            assert!(usize::from(snake.food()) < CELLS);
        }
    }

    #[test]
    fn a_full_grid_ends_the_game() {
        let all: std::vec::Vec<u8> = (0..CELLS as u8).collect();
        let mut snake = snake_at(&all, Dir::Right, 0);
        snake.place_food();
        assert!(snake.is_over());
    }

    #[test]
    fn food_goes_only_on_lit_cells() {
        let mut lit = CellSet::empty();
        lit.insert(5);
        lit.insert(40);
        for seed in 0..20 {
            let food = Snake::new(seed, lit).food();
            assert!(food == 5 || food == 40, "seed {seed}: food {food}");
        }
    }

    #[test]
    fn no_free_lit_cell_ends_the_game() {
        let mut snake = snake_at(&[cell(5, 0), cell(4, 0)], Dir::Right, 0);
        snake.lit = CellSet::empty();
        snake.lit.insert(cell(5, 0));
        snake.lit.insert(cell(4, 0));
        snake.place_food();
        assert!(snake.is_over());
    }

    #[test]
    fn the_seed_zero_still_gives_random_numbers() {
        assert_ne!(Snake::new(0, ALL_CELLS).rng, 0);
        assert_ne!(xorshift(1), 1);
    }

    #[test]
    fn neighbours_follow_the_directions() {
        for walls in [false, true] {
            assert_eq!(neighbour(cell(2, 2), Dir::Left, walls), Some(cell(1, 2)));
            assert_eq!(neighbour(cell(2, 2), Dir::Right, walls), Some(cell(3, 2)));
            assert_eq!(neighbour(cell(2, 2), Dir::Up, walls), Some(cell(2, 3)));
            assert_eq!(neighbour(cell(2, 2), Dir::Down, walls), Some(cell(2, 1)));
        }
    }

    #[test]
    fn direction_names() {
        assert_eq!(Dir::from_name("left"), Some(Dir::Left));
        assert_eq!(Dir::from_name("right"), Some(Dir::Right));
        assert_eq!(Dir::from_name("up"), Some(Dir::Up));
        assert_eq!(Dir::from_name("down"), Some(Dir::Down));
        assert_eq!(Dir::from_name("x"), None);
    }
}
