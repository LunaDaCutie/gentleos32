// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: os.rs - Shared helpers, and glue to the parts of the OS that are
// still in C

use crate::base::file::FileSt;
use crate::base::time::Time;

/// system_info_st in C, what the kernel found out at boot
#[repr(C)]
pub struct SystemInfo {
    pub mem_fields_valid: i32,
    pub mem_lower: u32,
    pub mem_upper: u32,

    pub initrd_start: u32,
    pub initrd_size: u32,
    /// The system image loaded by the boot loader to be installed, if any
    pub install_start: u32,
    pub install_size: u32,

    pub initrd_files_count: usize,
    pub initrd_files: *mut FileSt,

    pub fb_fields_valid: i32,
    pub fb_addr: *mut u8,
    pub fb_pitch: i32,
    pub fb_width: i32,
    pub fb_height: i32,
    pub fb_bpp: i32,
    pub fb_planar: i32,
    /// Position and size of red, green and blue, with more than 256 colors
    pub fb_rgb: [u8; 6],

    pub uart_mode: i32,
    pub debug_keyboard: i32,
}

impl SystemInfo {
    pub const EMPTY: SystemInfo = SystemInfo {
        mem_fields_valid: 0,
        mem_lower: 0,
        mem_upper: 0,
        initrd_start: 0,
        initrd_size: 0,
        install_start: 0,
        install_size: 0,
        initrd_files_count: 0,
        initrd_files: core::ptr::null_mut(),
        fb_fields_valid: 0,
        fb_addr: core::ptr::null_mut(),
        fb_pitch: 0,
        fb_width: 0,
        fb_height: 0,
        fb_bpp: 0,
        fb_planar: 0,
        fb_rgb: [0; 6],
        uart_mode: 0,
        debug_keyboard: 0,
    };
}

pub fn system_info() -> &'static mut SystemInfo {
    crate::kernel::main::krn_system_info.get()
}

pub fn timer_msecs() -> u32 {
    crate::kernel::timer::krn_timer_get_msecs()
}

pub unsafe fn rtc_set_time(t: *mut Time) {
    crate::kernel::rtc::krn_rtc_set_time(t)
}

pub use crate::kernel::cpu::{cli, hlt};

/// Stop the OS with a message if the condition is false, see kassert!
pub fn assert(cond: bool, file: &str, line: u32) {
    if !cond {
        unsafe { crate::kernel::debug::krn_debug_assert(0, file.as_ptr(), line) }
    }
}

/// A random number from the OS
pub fn rand() -> u32 {
    crate::base::rand::rand()
}

/// A random number from 0 to n - 1
pub fn rand_below(n: u32) -> u32 {
    if n == 0 {
        0
    } else {
        rand() % n
    }
}

/// Global state of an app or a driver. There is one CPU and apps run one at
/// a time, so a plain static is fine, this only hides the unsafe part. State
/// shared with an interrupt handler is changed under kernel::cpu::Lock.
/// It has the same layout as T, so C can use it as a global variable too.
#[repr(transparent)]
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

    /// For values that an interrupt changes: read without caching
    pub fn read(&self) -> T
    where
        T: Copy,
    {
        unsafe { core::ptr::read_volatile(self.0.get()) }
    }

    pub fn write(&self, value: T) {
        unsafe { core::ptr::write_volatile(self.0.get(), value) }
    }
}
