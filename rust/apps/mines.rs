// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/mines.rs - Mines game (was apps/mines.c)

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

pub extern "C" fn rust_mines_restart() {
    let g = GAME.get();

    g.mine = [[false; ROWS]; COLS];
    g.state = [[State::Hidden; ROWS]; COLS];
    g.placed = false;
    g.lost = false;
}

pub extern "C" fn rust_mines_reveal(col: i32, row: i32) {
    let g = GAME.get();

    if g.game_state() == PLAYING {
        g.reveal(col as usize % COLS, row as usize % ROWS);
    }
}

/// Put a flag on a hidden cell, or take it away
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
pub extern "C" fn rust_mines_state() -> i32 {
    GAME.get().game_state()
}

/// Mines left, by counting the flags
pub extern "C" fn rust_mines_remaining() -> u32 {
    MINES.saturating_sub(GAME.get().count(State::Flagged)) as u32
}

// The window

use crate::gui::*;
use crate::kernel::event::Event;

const CELL: i32 = 17;
const GRID_Y: i32 = TITLE_BAR_HEIGHT - 1;

const WIDTH: i32 = grid_size_spaced(CELL, COLS as i32, 1);
const HEIGHT: i32 = GRID_Y + grid_size_spaced(CELL, ROWS as i32, 1);

struct Ui {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { COUNT + 2 }>,
    cells: [Widget; COUNT],
    grid: Grid,
    shown: [[u8; ROWS]; COLS], // What is drawn on the screen
}

static STATE: AppSlot<Ui> = AppSlot::new();

extern "C" {
    static icon_mines: Bitmap;
    static sprite_flag: Bitmap;
    static sprite_mine: Bitmap;
}

#[no_mangle]
pub static app_mines: AppState<App> = app(c"Mines", &raw const icon_mines, init_app);

unsafe extern "C" fn draw_cell(widget: *mut Widget) {
    let a = STATE.get();
    let t = theme();
    let w = &*widget;
    let col = w.tag1 as usize % COLS;
    let row = w.tag1 as usize / COLS;
    let view = rust_mines_view(col as i32, row as i32);
    let rect = w.rect;
    let pressed = (*w.window).pressed_widget == widget;

    a.shown[col][row] = view;
    a.win.rect(rect, if pressed && view == VIEW_HIDDEN { t.widget_sel_bg } else { t.widget_bg });

    match view {
        VIEW_FLAGGED => a.win.bitmap_centered(rect, &raw const sprite_flag, t.widget_fg),
        VIEW_MINE => a.win.bitmap_centered(rect, &raw const sprite_mine, t.widget_fg),
        0 => a.win.rect(Rect::new(rect.x + rect.width / 2 - 1, rect.y + rect.height / 2, 2, 1), t.widget_fg),
        1..=8 => {
            let num = [b'0' + view, 0];
            let num_rect = Rect::new(rect.x + 1, rect.y, rect.width - 1, rect.height);
            gui_surface_draw_str_cc(a.win.sf(), num_rect, font_8x8(), num.as_ptr() as _, t.widget_fg, t.widget_bg);
        }
        _ => {}
    }

    a.win.render(rect);
}

/// Draw the cells that look different now
fn draw_changes(a: &mut Ui) {
    for row in 0..ROWS {
        for col in 0..COLS {
            if a.shown[col][row] != rust_mines_view(col as i32, row as i32) {
                unsafe { draw_cell(&mut a.cells[row * COLS + col]) };
            }
        }
    }
}

fn update_status() {
    unsafe {
        match rust_mines_state() {
            LOST => gui_status_set(c"Game Over! Press any cell to start a new game".as_ptr()),
            WON => gui_status_set(c"You Win! Press any cell to start a new game".as_ptr()),
            _ => gui_status_set(c"Remaining mines: %u".as_ptr(), rust_mines_remaining()),
        }
    }
}

fn restart_game(a: &mut Ui) {
    rust_mines_restart();
    draw_changes(a);
    update_status();
}

unsafe extern "C" fn on_cell_down(widget: *mut Widget, _: Event, _: Point) {
    draw_cell(widget);
}

unsafe extern "C" fn on_cell_up(widget: *mut Widget, _: Event, _: Point) {
    let a = STATE.get();
    let i = (*widget).tag1;

    if rust_mines_state() != PLAYING {
        restart_game(a);
        return;
    }

    rust_mines_reveal(i % COLS as i32, i / COLS as i32);
    draw_changes(a);
    draw_cell(widget);
    update_status();
}

unsafe extern "C" fn on_cell_alt(widget: *mut Widget, _: Event, _: Point) {
    let i = (*widget).tag1;

    if rust_mines_state() != PLAYING {
        return;
    }

    rust_mines_toggle_flag(i % COLS as i32, i / COLS as i32);
    draw_changes(STATE.get());
    update_status();
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    STATE.get().win.draw_frame(theme().border);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        update_status();
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_mines);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Mines app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Mines");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_close = Some(close_window);

    a.grid = Grid { cell_width: CELL, cell_height: CELL, cols: COLS as i32, rows: ROWS as i32, border: 1, x: 0, y: GRID_Y };

    for i in 0..COUNT {
        let c = &mut a.cells[i];

        gui_button_init(c);
        c.rect = gui_grid_cell_rect(&mut a.grid, (i % COLS) as i32, (i / COLS) as i32);
        c.draw = Some(draw_cell);
        c.tag1 = i as i32;
        c.on_pointer_down = Some(on_cell_down);
        c.on_pointer_up = Some(on_cell_up);
        c.on_pointer_alt = Some(on_cell_alt);

        a.win.add(c);
    }

    restart_game(a);
    app_mines.get().main_window = a.win.win();

    E_OK
}
