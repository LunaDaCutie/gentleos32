// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/pairs.rs - Pairs memory game (was apps/pairs.c)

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

pub extern "C" fn rust_pairs_restart() {
    GAME.get().restart();
}

/// Turn a card over: returns 0 if it can't be, 1 when it shows, and 2 when
/// it doesn't match the other card, which then both have to be hidden
pub extern "C" fn rust_pairs_pick(idx: i32) -> i32 {
    GAME.get().pick(idx as usize)
}

/// Turn the two cards that didn't match face down again
pub extern "C" fn rust_pairs_hide_mismatch() {
    GAME.get().hide_mismatch();
}

/// The icon on a card, or 255 when it is face down
pub extern "C" fn rust_pairs_icon(idx: i32) -> u8 {
    let g = GAME.get();
    let idx = idx as usize % CARDS;

    if g.state[idx] == State::Hidden {
        FACE_DOWN
    } else {
        g.icons[idx]
    }
}

pub extern "C" fn rust_pairs_tries() -> i32 {
    GAME.get().tries
}

pub extern "C" fn rust_pairs_won() -> i32 {
    (GAME.get().matched == PAIRS) as i32
}

// The window

use crate::gui::*;
use crate::kernel::event::Event;

const CELL: i32 = 36;
const GRID_COLS: i32 = 7;
const GRID_ROWS: i32 = 6;
const GRID_Y: i32 = TITLE_BAR_HEIGHT - 1;

const WIDTH: i32 = grid_size_spaced(CELL, GRID_COLS, 1);
const HEIGHT: i32 = GRID_Y + grid_size_spaced(CELL, GRID_ROWS, 1);

const MISMATCH_TICKS: u32 = TICK_FREQUENCY * 8 / 10; // 0.8s

struct Ui {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { CARDS + 2 }>,
    buttons: [Widget; CARDS],
    grid: Grid,
    shown: [u8; CARDS], // What is drawn on the screen
    waiting: u32,
}

static UI: AppSlot<Ui> = AppSlot::new();

extern "C" {
    static icon_pairs: Bitmap;
    static glyph_mn_bbchick_2x: Bitmap;
    static glyph_mn_beaver_2x: Bitmap;
    static glyph_mn_cactus_2x: Bitmap;
    static glyph_mn_dolphin_2x: Bitmap;
    static glyph_mn_drmcamel_2x: Bitmap;
    static glyph_mn_elephant_2x: Bitmap;
    static glyph_mn_flamingo_2x: Bitmap;
    static glyph_mn_horsefac_2x: Bitmap;
    static glyph_mn_monkey_2x: Bitmap;
    static glyph_mn_mushroom_2x: Bitmap;
    static glyph_mn_octopus_2x: Bitmap;
    static glyph_mn_pandafac_2x: Bitmap;
    static glyph_mn_palmtree_2x: Bitmap;
    static glyph_mn_pumpkin_2x: Bitmap;
    static glyph_mn_rabbit_2x: Bitmap;
    static glyph_mn_robotfac_2x: Bitmap;
    static glyph_mn_sloth_2x: Bitmap;
    static glyph_mn_snail_2x: Bitmap;
    static glyph_mn_tigerfac_2x: Bitmap;
    static glyph_mn_trex_2x: Bitmap;
    static glyph_mn_tulip_2x: Bitmap;
}

#[no_mangle]
pub static app_pairs: AppState<App> = app(c"Pairs", &raw const icon_pairs, init_app);

