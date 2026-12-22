// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/mod.rs - The basic library of GentleOS/32 (was lib/ in C)
//
// Every function here keeps the name and the C ABI of the C version it
// replaces, so the C code that is left keeps calling it the same way.
// The prototypes for C are in include/lib.h.

pub mod errors;
pub mod fat;
pub mod file;
pub mod heap;
pub mod install;
pub mod key;
pub mod printf;
pub mod rand;
pub mod sleep;
pub mod song;
pub mod string;
pub mod time;

/// A pointer to a C string, in a table that C reads
#[repr(transparent)]
pub struct CStr(pub *const u8);

unsafe impl Sync for CStr {}

/// A C string literal, as a pointer to its first byte
#[macro_export]
macro_rules! cstr {
    ($s:expr) => {
        $crate::base::CStr(concat!($s, "\0").as_ptr())
    };
}

/// Like ASSERT in C: stop the OS with a message when the condition fails
#[macro_export]
macro_rules! kassert {
    ($e:expr) => {
        $crate::os::assert($e, concat!(file!(), "\0"), line!())
    };
}

/// Length of a C string
pub unsafe fn c_strlen(s: *const u8) -> usize {
    string::strlen(s)
}
