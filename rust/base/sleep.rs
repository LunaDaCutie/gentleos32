// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/sleep.rs - Functions for suspending execution (was lib/sleep.c)

use crate::os;

#[no_mangle]
pub extern "C" fn sleep(msecs: u32) {
    let start = os::timer_msecs();

    while os::timer_msecs().wrapping_sub(start) < msecs {
        os::hlt();
    }
}

#[no_mangle]
pub extern "C" fn halt() -> ! {
    loop {
        os::cli();
        os::hlt();
    }
}
