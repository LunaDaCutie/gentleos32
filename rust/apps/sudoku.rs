// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/sudoku.rs - Sudoku game (was apps/sudoku.c)
//
// Not finished: the puzzle generator isn't written yet, so the board
// starts empty, and the app is not in the launcher.

use crate::base::key::{code, key_number_for_code};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;

const SIZE: usize = 9;
const CELLS: usize = SIZE * SIZE;
const CELL: i32 = 20;
const BOX: usize = 3;
const BOX_GAP: i32 = 1;
const GRID_Y: i32 = TITLE_BAR_HEIGHT - 1;

const WIDTH: i32 = grid_size_spaced(CELL, SIZE as i32, 1) + 2 * BOX_GAP;
const HEIGHT: i32 = GRID_Y + grid_size_spaced(CELL, SIZE as i32, 1) + 2 * BOX_GAP;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { CELLS + 2 }>,
    cells: [Widget; CELLS],
    grid: Grid,

    digits: [[u8; SIZE]; SIZE], // [col][row]
    givens: [[u8; SIZE]; SIZE],

    active: usize,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_sudoku: Bitmap;
}

#[no_mangle]
pub static app_sudoku: AppState<App> = app(c"Sudoku", &raw const icon_sudoku, init_app);

fn count_empty_cells(a: &State) -> u32 {
    a.digits.iter().flatten().filter(|&&d| d == 0).count() as u32
}

/// Where a digit is a second time: 1 in its row, 2 column, 3 box
fn conflicting_unit(a: &State, col: usize, row: usize) -> usize {
    let digit = a.digits[col][row];

    if digit == 0 {
        0
    } else if (0..SIZE).any(|i| i != col && a.digits[i][row] == digit) {
        1
    } else if (0..SIZE).any(|i| i != row && a.digits[col][i] == digit) {
        2
    } else if (0..BOX * BOX).any(|i| {
        let (c, r) = (col - col % BOX + i % BOX, row - row % BOX + i / BOX);
        (c != col || r != row) && a.digits[c][r] == digit
    }) {
        3
    } else {
        0
    }
}

/// The first digit that is there twice, and where
fn find_conflict(a: &State) -> Option<(u8, usize)> {
    (0..CELLS).find_map(|i| {
        let (col, row) = (i % SIZE, i / SIZE);
        let unit = conflicting_unit(a, col, row);
        (unit != 0).then(|| (a.digits[col][row], unit))
    })
}

fn is_solved(a: &State) -> bool {
    count_empty_cells(a) == 0 && find_conflict(a).is_none()
}

fn update_status(a: &State) {
    const UNITS: [&core::ffi::CStr; 4] = [c"", c"row", c"column", c"box"];

    unsafe {
        if let Some((digit, unit)) = find_conflict(a) {
            gui_status_set(c"Digit %d duplicated in a %s".as_ptr(), digit as i32, UNITS[unit].as_ptr());
        } else if count_empty_cells(a) != 0 {
            gui_status_set(c"Remaining: %u  \xb3  N: New game".as_ptr(), count_empty_cells(a));
        } else {
            gui_status_set(c"Solved, good job!  \xb3  N: New game".as_ptr());
        }
    }
}

unsafe extern "C" fn draw_cell(widget: *mut Widget) {
    let a = STATE.get();
    let t = theme();
    let w = &*widget;
    let (col, row) = (w.tag1 as usize % SIZE, w.tag1 as usize / SIZE);
    let given = a.givens[col][row] != 0;
    let digit = a.digits[col][row];
    let (fg, bg) = if given { (t.widget_sel_fg, t.widget_sel_bg) } else { (t.widget_fg, t.widget_bg) };
    let rect = w.rect;

    if w.tag1 as usize == a.active {
        a.win.rect(rect, t.border);
        a.win.rect(gui_rect_shrink(rect, 1), bg);
    } else {
        a.win.rect(rect, bg);
    }

    if given || digit != 0 {
        let s = [b'0' + digit, 0];
        gui_surface_draw_str_cc(a.win.sf(), rect, font_8x16(), s.as_ptr() as _, fg, bg);
    }

    a.win.render(rect);
}

fn draw_all_cells(a: &mut State) {
    for i in 0..CELLS {
        unsafe { draw_cell(&mut a.cells[i]) };
    }
}

fn new_game(a: &mut State) {
    a.active = 0;
    draw_all_cells(a);
    update_status(a);
}

fn set_active(a: &mut State, i: usize) {
    let prev = a.active;

    if i == prev {
        return;
    }

    a.active = i;

    unsafe {
        gui_widget_draw(&mut a.cells[prev]);
        gui_widget_draw(&mut a.cells[i]);
    }

    update_status(a);
}

fn move_active(a: &mut State, dc: i32, dr: i32) {
    let col = (a.active as i32 % SIZE as i32 + dc).clamp(0, SIZE as i32 - 1);
    let row = (a.active as i32 / SIZE as i32 + dr).clamp(0, SIZE as i32 - 1);

    set_active(a, (row * SIZE as i32 + col) as usize);
}

unsafe extern "C" fn on_cell_down(widget: *mut Widget, _: Event, _: Point) {
    set_active(STATE.get(), (*widget).tag1 as usize);
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    let digit = match event.key_code() {
        code::UP => return move_active(a, 0, -1),
        code::DOWN => return move_active(a, 0, 1),
        code::LEFT => return move_active(a, -1, 0),
        code::RIGHT => return move_active(a, 1, 0),
        code::N => return new_game(a),
        code::BKSP | code::DEL | code::SPACE => 0,
        k => key_number_for_code(k),
    };

    if digit < 0 || is_solved(a) {
        return;
    }

    let (col, row) = (a.active % SIZE, a.active / SIZE);

    if a.givens[col][row] != 0 || a.digits[col][row] as i32 == digit {
        return;
    }

    a.digits[col][row] = digit as u8;

    gui_widget_draw(&mut a.cells[a.active]);
    update_status(a);
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    STATE.get().win.draw_frame(theme().border);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        update_status(STATE.get());
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_sudoku);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Sudoku app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Sudoku");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_close = Some(close_window);

    a.grid = Grid { cell_width: CELL, cell_height: CELL, cols: SIZE as i32, rows: SIZE as i32, border: 1, x: 0, y: GRID_Y };

    for i in 0..CELLS {
        let (col, row) = (i % SIZE, i / SIZE);
        let mut rect = gui_grid_cell_rect(&mut a.grid, col as i32, row as i32);
        let c = &mut a.cells[i];

        // A gap between the 3x3 boxes
        rect.x += (col / BOX) as i32 * BOX_GAP;
        rect.y += (row / BOX) as i32 * BOX_GAP;

        gui_button_init(c);
        c.rect = rect;
        c.tag1 = i as i32;
        c.draw = Some(draw_cell);
        c.on_pointer_down = Some(on_cell_down);

        a.win.add(c);
    }

    new_game(a);
    app_sudoku.get().main_window = a.win.win();

    E_OK
}
