// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/freecell.rs - FreeCell solitaire (was apps/freecell.c)

use super::card::{self, Card, Pile};
use crate::base::key::code;
use crate::gui::*;
use crate::kassert;
use crate::kernel::event::Event;
use crate::os::AppState;
use core::ffi::CStr;
use core::ptr::null_mut;

const CARD_WIDTH: i32 = 38;
const CARD_HEIGHT: i32 = 45;

const COLUMN_STEP_MAX: i32 = 11;
const COLUMN_CARDS_MAX: usize = 21;

const CARD_COUNT: usize = 52;
const HOLD_COUNT: usize = 4;
const FOUND_COUNT: usize = 4;
const COLUMN_COUNT: usize = 8;
const PILE_COUNT: usize = HOLD_COUNT + FOUND_COUNT + COLUMN_COUNT;

const PAD_X: i32 = 8;
const PAD_Y: i32 = 8;
const GAP_X: i32 = 4;
const GAP_Y: i32 = 8;
const HOLDS_Y: i32 = TITLE_BAR_HEIGHT + PAD_Y;
const COLUMNS_Y: i32 = HOLDS_Y + CARD_HEIGHT + GAP_Y;
const COLUMNS_H: i32 = 200;

const WIDTH: i32 = 2 * PAD_X + COLUMN_COUNT as i32 * CARD_WIDTH + (COLUMN_COUNT as i32 + 1) * GAP_X;
const HEIGHT: i32 = COLUMNS_Y + COLUMNS_H + PAD_Y;

// Pile kinds
const HOLD: i32 = 1;
const FOUND: i32 = 2;
const COLUMN: i32 = 3;

// Where they are in all_piles
const HOLDS_IDX: usize = 0;
const FOUNDS_IDX: usize = HOLDS_IDX + HOLD_COUNT;
const COLUMNS_IDX: usize = FOUNDS_IDX + FOUND_COUNT;

#[derive(PartialEq, Clone, Copy)]
enum Phase {
    Playing,
    AutoPending, // A card is about to go to its foundation by itself
    Won,
}

const AUTO_MOVE_HIGHLIGHT_TICKS: u32 = 2;
const AUTO_MOVE_EXECUTE_TICKS: u32 = 6;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { PILE_COUNT + 2 }>,
    pile_widgets: [Widget; PILE_COUNT],

    hold_cards: [Card; HOLD_COUNT],
    holds: [Pile; HOLD_COUNT],
    found_cards: [Card; FOUND_COUNT],
    founds: [Pile; FOUND_COUNT],
    column_cards: [[Card; COLUMN_CARDS_MAX]; COLUMN_COUNT],
    columns: [Pile; COLUMN_COUNT],

    all_piles: [*mut Pile; PILE_COUNT],
    game: card::Game,
    phase: Phase,
    ticks_waited: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_freecell: Bitmap;
}

#[no_mangle]
pub static app_freecell: AppState<App> = app(c"FreeCell", &raw const icon_freecell, init_app);

fn draw_pile(a: &mut State, p: *mut Pile) {
    unsafe { a.game.draw_pile(&mut *p) };
}

fn draw_piles(a: &mut State) {
    for i in 0..PILE_COUNT {
        draw_pile(a, a.all_piles[i]);
    }
}

fn remaining_cards(a: &State) -> i32 {
    a.holds.iter().chain(a.columns.iter()).map(|p| p.count).sum()
}

fn deal_cards(a: &mut State) {
    let mut deck = [0; CARD_COUNT];

    card::deck_init(&mut deck);
    card::deck_shuffle(&mut deck);

    for i in 0..PILE_COUNT {
        unsafe { (*a.all_piles[i]).count = 0 };
    }

    for (i, &c) in deck.iter().enumerate() {
        a.columns[i % COLUMN_COUNT].push(c);
    }

    a.game.cur_move.src = null_mut();
    a.phase = Phase::Playing;
}

fn update_status(a: &State) {
    // May be called on a tick while another window is active
    if a.win.window.active == 0 {
        return;
    }

    unsafe {
        if a.phase == Phase::Won {
            gui_status_set(c"You won! Press R to restart".as_ptr());
        } else {
            gui_status_set(c"Remaining: %d  \xb3  R: Restart".as_ptr(), remaining_cards(a));
        }
    }
}

