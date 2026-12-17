/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: rust.h - Functions written in Rust, see rust/lib.rs
 */

#ifndef _RUST_H_
#define _RUST_H_

#include <lib.h>

#define RUST_LIFE_W 64
#define RUST_LIFE_H 40

extern void rust_life_random(uint8_t *cells, uint32_t seed);
extern uint32_t rust_life_step(const uint8_t *cells, uint8_t *next);
extern const char *rust_hello(void);

extern void rust_calc_reset(void);
extern void rust_calc_press(uint8_t key);
extern size_t rust_calc_display(char *buf, size_t size);

extern void rust_2048_restart(void);
extern int rust_2048_move(int dc, int dr);
extern void rust_2048_clear_flash(void);
extern uint8_t rust_2048_cell(int col, int row);
extern int rust_2048_flashed(int col, int row);
extern uint32_t rust_2048_score(void);
extern uint32_t rust_2048_best(void);
extern int rust_2048_state(void);

extern void rust_snake_restart(void);
extern int rust_snake_step(void);
extern void rust_snake_turn(int dir);
extern uint8_t rust_snake_cell(int x, int y);
extern int rust_snake_score(void);
extern int rust_snake_best(void);

extern void rust_tetris_restart(void);
extern void rust_tetris_tick(void);
extern int rust_tetris_move(int dy, int dx, int dr);
extern void rust_tetris_drop(void);
extern int rust_tetris_cell(int row, int col);
extern uint32_t rust_tetris_score(void);
extern uint32_t rust_tetris_best(void);
extern int rust_tetris_over(void);

extern void rust_mines_restart(void);
extern void rust_mines_reveal(int col, int row);
extern void rust_mines_toggle_flag(int col, int row);
extern uint8_t rust_mines_view(int col, int row);
extern int rust_mines_state(void);
extern uint32_t rust_mines_remaining(void);

extern void rust_pairs_restart(void);
extern int rust_pairs_pick(int idx);
extern void rust_pairs_hide_mismatch(void);
extern uint8_t rust_pairs_icon(int idx);
extern int rust_pairs_tries(void);
extern int rust_pairs_won(void);

extern void rust_blackjack_restart(void);
extern void rust_blackjack_hit(void);
extern void rust_blackjack_stand(void);
extern int rust_blackjack_over(void);
extern int rust_blackjack_count(int who);
extern uint8_t rust_blackjack_card(int who, int i);
extern int rust_blackjack_score(int who);
extern const char *rust_blackjack_message(void);
extern int rust_blackjack_wins(void);
extern int rust_blackjack_losses(void);

extern void rust_notepad_reset(void);
extern int rust_notepad_insert(uint8_t ch);
extern void rust_notepad_backspace(void);
extern void rust_notepad_delete(void);
extern void rust_notepad_move(int how);
extern void rust_notepad_move_rows(int delta);
extern const uint8_t *rust_notepad_text(void);
extern int rust_notepad_len(void);
extern int rust_notepad_cursor(void);
extern int rust_notepad_rows(void);
extern int rust_notepad_row_of(int pos);
extern int rust_notepad_row_start(int row);
extern int rust_notepad_row_end(int row);

extern void rust_pong_reset(void);
extern int rust_pong_step(int key_up, int key_down);
extern int rust_pong_pos(int what);
extern int rust_pong_score(int who);

#endif
