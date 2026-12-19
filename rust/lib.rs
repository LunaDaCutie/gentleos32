// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: lib.rs - The Rust part of GentleOS/32
//
// Built with #![no_std], so only Rust's core library is used, and linked
// into the kernel as a static library. C calls the functions marked
// extern "C": base/ and kernel/ through include/lib.h and include/kernel.h,
// the app rules through include/rust.h.

#![no_std]

use core::panic::PanicInfo;

pub mod base;
pub mod kernel;

mod blackjack;
mod calc;
mod game2048;
mod mines;
mod notepad;
pub mod os;
mod pairs;
mod pong;
mod snake;
mod tetris;

// The Life app, Conway's Game of Life on a grid that wraps around the edges.
// Every cell is one byte, 1 for alive and 0 for dead.

pub const LIFE_W: usize = 64;
pub const LIFE_H: usize = 40;

static mut SEED: u32 = 1;

fn next_random() -> u32 {
    // Xorshift, good enough to fill a grid
    unsafe {
        let mut x = SEED;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        SEED = x;
        x
    }
}

fn grid<'a>(cells: *mut u8) -> &'a mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(cells, LIFE_W * LIFE_H) }
}

/// Fill the grid at random, about one cell in four alive
#[no_mangle]
pub extern "C" fn rust_life_random(cells: *mut u8, seed: u32) {
    unsafe {
        SEED = seed | 1;
    }

    for cell in grid(cells).iter_mut() {
        *cell = (next_random() % 4 == 0) as u8;
    }
}

/// Compute the next generation into next, return how many cells are alive
#[no_mangle]
pub extern "C" fn rust_life_step(cells: *const u8, next: *mut u8) -> u32 {
    let cur = unsafe { core::slice::from_raw_parts(cells, LIFE_W * LIFE_H) };
    let out = grid(next);
    let mut alive = 0;

    for y in 0..LIFE_H {
        for x in 0..LIFE_W {
            let mut n = 0;

            for dy in [LIFE_H - 1, 0, 1] {
                for dx in [LIFE_W - 1, 0, 1] {
                    if dx == 0 && dy == 0 {
                        continue;
                    }

                    let nx = (x + dx) % LIFE_W;
                    let ny = (y + dy) % LIFE_H;
                    n += cur[ny * LIFE_W + nx];
                }
            }

            let live = matches!((cur[y * LIFE_W + x], n), (1, 2) | (_, 3));
            out[y * LIFE_W + x] = live as u8;
            alive += live as u32;
        }
    }

    alive
}

/// A greeting, as a C string
#[no_mangle]
pub extern "C" fn rust_hello() -> *const u8 {
    b"Hello from Rust!\0".as_ptr()
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    kernel::debug::panic(info)
}
