// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/life.rs - Conway's Game of Life (was apps/life.c)
//
// A grid that wraps around the edges, every cell one byte, 1 for alive
// and 0 for dead.

use crate::gui::*;
use crate::kernel::event::Event;
use crate::kernel::timer::krn_timer_get_msecs;
use crate::os::AppState;
use crate::text;

const LIFE_W: usize = 64;
const LIFE_H: usize = 40;
const CELLS: usize = LIFE_W * LIFE_H;

const KEY_SPACE: u8 = 0x39;
const KEY_R: u8 = 0x13;

const CELL: i32 = 6;
const PADDING: i32 = 6;
const HEADER_H: i32 = 16;

const HEADER_Y: i32 = TITLE_BAR_HEIGHT + PADDING;
const GRID_X: i32 = PADDING;
const GRID_Y: i32 = HEADER_Y + HEADER_H + PADDING;
const GRID_W: i32 = LIFE_W as i32 * CELL;
const GRID_H: i32 = LIFE_H as i32 * CELL;

const WIDTH: i32 = PADDING + GRID_W + PADDING;
const HEIGHT: i32 = GRID_Y + GRID_H + PADDING;

const STEP_MSECS: u32 = 120;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    cells: [u8; CELLS],
    next: [u8; CELLS],
    generation: u32,
    alive: u32,
    last_msecs: u32,
    paused: bool,
    seed: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_life: Bitmap;
}

#[no_mangle]
pub static app_life: AppState<App> = app(c"Life", &raw const icon_life, init_app);

impl State {
    /// Xorshift, good enough to fill a grid
    fn next_random(&mut self) -> u32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        x
    }

    /// Fill the grid at random, about one cell in four alive
    fn restart(&mut self, seed: u32) {
        self.seed = seed | 1;

        for i in 0..CELLS {
            self.cells[i] = (self.next_random() % 4 == 0) as u8;
        }

        self.generation = 0;
        self.alive = self.cells.iter().map(|&c| c as u32).sum();
    }

    /// Compute the next generation
    fn step(&mut self) {
        let mut alive = 0;

        for y in 0..LIFE_H {
            for x in 0..LIFE_W {
                let mut n = 0;

                for dy in [LIFE_H - 1, 0, 1] {
                    for dx in [LIFE_W - 1, 0, 1] {
                        if dx != 0 || dy != 0 {
                            n += self.cells[(y + dy) % LIFE_H * LIFE_W + (x + dx) % LIFE_W];
                        }
                    }
                }

                let live = matches!((self.cells[y * LIFE_W + x], n), (1, 2) | (_, 3));
                self.next[y * LIFE_W + x] = live as u8;
                alive += live as u32;
            }
        }

        self.cells = self.next;
        self.alive = alive;
        self.generation += 1;
    }
}

fn draw_header(a: &mut State) {
    let t = theme();
    let rect = Rect::new(PADDING, HEADER_Y, GRID_W, HEADER_H);
    let paused = if a.paused { "  Paused" } else { "" };
    let info = text!(48, "Gen {}  Alive {}{}", a.generation, a.alive, paused);

    a.win.rect(rect, t.widget_bg);
    a.win.text_at(PADDING, HEADER_Y, font_8x16(), info.as_cstr(), t.widget_fg, t.widget_bg);
    a.win.text_cr(rect, 0, font_8x16(), c"Hello from Rust!", t.accent, t.widget_bg);
    a.win.render(rect);
}

fn draw_grid(a: &mut State) {
    let t = theme();
    let rect = Rect::new(GRID_X, GRID_Y, GRID_W, GRID_H);

    a.win.rect(rect, t.card_black_fg);

    for y in 0..LIFE_H {
        for x in 0..LIFE_W {
            if a.cells[y * LIFE_W + x] != 0 {
                let cell = Rect::new(GRID_X + x as i32 * CELL, GRID_Y + y as i32 * CELL, CELL - 1, CELL - 1);
                a.win.rect(cell, t.accent);
            }
        }
    }

    a.win.render(rect);
}

unsafe extern "C" fn on_tick(window: *mut Window) {
    let a = STATE.get();
    let now = krn_timer_get_msecs();

    if (*window).visible == 0 || a.paused || now.wrapping_sub(a.last_msecs) < STEP_MSECS {
        return;
    }

    a.last_msecs = now;
    a.step();

    draw_header(a);
    draw_grid(a);
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    match event.key_code() {
        KEY_SPACE => a.paused = !a.paused,
        KEY_R => {
            a.restart(krn_timer_get_msecs());
            draw_grid(a);
        }
        _ => return,
    }

    draw_header(a);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        gui_status_set(c"Space: Pause  \xb3  R: New random start  \xb3  Written in Rust".as_ptr());
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    draw_header(a);
    draw_grid(a);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_life);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Life app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Life");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_active_change = Some(on_active_change);

    a.restart(krn_timer_get_msecs());
    app_life.get().main_window = a.win.win();

    E_OK
}
