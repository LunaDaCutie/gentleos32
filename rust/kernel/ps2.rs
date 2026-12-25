// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/ps2.rs - Driver for the PS/2 (i8042) controller (was
// kernel/ps2.c)
//
// Reads return the byte in the high 8 bits and 1 in the low ones, or 0
// when nothing came.

use super::cpu::{inb, outb};
use super::intr::IsrStack;
use crate::krn_print;

const PORT_DATA: u16 = 0x60;
const PORT_STATUS: u16 = 0x64;
const PORT_CMD: u16 = 0x64;
const PORT_RESET: u16 = 0xCF9;

const CMD_READ_CONFIG: u8 = 0x20;
const CMD_WRITE_CONFIG: u8 = 0x60;
const CMD_ENABLE_MOUSE: u8 = 0xA8;
const CMD_DISABLE_KBD: u8 = 0xAD;
const CMD_ENABLE_KBD: u8 = 0xAE;
const CMD_READ_OUTPUT: u8 = 0xD0;
const CMD_WRITE_OUTPUT: u8 = 0xD1;
const CMD_SEND_MOUSE: u8 = 0xD4;

const OUTPUT_SYSTEM_RESET: u8 = 1 << 0;
const OUTPUT_A20: u8 = 1 << 1;

const MOUSE_RESET: u8 = 0xFF;
const MOUSE_SET_DEFAULT: u8 = 0xF6;
const MOUSE_SET_RATE: u8 = 0xF3;
const MOUSE_GET_ID: u8 = 0xF2;
const MOUSE_ENABLE_REPORTING: u8 = 0xF4;

const CFG_ENABLE_KBD_IRQ: u8 = 1 << 0;
const CFG_ENABLE_MOUSE_IRQ: u8 = 1 << 1;
const CFG_DISABLE_KBD: u8 = 1 << 4;
const CFG_DISABLE_MOUSE: u8 = 1 << 5;
const CFG_TRANSLATION: u8 = 1 << 6;

const SPIN: u32 = 1_000_000;

fn ps2_outb(val: u8, port: u16) {
    // Wait until the input buffer is empty (status bit 1 clear)
    for _ in 0..SPIN {
        if inb(PORT_STATUS) & 2 == 0 {
            break;
        }
    }

    outb(val, port);
}

fn has_data() -> bool {
    inb(PORT_STATUS) & 1 != 0
}

#[no_mangle]
pub extern "C" fn krn_ps2_read_data_with_timeout(timeout: usize) -> u16 {
    let start = super::timer::krn_timer_get_msecs();

    loop {
        if has_data() {
            return ((inb(PORT_DATA) as u16) << 8) | 1;
        }

        if super::timer::krn_timer_get_msecs().wrapping_sub(start) >= timeout as u32 {
            return 0;
        }
    }
}

#[no_mangle]
pub extern "C" fn krn_ps2_read_data() -> u16 {
    for _ in 0..SPIN {
        if has_data() {
            return ((inb(PORT_DATA) as u16) << 8) | 1;
        }
    }

    0
}

fn skip_data(timeout: usize) {
    krn_ps2_read_data_with_timeout(timeout);
}

fn flush_data() {
    while has_data() {
        skip_data(0);
    }
}

fn read_config() -> u8 {
    flush_data();
    ps2_outb(CMD_READ_CONFIG, PORT_CMD);
    (krn_ps2_read_data_with_timeout(100) >> 8) as u8
}

fn write_config(cfg: u8) {
    ps2_outb(CMD_WRITE_CONFIG, PORT_CMD);
    ps2_outb(cfg, PORT_DATA);
}

#[no_mangle]
pub extern "C" fn krn_ps2_reboot() {
    outb(0xFE, PORT_CMD);

    // Newer PCs may have no such controller, but a reset port instead.
    // Wait about 0.1s first by reading a port, as the timer stands still
    // in the interrupt of Ctrl+Alt+Del.
    for _ in 0..100_000 {
        inb(PORT_STATUS);
    }

    outb(0x02, PORT_RESET);
    outb(0x06, PORT_RESET);
}

#[no_mangle]
pub extern "C" fn krn_ps2_enable_a20() {
    ps2_outb(CMD_DISABLE_KBD, PORT_CMD);

    ps2_outb(CMD_READ_OUTPUT, PORT_CMD);
    let val = (krn_ps2_read_data() >> 8) as u8;

    if val & OUTPUT_SYSTEM_RESET != 0 {
        ps2_outb(CMD_WRITE_OUTPUT, PORT_CMD);
        ps2_outb(val | OUTPUT_A20, PORT_DATA);
    }

    ps2_outb(CMD_ENABLE_KBD, PORT_CMD);
}

fn send_mouse(cmd: u8) {
    ps2_outb(CMD_SEND_MOUSE, PORT_CMD);
    ps2_outb(cmd, PORT_DATA);
}

extern "C" fn handle_intr(_: *mut IsrStack) {
    let data = (krn_ps2_read_data_with_timeout(0) >> 8) as u8;

    if super::vmware::krn_vmware_handle_mouse_intr() != 0 {
        return;
    }

    super::mouse::krn_mouse_handle_ps2_data(data);
}

#[no_mangle]
pub extern "C" fn krn_ps2_init() {
    krn_print!("Initializing PS2... ");

    ps2_outb(CMD_DISABLE_KBD, PORT_CMD);
    ps2_outb(CMD_ENABLE_MOUSE, PORT_CMD);
    flush_data();

    send_mouse(MOUSE_RESET);
    let mouse_detected = krn_ps2_read_data_with_timeout(100) >> 8 == 0xfa; // ACK
    let mut wheel = false;

    if mouse_detected {
        skip_data(750); // Self test
        skip_data(100); // Device id

        send_mouse(MOUSE_SET_DEFAULT);
        skip_data(100); // ACK

        // The wheel is turned on by setting the rate to 200, 100 and 80
        for rate in [200, 100, 80] {
            send_mouse(MOUSE_SET_RATE);
            skip_data(100); // ACK
            send_mouse(rate);
            skip_data(100); // ACK
        }

        send_mouse(MOUSE_GET_ID);
        skip_data(100); // ACK

        if krn_ps2_read_data_with_timeout(100) >> 8 == 3 {
            super::mouse::krn_mouse_set_ps2_wheel();
            wheel = true;
        }
    }

    let config = (read_config() | CFG_ENABLE_KBD_IRQ | CFG_ENABLE_MOUSE_IRQ | CFG_TRANSLATION)
        & !CFG_DISABLE_KBD
        & !CFG_DISABLE_MOUSE;
    write_config(config);

    super::intr::krn_intr_set_handler(0x2c, Some(handle_intr));

    ps2_outb(CMD_ENABLE_KBD, PORT_CMD);

    if mouse_detected {
        send_mouse(MOUSE_ENABLE_REPORTING);
        skip_data(100); // ACK
    }

    let found = match (mouse_detected, wheel) {
        (true, true) => b"with a wheel\0".as_ptr(),
        (true, false) => b"detected\0".as_ptr(),
        _ => b"not detected\0".as_ptr(),
    };
    krn_print!("ok (mouse %s)\n", found);
}
