// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/snake.rs - Snake game (was apps/snake.c)

use crate::os::{rand_below, AppState};

const COLS: usize = 24;
const ROWS: usize = 14;
const COUNT: usize = COLS * ROWS;

// Cell types, also the index of their color in draw_cell()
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

pub extern "C" fn rust_snake_restart() {
    GAME.get().restart();
}

/// Move one cell: returns 0 when moved, 1 when the game started again,
/// 2 when a fruit was eaten
pub extern "C" fn rust_snake_step() -> i32 {
    GAME.get().step()
}

/// Turn: 0 up, 1 down, 2 left, 3 right
pub extern "C" fn rust_snake_turn(dir: i32) {
    GAME.get().turn(dir as u8);
}

/// The type of a cell: 0 floor, 2 snake, 3 fruit
pub extern "C" fn rust_snake_cell(x: i32, y: i32) -> u8 {
    GAME.get().cells[x as usize % COLS][y as usize % ROWS]
}

pub extern "C" fn rust_snake_score() -> i32 {
    GAME.get().score
}

pub extern "C" fn rust_snake_best() -> i32 {
    let g = GAME.get();
    g.best.max(g.score)
}

// The window

use crate::base::key::code;
use crate::gui::*;
use crate::kernel::event::Event;

const CELL: i32 = 12;
const GRID_Y: i32 = TITLE_BAR_HEIGHT - 1;

const WIDTH: i32 = grid_size_spaced(CELL, COLS as i32, 1);
const HEIGHT: i32 = GRID_Y + grid_size_spaced(CELL, ROWS as i32, 1);

const MOVE_TICKS: u32 = TICK_FREQUENCY * 12 / 100; // 0.12s

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    grid: Grid,
    shown: [[u8; ROWS]; COLS], // What is drawn on the screen
    ticks: u32,
    paused: bool,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_snake: Bitmap;
}

#[no_mangle]
pub static app_snake: AppState<App> = app(c"Snake", &raw const icon_snake, init_app);

fn update_status(a: &State) {
    let msg = if a.paused { c"  \xb3  Press 'p' to resume" } else { c"" };

    unsafe { gui_status_set(c"Score: %d  Best: %d%s".as_ptr(), rust_snake_score(), rust_snake_best(), msg.as_ptr()) };
}

fn set_paused(a: &mut State, paused: bool) {
    a.paused = paused;
    update_status(a);
}

fn draw_cell(a: &mut State, x: usize, y: usize) {
    let t = theme();
    let colors = [t.snake_floor, t.snake_wall, t.snake_snake, t.snake_fruit];
    let r = unsafe { gui_grid_cell_rect(&mut a.grid, x as i32, y as i32) };

    a.shown[x][y] = rust_snake_cell(x as i32, y as i32);
    a.win.rect(r, colors[a.shown[x][y] as usize % 4]);
    a.win.render(r);
}

/// Draw only the cells that changed, or all of them
fn draw_board(a: &mut State, all: bool) {
    for y in 0..ROWS {
        for x in 0..COLS {
            if all || a.shown[x][y] != rust_snake_cell(x as i32, y as i32) {
                draw_cell(a, x, y);
            }
        }
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    draw_board(a, true);
}

unsafe extern "C" fn on_tick(window: *mut Window) {
    let a = STATE.get();

    if (*window).visible == 0 || a.paused {
        return;
    }

    a.ticks += 1;

    if a.ticks < MOVE_TICKS {
        return;
    }

    a.ticks = 0;

    if rust_snake_step() != STEP_MOVED {
        update_status(a);
    }

    draw_board(a, false);
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    match event.key_code() {
        code::P => set_paused(a, !a.paused),
        code::UP => rust_snake_turn(UP as i32),
        code::DOWN => rust_snake_turn(DOWN as i32),
        code::LEFT => rust_snake_turn(LEFT as i32),
        code::RIGHT => rust_snake_turn(RIGHT as i32),
        _ => {}
    }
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
    STATE.close(window, &app_snake);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Snake app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Snake");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    a.grid = Grid { cell_width: CELL, cell_height: CELL, cols: COLS as i32, rows: ROWS as i32, border: 1, x: 0, y: GRID_Y };

    rust_snake_restart();
    draw_board(a, false);
    set_paused(a, false);

    app_snake.get().main_window = a.win.win();

    E_OK
}
