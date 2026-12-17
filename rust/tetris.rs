// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: tetris.rs - The rules of the Tetris game (apps/tetris.c draws it)

use crate::os::{rand_below, AppState};

const COLS: usize = 10;
const ROWS: usize = 20;

// Each piece in its 4 rotations, as 4x4 bits from the top left
const PIECES: [[u16; 4]; 7] = [
    [0x4444, 0x0f00, 0x4444, 0x0f00], // I
    [0x44c0, 0x8e00, 0x6440, 0x0e20], // J
    [0x4460, 0x0e80, 0xc440, 0x2e00], // L
    [0x0cc0, 0x0cc0, 0x0cc0, 0x0cc0], // O
    [0x06c0, 0x4620, 0x06c0, 0x4620], // S
    [0x4e00, 0x4640, 0x0e40, 0x4c40], // T
    [0x0c60, 0x2640, 0x0c60, 0x2640], // Z
];

struct Game {
    board: [[bool; COLS]; ROWS],
    piece: usize,
    rot: usize,
    col: i32,
    row: i32,
    over: bool,
    score: u32,
    best: u32,
}

static GAME: AppState<Game> = AppState::new(Game {
    board: [[false; COLS]; ROWS],
    piece: 0,
    rot: 0,
    col: 0,
    row: 0,
    over: false,
    score: 0,
    best: 0,
});

/// The cells of a piece, as (row, col) offsets
fn blocks(piece: usize, rot: usize) -> impl Iterator<Item = (i32, i32)> {
    let bits = PIECES[piece][rot];

    (0..16)
        .filter(move |i| bits & (0x8000 >> i) != 0)
        .map(|i| (i / 4, i % 4))
}

impl Game {
    fn fits(&self, row: i32, col: i32, rot: usize) -> bool {
        blocks(self.piece, rot).all(|(dy, dx)| {
            let (y, x) = (row + dy, col + dx);

            x >= 0
                && x < COLS as i32
                && y >= 0
                && y < ROWS as i32
                && !self.board[y as usize][x as usize]
        })
    }

    fn try_move(&mut self, dy: i32, dx: i32, dr: usize) -> bool {
        let (row, col, rot) = (self.row + dy, self.col + dx, (self.rot + dr) % 4);

        if self.over || !self.fits(row, col, rot) {
            return false;
        }

        self.row = row;
        self.col = col;
        self.rot = rot;
        true
    }

    fn spawn(&mut self) {
        self.piece = rand_below(7) as usize;
        self.rot = 0;
        self.col = COLS as i32 / 2 - 1;
        self.row = 0;

        if !self.fits(self.row, self.col, self.rot) {
            self.over = true;
            self.best = self.best.max(self.score);
        }
    }

    fn lock(&mut self) {
        for (dy, dx) in blocks(self.piece, self.rot) {
            self.board[(self.row + dy) as usize][(self.col + dx) as usize] = true;
        }

        self.score += 5;

        // Remove full rows, from the bottom up
        let mut row = ROWS;

        while row > 0 {
            if self.board[row - 1].iter().all(|&b| b) {
                self.board.copy_within(0..row - 1, 1);
                self.board[0] = [false; COLS];
                self.score += 20;
            } else {
                row -= 1;
            }
        }
    }

    fn tick(&mut self) {
        if !self.over && !self.try_move(1, 0, 0) {
            self.lock();
            self.spawn();
        }
    }

    fn cell(&self, row: i32, col: i32) -> bool {
        if self.board[row as usize % ROWS][col as usize % COLS] {
            return true;
        }

        !self.over
            && blocks(self.piece, self.rot)
                .any(|(dy, dx)| self.row + dy == row && self.col + dx == col)
    }
}

#[no_mangle]
pub extern "C" fn rust_tetris_restart() {
    let g = GAME.get();

    g.board = [[false; COLS]; ROWS];
    g.over = false;
    g.score = 0;
    g.spawn();
}

/// The piece falls by one row, or lands and the next one comes
#[no_mangle]
pub extern "C" fn rust_tetris_tick() {
    GAME.get().tick();
}

/// Move or turn the piece, return 1 if it could
#[no_mangle]
pub extern "C" fn rust_tetris_move(dy: i32, dx: i32, dr: i32) -> i32 {
    GAME.get().try_move(dy, dx, dr.rem_euclid(4) as usize) as i32
}

/// Drop the piece all the way down
#[no_mangle]
pub extern "C" fn rust_tetris_drop() {
    let g = GAME.get();
    while g.try_move(1, 0, 0) {}
}

/// 1 if the cell is filled, by the landed blocks or the falling piece
#[no_mangle]
pub extern "C" fn rust_tetris_cell(row: i32, col: i32) -> i32 {
    GAME.get().cell(row, col) as i32
}

#[no_mangle]
pub extern "C" fn rust_tetris_score() -> u32 {
    GAME.get().score
}

#[no_mangle]
pub extern "C" fn rust_tetris_best() -> u32 {
    GAME.get().best
}

#[no_mangle]
pub extern "C" fn rust_tetris_over() -> i32 {
    GAME.get().over as i32
}
