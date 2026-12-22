// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/surface.rs - Drawing on surfaces (was gui/surface.c)
//
// A surface is a block of pixels of one byte each. These functions trust
// their callers to stay inside it, like the C code did.

use super::{Bitmap, Font, Rect, Surface};
use crate::base::c_strlen;
use crate::krn_print;
use core::ffi::c_char;
use core::ptr::{copy_nonoverlapping, write_bytes};

unsafe fn pixel_ptr(surface: *mut Surface, x: i32, y: i32) -> *mut u8 {
    let s = &*surface;
    s.pixels.offset((y * s.pitch + x) as isize)
}

/// Copy a part of one surface onto another
pub unsafe extern "C" fn gui_surface_copy(dst_sf: *mut Surface, dst_x: i32, dst_y: i32, src_sf: *mut Surface, mut src_rect: Rect) {
    let dst = &*dst_sf;

    if dst_x + src_rect.width > dst.size.width {
        src_rect.width = (dst.size.width - dst_x).max(0);
    }

    if dst_y + src_rect.height > dst.size.height {
        src_rect.height = (dst.size.height - dst_y).max(0);
    }

    if dst_y < 0 || dst_y + src_rect.height > dst.size.height {
        krn_print!("err: dst_y: %d, src_rect.height: %d, dst_sf->size.height: %d\n", dst_y, src_rect.height, dst.size.height);
        return;
    }

    if dst_x < 0 || dst_x + src_rect.width > dst.size.width {
        krn_print!("err: dst_x: %d, src_rect.width: %d, dst_sf->size.width: %d\n", dst_x, src_rect.width, dst.size.width);
        return;
    }

    for i in 0..src_rect.height {
        copy_nonoverlapping(
            pixel_ptr(src_sf, src_rect.x, src_rect.y + i),
            pixel_ptr(dst_sf, dst_x, dst_y + i),
            src_rect.width.max(0) as usize,
        );
    }
}

pub unsafe extern "C" fn gui_surface_draw_h_seg(surface: *mut Surface, x: i32, y: i32, w: i32, color: u8) {
    write_bytes(pixel_ptr(surface, x, y), color, w.max(0) as usize);
}

pub unsafe extern "C" fn gui_surface_draw_v_seg(surface: *mut Surface, x: i32, y: i32, h: i32, color: u8) {
    for i in 0..h {
        *pixel_ptr(surface, x, y + i) = color;
    }
}

pub unsafe extern "C" fn gui_surface_draw_border(surface: *mut Surface, r: Rect, color: u8) {
    gui_surface_draw_h_seg(surface, r.x, r.y, r.width, color);
    gui_surface_draw_h_seg(surface, r.x, r.y + r.height - 1, r.width, color);
    gui_surface_draw_v_seg(surface, r.x, r.y, r.height, color);
    gui_surface_draw_v_seg(surface, r.x + r.width - 1, r.y, r.height, color);
}

pub unsafe extern "C" fn gui_surface_draw_rect(surface: *mut Surface, r: Rect, color: u8) {
    for i in 0..r.height {
        gui_surface_draw_h_seg(surface, r.x, r.y + i, r.width, color);
    }
}

/// Draw a character, a 0 is drawn as a space
pub unsafe extern "C" fn gui_surface_draw_char(surface: *mut Surface, x: u16, y: u16, font: *mut Font, ch: u8, fg: u8, bg: u8) {
    let font = &*font;
    let ch = if ch == 0 { b' ' } else { ch };
    let glyph = font.pixels.add(ch as usize * font.size.height as usize);

    for j in 0..font.size.height {
        let row = *glyph.add(j as usize);
        let dst = pixel_ptr(surface, x as i32, y as i32 + j);

        for i in 0..font.size.width {
            *dst.add(i as usize) = if row & (0x80 >> i) != 0 { fg } else { bg };
        }
    }
}