fn icon(i: u8) -> *const Bitmap {
    const ICONS: [*const Bitmap; PAIRS] = [
        &raw const glyph_mn_bbchick_2x,
        &raw const glyph_mn_beaver_2x,
        &raw const glyph_mn_cactus_2x,
        &raw const glyph_mn_dolphin_2x,
        &raw const glyph_mn_drmcamel_2x,
        &raw const glyph_mn_elephant_2x,
        &raw const glyph_mn_flamingo_2x,
        &raw const glyph_mn_horsefac_2x,
        &raw const glyph_mn_monkey_2x,
        &raw const glyph_mn_mushroom_2x,
        &raw const glyph_mn_octopus_2x,
        &raw const glyph_mn_pandafac_2x,
        &raw const glyph_mn_palmtree_2x,
        &raw const glyph_mn_pumpkin_2x,
        &raw const glyph_mn_rabbit_2x,
        &raw const glyph_mn_robotfac_2x,
        &raw const glyph_mn_sloth_2x,
        &raw const glyph_mn_snail_2x,
        &raw const glyph_mn_tigerfac_2x,
        &raw const glyph_mn_trex_2x,
        &raw const glyph_mn_tulip_2x,
    ];

    ICONS[i as usize % PAIRS]
}

unsafe extern "C" fn draw_button(widget: *mut Widget) {
    let a = UI.get();
    let t = theme();
    let w = &*widget;
    let idx = w.tag1;
    let face = rust_pairs_icon(idx);
    let pressed = (*w.window).pressed_widget == widget && a.waiting == 0;

    a.shown[idx as usize] = face;

    if face == FACE_DOWN {
        a.win.rect(w.rect, if pressed { t.widget_sel_bg } else { t.widget_bg });
    } else {
        a.win.rect(w.rect, t.widget_bg);
        a.win.bitmap_centered(w.rect, icon(face), t.widget_fg);
    }

    a.win.render(w.rect);
}

/// Draw the cards that changed
fn draw_changes(a: &mut Ui) {
    for i in 0..CARDS {
        if a.shown[i] != rust_pairs_icon(i as i32) {
            unsafe { draw_button(&mut a.buttons[i]) };
        }
    }
}

fn update_status(a: &Ui) {
    // May be called on a tick while another window is active
    if a.win.window.active == 0 {
        return;
    }

    unsafe {
        if rust_pairs_won() != 0 {
            gui_status_set(c"You won after %d tries! Click to play again".as_ptr(), rust_pairs_tries());
        } else {
            gui_status_set(c"Tries: %d".as_ptr(), rust_pairs_tries());
        }
    }
}

fn restart_game(a: &mut Ui) {
    a.waiting = 0;
    rust_pairs_restart();
    draw_changes(a);
    update_status(a);
}

unsafe extern "C" fn on_tick(_: *mut Window) {
    let a = UI.get();

    if a.waiting == 0 {
        return;
    }

    a.waiting -= 1;

    if a.waiting == 0 {
        rust_pairs_hide_mismatch();
        draw_changes(a);
        update_status(a);
    }
}

unsafe extern "C" fn on_card_up(widget: *mut Widget, _: Event, _: Point) {
    let a = UI.get();

    if rust_pairs_won() != 0 {
        restart_game(a);
        return;
    }

    if a.waiting != 0 {
        return;
    }

    if rust_pairs_pick((*widget).tag1) == PICK_MISMATCH {
        a.waiting = MISMATCH_TICKS;
    }

    draw_changes(a);
    draw_button(widget);
    update_status(a);
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    UI.get().win.draw_frame(theme().border);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        update_status(UI.get());
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    UI.close(window, &app_pairs);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = UI.open(c"Pairs app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Pairs");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    a.grid = Grid { cell_width: CELL, cell_height: CELL, cols: GRID_COLS, rows: GRID_ROWS, border: 1, x: 0, y: GRID_Y };

    for i in 0..CARDS {
        let b = &mut a.buttons[i];

        gui_button_init(b);
        b.rect = gui_grid_cell_rect(&mut a.grid, i as i32 % GRID_COLS, i as i32 / GRID_COLS);
        b.tag1 = i as i32;
        b.draw = Some(draw_button);
        b.on_pointer_up = Some(on_card_up);
        b.hide_border = 1;

        a.win.add(b);
    }

    restart_game(a);
    app_pairs.get().main_window = a.win.win();

    E_OK
}
