// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/mod.rs - The kernel of GentleOS/32 (was kernel/ in C)
//
// Only the start-up code and the interrupt entry points stay in assembly,
// in kernel/core.s. Every function C still calls keeps its name and C ABI,
// the prototypes are in include/kernel.h.

pub mod ahci;
pub mod ata;
pub mod cpu;
pub mod debug;
pub mod event;
pub mod floppy;
pub mod initrd;
pub mod intr;
pub mod keyboard;
pub mod main;
pub mod mboot;
pub mod mem;
pub mod mouse;
pub mod pci;
pub mod pic;
pub mod ps2;
pub mod rtc;
pub mod sb16;
pub mod speaker;
pub mod system;
pub mod timer;
pub mod uart;
pub mod usb;
pub mod vga;
pub mod vmware;

/// Write to the debug log with a printf-style format, like
/// krn_debug_printf in C: krn_print!("Mem low: %u KB\n", n)
#[macro_export]
macro_rules! krn_print {
    ($fmt:expr $(, $arg:expr)* $(,)?) => {
        #[allow(unused_unsafe)]
        unsafe { $crate::kernel::debug::krn_debug_vprintf(concat!($fmt, "\0").as_ptr(), $crate::va_args!($($arg),*).as_ptr()) }
    };
}
