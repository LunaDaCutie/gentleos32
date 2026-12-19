// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/pic.rs - Driver for PIC 8259 (was kernel/pic.c)

use super::cpu::{outb, sti};

const PIC1_CMD: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;

#[no_mangle]
pub extern "C" fn krn_pic_init() {
    // "Init & require ICW4" to both PICs
    outb(0x11, PIC1_CMD);
    outb(0x11, PIC2_CMD);

    // Interrupt offsets
    outb(0x20, PIC1_DATA);
    outb(0x28, PIC2_DATA);

    // "Master PIC has slave on irq 2" to PIC1, "slave PIC id is 2" to PIC2
    outb(0x04, PIC1_DATA);
    outb(0x02, PIC2_DATA);

    // "8086 mode" to both PICs
    outb(0x01, PIC1_DATA);
    outb(0x01, PIC2_DATA);

    // Unmask all interrupts in both PICs
    outb(0x00, PIC1_DATA);
    outb(0x00, PIC2_DATA);

    sti();
}
