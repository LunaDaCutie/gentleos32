// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/rand.rs - Random number generator (was lib/rand.c)

use crate::os::AppState;

static SEED: AppState<u32> = AppState::new(1);

#[no_mangle]
pub extern "C" fn rand_add_entropy(seed: u32) {
    let s = SEED.get();

    *s ^= seed;

    if *s == 0 {
        *s = 1;
    }
}

/// Xorshift, see https://en.wikipedia.org/wiki/Xorshift
#[no_mangle]
pub extern "C" fn rand() -> u32 {
    let s = SEED.get();
    let mut x = *s;

    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *s = x;

    x
}
