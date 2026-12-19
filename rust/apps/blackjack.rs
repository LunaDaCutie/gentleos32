// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/blackjack.rs - Blackjack card game (was apps/blackjack.c)
//
// Cards are numbered like in apps/card.rs: rank is card % 13, with 0 the ace.

use crate::os::{rand_below, AppState};

const DECK: usize = 52;
const HAND_MAX: usize = 11; // 4 aces, 4 twos and 3 threes make 21

const PLAYER: i32 = 0;

#[derive(Clone, Copy)]
struct Hand {
    cards: [u8; HAND_MAX],
    count: usize,
}

const EMPTY_HAND: Hand = Hand { cards: [0; HAND_MAX], count: 0 };

impl Hand {
    fn score(&self) -> i32 {
        let mut score = 0;
        let mut aces = 0;

        for &card in &self.cards[..self.count] {
            score += match card % 13 {
                0 => {
                    aces += 1;
                    11
                }
                rank if rank >= 10 => 10,
                rank => rank as i32 + 1,
            };
        }

        // Aces count 1 instead of 11 when the hand would bust
        while score > 21 && aces > 0 {
            score -= 10;
            aces -= 1;
        }

        score
    }

    fn is_blackjack(&self) -> bool {
        self.count == 2 && self.score() == 21
    }
}

struct Game {
    deck: [u8; DECK],
    deck_pos: usize,
    player: Hand,
    dealer: Hand,
    over: bool,
    message: &'static [u8],
    wins: i32,
    losses: i32,
}

static GAME: AppState<Game> = AppState::new(Game {
    deck: [0; DECK],
    deck_pos: 0,
    player: EMPTY_HAND,
    dealer: EMPTY_HAND,
    over: true,
    message: b"\0",
    wins: 0,
    losses: 0,
});

impl Game {
    fn deal(&mut self, to_player: bool) {
        let card = self.deck[self.deck_pos % DECK];
        self.deck_pos += 1;

        let hand = if to_player { &mut self.player } else { &mut self.dealer };

        if hand.count < HAND_MAX {
            hand.cards[hand.count] = card;
            hand.count += 1;
        }
    }

    fn end(&mut self, message: &'static [u8]) {
        self.over = true;
        self.message = message;
    }

    fn restart(&mut self) {
        for (i, card) in self.deck.iter_mut().enumerate() {
            *card = i as u8;
        }

        for i in (1..DECK).rev() {
            let j = rand_below(i as u32 + 1) as usize;
            self.deck.swap(i, j);
        }

        self.deck_pos = 0;
        self.player = EMPTY_HAND;
        self.dealer = EMPTY_HAND;
        self.over = false;

        self.deal(true);
        self.deal(false);
        self.deal(true);
        self.deal(false);

        match (self.player.is_blackjack(), self.dealer.is_blackjack()) {
            (true, true) => self.end(b"Both Blackjack! Push\0"),
            (true, false) => {
                self.wins += 1;
                self.end(b"Blackjack! You win!\0");
            }
            (false, true) => {
                self.losses += 1;
                self.end(b"Dealer Blackjack!\0");
            }
            _ => {}
        }
    }

    fn stand(&mut self) {
        if self.over {
            return;
        }

        // The dealer draws to 17
        while self.dealer.score() < 17 && self.dealer.count < HAND_MAX {
            self.deal(false);
        }

        let (player, dealer) = (self.player.score(), self.dealer.score());

        if dealer > 21 {
            self.wins += 1;
            self.end(b"Dealer busts! You win!\0");
        } else if player > dealer {
            self.wins += 1;
            self.end(b"You win!\0");
        } else if dealer > player {
            self.losses += 1;
            self.end(b"Dealer wins\0");
        } else {
            self.end(b"Push!\0");
        }
    }

    fn hit(&mut self) {
        if self.over || self.player.count >= HAND_MAX {
            return;
        }

        self.deal(true);

        let score = self.player.score();

        if score > 21 {
            self.losses += 1;
            self.end(b"Bust! You lose\0");
        } else if score == 21 {
            self.stand();
        }
    }

