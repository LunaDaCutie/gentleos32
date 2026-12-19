// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/timer.rs - Driver for PIT 8254 (was kernel/timer.c)

use super::cpu::{inb, outb, Lock};
use super::event::{krn_event_ipush, Event};
use super::intr::IsrStack;
use crate::krn_print;
use crate::os::AppState;

const PIT_CR0: u16 = 0x40;
const PIT_CWR: u16 = 0x43;
const TICK_FREQUENCY: u32 = 100;

/// Set by the GUI while it waits for events, to measure CPU usage
#[no_mangle]
pub static krn_timer_is_cpu_idle: AppState<u8> = AppState::new(0);

static MSECS: AppState<u32> = AppState::new(0);
static IDLE_TICKS: AppState<u32> = AppState::new(0);
static TOTAL_TICKS: AppState<u32> = AppState::new(0);

extern "C" fn handle_intr(_: *mut IsrStack) {
    let msecs = MSECS.read().wrapping_add(10);
    MSECS.write(msecs);

    *TOTAL_TICKS.get() += 1;

    if krn_timer_is_cpu_idle.read() != 0 {
        *IDLE_TICKS.get() += 1;
    }

    super::speaker::krn_speaker_on_tick();

    krn_event_ipush(Event::timer_tick(msecs));
}

#[no_mangle]
pub extern "C" fn krn_timer_get_msecs() -> u32 {
    MSECS.read()
}

#[no_mangle]
pub extern "C" fn krn_timer_get_counter_0() -> u16 {
    // Latch counter 0 and read the snapshot
    outb(0x00, PIT_CWR);
    let lo = inb(PIT_CR0) as u16;
    let hi = inb(PIT_CR0) as u16;

    (hi << 8) | lo
}

#[no_mangle]
pub extern "C" fn krn_timer_get_cpu_usage() -> u8 {
    let (mut idle, mut total) = {
        let _lock = Lock::new();
        let counts = (*IDLE_TICKS.get(), *TOTAL_TICKS.get());
        *IDLE_TICKS.get() = 0;
        *TOTAL_TICKS.get() = 0;
        counts
    };

    if total == 0 {
        return 0;
    }

    // Prevent an overflow when it wasn't checked for days
    while total > 0xff_ffff {
        idle >>= 1;
        total >>= 1;
    }

    (100 - idle * 100 / total) as u8
}

#[no_mangle]
pub extern "C" fn krn_timer_init() {
    let div = 1_193_180 / TICK_FREQUENCY;

    krn_print!("Initializing timer... ");

    // Counter 0, write both LSB and MSB, mode 3, binary counter
    outb(0x36, PIT_CWR);
    outb(div as u8, PIT_CR0);
    outb((div >> 8) as u8, PIT_CR0);

    super::intr::krn_intr_set_handler(0x20, Some(handle_intr));

    krn_print!("ok\n");
}
