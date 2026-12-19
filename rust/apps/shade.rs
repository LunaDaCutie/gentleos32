// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/shade.rs - Drawing in shades, shared by Demos and Racer
//
// The frame is drawn as shades into a buffer, which is then dithered to
// 10 colors: black, white, and the 8 palette slots of the wallpaper,
// borrowed while the window is active. Everything uses integers and
// tables, so that it runs well even on an old Pentium. The tables are
// made when compiling.

use crate::kernel::vga::krn_vga_set_color;

/// A shade is level * 8 + fraction, the fraction is dithered
pub const LEVELS: usize = 10;
pub const SHADE_MAX: i32 = (LEVELS as i32 - 1) * 8;

/// One entry for each byte, so a shade needs no bounds check
const DITHER_SIZE: usize = 256;

pub const fn shade(level: i32) -> u8 {
    (level * 8) as u8
}

/// The colors of the 8 middle levels, from the darkest
pub type Colors = [u32; LEVELS - 2];

/// Palette slots of the 10 levels, from the darkest
const LEVEL_SLOTS: [u8; LEVELS] = [0x00, 0x01, 0x02, 0x05, 0x06, 0x09, 0x0c, 0x0d, 0x0e, 0x0f];

const BAYER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/// sin(x) * 256 for x in 0..90 degrees, in 1/256 of a full circle
const SIN_QUARTER: [i16; 65] = [
    0, 6, 13, 19, 25, 31, 38, 44, 50, 56, 62, 68, 74, 80, 86, 92, 98, 104, 109, 115, 121, 126, 132, 137, 142, 147,
    152, 157, 162, 167, 172, 177, 181, 185, 190, 194, 198, 202, 206, 209, 213, 216, 220, 223, 226, 229, 231, 234,
    237, 239, 241, 243, 245, 247, 248, 250, 251, 252, 253, 254, 255, 255, 256, 256, 256,
];

const SIN_TABLE: [i16; 256] = {
    let mut t = [0; 256];
    let mut i = 0;

    while i < 256 {
        let q = i & 63;
        let v = if i & 64 != 0 { SIN_QUARTER[64 - q] } else { SIN_QUARTER[q] };
        t[i] = if i & 128 != 0 { -v } else { v };
        i += 1;
    }

    t
};

/// The palette slot for each pixel of a 4x4 cell, and each shade
const DITHER: [[u8; DITHER_SIZE]; 16] = {
    let mut d = [[0; DITHER_SIZE]; 16];
    let mut i = 0;

    while i < 16 {
        let threshold = BAYER[i] as i32 >> 1;
        let mut s = 0;

        while s < DITHER_SIZE {
            let shade = if (s as i32) < SHADE_MAX { s as i32 } else { SHADE_MAX };
            let level = (shade >> 3) + ((shade & 7) > threshold) as i32;
            d[i][s] = LEVEL_SLOTS[if level < LEVELS as i32 { level as usize } else { LEVELS - 1 }];
            s += 1;
        }

        i += 1;
    }

    d
};

/// sin of an angle in 1/256 of a full circle, times 256
pub fn sin(a: i32) -> i32 {
    SIN_TABLE[a as u8 as usize] as i32
}

pub fn cos(a: i32) -> i32 {
    sin(a + 64)
}

/// Lend the palette slots to these colors
pub fn set_palette(colors: &Colors) {
    for (i, &c) in colors.iter().enumerate() {
        krn_vga_set_color(LEVEL_SLOTS[i + 1] as i32, c);
    }
}

/// A random number generator, xorshift, with its state
pub fn next_random(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}

/// A buffer of shades, w x h, to draw into
pub struct Canvas<'a> {
    pub buf: &'a mut [u8],
    pub w: i32,
    pub h: i32,
}

impl Canvas<'_> {
    pub fn row(&mut self, y: i32) -> &mut [u8] {
        let w = self.w as usize;
        &mut self.buf[y as usize * w..][..w]
    }

    /// Fill pixels x0..x1-1 of a row, cut to the width
    pub fn span(&mut self, y: i32, x0: i32, x1: i32, shade: u8) {
        let (x0, x1) = (x0.max(0), x1.min(self.w));

        if x0 < x1 {
            self.row(y)[x0 as usize..x1 as usize].fill(shade);
        }
    }

    pub fn fill_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, shade: u8) {
        for y in y0.max(0)..y1.min(self.h) {
            self.span(y, x0, x1, shade);
        }
    }

    /// A vertical gradient between two neighbouring levels, dithered
    pub fn fill_gradient(&mut self, y0: i32, y1: i32, level: i32) {
        for y in y0..y1 {
            self.row(y).fill(shade(level) + ((y - y0) * 8 / (y1 - y0)) as u8);
        }
    }

    /// Set a pixel to a shade, if it is brighter and inside
    pub fn plot(&mut self, x: i32, y: i32, shade: u8) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            let p = &mut self.buf[(y * self.w + x) as usize];
            *p = (*p).max(shade);
        }
    }
}

/// Dither the shades of a w x h buffer to the pixels, each shade doubled
/// sideways and down when sh is 1. The width of the result is a multiple
/// of 4.
pub fn blit(src: &[u8], dst: &mut [u8], pitch: usize, w: usize, h: usize, sh: u32) {
    let sw = w >> sh;

    for y in 0..h {
        let row = &src[(y >> sh) * sw..][..sw];
        let out = &mut dst[y * pitch..][..w];
        let d = &DITHER[(y & 3) * 4..][..4];

        for (x, px) in out.iter_mut().enumerate() {
            *px = d[x & 3][row[x >> sh] as usize];
        }
    }
}