    fn hand(&self, who: i32) -> &Hand {
        if who == PLAYER {
            &self.player
        } else {
            &self.dealer
        }
    }
}

pub extern "C" fn rust_blackjack_restart() {
    GAME.get().restart();
}

pub extern "C" fn rust_blackjack_hit() {
    GAME.get().hit();
}

pub extern "C" fn rust_blackjack_stand() {
    GAME.get().stand();
}

/// 1 once the round is over
pub extern "C" fn rust_blackjack_over() -> i32 {
    GAME.get().over as i32
}

/// The number of cards in a hand, who is 0 for the player, 1 for the dealer
pub extern "C" fn rust_blackjack_count(who: i32) -> i32 {
    GAME.get().hand(who).count as i32
}

pub extern "C" fn rust_blackjack_card(who: i32, i: i32) -> u8 {
    GAME.get().hand(who).cards[i as usize % HAND_MAX]
}

pub extern "C" fn rust_blackjack_score(who: i32) -> i32 {
    GAME.get().hand(who).score()
}

/// How the round ended, as a C string
pub extern "C" fn rust_blackjack_message() -> *const u8 {
    GAME.get().message.as_ptr()
}

pub extern "C" fn rust_blackjack_wins() -> i32 {
    GAME.get().wins
}

pub extern "C" fn rust_blackjack_losses() -> i32 {
    GAME.get().losses
}

// The window

use super::card;
use crate::gui::*;
use crate::kernel::event::Event;

const SPACING: i32 = 10;

const CARD_WIDTH: i32 = 30;
const CARD_HEIGHT: i32 = 45;
const CARD_SPACING: i32 = 4;
const CARDS_X: i32 = SPACING;
const CARDS_MAX: i32 = 6;
const CARDS_WIDTH: i32 = CARDS_MAX * CARD_WIDTH + (CARDS_MAX - 1) * CARD_SPACING;
const CARDS_DEALER_Y: i32 = TITLE_BAR_HEIGHT + SPACING;
const DIVIDER_Y: i32 = CARDS_DEALER_Y + CARD_HEIGHT + SPACING;
const CARDS_PLAYER_Y: i32 = DIVIDER_Y + 1 + SPACING;

const WIDTH: i32 = CARDS_X + CARDS_WIDTH + SPACING;

const BUTTON_WIDTH: i32 = 60;
const BUTTON_HEIGHT: i32 = 28;
const BUTTON_SPACING: i32 = SPACING * 2;
const BUTTONS_Y: i32 = CARDS_PLAYER_Y + CARD_HEIGHT + SPACING;
const BUTTON_HIT_X: i32 = (WIDTH - (2 * BUTTON_WIDTH + BUTTON_SPACING)) / 2;
const BUTTON_STAND_X: i32 = BUTTON_HIT_X + BUTTON_WIDTH + BUTTON_SPACING;
const BUTTON_DEAL_X: i32 = (WIDTH - BUTTON_WIDTH) / 2;

const HEIGHT: i32 = BUTTONS_Y + BUTTON_HEIGHT + SPACING;

const DEALER: i32 = 1;

struct Ui {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 5>,
    hit_button: Widget,
    stand_button: Widget,
    deal_button: Widget,
    game: card::Game,
}

static UI: AppSlot<Ui> = AppSlot::new();

extern "C" {
    static icon_blackjack: Bitmap;
}

#[no_mangle]
pub static app_blackjack: AppState<App> = app(c"Blackjack", &raw const icon_blackjack, init_app);

fn over() -> bool {
    rust_blackjack_over() != 0
}

fn draw_hand(a: &mut Ui, who: i32) {
    let count = rust_blackjack_count(who);
    let y = if who == PLAYER { CARDS_PLAYER_Y } else { CARDS_DEALER_Y };
    let all_face_up = who == PLAYER || over();
    let r = Rect::new(CARDS_X, y, CARDS_WIDTH, CARD_HEIGHT);
    let mut step = CARD_WIDTH + CARD_SPACING;

    a.win.rect(r, theme().widget_bg);

    if count > 1 {
        step = step.min((CARDS_WIDTH - CARD_WIDTH) / (count - 1));
    }

    for i in 0..count {
        let x = CARDS_X + i * step;

        // The dealer's second card stays hidden until the end
        if all_face_up || i == 0 {
            a.game.draw_card(x, y, rust_blackjack_card(who, i), false);
        } else {
            a.game.draw_back(x, y);
        }
    }

    a.win.render(r);
}