fn check_win(a: &mut State) {
    if card::all_founds_full(&a.founds) {
        a.phase = Phase::Won;
        update_status(a);
    }
}

fn start_move(a: &mut State, pile: *mut Pile, count: i32) {
    a.game.cur_move.src = pile;
    a.game.cur_move.count = count;
    draw_pile(a, pile);
    update_status(a);
}

fn cancel_move(a: &mut State) {
    let old = a.game.cur_move.src;

    a.game.cur_move.src = null_mut();

    if !old.is_null() {
        draw_pile(a, old);
    }

    update_status(a);
}

fn show_error(a: &mut State, msg: &CStr) {
    cancel_move(a);
    unsafe { gui_status_set(c"%s".as_ptr(), msg.as_ptr()) };
}

fn check_auto_move(a: &mut State) {
    for i in 0..HOLD_COUNT + COLUMN_COUNT {
        let src: *mut Pile = if i < HOLD_COUNT { &mut a.holds[i] } else { &mut a.columns[i - HOLD_COUNT] };
        let c = unsafe { (*src).top() };

        if c != card::EMPTY && card::should_auto_promote(&a.founds, c) {
            a.game.cur_move.src = src;
            a.game.cur_move.dst = &mut a.founds[card::suit(c) as usize];
            a.game.cur_move.count = 1;
            a.phase = Phase::AutoPending;
            a.ticks_waited = 0;
            return;
        }
    }
}

fn exec_move(a: &mut State) {
    a.game.exec_cur_move();
    update_status(a);
    check_win(a);

    if a.phase != Phase::Won {
        check_auto_move(a);
    }
}

/// How many cards can be moved at once, one by one through the free
/// cells and empty columns
fn max_movable(a: &State, dst: *const Pile) -> i32 {
    let free_holds = a.holds.iter().filter(|h| h.count == 0).count() as i32;
    let free_cols = a.columns.iter().filter(|c| c.count == 0 && *c as *const Pile != dst).count() as i32;

    (1 + free_holds) * (1 + free_cols)
}

fn fits_on(dst_top: Card, c: Card) -> bool {
    card::rank(dst_top) == card::rank(c) + 1 && card::is_red(dst_top) != card::is_red(c)
}

fn request_move_to_found(a: &mut State) {
    if a.game.cur_move.count != 1 {
        show_error(a, c"Invalid move");
        return;
    }

    let c = unsafe { (*a.game.cur_move.src).top() };
    let found = &mut a.founds[card::suit(c) as usize];
    let expected = if found.count == 0 { 0 } else { card::rank(found.top()) + 1 };

    if card::rank(c) != expected {
        show_error(a, c"Invalid move");
        return;
    }

    a.game.cur_move.dst = found;
    exec_move(a);
}

fn request_move(a: &mut State) {
    let (src, dst) = unsafe { (&*a.game.cur_move.src, &*a.game.cur_move.dst) };
    let n = a.game.cur_move.count;

    let error = match dst.kind {
        HOLD if n != 1 => Some(c"Invalid move"),
        HOLD if dst.count > 0 => Some(c"Cell not empty"),
        HOLD => None,
        FOUND => return request_move_to_found(a),
        _ if src.kind == HOLD => (dst.count > 0 && !fits_on(dst.top(), src.top())).then_some(c"Invalid move"),
        _ => {
            kassert!(src.kind == COLUMN);

            let ok = n <= card::sequence_len(src, 0)
                && n <= max_movable(a, dst)
                && (dst.count == 0 || fits_on(dst.top(), src.card(src.count - n)));

            (!ok).then_some(c"Invalid move")
        }
    };

    match error {
        Some(msg) => show_error(a, msg),
        None => exec_move(a),
    }
}

fn restart_game(a: &mut State) {
    deal_cards(a);
    draw_piles(a);
    update_status(a);
}

unsafe extern "C" fn pile_draw(widget: *mut Widget) {
    let a = STATE.get();
    draw_pile(a, a.all_piles[(*widget).tag1 as usize]);
}

