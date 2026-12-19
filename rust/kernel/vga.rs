// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/vga.rs - VGA driver (was kernel/vga.c)
//
// The code for setting the video mode is based on:
// - https://files.osdev.org/mirrors/geezer/osd/graphics/modes.c
// - https://github.com/qemu/seabios/blob/master/vgasrc/stdvgamodes.c

use super::cpu::{inb, outb, outw};
use crate::krn_print;
use crate::os::system_info;

const AC_WRITE: u16 = 0x3C0;
const AC_INDEX: u16 = 0x3C0;
const MISC_WRITE: u16 = 0x3C2;
const SEQ_INDEX: u16 = 0x3C4;
const SEQ_DATA: u16 = 0x3C5;
const GC_INDEX: u16 = 0x3CE;
const GC_DATA: u16 = 0x3CF;
const CRTC_INDEX: u16 = 0x3D4;
const CRTC_DATA: u16 = 0x3D5;
const INSTAT_READ: u16 = 0x3DA;

/// The registers for mode 12h, 640x480 in 16 colors
const MISC_12H: u8 = 0xE3;
const SEQ_12H: [u8; 5] = [0x03, 0x01, 0x0F, 0x00, 0x06];
const CRTC_12H: [u8; 25] = [
    0x5F, 0x4F, 0x50, 0x82, 0x54, 0x80, 0x0B, 0x3E, //
    0x00, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, //
    0xEA, 0x0C, 0xDF, 0x28, 0x00, 0xE7, 0x04, 0xE3, //
    0xFF,
];
const GC_12H: [u8; 9] = [0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x05, 0x0F, 0xFF];
const AC_12H: [u8; 21] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x14, 0x07, //
    0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, //
    0x01, 0x00, 0x0F, 0x00, 0x00,
];

/// Which palette (DAC) entry each of the 16 colors of mode 12h uses
const DAC_INDEXES: [u8; 16] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x14, 0x07, //
    0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F,
];

fn set_mode_12h() {
    outb(MISC_12H, MISC_WRITE);

    for (i, &v) in SEQ_12H.iter().enumerate() {
        outb(i as u8, SEQ_INDEX);
        outb(v, SEQ_DATA);
    }

    // Unlock the CRTC registers
    outb(0x03, CRTC_INDEX);
    outb(inb(CRTC_DATA) | 0x80, CRTC_DATA);
    outb(0x11, CRTC_INDEX);
    outb(inb(CRTC_DATA) & !0x80, CRTC_DATA);

    for (i, &v) in CRTC_12H.iter().enumerate() {
        outb(i as u8, CRTC_INDEX);
        outb(v, CRTC_DATA);
    }

    for (i, &v) in GC_12H.iter().enumerate() {
        outb(i as u8, GC_INDEX);
        outb(v, GC_DATA);
    }

    for (i, &v) in AC_12H.iter().enumerate() {
        inb(INSTAT_READ);
        outb(i as u8, AC_INDEX);
        outb(v, AC_WRITE);
    }

    // Enable the display again
    inb(INSTAT_READ);
    outb(0x20, AC_INDEX);
}

#[no_mangle]
pub extern "C" fn krn_vga_set_color(index: i32, rgb: u32) {
    let dac_index = if system_info().fb_planar != 0 {
        DAC_INDEXES[(index & 0x0F) as usize]
    } else {
        index as u8
    };

    outb(dac_index, 0x3C8);
    outb(((rgb >> 18) & 0x3F) as u8, 0x3C9);
    outb(((rgb >> 10) & 0x3F) as u8, 0x3C9);
    outb(((rgb >> 2) & 0x3F) as u8, 0x3C9);
}

#[no_mangle]
pub extern "C" fn krn_vga_init() {
    let si = system_info();

    if si.fb_fields_valid == 0 || si.fb_bpp != 8 {
        krn_print!("Initializing video mode 12h... ");

        set_mode_12h();
        outw(0x05, GC_INDEX); // Write mode 0
        outw(0xFF08, GC_INDEX); // Bit mask 0xFF

        let pixels = 0xA0000 as *mut u8;
        unsafe { crate::base::string::memset(pixels, 0, 640 * 480 / 8) };

        si.fb_addr = pixels;
        si.fb_width = 640;
        si.fb_height = 480;
        si.fb_pitch = 640 / 8;
        si.fb_bpp = 4;
        si.fb_planar = 1;
        si.fb_fields_valid = 1;

        krn_print!("ok\n");
    }

    krn_print!("Initializing color palette... ");

    krn_vga_set_color(0x01, 0x002041);
    krn_vga_set_color(0x05, 0x710071);
    krn_vga_set_color(0x09, 0x3366aa);
    krn_vga_set_color(0x0d, 0xff00ff);
    krn_vga_set_color(0x0e, 0xffcc00);

    krn_print!("ok\n");
}

/// Which of the 4 planes the next writes go to, in the planar mode
pub fn set_write_planes(plane_mask: u8) {
    outw(((plane_mask as u16) << 8) | 0x02, SEQ_INDEX);
}

/// Which bits of a byte the next writes change
pub fn set_bit_mask(mask: u8) {
    outw(((mask as u16) << 8) | 0x08, GC_INDEX);
}

/// How written bits combine with the latched ones, 0x18 is xor
pub fn set_logic_op(op: u8) {
    outw(((op as u16) << 8) | 0x03, GC_INDEX);
}

/// Read the byte to fill the latches, then write it back changed
pub unsafe fn latch_write(addr: *mut u8, val: u8) {
    core::ptr::read_volatile(addr);
    core::ptr::write_volatile(addr, val);
}