fn draw_buttons(a: &mut Ui) {
    unsafe {
        gui_widget_draw(&mut a.hit_button);
        gui_widget_draw(&mut a.stand_button);
        gui_widget_draw(&mut a.deal_button);
    }
}

fn update_buttons(a: &mut Ui) {
    let over = over() as i32;
    let r = Rect::new(1, BUTTONS_Y, WIDTH - 2, BUTTON_HEIGHT);

    a.hit_button.hidden = over;
    a.stand_button.hidden = over;
    a.deal_button.hidden = 1 - over;

    a.win.rect(r, theme().widget_bg);
    draw_buttons(a);
    a.win.render(r);
}

fn update_status() {
    unsafe {
        if !over() {
            gui_status_set(
                c"Dealer: ?  You:%2d  \xb3  W:%d  L:%d".as_ptr(),
                rust_blackjack_score(PLAYER),
                rust_blackjack_wins(),
                rust_blackjack_losses(),
            );
        } else {
            gui_status_set(
                c"Dealer:%2d  You:%2d  \xb3  %s  \xb3  W:%d  L:%d".as_ptr(),
                rust_blackjack_score(DEALER),
                rust_blackjack_score(PLAYER),
                rust_blackjack_message(),
                rust_blackjack_wins(),
                rust_blackjack_losses(),
            );
        }
    }
}

/// Show everything after a move
fn update_all(a: &mut Ui) {
    draw_hand(a, PLAYER);
    draw_hand(a, DEALER);
    update_buttons(a);
    update_status();
}

unsafe extern "C" fn on_hit_button(widget: *mut Widget, event: Event, pos: Point) {
    gui_button_on_pointer_up(widget, event, pos);

    if !over() {
        rust_blackjack_hit();
        update_all(UI.get());
    }
}

unsafe extern "C" fn on_stand_button(widget: *mut Widget, event: Event, pos: Point) {
    gui_button_on_pointer_up(widget, event, pos);

    if !over() {
        rust_blackjack_stand();
        update_all(UI.get());
    }
}

unsafe extern "C" fn on_deal_button(widget: *mut Widget, event: Event, pos: Point) {
    gui_button_on_pointer_up(widget, event, pos);

    if over() {
        rust_blackjack_restart();
        update_all(UI.get());
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = UI.get();

    a.win.draw_frame(theme().widget_bg);
    a.win.h_seg(1, DIVIDER_Y, WIDTH - 2, theme().border);

    draw_hand(a, PLAYER);
    draw_hand(a, DEALER);
    draw_buttons(a);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        update_status();
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    UI.close(window, &app_blackjack);
}

fn button(b: &mut Widget, x: i32, label: &'static core::ffi::CStr, on_up: unsafe extern "C" fn(*mut Widget, Event, Point)) {
    unsafe { gui_button_init(b) };
    b.rect = Rect::new(x, BUTTONS_Y, BUTTON_WIDTH, BUTTON_HEIGHT);
    b.label = label.as_ptr();
    b.on_pointer_up = Some(on_up);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = UI.open(c"Blackjack app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Blackjack");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_close = Some(close_window);

    a.game.surface = a.win.sf();
    a.game.card_width = CARD_WIDTH;
    a.game.card_height = CARD_HEIGHT;

    button(&mut a.hit_button, BUTTON_HIT_X, c"Hit", on_hit_button);
    button(&mut a.stand_button, BUTTON_STAND_X, c"Stand", on_stand_button);
    button(&mut a.deal_button, BUTTON_DEAL_X, c"Deal", on_deal_button);
    a.deal_button.hidden = 1;

    a.win.add(&mut a.hit_button);
    a.win.add(&mut a.stand_button);
    a.win.add(&mut a.deal_button);

    rust_blackjack_restart();
    update_all(a);

    app_blackjack.get().main_window = a.win.win();

    E_OK
}
