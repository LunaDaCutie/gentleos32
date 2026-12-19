// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: lib.rs - The Rust part of GentleOS/32
//
// Built with #![no_std], so only Rust's core library is used, and linked
// into the kernel as a static library. C calls the functions marked
// extern "C" through include/lib.h and include/kernel.h, and finds the apps
// by their app_<name> statics.

#![no_std]

use core::panic::PanicInfo;

pub mod apps;
pub mod base;
pub mod gui;
pub mod kernel;

pub mod os;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    kernel::debug::panic(info)
}
