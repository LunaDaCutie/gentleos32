// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/tetris.rs - Tetris game (was apps/tetris.c)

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

pub extern "C" fn rust_tetris_restart() {
    let g = GAME.get();

    g.board = [[false; COLS]; ROWS];
    g.over = false;
    g.score = 0;
    g.spawn();
}

/// The piece falls by one row, or lands and the next one comes
pub extern "C" fn rust_tetris_tick() {
    GAME.get().tick();
}

/// Move or turn the piece, return 1 if it could
pub extern "C" fn rust_tetris_move(dy: i32, dx: i32, dr: i32) -> i32 {
    GAME.get().try_move(dy, dx, dr.rem_euclid(4) as usize) as i32
}

/// Drop the piece all the way down
pub extern "C" fn rust_tetris_drop() {
    let g = GAME.get();
    while g.try_move(1, 0, 0) {}
}

/// 1 if the cell is filled, by the landed blocks or the falling piece
pub extern "C" fn rust_tetris_cell(row: i32, col: i32) -> i32 {
    GAME.get().cell(row, col) as i32
}

pub extern "C" fn rust_tetris_score() -> u32 {
    GAME.get().score
}

pub extern "C" fn rust_tetris_best() -> u32 {
    GAME.get().best
}

pub extern "C" fn rust_tetris_over() -> i32 {
    GAME.get().over as i32
}

// The window

use crate::base::key::code;
use crate::gui::*;
use crate::kernel::event::Event;

const CELL: i32 = 14;
const GRID_Y: i32 = TITLE_BAR_HEIGHT - 1;

const WIDTH: i32 = grid_size_spaced(CELL, COLS as i32, 1);
const HEIGHT: i32 = GRID_Y + grid_size_spaced(CELL, ROWS as i32, 1);

const DROP_TICKS: u32 = TICK_FREQUENCY * 3 / 10; // 0.3s

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    grid: Grid,
    shown: [[u8; COLS]; ROWS], // What is drawn on the screen
    shown_score: u32,
    ticks: u32,
    paused: bool,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_tetris: Bitmap;
}

#[no_mangle]
pub static app_tetris: AppState<App> = app(c"Tetris", &raw const icon_tetris, init_app);

fn update_status(a: &mut State) {
    a.shown_score = rust_tetris_score();

    unsafe {
        if rust_tetris_over() != 0 {
            gui_status_set(
                c"Game Over!  Score: %u  Best: %u  \xb3  R: Restart".as_ptr(),
                rust_tetris_score(),
                rust_tetris_best(),
            );
        } else {
            let msg = if a.paused { c"  \xb3  Press 'p' to resume" } else { c"" };
            gui_status_set(c"Score: %u  Best: %u%s".as_ptr(), rust_tetris_score(), rust_tetris_best(), msg.as_ptr());
        }
    }
}

fn set_paused(a: &mut State, paused: bool) {
    a.paused = paused;
    update_status(a);
}

fn draw_cell(a: &mut State, row: usize, col: usize) {
    let t = theme();
    let cell = unsafe { gui_grid_cell_rect(&mut a.grid, col as i32, row as i32) };

    a.shown[row][col] = rust_tetris_cell(row as i32, col as i32) as u8;
    a.win.rect(cell, if a.shown[row][col] != 0 { t.tetris_block } else { t.widget_bg });
    a.win.render(cell);
}

/// Draw the cells that changed, or all of them, and the score if it changed
fn draw_board(a: &mut State, all: bool) {
    for row in 0..ROWS {
        for col in 0..COLS {
            if all || a.shown[row][col] as i32 != rust_tetris_cell(row as i32, col as i32) {
                draw_cell(a, row, col);
            }
        }
    }

    if a.shown_score != rust_tetris_score() || rust_tetris_over() != 0 {
        update_status(a);
    }
}

fn restart_game(a: &mut State) {
    rust_tetris_restart();
    draw_board(a, false);
    set_paused(a, false);
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    draw_board(a, true);
}

unsafe extern "C" fn on_tick(window: *mut Window) {
    let a = STATE.get();

    if (*window).visible == 0 || rust_tetris_over() != 0 || a.paused {
        return;
    }

    a.ticks += 1;

    if a.ticks < DROP_TICKS {
        return;
    }

    a.ticks = 0;
    rust_tetris_tick();
    draw_board(a, false);
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();
    let key = event.key_code();

    // Don't restart with any key, some may still be held from playing
    if rust_tetris_over() != 0 {
        if key == code::R {
            restart_game(a);
        }

        return;
    }

    if key == code::P {
        set_paused(a, !a.paused);
        return;
    }

    if a.paused {
        return;
    }

    match key {
        code::LEFT => {
            rust_tetris_move(0, -1, 0);
        }
        code::RIGHT => {
            rust_tetris_move(0, 1, 0);
        }
        code::DOWN => {
            rust_tetris_move(1, 0, 0);
        }
        code::UP => {
            rust_tetris_move(0, 0, 1);
        }
        code::SPACE => rust_tetris_drop(),
        _ => return,
    }

    draw_board(a, false);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    let a = STATE.get();

    if (*window).active != 0 {
        update_status(a);
    } else {
        set_paused(a, true);
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_tetris);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Tetris app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Tetris");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    a.grid = Grid { cell_width: CELL, cell_height: CELL, cols: COLS as i32, rows: ROWS as i32, border: 1, x: 0, y: GRID_Y };

    restart_game(a);
    app_tetris.get().main_window = a.win.win();

    E_OK
}
