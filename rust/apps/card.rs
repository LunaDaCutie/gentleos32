// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/card.rs - Shared code for the card games (was feat/card.c)
//
// A card is a number from 0 to 51: its rank is card % 13, with 0 the ace,
// and its suit card / 13, hearts, diamonds, clubs and spades.

use crate::gui::*;
use crate::kassert;
use crate::os::rand_below;
use core::ffi::CStr;
use core::ptr::null_mut;

pub type Card = u8;

pub const RANKS: u8 = 13;
pub const DECK_SIZE: usize = 52;

pub const EMPTY: Card = 0xff;
pub const ALL_FACE_DOWN: i32 = 0xff;

const RANK_STR: [&CStr; 13] = [c"A", c"2", c"3", c"4", c"5", c"6", c"7", c"8", c"9", c"10", c"J", c"Q", c"K"];
const SUIT_STR: [&CStr; 4] = [c"\x03", c"\x04", c"\x05", c"\x06"];

pub fn rank(c: Card) -> u8 {
    c % RANKS
}

pub fn suit(c: Card) -> u8 {
    (c / RANKS) % 4
}

/// Hearts and diamonds
pub fn is_red(c: Card) -> bool {
    suit(c) <= 1
}

/// A pile of cards on the table, drawn by its widget
#[repr(C)]
pub struct Pile {
    pub kind: i32,
    pub index: i32,
    pub count: i32,
    pub capacity: i32,
    pub face_up_from: i32,
    pub is_cascade: i32,
    pub replace_on_push: i32,
    pub step: i32,
    pub cards: *mut Card,
    pub widget: *mut Widget,
}

/// Cards being moved from one pile to another
#[repr(C)]
pub struct Move {
    pub src: *mut Pile,
    pub dst: *mut Pile,
    pub count: i32,
}

#[repr(C)]
pub struct Game {
    pub surface: *mut Surface,
    pub card_width: i32,
    pub card_height: i32,
    pub card_step: i32,
    pub cur_move: Move,
}

pub fn deck_init(deck: &mut [Card]) {
    for (i, c) in deck.iter_mut().enumerate() {
        *c = i as Card;
    }
}

pub fn deck_shuffle(deck: &mut [Card]) {
    for i in (1..deck.len()).rev() {
        deck.swap(i, rand_below(i as u32 + 1) as usize);
    }
}

/// How many cards from the top of a pile go down in rank with their
/// colors changing, looking no lower than the card at `lowest`
pub fn sequence_len(p: &Pile, lowest: i32) -> i32 {
    if p.count == 0 {
        return 0;
    }

    let mut i = p.count - 1;

    while i > lowest {
        let (curr, prev) = (p.card(i), p.card(i - 1));

        if rank(prev) != rank(curr) + 1 || is_red(prev) == is_red(curr) {
            break;
        }

        i -= 1;
    }

    p.count - i
}

/// Whether a card can go to its foundation by itself: it fits there, and
/// no card of the other color could still need it. The foundations are
/// one per suit, in suit order.
pub fn should_auto_promote(founds: &[Pile], c: Card) -> bool {
    let r = rank(c);
    let found = &founds[suit(c) as usize];

    if found.count == 0 {
        if r != 0 {
            return false;
        }
    } else if r != rank(found.top()) + 1 {
        return false;
    }

    r <= 1
        || founds.iter().enumerate().all(|(i, f)| {
            is_red(i as u8 * RANKS) == is_red(c) || (f.count > 0 && rank(f.top()) + 1 >= r)
        })
}

/// Whether all foundations are full, up to the king
pub fn all_founds_full(founds: &[Pile]) -> bool {
    founds.iter().all(|f| f.count > 0 && rank(f.top()) == 12)
}

impl Pile {
    pub fn card(&self, i: i32) -> Card {
        unsafe { *self.cards.add(i as usize) }
    }

    pub fn set_card(&mut self, i: i32, c: Card) {
        unsafe { *self.cards.add(i as usize) = c };
    }

    pub fn top(&self) -> Card {
        if self.count > 0 {
            self.card(self.count - 1)
        } else {
            EMPTY
        }
    }

    pub fn rect(&self) -> Rect {
        unsafe { (*self.widget).rect }
    }

    pub fn update_step(&mut self, game: &Game) {
        if self.is_cascade == 0 || self.count <= 1 {
            self.step = game.card_step;
            return;
        }

        let avail = self.rect().height - game.card_height;
        self.step = (avail / (self.count - 1)).max(1).min(game.card_step);
    }

    /// The card under a point, ypos from the top of the pile
    pub fn card_index_at(&self, ypos: i32) -> i32 {
        if self.is_cascade == 0 || self.count <= 1 {
            return self.count - 1;
        }

        if ypos < 0 {
            return 0;
        }

        if ypos >= (self.count - 1) * self.step {
            return self.count - 1;
        }

        (ypos / self.step).min(self.count - 1)
    }

    pub fn pop(&mut self) -> Card {
        kassert!(self.count > 0);
        self.count -= 1;
        self.card(self.count)
    }

    pub fn push(&mut self, c: Card) {
        if self.replace_on_push != 0 {
            self.set_card(0, c);
            self.count = 1;
            return;
        }

        kassert!(self.count < self.capacity);
        self.set_card(self.count, c);
        self.count += 1;
    }

    pub fn uncover_top(&mut self) {
        if self.count > 0 && self.face_up_from > self.count - 1 {
            self.face_up_from = self.count - 1;
        }
    }

    pub fn top_y(&self) -> i32 {
        if self.is_cascade == 0 || self.count <= 1 {
            self.rect().y
        } else {
            self.rect().y + (self.count - 1) * self.step
        }
    }
}

