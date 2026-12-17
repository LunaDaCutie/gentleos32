// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: os.rs - C functions of the OS that the Rust code uses

extern "C" {
    #[link_name = "rand"]
    fn c_rand() -> u32;
}

/// A random number from the OS (lib/rand.c)
pub fn rand() -> u32 {
    unsafe { c_rand() }
}

/// A random number from 0 to n - 1
pub fn rand_below(n: u32) -> u32 {
    if n == 0 {
        0
    } else {
        rand() % n
    }
}

/// Global state of an app. Apps run one at a time on one CPU, so a plain
/// static is fine, this only hides the unsafe part.
pub struct AppState<T>(core::cell::UnsafeCell<T>);

unsafe impl<T> Sync for AppState<T> {}

impl<T> AppState<T> {
    pub const fn new(value: T) -> Self {
        AppState(core::cell::UnsafeCell::new(value))
    }

    #[allow(clippy::mut_from_ref)]
    pub fn get(&self) -> &mut T {
        unsafe { &mut *self.0.get() }
    }
}
