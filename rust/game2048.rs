// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: game2048.rs - The rules of the 2048 game (apps/2048.c draws it)
//
// A cell holds the exponent of its tile: 1 is 2, 2 is 4, 11 is 2048.

use crate::os::{rand_below, AppState};

const SIZE: usize = 4;
const EXP_WIN: u8 = 11;

#[derive(Clone, Copy)]
struct Cell {
    exp: u8,
    flashed: bool, // merged by the last move
}

const EMPTY: Cell = Cell { exp: 0, flashed: false };

struct Game {
    board: [[Cell; SIZE]; SIZE], // [col][row]
    score: u32,
    best: u32,
    won: bool,
    over: bool,
}

static GAME: AppState<Game> = AppState::new(Game {
    board: [[EMPTY; SIZE]; SIZE],
    score: 0,
    best: 0,
    won: false,
    over: false,
});

impl Game {
    fn add_score(&mut self, points: u32) {
        self.score += points;
        self.best = self.best.max(self.score);
    }

    fn cells(&self) -> impl Iterator<Item = &Cell> {
        self.board.iter().flatten()
    }

    fn has_moves(&self) -> bool {
        for col in 0..SIZE {
            for row in 0..SIZE {
                let cur = self.board[col][row].exp;

                if cur == 0
                    || (col + 1 < SIZE && self.board[col + 1][row].exp == cur)
                    || (row + 1 < SIZE && self.board[col][row + 1].exp == cur)
                {
                    return true;
                }
            }
        }

        false
    }

    fn add_random_tile(&mut self) {
        let empty = self.cells().filter(|c| c.exp == 0).count() as u32;

        if empty == 0 {
            return;
        }

        let mut index = rand_below(empty);

        // Row by row, like the original game
        for row in 0..SIZE {
            for col in 0..SIZE {
                let cell = &mut self.board[col][row];

                if cell.exp != 0 {
                    continue;
                }

                if index > 0 {
                    index -= 1;
                    continue;
                }

                // 1 in 10 times start with 4
                cell.exp = if rand_below(10) != 0 { 1 } else { 2 };
                return;
            }
        }
    }

    /// Slide a line towards its start, merging equal neighbours once
    fn slide_line(&mut self, line: &mut [Cell; SIZE]) {
        let mut out = [EMPTY; SIZE];
        let mut n = 0;

        for cell in line.iter().filter(|c| c.exp != 0) {
            if n > 0 && out[n - 1].exp == cell.exp && !out[n - 1].flashed {
                out[n - 1].exp += 1;
                out[n - 1].flashed = true;
                self.add_score(1 << out[n - 1].exp);
            } else {
                out[n] = Cell { exp: cell.exp, flashed: false };
                n += 1;
            }
        }

        *line = out;
    }

    /// Move all tiles by (dc, dr), return whether anything changed
    fn slide(&mut self, dc: i32, dr: i32) -> bool {
        let mut changed = false;

        for i in 0..SIZE {
            // The line starts at the edge the tiles move towards
            let pos = |j: usize| -> (usize, usize) {
                let start_col = if dc > 0 { SIZE - 1 } else if dc < 0 { 0 } else { i };
                let start_row = if dr > 0 { SIZE - 1 } else if dr < 0 { 0 } else { i };
                let col = start_col as i32 - j as i32 * dc;
                let row = start_row as i32 - j as i32 * dr;
                (col as usize, row as usize)
            };

            let mut line = [EMPTY; SIZE];

            for (j, cell) in line.iter_mut().enumerate() {
                let (col, row) = pos(j);
                *cell = self.board[col][row];
            }

            self.slide_line(&mut line);

            for (j, cell) in line.iter().enumerate() {
                let (col, row) = pos(j);
                let old = &mut self.board[col][row];

                if old.exp != cell.exp || cell.flashed {
                    changed = true;
                }

                *old = *cell;
            }
        }

        changed
    }
}

#[no_mangle]
pub extern "C" fn rust_2048_restart() {
    let g = GAME.get();

    g.board = [[EMPTY; SIZE]; SIZE];
    g.score = 0;
    g.won = false;
    g.over = false;
    g.add_random_tile();
    g.add_random_tile();
}

/// Slide the tiles, return 1 if the board changed
#[no_mangle]
pub extern "C" fn rust_2048_move(dc: i32, dr: i32) -> i32 {
    let g = GAME.get();

    if g.won || g.over {
        return 0;
    }

    rust_2048_clear_flash();

    if !g.slide(dc.signum(), dr.signum()) {
        return 0;
    }

    g.add_random_tile();
    let won = g.cells().any(|c| c.exp >= EXP_WIN);
    g.won = won;
    g.over = !g.has_moves();

    1
}

#[no_mangle]
pub extern "C" fn rust_2048_clear_flash() {
    for col in GAME.get().board.iter_mut() {
        for cell in col.iter_mut() {
            cell.flashed = false;
        }
    }
}

/// The exponent of a tile, 0 for an empty cell
#[no_mangle]
pub extern "C" fn rust_2048_cell(col: i32, row: i32) -> u8 {
    GAME.get().board[col as usize % SIZE][row as usize % SIZE].exp
}

#[no_mangle]
pub extern "C" fn rust_2048_flashed(col: i32, row: i32) -> i32 {
    GAME.get().board[col as usize % SIZE][row as usize % SIZE].flashed as i32
}

#[no_mangle]
pub extern "C" fn rust_2048_score() -> u32 {
    GAME.get().score
}

#[no_mangle]
pub extern "C" fn rust_2048_best() -> u32 {
    GAME.get().best
}

/// 0 while playing, 1 when won, 2 when there are no moves left
#[no_mangle]
pub extern "C" fn rust_2048_state() -> i32 {
    let g = GAME.get();

    if g.won {
        1
    } else if g.over {
        2
    } else {
        0
    }
}