impl Game {
    pub const fn new() -> Game {
        Game {
            surface: null_mut(),
            card_width: 0,
            card_height: 0,
            card_step: 0,
            cur_move: Move { src: null_mut(), dst: null_mut(), count: 0 },
        }
    }

    pub fn is_selected(&self, p: *const Pile) -> bool {
        self.cur_move.src as *const Pile == p
    }

    fn colors(c: Card, selected: bool) -> (u8, u8) {
        let t = theme();

        if selected {
            (t.card_sel_fg, t.card_sel_bg)
        } else {
            (if is_red(c) { t.card_red_fg } else { t.card_black_fg }, t.card_front_bg)
        }
    }

    fn text_at(&self, x: i32, y: i32, font: *mut Font, s: &CStr, fg: u8, bg: u8) {
        unsafe { gui_surface_draw_str_at(self.surface, x as u16, y as u16, font, s.as_ptr(), fg, bg) };
    }

    /// The sides and top of a card partly covered by the next one
    fn stub_frame(&self, x: i32, y: i32, height: i32) {
        let b = theme().border;

        unsafe {
            gui_surface_draw_h_seg(self.surface, x, y, self.card_width, b);
            gui_surface_draw_v_seg(self.surface, x, y, height, b);
            gui_surface_draw_v_seg(self.surface, x + self.card_width - 1, y, height, b);
        }
    }

    pub fn draw_card(&self, x: i32, y: i32, c: Card, selected: bool) {
        let t = theme();
        let r = Rect::new(x, y, self.card_width, self.card_height);

        unsafe {
            if c == EMPTY {
                gui_surface_draw_rect(self.surface, r, t.widget_bg);
                gui_surface_draw_border(self.surface, r, t.border);
                return;
            }

            let (fg, bg) = Self::colors(c, selected);
            let rank = RANK_STR[rank(c) as usize];

            gui_surface_draw_rect(self.surface, r, bg);
            gui_surface_draw_border(self.surface, r, t.border);

            self.text_at(x + 3, y + 2, font_8x8(), rank, fg, bg);
            gui_surface_draw_str_cc(self.surface, r, font_8x16(), SUIT_STR[suit(c) as usize].as_ptr(), fg, bg);

            let rx = x + self.card_width - rank.count_bytes() as i32 * 8 - 3;
            self.text_at(rx, y + self.card_height - 10, font_8x8(), rank, fg, bg);
        }
    }

    pub fn draw_stub(&self, x: i32, y: i32, height: i32, c: Card, selected: bool) {
        let (fg, bg) = Self::colors(c, selected);

        unsafe { gui_surface_draw_rect(self.surface, Rect::new(x, y, self.card_width, height), bg) };
        self.stub_frame(x, y, height);

        self.text_at(x + 3, y + 2, font_8x8(), RANK_STR[rank(c) as usize], fg, bg);
        self.text_at(x + self.card_width - 8 - 3, y + 2, font_8x8(), SUIT_STR[suit(c) as usize], fg, bg);
    }

    fn back_pattern(&self, r: Rect) {
        let t = theme();
        unsafe { gui_surface_draw_pattern_rel(self.surface, r, &raw const bitmap_pattern_card, t.card_back_bg_1, t.card_back_bg_2) };
    }

    pub fn draw_back(&self, x: i32, y: i32) {
        let r = Rect::new(x, y, self.card_width, self.card_height);

        self.back_pattern(r);
        unsafe { gui_surface_draw_border(self.surface, r, theme().border) };
    }

    pub fn draw_back_stub(&self, x: i32, y: i32, height: i32) {
        self.back_pattern(Rect::new(x, y, self.card_width, height));
        self.stub_frame(x, y, height);
    }

    pub fn draw_pile(&self, p: &mut Pile) {
        let rect = p.rect();
        let x = rect.x;
        let top_face_down = p.count > 0 && p.face_up_from > p.count - 1;
        let sel_count = if self.is_selected(p) { self.cur_move.count } else { 0 };
        let seq_start = p.count - sel_count;

        p.update_step(self);
        let top_y = p.top_y();

        unsafe { gui_surface_draw_rect(self.surface, rect, theme().widget_bg) };

        if p.is_cascade != 0 && p.count > 1 {
            for i in 0..p.count - 1 {
                let y = rect.y + i * p.step;

                if i < p.face_up_from {
                    self.draw_back_stub(x, y, p.step);
                } else {
                    self.draw_stub(x, y, p.step, p.card(i), i >= seq_start);
                }
            }
        }

        if top_face_down {
            self.draw_back(x, top_y);
        } else {
            self.draw_card(x, top_y, p.top(), sel_count > 0);
        }

        unsafe { gui_wm_render_window_region((*p.widget).window, rect) };
    }

    /// Move the selected cards to their pile and draw both piles
    pub fn exec_cur_move(&mut self) {
        let count = self.cur_move.count;
        let src = self.cur_move.src;
        let dst = self.cur_move.dst;

        self.cur_move.src = null_mut();

        kassert!(!src.is_null() && !dst.is_null());

        let (src, dst) = unsafe { (&mut *src, &mut *dst) };

        kassert!(count <= src.count);
        kassert!(dst.replace_on_push != 0 || dst.count + count <= dst.capacity);

        for i in 0..count {
            dst.push(src.card(src.count - count + i));
        }

        src.count -= count;

        if src.is_cascade != 0 {
            src.uncover_top();
        }

        self.draw_pile(src);
        self.draw_pile(dst);
    }
}

extern "C" {
    static bitmap_pattern_card: Bitmap;
}
