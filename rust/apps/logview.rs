// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/logview.rs - Debug log viewer app (was apps/logview.c)

use crate::gui::*;
use crate::kernel::debug::{krn_debug_buffer, krn_debug_buffer_gen, COLS, ROWS};
use crate::os::AppState;

const CHAR_WIDTH: i32 = 5;
const CHAR_HEIGHT: i32 = 8;

const TEXT_COLS: i32 = COLS as i32;
const TEXT_ROWS: i32 = ROWS as i32 - 1;
const TEXT_PAD: i32 = 2;
const TEXT_X: i32 = 1 + TEXT_PAD;
const TEXT_Y: i32 = TITLE_BAR_HEIGHT + TEXT_PAD;
const TEXT_WIDTH: i32 = CHAR_WIDTH * TEXT_COLS;
const TEXT_HEIGHT: i32 = CHAR_HEIGHT * TEXT_ROWS;

const WIDTH: i32 = TEXT_X + TEXT_WIDTH + TEXT_PAD + 1;
const HEIGHT: i32 = TEXT_Y + TEXT_HEIGHT + TEXT_PAD + 1;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    last_buffer_gen: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

#[no_mangle]
pub static app_logview: AppState<App> = app(c"Log Viewer", NULL_BITMAP, init_app);

fn draw_logs(a: &mut State) {
    let t = theme();
    let generation = *krn_debug_buffer_gen.get();
    let buffer = krn_debug_buffer.get();

    for row in 0..TEXT_ROWS {
        for col in 0..TEXT_COLS {
            let c = buffer[row as usize][col as usize];
            let c = if c < 0x20 { b' ' } else { c };

            a.win.char_at(TEXT_X + col * CHAR_WIDTH, TEXT_Y + row * CHAR_HEIGHT, font_5x8(), c, t.widget_fg, t.widget_bg);
        }
    }

    a.win.render(Rect::new(TEXT_X, TEXT_Y, TEXT_WIDTH, TEXT_HEIGHT));
    a.last_buffer_gen = generation;
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    draw_logs(a);
}

unsafe extern "C" fn on_tick(window: *mut Window) {
    let a = STATE.get();

    if (*window).visible != 0 && *krn_debug_buffer_gen.get() != a.last_buffer_gen {
        draw_logs(a);
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_logview);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Log Viewer") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Log Viewer");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    app_logview.get().main_window = a.win.win();

    E_OK
}
