// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: pairs.rs - The rules of the Pairs game (apps/pairs.c draws it)

use crate::os::{rand_below, AppState};

const CARDS: usize = 42;
const PAIRS: usize = CARDS / 2;

/// What rust_pairs_icon() returns for a card that is face down
const FACE_DOWN: u8 = 0xff;

// What rust_pairs_pick() returns
const PICK_IGNORED: i32 = 0;
const PICK_SHOWN: i32 = 1;
const PICK_MISMATCH: i32 = 2;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Hidden,
    Revealed,
    Matched,
}

struct Game {
    icons: [u8; CARDS],
    state: [State; CARDS],
    first: Option<usize>,
    second: Option<usize>,
    tries: i32,
    matched: usize,
}

static GAME: AppState<Game> = AppState::new(Game {
    icons: [0; CARDS],
    state: [State::Hidden; CARDS],
    first: None,
    second: None,
    tries: 0,
    matched: 0,
});

impl Game {
    fn restart(&mut self) {
        // Two of every icon, shuffled
        for (i, icon) in self.icons.iter_mut().enumerate() {
            *icon = (i / 2) as u8;
        }

        for i in (1..CARDS).rev() {
            let j = rand_below(i as u32 + 1) as usize;
            self.icons.swap(i, j);
        }

        self.state = [State::Hidden; CARDS];
        self.first = None;
        self.second = None;
        self.tries = 0;
        self.matched = 0;
    }

    fn pick(&mut self, idx: usize) -> i32 {
        if idx >= CARDS || self.second.is_some() || self.state[idx] != State::Hidden {
            return PICK_IGNORED;
        }

        self.state[idx] = State::Revealed;

        let Some(first) = self.first else {
            self.first = Some(idx);
            return PICK_SHOWN;
        };

        self.tries += 1;

        if self.icons[first] == self.icons[idx] {
            self.state[first] = State::Matched;
            self.state[idx] = State::Matched;
            self.first = None;
            self.matched += 1;
            PICK_SHOWN
        } else {
            // Both stay visible until rust_pairs_hide_mismatch()
            self.second = Some(idx);
            PICK_MISMATCH
        }
    }

    fn hide_mismatch(&mut self) {
        for idx in [self.first.take(), self.second.take()].into_iter().flatten() {
            self.state[idx] = State::Hidden;
        }
    }
}

#[no_mangle]
pub extern "C" fn rust_pairs_restart() {
    GAME.get().restart();
}

/// Turn a card over: returns 0 if it can't be, 1 when it shows, and 2 when
/// it doesn't match the other card, which then both have to be hidden
#[no_mangle]
pub extern "C" fn rust_pairs_pick(idx: i32) -> i32 {
    GAME.get().pick(idx as usize)
}

/// Turn the two cards that didn't match face down again
#[no_mangle]
pub extern "C" fn rust_pairs_hide_mismatch() {
    GAME.get().hide_mismatch();
}

/// The icon on a card, or 255 when it is face down
#[no_mangle]
pub extern "C" fn rust_pairs_icon(idx: i32) -> u8 {
    let g = GAME.get();
    let idx = idx as usize % CARDS;

    if g.state[idx] == State::Hidden {
        FACE_DOWN
    } else {
        g.icons[idx]
    }
}

#[no_mangle]
pub extern "C" fn rust_pairs_tries() -> i32 {
    GAME.get().tries
}

#[no_mangle]
pub extern "C" fn rust_pairs_won() -> i32 {
    (GAME.get().matched == PAIRS) as i32
}
