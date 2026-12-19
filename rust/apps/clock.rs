// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/clock.rs - Clock app (was apps/clock.c)

use crate::base::time::{time_get, Time};
use crate::gui::*;
use crate::os::AppState;

const GRID_BORDER: i32 = 1;
const CELL: i32 = 8;
const GRID_COLS: i32 = 29;
const GRID_ROWS: i32 = 7;
const GRID_Y: i32 = TITLE_BAR_HEIGHT - 1;

const WIDTH: i32 = grid_size_spaced(CELL, GRID_COLS, GRID_BORDER);
const HEIGHT: i32 = GRID_Y + grid_size_spaced(CELL, GRID_ROWS, GRID_BORDER);

/// Redraw three times a second
const REFRESH_TICKS: u32 = TICK_FREQUENCY / 3;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    grid: Grid,
    last_time: Time,
    ticks: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_clock: Bitmap;
}

#[no_mangle]
pub static app_clock: AppState<App> = app(c"Clock", &raw const icon_clock, init_app);

fn draw_cell(a: &mut State, x: i32, y: i32, on: bool) {
    let r = unsafe { gui_grid_cell_rect(&mut a.grid, x, y) };
    let color = if on { theme().widget_fg } else { theme().widget_bg };

    a.win.rect(r, color);
    a.win.render(r);
}

/// A digit of 3x5 cells, the top left cell in the highest bit
fn draw_digit(a: &mut State, x: i32, y: i32, digit: u8) {
    const PIXELS: [u16; 10] = [0xf6de, 0x592e, 0xe7ce, 0xe79e, 0xb792, 0xf39e, 0xf3de, 0xe492, 0xf7de, 0xf79e];

    for i in 0..15 {
        draw_cell(a, x + i % 3, y + i / 3, PIXELS[digit as usize] & (1 << (15 - i)) != 0);
    }
}

fn draw_time(a: &mut State) {
    let mut t = a.last_time;
    unsafe { time_get(&mut t) };

    if t == a.last_time {
        return;
    }

    a.last_time = t;

    for (x, value) in [(1, t.hour), (11, t.minute), (21, t.second)] {
        draw_digit(a, x, 1, value / 10);
        draw_digit(a, x + 4, 1, value % 10);
    }

    for x in [9, 19] {
        draw_cell(a, x, 2, true);
        draw_cell(a, x, 4, true);
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);

    // Draw the digits even if the time is still the same
    a.last_time = Time { second: 0, minute: 0, hour: 0, day: 0, month: 0, year: 0 };
    draw_time(a);
}

unsafe extern "C" fn on_tick(window: *mut Window) {
    let a = STATE.get();

    if (*window).visible == 0 {
        return;
    }

    a.ticks += 1;

    if a.ticks >= REFRESH_TICKS {
        a.ticks = 0;
        draw_time(a);
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_clock);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Clock app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Clock");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    a.grid = Grid { cell_width: CELL, cell_height: CELL, cols: GRID_COLS, rows: GRID_ROWS, border: GRID_BORDER, x: 0, y: GRID_Y };

    app_clock.get().main_window = a.win.win();

    E_OK
}