unsafe extern "C" fn on_pile_up(widget: *mut Widget, _: Event, pos: Point) {
    let a = STATE.get();

    if a.phase != Phase::Playing {
        return;
    }

    let pile = a.all_piles[(*widget).tag1 as usize];
    let p = &*pile;

    if a.game.cur_move.src.is_null() {
        if p.kind == FOUND || p.count == 0 {
            return;
        }

        let count = p.count - p.card_index_at(pos.y - (*widget).rect.y);

        if count > card::sequence_len(p, 0) {
            show_error(a, c"Invalid sequence");
            return;
        }

        start_move(a, pile, count);
    } else if pile == a.game.cur_move.src {
        cancel_move(a);
    } else {
        a.game.cur_move.dst = pile;
        request_move(a);
    }
}

/// Send the top card to its foundation
unsafe extern "C" fn on_pile_alt(widget: *mut Widget, _: Event, _: Point) {
    let a = STATE.get();
    let pile = a.all_piles[(*widget).tag1 as usize];
    let p = &*pile;

    if a.phase != Phase::Playing || (p.kind != HOLD && p.kind != COLUMN) || p.count == 0 {
        return;
    }

    cancel_move(a);
    start_move(a, pile, 1);
    request_move_to_found(a);
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    if a.phase != Phase::AutoPending && event.key_code() == code::R {
        restart_game(a);
    }
}

unsafe extern "C" fn on_tick(_: *mut Window) {
    let a = STATE.get();

    if a.phase != Phase::AutoPending {
        return;
    }

    a.ticks_waited += 1;

    if a.ticks_waited == AUTO_MOVE_HIGHLIGHT_TICKS {
        draw_pile(a, a.game.cur_move.src);
    } else if a.ticks_waited > AUTO_MOVE_EXECUTE_TICKS {
        a.phase = Phase::Playing;
        exec_move(a);
    }
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        update_status(STATE.get());
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    draw_piles(a);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_freecell);
}

fn init_game(a: &mut State) {
    let step = CARD_WIDTH + GAP_X;

    a.game.surface = a.win.sf();
    a.game.card_width = CARD_WIDTH;
    a.game.card_height = CARD_HEIGHT;
    a.game.card_step = COLUMN_STEP_MAX;

    for i in 0..PILE_COUNT {
        let (pile, kind, index, cards, capacity, rect): (*mut Pile, i32, usize, *mut Card, usize, Rect);

        if i < FOUNDS_IDX {
            index = i - HOLDS_IDX;
            (pile, kind, cards, capacity) = (&mut a.holds[index], HOLD, &mut a.hold_cards[index], 1);
            rect = Rect::new(PAD_X + index as i32 * step, HOLDS_Y, CARD_WIDTH, CARD_HEIGHT);
        } else if i < COLUMNS_IDX {
            index = i - FOUNDS_IDX;
            (pile, kind, cards, capacity) = (&mut a.founds[index], FOUND, &mut a.found_cards[index], 1);
            rect = Rect::new(PAD_X + 2 * GAP_X + (index + HOLD_COUNT) as i32 * step, HOLDS_Y, CARD_WIDTH, CARD_HEIGHT);
        } else {
            index = i - COLUMNS_IDX;
            (pile, kind, cards, capacity) =
                (&mut a.columns[index], COLUMN, a.column_cards[index].as_mut_ptr(), COLUMN_CARDS_MAX);
            rect = Rect::new(PAD_X + GAP_X + index as i32 * step, COLUMNS_Y, CARD_WIDTH, COLUMNS_H);
        }

        let p = unsafe { &mut *pile };
        let w = &mut a.pile_widgets[i];

        p.kind = kind;
        p.index = index as i32;
        p.capacity = capacity as i32;
        p.cards = cards;
        p.replace_on_push = (kind == FOUND) as i32;
        p.is_cascade = (kind == COLUMN) as i32;
        p.widget = w;

        w.rect = rect;
        w.draw = Some(pile_draw);
        w.on_pointer_up = Some(on_pile_up);
        w.on_pointer_alt = Some(on_pile_alt);
        w.tag1 = i as i32;

        a.all_piles[i] = pile;
        a.win.add(w);
    }
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"FreeCell app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"FreeCell");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    init_game(a);
    restart_game(a);

    app_freecell.get().main_window = a.win.win();

    E_OK
}
