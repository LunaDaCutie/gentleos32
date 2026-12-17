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

#endif