/// Draw a character in bold, by drawing each pixel twice side by side
pub unsafe fn gui_surface_draw_char_bold(surface: *mut Surface, x: u16, y: u16, font: *mut Font, ch: u8, fg: u8, bg: u8) {
    let font = &*font;
    let ch = if ch == 0 { b' ' } else { ch };
    let glyph = font.pixels.add(ch as usize * font.size.height as usize);

    for j in 0..font.size.height {
        let row = *glyph.add(j as usize);
        let row = row | (row >> 1);
        let dst = pixel_ptr(surface, x as i32, y as i32 + j);

        for i in 0..font.size.width {
            *dst.add(i as usize) = if row & (0x80 >> i) != 0 { fg } else { bg };
        }
    }
}

/// Draw a character twice as wide and tall, each pixel as 2x2
pub unsafe fn gui_surface_draw_char_2x(surface: *mut Surface, x: u16, y: u16, font: *mut Font, ch: u8, fg: u8, bg: u8) {
    let font = &*font;
    let ch = if ch == 0 { b' ' } else { ch };
    let glyph = font.pixels.add(ch as usize * font.size.height as usize);

    for j in 0..font.size.height * 2 {
        let row = *glyph.add((j / 2) as usize);
        let dst = pixel_ptr(surface, x as i32, y as i32 + j);

        for i in 0..font.size.width * 2 {
            *dst.add(i as usize) = if row & (0x80 >> (i / 2)) != 0 { fg } else { bg };
        }
    }
}

/// Draw a text from this position, the caller makes sure that it fits
pub unsafe extern "C" fn gui_surface_draw_str_at(surface: *mut Surface, x: u16, y: u16, font: *mut Font, s: *const c_char, fg: u8, bg: u8) {
    let width = (*font).size.width;

    for i in 0..c_strlen(s as *const u8) {
        let cx = x as i32 + i as i32 * width;
        gui_surface_draw_char(surface, cx as u16, y, font, *s.add(i) as u8, fg, bg);
    }
}

/// Draw the characters which fit in the rectangle
unsafe fn draw_str(surface: *mut Surface, x: i32, y: i32, rect: Rect, font: *mut Font, s: *const c_char, fg: u8, bg: u8) {
    let size = (*font).size;

    if y < rect.y || y + size.height > rect.y + rect.height {
        return;
    }

    for i in 0..c_strlen(s as *const u8) {
        let cx = x + i as i32 * size.width;

        if cx < rect.x || cx + size.width > rect.x + rect.width {
            continue;
        }

        gui_surface_draw_char(surface, cx as u16, y as u16, font, *s.add(i) as u8, fg, bg);
    }
}

/// Draw a text centered in the rectangle
pub unsafe extern "C" fn gui_surface_draw_str_cc(surface: *mut Surface, rect: Rect, font: *mut Font, s: *const c_char, fg: u8, bg: u8) {
    let size = (*font).size;
    let text_width = c_strlen(s as *const u8) as i32 * size.width;
    let x = rect.x + (rect.width - text_width) / 2;
    let mut y = rect.y + (rect.height - size.height) / 2;

    if rect.height > size.height {
        y += 1;
    }

    draw_str(surface, x, y, rect, font, s, fg, bg);
}

/// Draw a text on the left of the rectangle, centered vertically
pub unsafe extern "C" fn gui_surface_draw_str_cl(surface: *mut Surface, rect: Rect, padding: i32, font: *mut Font, s: *const c_char, fg: u8, bg: u8) {
    let x = rect.x + padding;
    let y = rect.y + (rect.height - (*font).size.height) / 2;

    draw_str(surface, x, y, rect, font, s, fg, bg);
}

/// Draw a text on the right of the rectangle, centered vertically
pub unsafe extern "C" fn gui_surface_draw_str_cr(surface: *mut Surface, rect: Rect, padding: i32, font: *mut Font, s: *const c_char, fg: u8, bg: u8) {
    let size = (*font).size;
    let x = rect.x + rect.width - padding - c_strlen(s as *const u8) as i32 * size.width;
    let y = rect.y + (rect.height - size.height) / 2;

    draw_str(surface, x, y, rect, font, s, fg, bg);
}

/// An 8-bit bitmap, without the pixels of the alpha color
unsafe fn draw_bitmap_8bpp(surface: *mut Surface, src_rect: Rect, dst_x: i32, dst_y: i32, bitmap: *const Bitmap) {
    let b = &*bitmap;
    let alpha = b.alpha as u8;

    for i in 0..src_rect.height {
        let src = b.pixels.add((i * b.pitch) as usize);
        let dst = pixel_ptr(surface, dst_x, dst_y + i);

        for j in 0..src_rect.width as usize {
            let pixel = *src.add(j);

            if pixel != alpha {
                *dst.add(j) = pixel;
            }
        }
    }
}

