// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: lib.rs - The Rust part of GentleOS/32
//
// Built with #![no_std], so only Rust's core library is used, and linked
// with the start-up code in assembly (kernel/core.s) into the kernel. The
// boot loader (boot/) stays in C and assembly.

#![no_std]

use core::panic::PanicInfo;

pub mod apps;
pub mod base;
pub mod gui;
pub mod kernel;

/// Bitmaps, fonts and built-in files, made by tools/mkdata.py
#[path = "../build/data.rs"]
#[allow(non_upper_case_globals)]
pub mod data;

pub mod os;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    kernel::debug::panic(info)
}
