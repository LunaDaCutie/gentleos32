// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/errors.rs - Error messages (was lib/errors.c)

use crate::cstr;

static ERROR_MESSAGES: [super::CStr; 3] = [
    super::CStr(core::ptr::null()),
    cstr!("Not enough memory"),
    cstr!("Too many windows"),
];

#[no_mangle]
pub extern "C" fn error_message_for(code: i32) -> *const u8 {
    match ERROR_MESSAGES.get(code as usize) {
        Some(msg) if code >= 0 => msg.0,
        _ => core::ptr::null(),
    }
}
