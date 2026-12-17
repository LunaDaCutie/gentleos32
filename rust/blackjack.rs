// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: blackjack.rs - The rules of Blackjack (apps/blackjack.c draws it)
//
// Cards are numbered like in feat/card.c: rank is card % 13, with 0 the ace.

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

#[no_mangle]
pub extern "C" fn rust_blackjack_restart() {
    GAME.get().restart();
}

#[no_mangle]
pub extern "C" fn rust_blackjack_hit() {
    GAME.get().hit();
}

#[no_mangle]
pub extern "C" fn rust_blackjack_stand() {
    GAME.get().stand();
}

/// 1 once the round is over
#[no_mangle]
pub extern "C" fn rust_blackjack_over() -> i32 {
    GAME.get().over as i32
}

/// The number of cards in a hand, who is 0 for the player, 1 for the dealer
#[no_mangle]
pub extern "C" fn rust_blackjack_count(who: i32) -> i32 {
    GAME.get().hand(who).count as i32
}

#[no_mangle]
pub extern "C" fn rust_blackjack_card(who: i32, i: i32) -> u8 {
    GAME.get().hand(who).cards[i as usize % HAND_MAX]
}

#[no_mangle]
pub extern "C" fn rust_blackjack_score(who: i32) -> i32 {
    GAME.get().hand(who).score()
}

/// How the round ended, as a C string
#[no_mangle]
pub extern "C" fn rust_blackjack_message() -> *const u8 {
    GAME.get().message.as_ptr()
}

#[no_mangle]
pub extern "C" fn rust_blackjack_wins() -> i32 {
    GAME.get().wins
}

#[no_mangle]
pub extern "C" fn rust_blackjack_losses() -> i32 {
    GAME.get().losses
}
