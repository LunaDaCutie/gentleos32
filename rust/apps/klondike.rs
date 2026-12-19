// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/klondike.rs - Klondike solitaire (was apps/klondike.c)

use super::card::{self, Card, Pile};
use crate::base::key::code;
use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;
use core::ffi::CStr;
use core::ptr::null_mut;

const CARD_WIDTH: i32 = 38;
const CARD_HEIGHT: i32 = 44;

const COLUMN_CARDS_STEP: i32 = 11;
const COLUMN_CARDS_MAX: usize = 24;

const CARD_COUNT: usize = 52;
const FOUND_COUNT: usize = 4;
const COLUMN_COUNT: usize = 7;
const PILE_COUNT: usize = 2 + FOUND_COUNT + COLUMN_COUNT;

const PAD_X: i32 = 8;
const PAD_Y: i32 = 8;
const GAP_X: i32 = 4;
const GAP_Y: i32 = 8;
const HOLDS_Y: i32 = TITLE_BAR_HEIGHT + PAD_Y;
const COLUMNS_Y: i32 = HOLDS_Y + CARD_HEIGHT + GAP_Y;
const COLUMNS_H: i32 = 150;

const WIDTH: i32 = 2 * PAD_X + COLUMN_COUNT as i32 * CARD_WIDTH + (COLUMN_COUNT as i32 - 1) * GAP_X;
const HEIGHT: i32 = COLUMNS_Y + COLUMNS_H + PAD_Y;

// Pile kinds
const STOCK: i32 = 1;
const WASTE: i32 = 2;
const FOUND: i32 = 3;
const COLUMN: i32 = 4;

// Where they are in all_piles
const STOCK_IDX: usize = 0;
const WASTE_IDX: usize = 1;
const FOUNDS_IDX: usize = 2;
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

    stock_cards: [Card; CARD_COUNT],
    stock: Pile,
    waste_cards: [Card; CARD_COUNT],
    waste: Pile,
    found_cards: [[Card; 1]; FOUND_COUNT],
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
    static icon_klondike: Bitmap;
}

#[no_mangle]
pub static app_klondike: AppState<App> = app(c"Klondike", &raw const icon_klondike, init_app);

fn draw_pile(a: &mut State, p: *mut Pile) {
    unsafe { a.game.draw_pile(&mut *p) };
}

fn draw_all_piles(a: &mut State) {
    for i in 0..PILE_COUNT {
        draw_pile(a, a.all_piles[i]);
    }
}

fn remaining_cards(a: &State) -> i32 {
    a.stock.count + a.waste.count + a.columns.iter().map(|c| c.count).sum::<i32>()
}

