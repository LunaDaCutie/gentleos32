// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/uart.rs - Driver for UART 8250 (was kernel/uart.c)
//
// The serial port is used either for the debug log or for a serial mouse.

use super::cpu::{inb, outb};
use super::intr::IsrStack;
use crate::os::system_info;

const BASE: u16 = 0x3F8; // COM1

const RBR: u16 = 0; // Receiver Buffer Register (read, DLAB=0)
const THR: u16 = 0; // Transmitter Holding Register (write, DLAB=0)
const DLL: u16 = 0; // Divisor Latch LSB (DLAB=1)
const IER: u16 = 1; // Interrupt Enable (DLAB=0)
const DLM: u16 = 1; // Divisor Latch MSB (DLAB=1)
const FCR: u16 = 2; // FIFO Control (write)
const LCR: u16 = 3; // Line Control
const MCR: u16 = 4; // Modem Control
const LSR: u16 = 5; // Line Status
const SR: u16 = 7; // Scratch Register

const MODE_NONE: i32 = 0;
const MODE_MOUSE: i32 = 1;
const MODE_DEBUG: i32 = 2;

fn uart_outb(val: u8, reg: u16) {
    outb(val, BASE + reg);
}

fn uart_inb(reg: u16) -> u8 {
    inb(BASE + reg)
}

/// Whether there is a UART, by writing and reading its scratch register
fn probe() -> bool {
    [0xAA, 0x55].iter().all(|&v| {
        uart_outb(v, SR);
        uart_inb(SR) == v
    })
}

fn has_data() -> bool {
    uart_inb(LSR) & 0x01 != 0
}

fn flush_data() {
    for _ in 0..1024 {
        if !has_data() {
            break;
        }

        uart_inb(RBR);
    }
}

#[no_mangle]
pub extern "C" fn krn_uart_write_data(data: u8) {
    for _ in 0..1_000_000 {
        if uart_inb(LSR) & 0x20 != 0 {
            uart_outb(data, THR);
            break;
        }
    }
}

extern "C" fn handle_intr(_: *mut IsrStack) {
    while has_data() {
        let data = uart_inb(RBR);

        if system_info().uart_mode == MODE_MOUSE {
            super::mouse::krn_mouse_handle_uart_data(data);
        }
    }
}

fn set_baud_rate(rate: u32) {
    let div = (115_200 / rate) as u16;
    let lcr = uart_inb(LCR);

    uart_outb(lcr | 0x80, LCR);
    uart_outb(div as u8, DLL);
    uart_outb((div >> 8) as u8, DLM);
    uart_outb(lcr & 0x7F, LCR);
}

#[no_mangle]
pub extern "C" fn krn_uart_set_mode(mode: i32) -> i32 {
    let si = system_info();

    if !probe() {
        si.uart_mode = MODE_NONE;
        return 0;
    }

    uart_outb(0x00, IER);
    super::intr::krn_intr_set_handler(0x24, Some(handle_intr));

    uart_outb(0x00, FCR);

    if mode == MODE_MOUSE {
        set_baud_rate(1200);
        uart_outb(0x02, LCR); // 7N1
        uart_outb(0x0B, MCR); // DTR + RTS + OUT2
    } else if mode == MODE_DEBUG {
        set_baud_rate(9600);
        uart_outb(0x03, LCR); // 8N1
        uart_outb(0x08, MCR); // OUT2
    }

    flush_data();
    uart_outb(0x01, IER);

    si.uart_mode = mode;
    1
}

#[no_mangle]
pub extern "C" fn krn_uart_init() {
    let mode = system_info().uart_mode;

    if mode != MODE_NONE {
        krn_uart_set_mode(mode);
    }
}
