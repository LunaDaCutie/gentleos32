// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: snake.rs - The rules of the Snake game (apps/snake.c draws it)

use crate::os::{rand_below, AppState};

const COLS: usize = 24;
const ROWS: usize = 14;
const COUNT: usize = COLS * ROWS;

// Cell types, the same numbers as in apps/snake.c
const FLOOR: u8 = 0;
const SNAKE: u8 = 2;
const FRUIT: u8 = 3;

// Directions
const UP: u8 = 0;
const DOWN: u8 = 1;
const LEFT: u8 = 2;
const RIGHT: u8 = 3;

// What rust_snake_step() returns
const STEP_MOVED: i32 = 0;
const STEP_RESTARTED: i32 = 1;
const STEP_ATE: i32 = 2;

struct Game {
    cells: [[u8; ROWS]; COLS],
    body: [(u8, u8); COUNT], // body[0] is the head
    len: usize,
    grow: u32,
    prev_dir: u8,
    next_dir: u8,
    score: i32,
    best: i32,
}

static GAME: AppState<Game> = AppState::new(Game {
    cells: [[FLOOR; ROWS]; COLS],
    body: [(0, 0); COUNT],
    len: 0,
    grow: 0,
    prev_dir: RIGHT,
    next_dir: RIGHT,
    score: 0,
    best: 0,
});

impl Game {
    fn restart(&mut self) {
        self.best = self.best.max(self.score);
        self.score = 0;
        self.cells = [[FLOOR; ROWS]; COLS];
        self.body[0] = ((COLS / 2) as u8, (ROWS / 2) as u8);
        self.len = 1;
        self.grow = 7;
        self.prev_dir = RIGHT;
        self.next_dir = RIGHT;
        self.add_fruit();
    }

    fn add_fruit(&mut self) {
        loop {
            let x = rand_below(COLS as u32) as usize;
            let y = rand_below(ROWS as u32) as usize;

            if self.cells[x][y] == FLOOR {
                self.cells[x][y] = FRUIT;
                return;
            }
        }
    }

    fn step(&mut self) -> i32 {
        let (hx, hy) = (self.body[0].0 as i32, self.body[0].1 as i32);

        let (nx, ny) = match self.next_dir {
            UP => (hx, hy - 1),
            DOWN => (hx, hy + 1),
            LEFT => (hx - 1, hy),
            _ => (hx + 1, hy),
        };

        // Hitting a wall or the snake starts again
        if nx < 0 || nx >= COLS as i32 || ny < 0 || ny >= ROWS as i32 {
            self.restart();
            return STEP_RESTARTED;
        }

        let (nx, ny) = (nx as usize, ny as usize);
        let next = self.cells[nx][ny];

        if next != FLOOR && next != FRUIT {
            self.restart();
            return STEP_RESTARTED;
        }

        if next == FRUIT {
            self.grow += 2;
            self.score += 5;
        }

        // Grow by keeping the tail, otherwise it leaves its cell
        if self.grow > 0 {
            self.len += 1;
            self.grow -= 1;
        } else {
            let (tx, ty) = self.body[self.len - 1];
            self.cells[tx as usize][ty as usize] = FLOOR;
        }

        self.body.copy_within(0..self.len - 1, 1);
        self.body[0] = (nx as u8, ny as u8);
        self.cells[nx][ny] = SNAKE;
        self.prev_dir = self.next_dir;

        if next == FRUIT {
            // The snake fills the whole board, there's no space for a fruit
            if self.len >= COUNT {
                self.restart();
                return STEP_RESTARTED;
            }

            self.add_fruit();
            return STEP_ATE;
        }

        STEP_MOVED
    }

    fn turn(&mut self, dir: u8) {
        let opposite = match dir {
            UP => DOWN,
            DOWN => UP,
            LEFT => RIGHT,
            _ => LEFT,
        };

        // No turning back into the snake itself
        if dir <= RIGHT && self.prev_dir != opposite {
            self.next_dir = dir;
        }
    }
}

#[no_mangle]
pub extern "C" fn rust_snake_restart() {
    GAME.get().restart();
}

/// Move one cell: returns 0 when moved, 1 when the game started again,
/// 2 when a fruit was eaten
#[no_mangle]
pub extern "C" fn rust_snake_step() -> i32 {
    GAME.get().step()
}

/// Turn: 0 up, 1 down, 2 left, 3 right
#[no_mangle]
pub extern "C" fn rust_snake_turn(dir: i32) {
    GAME.get().turn(dir as u8);
}

/// The type of a cell: 0 floor, 2 snake, 3 fruit
#[no_mangle]
pub extern "C" fn rust_snake_cell(x: i32, y: i32) -> u8 {
    GAME.get().cells[x as usize % COLS][y as usize % ROWS]
}

#[no_mangle]
pub extern "C" fn rust_snake_score() -> i32 {
    GAME.get().score
}

#[no_mangle]
pub extern "C" fn rust_snake_best() -> i32 {
    let g = GAME.get();
    g.best.max(g.score)
}