fn deal_cards(a: &mut State) {
    let mut deck = [0; CARD_COUNT];

    card::deck_init(&mut deck);
    card::deck_shuffle(&mut deck);

    a.stock.count = 0;
    a.waste.count = 0;
    a.founds.iter_mut().for_each(|f| f.count = 0);

    let mut k = 0;

    for i in 0..COLUMN_COUNT {
        a.columns[i].count = 0;

        for _ in 0..=i {
            a.columns[i].push(deck[k]);
            k += 1;
        }

        a.columns[i].face_up_from = i as i32;
    }

    while k < CARD_COUNT {
        a.stock.push(deck[k]);
        k += 1;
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

fn set_auto_move(a: &mut State, src: *mut Pile, dst: *mut Pile) {
    a.game.cur_move.src = src;
    a.game.cur_move.dst = dst;
    a.game.cur_move.count = 1;
    a.phase = Phase::AutoPending;
    a.ticks_waited = 0;
}

fn check_auto_move(a: &mut State) {
    let c = a.waste.top();

    if c != card::EMPTY && card::should_auto_promote(&a.founds, c) {
        let (src, dst) = (&mut a.waste as *mut Pile, &mut a.founds[card::suit(c) as usize] as *mut Pile);
        set_auto_move(a, src, dst);
        return;
    }

    for i in 0..COLUMN_COUNT {
        let c = a.columns[i].top();

        if c != card::EMPTY && card::should_auto_promote(&a.founds, c) {
            let (src, dst) = (&mut a.columns[i] as *mut Pile, &mut a.founds[card::suit(c) as usize] as *mut Pile);
            set_auto_move(a, src, dst);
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

fn can_move_to_column(col: &Pile, bottom: Card) -> bool {
    if col.count == 0 {
        return card::rank(bottom) == 12;
    }

    let top = col.top();
    card::rank(top) == card::rank(bottom) + 1 && card::is_red(top) != card::is_red(bottom)
}

fn can_move_to_found(found: &Pile, c: Card) -> bool {
    if card::suit(c) as i32 != found.index {
        return false;
    }

    if found.count == 0 {
        return card::rank(c) == 0;
    }

    card::rank(found.top()) + 1 == card::rank(c)
}

fn request_move(a: &mut State) {
    let (src, dst) = unsafe { (&*a.game.cur_move.src, &*a.game.cur_move.dst) };
    let n = a.game.cur_move.count;

    let valid = match dst.kind {
        COLUMN => {
            !(src.kind == COLUMN && n > card::sequence_len(src, src.face_up_from)) && can_move_to_column(dst, src.card(src.count - n))
        }
        FOUND => n == 1 && can_move_to_found(dst, src.top()),
        _ => false,
    };

    if valid {
        exec_move(a);
    } else {
        show_error(a, c"Invalid move");
    }
}

fn draw_card_from_stock(a: &mut State) {
    if a.stock.count > 0 {
        let c = a.stock.pop();
        a.waste.push(c);
    } else {
        while a.waste.count > 0 {
            let c = a.waste.pop();
            a.stock.push(c);
        }
    }

    let (stock, waste) = (&mut a.stock as *mut Pile, &mut a.waste as *mut Pile);
    draw_pile(a, stock);
    draw_pile(a, waste);
    update_status(a);
    check_auto_move(a);
}

fn restart_game(a: &mut State) {
    deal_cards(a);
    draw_all_piles(a);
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

    if p.kind == STOCK {
        cancel_move(a);
        draw_card_from_stock(a);
    } else if a.game.cur_move.src.is_null() {
        if p.kind == FOUND || p.count == 0 {
            return;
        }

        let idx = p.card_index_at(pos.y - (*widget).rect.y);

        if p.kind == COLUMN && idx < p.face_up_from {
            return;
        }

        start_move(a, pile, p.count - idx);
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

    if a.phase != Phase::Playing {
        return;
    }

    let pile = a.all_piles[(*widget).tag1 as usize];
    let p = &*pile;

    if (p.kind != WASTE && p.kind != COLUMN) || p.count == 0 {
        return;
    }

    cancel_move(a);
    start_move(a, pile, 1);

    a.game.cur_move.dst = &mut a.founds[card::suit(p.top()) as usize];
    request_move(a);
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
    } else if a.ticks_waited >= AUTO_MOVE_EXECUTE_TICKS {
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
    draw_all_piles(a);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_klondike);
}

fn init_pile(a: &mut State, idx: usize, kind: i32, index: i32, capacity: usize, cards: *mut Card, rect: Rect) {
    let p = unsafe { &mut *a.all_piles[idx] };

    p.kind = kind;
    p.index = index;
    p.capacity = capacity as i32;
    p.cards = cards;
    p.widget = &mut a.pile_widgets[idx];
    a.pile_widgets[idx].rect = rect;
}

fn init_game(a: &mut State) {
    let step_x = CARD_WIDTH + GAP_X;
    let x = |i: usize| PAD_X + i as i32 * step_x;

    a.game.surface = a.win.sf();
    a.game.card_width = CARD_WIDTH;
    a.game.card_height = CARD_HEIGHT;
    a.game.card_step = COLUMN_CARDS_STEP;

    a.all_piles[STOCK_IDX] = &mut a.stock;
    a.all_piles[WASTE_IDX] = &mut a.waste;

    for i in 0..FOUND_COUNT {
        a.all_piles[FOUNDS_IDX + i] = &mut a.founds[i];
    }

    for i in 0..COLUMN_COUNT {
        a.all_piles[COLUMNS_IDX + i] = &mut a.columns[i];
    }

    let card_rect = |i| Rect::new(x(i), HOLDS_Y, CARD_WIDTH, CARD_HEIGHT);

    let cards = a.stock_cards.as_mut_ptr();
    init_pile(a, STOCK_IDX, STOCK, 0, CARD_COUNT, cards, card_rect(0));
    a.stock.face_up_from = card::ALL_FACE_DOWN;

    let cards = a.waste_cards.as_mut_ptr();
    init_pile(a, WASTE_IDX, WASTE, 0, CARD_COUNT, cards, card_rect(1));

    for i in 0..FOUND_COUNT {
        let cards = a.found_cards[i].as_mut_ptr();
        init_pile(a, FOUNDS_IDX + i, FOUND, i as i32, 1, cards, card_rect(i + 3));
        a.founds[i].replace_on_push = 1;
    }

    for i in 0..COLUMN_COUNT {
        let cards = a.column_cards[i].as_mut_ptr();
        init_pile(a, COLUMNS_IDX + i, COLUMN, i as i32, COLUMN_CARDS_MAX, cards, Rect::new(x(i), COLUMNS_Y, CARD_WIDTH, COLUMNS_H));
        a.columns[i].is_cascade = 1;
    }

    for i in 0..PILE_COUNT {
        let w = &mut a.pile_widgets[i];

        w.draw = Some(pile_draw);
        w.on_pointer_up = Some(on_pile_up);
        w.on_pointer_alt = Some(on_pile_alt);
        w.tag1 = i as i32;

        a.win.add(w);
    }
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Klondike app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Klondike");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    init_game(a);
    restart_game(a);

    app_klondike.get().main_window = a.win.win();

    E_OK
}