/// A 1-bit bitmap, its pixels which are set are drawn in the fill color
pub unsafe extern "C" fn gui_surface_draw_bitmap_1bpp(surface: *mut Surface, src_rect: Rect, dst_x: i32, dst_y: i32, bitmap: *const Bitmap, fill: u8) {
    let b = &*bitmap;

    for i in 0..src_rect.height {
        let src = b.pixels.add((i * b.pitch) as usize);
        let dst = pixel_ptr(surface, dst_x, dst_y + i);

        for j in 0..src_rect.width as usize {
            if (*src.add(j / 8) >> (7 - j % 8)) & 1 != 0 {
                *dst.add(j) = fill;
            }
        }
    }
}

/// Draw a bitmap, cut off at the right and the bottom of the surface
pub unsafe extern "C" fn gui_surface_draw_bitmap(surface: *mut Surface, dst_x: i32, dst_y: i32, bitmap: *const Bitmap, fill: u8) {
    let b = &*bitmap;
    let s = &*surface;
    let mut src_rect = Rect::new(0, 0, b.size.width, b.size.height);

    if dst_x + src_rect.width > s.size.width {
        src_rect.width = (s.size.width - dst_x).max(0);
    }

    if dst_y + src_rect.height > s.size.height {
        src_rect.height = (s.size.height - dst_y).max(0);
    }

    match b.bpp {
        1 => gui_surface_draw_bitmap_1bpp(surface, src_rect, dst_x, dst_y, bitmap, fill),
        8 => draw_bitmap_8bpp(surface, src_rect, dst_x, dst_y, bitmap),
        _ => {}
    }
}

pub unsafe extern "C" fn gui_surface_draw_bitmap_centered(surface: *mut Surface, rect: Rect, bitmap: *const Bitmap, fill: u8) {
    let size = (*bitmap).size;
    let x = rect.x + (rect.width - size.width) / 2;
    let y = rect.y + (rect.height - size.height) / 2;

    gui_surface_draw_bitmap(surface, x, y, bitmap, fill);
}

/// Fill the region with a 1-bit pattern, which starts at its top left
pub unsafe extern "C" fn gui_surface_draw_pattern_rel(surface: *mut Surface, reg: Rect, b: *const Bitmap, col1: u8, col2: u8) {
    let b = &*b;

    for dy in 0..reg.height {
        let tile_y = dy % b.size.height;
        let dst = pixel_ptr(surface, reg.x, reg.y + dy);

        for dx in 0..reg.width {
            let tile_x = dx % b.size.width;
            let byte = *b.pixels.add((tile_y * b.pitch + tile_x / 8) as usize);

            *dst.add(dx as usize) = if (byte >> (7 - tile_x % 8)) & 1 != 0 { col1 } else { col2 };
        }
    }
}

/// Fill a rectangle with slightly rounded corners, with a border unless it
/// is negative. The pixels outside of the corners are left untouched.
pub unsafe extern "C" fn gui_surface_draw_round_rect(surface: *mut Surface, r: Rect, fill: u8, border: i32) {
    const INSETS: [i32; 2] = [2, 1];
    let count = INSETS.len() as i32;

    if r.width < 2 * count || r.height < 2 * count {
        gui_surface_draw_rect(surface, r, fill);
        return;
    }

    for i in 0..r.height {
        let edge = i.min(r.height - 1 - i);
        let inset = if edge < count { INSETS[edge as usize] } else { 0 };
        let x = r.x + inset;
        let width = r.width - 2 * inset;

        if border >= 0 && edge == 0 {
            gui_surface_draw_h_seg(surface, x, r.y + i, width, border as u8);
            continue;
        }

        gui_surface_draw_h_seg(surface, x, r.y + i, width, fill);

        if border >= 0 {
            gui_surface_draw_h_seg(surface, x, r.y + i, 1, border as u8);
            gui_surface_draw_h_seg(surface, x + width - 1, r.y + i, 1, border as u8);
        }
    }
}
