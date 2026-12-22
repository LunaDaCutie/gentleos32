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

/// With more than 256 colors there's no palette in the hardware: the
/// screen buffer still has one byte per pixel, and each byte becomes the
/// pixel value from this table when it's copied to the video memory.
pub static PIXELS: crate::os::AppState<[u32; 256]> = crate::os::AppState::new([0; 256]);

/// The table changed, so the whole screen has to be copied again
pub static PIXELS_CHANGED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The colors of the 256 indexes, as 0xRRGGBB
pub static COLORS: crate::os::AppState<[u32; 256]> = crate::os::AppState::new([0; 256]);

/// The 256 colors a VGA card starts with, which the GUI only partly changes
pub fn default_color(i: usize) -> u32 {
    const EGA: [u32; 16] = [
        0x000000, 0x0000aa, 0x00aa00, 0x00aaaa, 0xaa0000, 0xaa00aa, 0xaa5500, 0xaaaaaa,
        0x555555, 0x5555ff, 0x55ff55, 0x55ffff, 0xff5555, 0xff55ff, 0xffff55, 0xffffff,
    ];
    const GRAYS: [u32; 16] = [0, 5, 8, 11, 14, 17, 20, 24, 28, 32, 36, 40, 45, 50, 56, 63];
    // 5 levels for each of 3 brightnesses and 3 saturations, of 6 bits
    const LEVELS: [[u32; 5]; 9] = [
        [0, 16, 31, 47, 63], [31, 39, 47, 55, 63], [45, 49, 54, 58, 63],
        [0, 7, 14, 21, 28], [14, 17, 21, 24, 28], [20, 22, 24, 26, 28],
        [0, 4, 8, 12, 16], [8, 10, 12, 14, 16], [11, 12, 13, 15, 16],
    ];
    // The 24 hues, from blue around to blue, as levels of red, green, blue
    const HUES: [(usize, usize, usize); 24] = [
        (0, 0, 4), (1, 0, 4), (2, 0, 4), (3, 0, 4), (4, 0, 4), (4, 0, 3), (4, 0, 2), (4, 0, 1),
        (4, 0, 0), (4, 1, 0), (4, 2, 0), (4, 3, 0), (4, 4, 0), (3, 4, 0), (2, 4, 0), (1, 4, 0),
        (0, 4, 0), (0, 4, 1), (0, 4, 2), (0, 4, 3), (0, 4, 4), (0, 3, 4), (0, 2, 4), (0, 1, 4),
    ];
    let eight = |v: u32| v << 2 | v >> 4;

    match i {
        0..=15 => EGA[i],
        16..=31 => eight(GRAYS[i - 16]) * 0x010101,
        32..=247 => {
            let (l, (r, g, b)) = (&LEVELS[(i - 32) / 24], HUES[(i - 32) % 24]);
            eight(l[r]) << 16 | eight(l[g]) << 8 | eight(l[b])
        }
        _ => 0,
    }
}

pub fn direct_color() -> bool {
    system_info().fb_bpp > 8
}

/// The pixel value of a color in a mode with more than 256 colors
pub fn pixel_value(rgb: u32) -> u32 {
    let f = system_info().fb_rgb;
    // Red, green and blue as (position, size), like in multiboot
    let part = |value: u32, pos: u8, size: u8| ((value & 0xff) >> (8 - size.min(8) as u32)) << pos;

    part(rgb >> 16, f[0], f[1]) | part(rgb >> 8, f[2], f[3]) | part(rgb, f[4], f[5])
}

#[no_mangle]
pub extern "C" fn krn_vga_set_color(index: i32, rgb: u32) {
    COLORS.get()[(index & 0xff) as usize] = rgb;

    if direct_color() {
        let value = pixel_value(rgb);
        let slot = &mut PIXELS.get()[(index & 0xff) as usize];

        if *slot != value {
            *slot = value;
            PIXELS_CHANGED.store(true, core::sync::atomic::Ordering::SeqCst);
        }

        return;
    }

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
    for (i, c) in COLORS.get().iter_mut().enumerate() {
        *c = default_color(i);
    }

    let si = system_info();

    if si.fb_fields_valid == 0 || !matches!(si.fb_bpp, 8 | 15 | 16 | 24 | 32) {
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

    if direct_color() {
        for i in 0..256 {
            krn_vga_set_color(i as i32, default_color(i));
        }
    }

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
