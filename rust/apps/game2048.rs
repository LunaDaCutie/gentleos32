// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/game2048.rs - 2048 game (was apps/2048.c)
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

pub extern "C" fn rust_2048_clear_flash() {
    for col in GAME.get().board.iter_mut() {
        for cell in col.iter_mut() {
            cell.flashed = false;
        }
    }
}

/// The exponent of a tile, 0 for an empty cell
pub extern "C" fn rust_2048_cell(col: i32, row: i32) -> u8 {
    GAME.get().board[col as usize % SIZE][row as usize % SIZE].exp
}

pub extern "C" fn rust_2048_flashed(col: i32, row: i32) -> i32 {
    GAME.get().board[col as usize % SIZE][row as usize % SIZE].flashed as i32
}

pub extern "C" fn rust_2048_score() -> u32 {
    GAME.get().score
}

pub extern "C" fn rust_2048_best() -> u32 {
    GAME.get().best
}

/// 0 while playing, 1 when won, 2 when there are no moves left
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

// The window

use crate::base::key::code;
use crate::gui::*;
use crate::kernel::event::Event;
use crate::text;

const CELL: i32 = 48;
const GRID_Y: i32 = TITLE_BAR_HEIGHT - 1;
const GRID_SIZE: i32 = grid_size_spaced(CELL, SIZE as i32, 1);

const WIDTH: i32 = GRID_SIZE;
const HEIGHT: i32 = GRID_Y + GRID_SIZE;

const FLASH_TICKS: u32 = TICK_FREQUENCY * 15 / 100; // 0.15s

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    grid: Grid,
    skip_intro: bool,
    flash_ticks: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_2048: Bitmap;
}

#[no_mangle]
pub static app_2048: AppState<App> = app(c"2048", &raw const icon_2048, init_app);

fn update_status() {
    let prefix = [c"", c"You won!  ", c"Game over!  "][rust_2048_state() as usize];

    unsafe {
        gui_status_set(
            c"%sScore: %u  Best: %u  \xb3  R: Restart".as_ptr(),
            prefix.as_ptr(),
            rust_2048_score(),
            rust_2048_best(),
        )
    };
}

fn draw_cell(a: &mut State, col: i32, row: i32) {
    let t = theme();
    let exp = rust_2048_cell(col, row);
    let rect = unsafe { gui_grid_cell_rect(&mut a.grid, col, row) };

    let (bg, fg) = if rust_2048_flashed(col, row) != 0 {
        (t.accent, t.accent_fg)
    } else if exp != 0 {
        (t.card_front_bg, t.card_black_fg)
    } else {
        (t.widget_bg, t.widget_fg)
    };

    a.win.rect(rect, bg);

    if exp != 0 {
        a.win.text_cc(rect, font_8x16(), text!(8, "{}", 1u32 << exp).as_cstr(), fg, bg);
    }

    a.win.render(rect);
}

fn draw_board(a: &mut State) {
    for row in 0..SIZE as i32 {
        for col in 0..SIZE as i32 {
            draw_cell(a, col, row);
        }
    }
}

fn restart_game(a: &mut State) {
    a.flash_ticks = 0;
    rust_2048_restart();
    draw_board(a);
    update_status();
}

fn make_move(a: &mut State, dc: i32, dr: i32) {
    if rust_2048_move(dc, dr) == 0 {
        return;
    }

    a.flash_ticks = FLASH_TICKS;
    draw_board(a);
    update_status();
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().border);
    draw_board(a);
}

unsafe extern "C" fn on_tick(_: *mut Window) {
    let a = STATE.get();

    if a.flash_ticks == 0 {
        return;
    }

    a.flash_ticks -= 1;

    if a.flash_ticks == 0 {
        rust_2048_clear_flash();
        draw_board(a);
    }
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    match event.key_code() {
        code::R => restart_game(a),
        code::LEFT => make_move(a, -1, 0),
        code::RIGHT => make_move(a, 1, 0),
        code::UP => make_move(a, 0, -1),
        code::DOWN => make_move(a, 0, 1),
        _ => {}
    }
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    let a = STATE.get();

    if (*window).active == 0 {
        return;
    }

    if !a.skip_intro {
        gui_status_set(c"Slide and merge tiles with arrow keys to reach 2048".as_ptr());
        a.skip_intro = true;
        return;
    }

    update_status();
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_2048);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"2048 app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"2048");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    a.grid = Grid { cell_width: CELL, cell_height: CELL, cols: SIZE as i32, rows: SIZE as i32, border: 1, x: 0, y: GRID_Y };

    restart_game(a);
    app_2048.get().main_window = a.win.win();

    E_OK
}
