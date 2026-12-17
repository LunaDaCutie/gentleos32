// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: mines.rs - The rules of the Mines game (apps/mines.c draws it)

use crate::os::{rand_below, AppState};

const COLS: usize = 18;
const ROWS: usize = 11;
const COUNT: usize = COLS * ROWS;
const MINES: usize = 32;

// What a cell looks like, see rust_mines_view()
const VIEW_MINE: u8 = 9;
const VIEW_HIDDEN: u8 = 10;
const VIEW_FLAGGED: u8 = 11;

const PLAYING: i32 = 0;
const WON: i32 = 1;
const LOST: i32 = 2;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Hidden,
    Revealed,
    Flagged,
}

struct Game {
    mine: [[bool; ROWS]; COLS],
    state: [[State; ROWS]; COLS],
    placed: bool, // the mines are placed on the first click
    lost: bool,
}

static GAME: AppState<Game> = AppState::new(Game {
    mine: [[false; ROWS]; COLS],
    state: [[State::Hidden; ROWS]; COLS],
    placed: false,
    lost: false,
});

fn neighbours(col: usize, row: usize) -> impl Iterator<Item = (usize, usize)> {
    (-1i32..=1)
        .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
        .filter(|&(dx, dy)| dx != 0 || dy != 0)
        .map(move |(dx, dy)| (col as i32 + dx, row as i32 + dy))
        .filter(|&(x, y)| x >= 0 && x < COLS as i32 && y >= 0 && y < ROWS as i32)
        .map(|(x, y)| (x as usize, y as usize))
}

impl Game {
    fn count(&self, state: State) -> usize {
        self.state.iter().flatten().filter(|&&s| s == state).count()
    }

    fn adjacent_mines(&self, col: usize, row: usize) -> u8 {
        neighbours(col, row).filter(|&(x, y)| self.mine[x][y]).count() as u8
    }

    fn game_state(&self) -> i32 {
        if self.lost {
            LOST
        } else if self.count(State::Revealed) == COUNT - MINES {
            WON
        } else {
            PLAYING
        }
    }

    fn place_mines(&mut self, except_col: usize, except_row: usize) {
        let mut remaining = MINES;

        while remaining > 0 {
            let col = rand_below(COLS as u32) as usize;
            let row = rand_below(ROWS as u32) as usize;

            if (col, row) != (except_col, except_row) && !self.mine[col][row] {
                self.mine[col][row] = true;
                remaining -= 1;
            }
        }

        self.placed = true;
    }

    fn set_all_mines(&mut self, state: State) {
        for col in 0..COLS {
            for row in 0..ROWS {
                if self.mine[col][row] {
                    self.state[col][row] = state;
                }
            }
        }
    }

    fn reveal(&mut self, col: usize, row: usize) {
        if self.state[col][row] != State::Hidden {
            return;
        }

        if !self.placed {
            self.place_mines(col, row);
        }

        if self.mine[col][row] {
            self.lost = true;
            self.set_all_mines(State::Revealed);
            return;
        }

        // Open the cell, and around it while there are no mines nearby
        let mut stack = [(0u8, 0u8); COUNT];
        let mut len = 0;

        self.state[col][row] = State::Revealed;
        stack[0] = (col as u8, row as u8);
        len += 1;

        while len > 0 {
            len -= 1;
            let (c, r) = (stack[len].0 as usize, stack[len].1 as usize);

            if self.adjacent_mines(c, r) != 0 {
                continue;
            }

            for (x, y) in neighbours(c, r) {
                if self.state[x][y] == State::Hidden {
                    self.state[x][y] = State::Revealed;
                    stack[len] = (x as u8, y as u8);
                    len += 1;
                }
            }
        }

        if self.game_state() == WON {
            self.set_all_mines(State::Flagged);
        }
    }
}

#[no_mangle]
pub extern "C" fn rust_mines_restart() {
    let g = GAME.get();

    g.mine = [[false; ROWS]; COLS];
    g.state = [[State::Hidden; ROWS]; COLS];
    g.placed = false;
    g.lost = false;
}

#[no_mangle]
pub extern "C" fn rust_mines_reveal(col: i32, row: i32) {
    let g = GAME.get();

    if g.game_state() == PLAYING {
        g.reveal(col as usize % COLS, row as usize % ROWS);
    }
}

/// Put a flag on a hidden cell, or take it away
#[no_mangle]
pub extern "C" fn rust_mines_toggle_flag(col: i32, row: i32) {
    let g = GAME.get();

    if g.game_state() != PLAYING {
        return;
    }

    let state = &mut g.state[col as usize % COLS][row as usize % ROWS];

    *state = match *state {
        State::Hidden => State::Flagged,
        State::Flagged => State::Hidden,
        State::Revealed => State::Revealed,
    };
}

/// What to show: 0 to 8 mines around an open cell, 9 an open mine,
/// 10 a hidden cell, 11 a flag
#[no_mangle]
pub extern "C" fn rust_mines_view(col: i32, row: i32) -> u8 {
    let g = GAME.get();
    let (col, row) = (col as usize % COLS, row as usize % ROWS);

    match g.state[col][row] {
        State::Hidden => VIEW_HIDDEN,
        State::Flagged => VIEW_FLAGGED,
        State::Revealed if g.mine[col][row] => VIEW_MINE,
        State::Revealed => g.adjacent_mines(col, row),
    }
}

/// 0 while playing, 1 when won, 2 when lost
#[no_mangle]
pub extern "C" fn rust_mines_state() -> i32 {
    GAME.get().game_state()
}

/// Mines left, by counting the flags
#[no_mangle]
pub extern "C" fn rust_mines_remaining() -> u32 {
    MINES.saturating_sub(GAME.get().count(State::Flagged)) as u32
}
