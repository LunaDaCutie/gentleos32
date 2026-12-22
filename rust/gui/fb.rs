// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/fb.rs - The screen (was gui/fb.c, planar.c, pointer.c and
// drag.c)
//
// Everything is drawn in a buffer first, and only the parts which changed
// (the dirty rectangles) are copied to the video memory. With 256 colors the
// buffer has one byte per pixel. In the 16 color planar mode it has 4
// planes of one bit per pixel, like the video memory.

use super::surface::{gui_surface_copy, gui_surface_draw_bitmap, gui_surface_draw_border, gui_surface_draw_rect};
use super::wallpaper::gui_wallpaper_draw_row;
use super::wm::{gui_wm_render_desktop_region, wm_container};
use super::{fb_planar, theme, Bitmap, Point, Rect, Size, Surface};
use crate::base::heap::heap_alloc;
use crate::kernel::event::Event;
use crate::kernel::vga::{direct_color, latch_write, set_bit_mask, set_logic_op, set_write_planes, PIXELS, PIXELS_CHANGED};
use core::sync::atomic::Ordering;
use crate::os::{system_info, AppState};
use core::ptr::{copy_nonoverlapping, null_mut, write_bytes};

/// With more than 256 colors, these indexes get their color from the
/// sky of the wallpaper, or from a picture with all its colors
pub const TRUE_SKY: u8 = 254;
pub const TRUE_PICTURE: u8 = 255;

/// A picture with all its colors, in a window: where, and its pixels
#[derive(Clone, Copy)]
struct Picture {
    window: *const super::Window,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    pixels: *const u32,
}

const PICTURES_MAX: usize = 4;

static PICTURES: AppState<[Option<Picture>; PICTURES_MAX]> = AppState::new([None; PICTURES_MAX]);

/// Show a picture of 0xRRGGBB pixels where its window has TRUE_PICTURE,
/// at x, y in the window, one per window. Null pixels to stop.
pub fn gui_fb_set_picture(window: *const super::Window, x: i32, y: i32, width: i32, height: i32, pixels: *const u32) {
    let all = PICTURES.get();

    for p in all.iter_mut() {
        if matches!(p, Some(q) if core::ptr::eq(q.window, window)) {
            *p = None;
        }
    }

    if !pixels.is_null() {
        if let Some(p) = all.iter_mut().find(|p| p.is_none()) {
            *p = Some(Picture { window, x, y, width, height, pixels });
        }
    }
}

/// If the screen has more than 256 colors
pub fn gui_fb_true_color() -> bool {
    FB.get().direct_bytes != 0
}

const GUI_MIN_WIDTH: i32 = 640;
const GUI_MIN_HEIGHT: i32 = 480;

const DIRTY_RECTS_MAX: usize = 8;

const EMPTY_SURFACE: Surface = Surface { size: Size { width: 0, height: 0 }, pitch: 0, pixels: null_mut() };

struct Fb {
    /// The video memory. With more than 256 colors, a copy of the screen
    /// with one byte per pixel, turned into pixels of the video memory by
    /// show.
    vram: Surface,
    /// The video memory with more than 256 colors, and its bytes per pixel
    direct: Surface,
    direct_bytes: i32,
    /// The buffer, with 256 colors
    linear: Surface,
    screen: Rect,
    dirty: [Rect; DIRTY_RECTS_MAX],
    dirty_count: usize,
}

static FB: AppState<Fb> = AppState::new(Fb {
    vram: EMPTY_SURFACE,
    direct: EMPTY_SURFACE,
    direct_bytes: 0,
    linear: EMPTY_SURFACE,
    screen: Rect::new(0, 0, 0, 0),
    dirty: [Rect::new(0, 0, 0, 0); DIRTY_RECTS_MAX],
    dirty_count: 0,
});

pub fn screen_rect() -> Rect {
    FB.get().screen
}

/// Remember that a part of the screen has to be copied to the video memory.
/// There are a few slots, so close rectangles are merged into one.
pub fn gui_fb_mark_dirty(rect: Rect) {
    let fb = FB.get();
    let mut rect = rect.clip(fb.screen);

    if rect.is_empty() {
        return;
    }

    loop {
        // Keep absorbing the slots which the rectangle touches
        let mut absorbed = true;

        while absorbed {
            absorbed = false;
            let mut i = 0;

            while i < fb.dirty_count {
                if rect.touches(fb.dirty[i]) {
                    rect = rect.enclose(fb.dirty[i]);
                    fb.dirty_count -= 1;
                    fb.dirty[i] = fb.dirty[fb.dirty_count];
                    absorbed = true;
                }

                i += 1;
            }
        }

        if fb.dirty_count < DIRTY_RECTS_MAX {
            break;
        }

        // Otherwise absorb the slot which grows the least, and try again in
        // case the bigger rectangle touches others now
        let mut min_index = 0;
        let mut min_growth = 0;

        for i in 0..fb.dirty_count {
            let growth = fb.dirty[i].enclose(rect).area() - fb.dirty[i].area();

            if i == 0 || growth < min_growth {
                min_index = i;
                min_growth = growth;
            }
        }

        rect = rect.enclose(fb.dirty[min_index]);
        fb.dirty_count -= 1;
        fb.dirty[min_index] = fb.dirty[fb.dirty_count];
    }

    fb.dirty[fb.dirty_count] = rect;
    fb.dirty_count += 1;
}

pub fn gui_fb_draw_rect(rect: Rect, color: u8, mark_dirty: bool) {
    if fb_planar() {
        planar_draw_rect(rect, color);
    } else {
        unsafe { gui_surface_draw_rect(&mut FB.get().linear, rect, color) };
    }

    if mark_dirty {
        gui_fb_mark_dirty(rect);
    }
}

pub unsafe fn gui_fb_draw_surface(dst_x: i32, dst_y: i32, src: *mut Surface, src_rect: Rect, mark_dirty: bool) {
    if fb_planar() {
        planar_draw_surface(dst_x, dst_y, src, src_rect);
    } else {
        gui_surface_copy(&mut FB.get().linear, dst_x, dst_y, src, src_rect);
    }

    if mark_dirty {
        gui_fb_mark_dirty(Rect::new(dst_x, dst_y, src_rect.width, src_rect.height));
    }
}

pub fn gui_fb_draw_wallpaper(rect: Rect) {
    static ROW: AppState<[u8; 256]> = AppState::new([0; 256]);

    let pixels = ROW.get();
    let mut row = Surface { size: Size { width: 256, height: 1 }, pitch: 256, pixels: pixels.as_mut_ptr() };
    let c = wm_container();
    let rect = rect.clip(c);

    for y in rect.y..rect.y + rect.height {
        let mut x = rect.x;

        while x < rect.x + rect.width {
            let count = (rect.x + rect.width - x).min(256);

            unsafe {
                gui_wallpaper_draw_row(pixels.as_mut_ptr(), x - c.x, y - c.y, count, Size { width: c.width, height: c.height }, direct_color());
                gui_fb_draw_surface(x, y, &mut row, Rect::new(0, 0, count, 1), false);
            }
            x += count;
        }
    }

    gui_fb_mark_dirty(rect);
}

fn draw_outline(rect: Rect) {
    if fb_planar() {
        planar_xor_corners(rect);
    } else {
        unsafe { gui_surface_draw_border(&mut FB.get().vram, rect, theme().border) };

        let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
        show(Rect::new(x, y, w, 1));
        show(Rect::new(x, y + h - 1, w, 1));
        show(Rect::new(x, y, 1, h));
        show(Rect::new(x + w - 1, y, 1, h));
    }
}

/// With more than 256 colors: turn a part of the copy of the screen into
/// pixels of the video memory
fn show(rect: Rect) {
    let fb = FB.get();

    if fb.direct_bytes == 0 {
        return;
    }

    let rect = rect.clip(fb.screen);
    let lut = PIXELS.get();
    let (w, bytes) = (rect.width as usize, fb.direct_bytes as usize);
    let c = wm_container();
    let desktop = Size { width: c.width, height: c.height };

    // Where the pictures are on the screen now, from the top window, so
    // that a window in front shows its own
    let mut pictures = [None; PICTURES_MAX];
    let mut count = 0;

    for i in 0..super::wm::GUI_WINDOWS_MAX {
        let w = super::wm::gui_wm_window_at_index(i);

        if let Some(p) = PICTURES.get().iter().flatten().find(|p| !w.is_null() && core::ptr::eq(p.window, w)) {
            let r = unsafe { (*p.window).rect };
            pictures[count] = Some((*p, Rect::new(r.x + p.x, r.y + p.y, p.width, p.height)));
            count += 1;
        }
    }

    let mut values = [0u32; 256];

    for y in rect.y..rect.y + rect.height {
        let src = unsafe { core::slice::from_raw_parts(fb.vram.pixels.add((y * fb.vram.pitch + rect.x) as usize), w) };
        let mut sky: Option<super::wallpaper::SkyRow> = None;

        // The pixel values of the row, through the table but for the
        // indexes with all the colors
        let mut x0 = 0;

        while x0 < w {
            let n = (w - x0).min(values.len());

            for i in 0..n {
                let v = src[x0 + i];
                let x = rect.x + (x0 + i) as i32;

                values[i] = match v {
                    TRUE_SKY => {
                        let row = sky.get_or_insert_with(|| super::wallpaper::gui_wallpaper_sky_row(y - c.y, desktop));
                        super::wallpaper::gui_wallpaper_sky_at(row, x - c.x, desktop)
                    }
                    TRUE_PICTURE => match pictures.iter().flatten().find(|(_, r)| r.contains(Point { x, y })) {
                        Some((p, r)) => {
                            let rgb = unsafe { *p.pixels.add(((y - r.y) * p.width + (x - r.x)) as usize) };
                            crate::kernel::vga::pixel_value(rgb)
                        }
                        None => lut[v as usize],
                    },
                    _ => lut[v as usize],
                };
            }

            unsafe {
                let dst = fb.direct.pixels.add((y * fb.direct.pitch) as usize + (rect.x as usize + x0) * bytes);

                match bytes {
                    2 => {
                        let dst = dst as *mut u16;

                        for i in 0..n {
                            *dst.add(i) = values[i] as u16;
                        }
                    }
                    3 => {
                        for i in 0..n {
                            let v = values[i];
                            *dst.add(i * 3) = v as u8;
                            *dst.add(i * 3 + 1) = (v >> 8) as u8;
                            *dst.add(i * 3 + 2) = (v >> 16) as u8;
                        }
                    }
                    _ => {
                        let dst = dst as *mut u32;

                        for i in 0..n {
                            *dst.add(i) = values[i];
                        }
                    }
                }
            }

            x0 += n;
        }
    }
}

/// The colors changed: all of the screen has to be shown again
fn show_new_colors() {
    if FB.get().direct_bytes != 0 && PIXELS_CHANGED.swap(false, Ordering::SeqCst) {
        show(FB.get().screen);
    }
}

/// Copy the parts that changed to the video memory, and draw the pointer
/// and the outline of a dragged window over them
pub fn gui_fb_flush() {
    let fb = FB.get();

    if fb.dirty_count == 0 {
        show_new_colors();
        return;
    }

    // This may add or merge dirty rectangles, so count them only after it
    drag_clear_outline();

    // Empty the list first, as an alert in the status bar comes back here
    let count = fb.dirty_count;
    let rects = fb.dirty;
    fb.dirty_count = 0;

    for &r in &rects[..count] {
        copy_to_vram(r);
    }

    pointer_draw();
    drag_draw_outline();
    show_new_colors();
}

fn copy_to_vram(rect: Rect) {
    if fb_planar() {
        planar_flush(rect);
    } else {
        let fb = FB.get();
        unsafe { gui_surface_copy(&mut fb.vram, rect.x, rect.y, &mut fb.linear, rect) };
        show(rect);
    }
}

/// Copy a part of the buffer to the screen, without the pointer
pub fn gui_fb_present(rect: Rect) {
    let rect = rect.clip(FB.get().screen);

    if !rect.is_empty() {
        copy_to_vram(rect);
    }

    show_new_colors();
}

pub fn gui_fb_init() {
    let si = system_info();
    let fb = FB.get();

    crate::kassert!(si.fb_width >= GUI_MIN_WIDTH && si.fb_height >= GUI_MIN_HEIGHT);

    let size = Size { width: si.fb_width, height: si.fb_height };

    fb.screen = Rect::new(0, 0, size.width, size.height);
    fb.vram = Surface { size, pitch: si.fb_pitch, pixels: si.fb_addr };

    if direct_color() {
        fb.direct = fb.vram;
        fb.direct_bytes = (si.fb_bpp + 7) / 8;
        let pixels = unsafe { heap_alloc((size.width * size.height) as usize, c"screen copy".as_ptr() as _, 1) };
        fb.vram = Surface { size, pitch: size.width, pixels };
    }

    if !fb_planar() {
        let pixels = unsafe { heap_alloc((size.width * size.height) as usize, c"linear pixels".as_ptr() as _, 1) };
        fb.linear = Surface { size, pitch: size.width, pixels };
    }
}

// The 16 color planar mode, always 640x480

const FB_WIDTH: i32 = 640;
const FB_HEIGHT: i32 = 480;
const FB_PITCH: i32 = FB_WIDTH / 8;
const FB_PLANE_SIZE: usize = (FB_HEIGHT * FB_PITCH) as usize;

struct Planar {
    /// The 4 planes, one after the other
    pixels: *mut u8,
    /// The 4 bits of each color, one in each byte. There are 256 entries
    /// instead of 16, so that any byte can be looked up without a check.
    lut: [u32; 256],
}

static PLANAR: AppState<Planar> = AppState::new(Planar { pixels: null_mut(), lut: [0; 256] });

fn plane(i: usize) -> *mut u8 {
    unsafe { PLANAR.get().pixels.add(i * FB_PLANE_SIZE) }
}

fn planar_flush(rect: Rect) {
    let vram = FB.get().vram;
    let x0 = (rect.x / 8) * 8;
    let x1 = ((rect.x + rect.width + 7) / 8) * 8;
    let byte_x0 = x0 / 8;
    let byte_count = ((x1 - x0) / 8) as usize;

    for p in 0..4 {
        set_write_planes(1 << p);

        for y in rect.y..rect.y + rect.height {
            unsafe {
                copy_nonoverlapping(
                    plane(p).add((y * FB_PITCH + byte_x0) as usize),
                    vram.pixels.add((y * vram.pitch + byte_x0) as usize),
                    byte_count,
                );
            }
        }
    }
}

fn planar_draw_rect(rect: Rect, color: u8) {
    let l_x = rect.x;
    let r_x = rect.x + rect.width - 1;

    if r_x < l_x {
        return;
    }

    let l_byte = (l_x / 8) as usize;
    let r_byte = (r_x / 8) as usize;
    let l_mask = 0xFFu8 >> (l_x & 7);
    let r_mask = 0xFFu8 << (7 - (r_x & 7));

    for p in 0..4 {
        let fill = if (color >> p) & 1 != 0 { 0xFF } else { 0x00 };

        for y in rect.y..rect.y + rect.height {
            unsafe {
                let row = plane(p).add((y * FB_PITCH) as usize);
                let set = |i: usize, mask: u8| *row.add(i) = (*row.add(i) & !mask) | (fill & mask);

                if l_byte == r_byte {
                    set(l_byte, l_mask & r_mask);
                    continue;
                }

                set(l_byte, l_mask);

                if r_byte > l_byte + 1 {
                    write_bytes(row.add(l_byte + 1), fill, r_byte - l_byte - 1);
                }

                set(r_byte, r_mask);
            }
        }
    }
}

/// The planar bits of 8 pixels from a row, starting at this x of the
/// surface. Pixels outside of 0..width are left out.
unsafe fn planar_bits(src_row: *const u8, x0: i32, width: i32, lut: &[u32; 256]) -> u32 {
    let mut acc = 0;

    for bit in 0..8 {
        let x = x0 + bit;
        acc <<= 1;

        if x >= 0 && x < width {
            acc |= lut[*src_row.offset(x as isize) as usize];
        }
    }

    acc
}

unsafe fn planar_put(ofs: usize, mask: u8, acc: u32) {
    for i in 0..4 {
        let dst = plane(i).add(ofs);
        *dst = (*dst & !mask) | ((acc >> (i * 8)) as u8 & mask);
    }
}

unsafe fn planar_draw_surface(dst_x: i32, dst_y: i32, src: *mut Surface, src_rect: Rect) {
    if src_rect.width <= 0 || src_rect.height <= 0 {
        return;
    }

    let lut = &PLANAR.get().lut;
    let src = &*src;
    let (p0, p1, p2, p3) = (plane(0), plane(1), plane(2), plane(3));

    let dst_l_x = dst_x;
    let dst_r_x = dst_x + src_rect.width - 1;
    let dst_l_byte = dst_l_x / 8;
    let dst_r_byte = dst_r_x / 8;
    let dst_l_full_byte = (dst_l_x + 7) / 8;
    let dst_r_full_byte = (dst_r_x + 1) / 8;
    let dst_l_mask = 0xFFu8 >> (dst_l_x & 7);
    let dst_r_mask = 0xFFu8 << (7 - (dst_r_x & 7));

    for row in 0..src_rect.height {
        let src_row = src.pixels.offset(((src_rect.y + row) * src.pitch + src_rect.x) as isize);
        let dst_row_ofs = (dst_y + row) * FB_PITCH;

        if dst_l_byte == dst_r_byte {
            let acc = planar_bits(src_row, dst_l_byte * 8 - dst_x, src_rect.width, lut);
            planar_put((dst_row_ofs + dst_l_byte) as usize, dst_l_mask & dst_r_mask, acc);
            continue;
        }

        if dst_l_byte < dst_l_full_byte {
            let acc = planar_bits(src_row, dst_l_byte * 8 - dst_x, src_rect.width, lut);
            planar_put((dst_row_ofs + dst_l_byte) as usize, dst_l_mask, acc);
        }

        // The busiest part, 8 whole pixels at a time
        for x in dst_l_full_byte..dst_r_full_byte {
            let sp = src_row.offset((x * 8 - dst_x) as isize);
            let ofs = (dst_row_ofs + x) as usize;
            let mut acc = lut[*sp as usize];

            for i in 1..8 {
                acc = (acc << 1) | lut[*sp.add(i) as usize];
            }

            *p0.add(ofs) = acc as u8;
            *p1.add(ofs) = (acc >> 8) as u8;
            *p2.add(ofs) = (acc >> 16) as u8;
            *p3.add(ofs) = (acc >> 24) as u8;
        }

        if dst_r_byte >= dst_r_full_byte {
            let acc = planar_bits(src_row, dst_r_byte * 8 - dst_x, src_rect.width, lut);
            planar_put((dst_row_ofs + dst_r_byte) as usize, dst_r_mask, acc);
        }
    }
}

/// Draw the pointer straight to the video memory, over the buffer
fn planar_draw_pointer(dst_x: i32, dst_y: i32) {
    let b = &BITMAP_POINTER;
    let alpha = b.alpha as u8;
    let vram = FB.get().vram.pixels;
    let bmp_w = b.size.width.min(FB_WIDTH - dst_x);
    let bmp_h = b.size.height.min(FB_HEIGHT - dst_y);

    if bmp_w <= 0 || bmp_h <= 0 {
        return;
    }

    let dst_l_x = (dst_x / 8) * 8;
    let dst_r_x = ((dst_x + bmp_w + 7) / 8) * 8;
    let dst_l_byte = dst_l_x / 8;
    let dst_byte_count = (dst_r_x - dst_l_x) / 8;

    for p in 0..4 {
        set_write_planes(1 << p);

        for row in 0..bmp_h {
            let y = dst_y + row;

            for byte in 0..dst_byte_count {
                let mut val = 0u8;

                for bit in 0..8 {
                    let px_x = dst_l_x + byte * 8 + bit;
                    let bmp_x = px_x - dst_x;
                    let c = if bmp_x >= 0 && bmp_x < bmp_w {
                        unsafe { *b.pixels.add((row * b.pitch + bmp_x) as usize) }
                    } else {
                        alpha
                    };

                    let on = if c != alpha {
                        (c >> p) & 1
                    } else {
                        unsafe { (*plane(p).add((y * FB_PITCH + px_x / 8) as usize) >> (7 - (px_x & 7))) & 1 }
                    };

                    val |= on << (7 - bit);
                }

                unsafe { *vram.add((y * FB_PITCH + dst_l_byte + byte) as usize) = val };
            }
        }
    }
}

/// Only for planar_xor_corners(), which sets up the VGA for it
unsafe fn planar_xor_h_seg(vram: *mut u8, x: i32, y: i32, w: i32) {
    if w <= 0 {
        return;
    }

    let l_x = x;
    let r_x = x + w - 1;
    let l_byte = l_x / 8;
    let r_byte = r_x / 8;
    let l_mask = 0xFFu8 >> (l_x & 7);
    let r_mask = 0xFFu8 << (7 - (r_x & 7));
    let row = vram.add((y * FB_PITCH) as usize);

    if l_byte == r_byte {
        set_bit_mask(l_mask & r_mask);
        latch_write(row.add(l_byte as usize), 0xFF);
        return;
    }

    set_bit_mask(l_mask);
    latch_write(row.add(l_byte as usize), 0xFF);

    if r_byte > l_byte + 1 {
        set_bit_mask(0xFF);

        for b in l_byte + 1..r_byte {
            latch_write(row.add(b as usize), 0xFF);
        }
    }

    set_bit_mask(r_mask);
    latch_write(row.add(r_byte as usize), 0xFF);
}

/// Only for planar_xor_corners(), which sets up the VGA for it
unsafe fn planar_xor_v_seg(vram: *mut u8, x: i32, y: i32, h: i32) {
    if h <= 0 {
        return;
    }

    set_bit_mask(0x80 >> (x & 7));

    for row in 0..h {
        latch_write(vram.add(((y + row) * FB_PITCH + x / 8) as usize), 0xFF);
    }
}

/// Invert the corners of a rectangle on the screen, drawing it the second
/// time removes it
fn planar_xor_corners(rect: Rect) {
    const ARM: i32 = 16;
    let vram = FB.get().vram.pixels;
    let l_x = rect.x;
    let t_y = rect.y;
    let r_x = rect.x + rect.width - 1;
    let b_y = rect.y + rect.height - 1;

    set_write_planes(0x0F);
    set_logic_op(0x18);

    unsafe {
        planar_xor_h_seg(vram, l_x, t_y, ARM);
        planar_xor_v_seg(vram, l_x, t_y + 1, ARM - 1);

        planar_xor_h_seg(vram, r_x - ARM + 1, t_y, ARM);
        planar_xor_v_seg(vram, r_x, t_y + 1, ARM - 1);

        planar_xor_h_seg(vram, l_x, b_y, ARM);
        planar_xor_v_seg(vram, l_x, b_y - ARM + 1, ARM - 1);

        planar_xor_h_seg(vram, r_x - ARM + 1, b_y, ARM);
        planar_xor_v_seg(vram, r_x, b_y - ARM + 1, ARM - 1);
    }

    set_logic_op(0x00);
    set_bit_mask(0xFF);
}

pub fn gui_planar_init() {
    if !fb_planar() {
        return;
    }

    let planar = PLANAR.get();

    planar.pixels = unsafe { heap_alloc(4 * FB_PLANE_SIZE, c"Planar pixels".as_ptr() as _, 1) };

    for (c, entry) in planar.lut.iter_mut().enumerate() {
        let c = c as u32;
        *entry = (c & 1) | ((c >> 1) & 1) << 8 | ((c >> 2) & 1) << 16 | ((c >> 3) & 1) << 24;
    }
}

// The mouse pointer

pub static BITMAP_POINTER: Bitmap = Bitmap {
    size: Size { width: 11, height: 15 },
    bpp: 8,
    pitch: 11,
    foreground: 0x00,
    alpha: 0x56,
    pixels: b"\
        \x00\x56\x56\x56\x56\x56\x56\x56\x56\x56\x56\
        \x00\x00\x56\x56\x56\x56\x56\x56\x56\x56\x56\
        \x00\x0f\x00\x56\x56\x56\x56\x56\x56\x56\x56\
        \x00\x0f\x0f\x00\x56\x56\x56\x56\x56\x56\x56\
        \x00\x0f\x0f\x0f\x00\x56\x56\x56\x56\x56\x56\
        \x00\x0f\x0f\x0f\x0f\x00\x56\x56\x56\x56\x56\
        \x00\x0f\x0f\x0f\x0f\x0f\x00\x56\x56\x56\x56\
        \x00\x0f\x0f\x0f\x0f\x0f\x0f\x00\x56\x56\x56\
        \x00\x0f\x0f\x0f\x0f\x0f\x0f\x0f\x00\x56\x56\
        \x00\x0f\x0f\x0f\x0f\x0f\x0f\x0f\x0f\x00\x56\
        \x00\x0f\x0f\x0f\x00\x00\x00\x00\x00\x00\x00\
        \x00\x0f\x0f\x00\x56\x56\x56\x56\x56\x56\x56\
        \x00\x0f\x00\x56\x56\x56\x56\x56\x56\x56\x56\
        \x00\x00\x56\x56\x56\x56\x56\x56\x56\x56\x56\
        \x00\x56\x56\x56\x56\x56\x56\x56\x56\x56\x56\
        "
    .as_ptr(),
};

static POINTER: AppState<Rect> = AppState::new(Rect::new(0, 0, 0, 0));

fn pointer_draw() {
    let r = *POINTER.get();

    if fb_planar() {
        planar_draw_pointer(r.x, r.y);
    } else {
        unsafe { gui_surface_draw_bitmap(&mut FB.get().vram, r.x, r.y, &BITMAP_POINTER, 0) };
        show(r);
    }
}

pub fn gui_pointer_pos() -> Point {
    let r = POINTER.get();
    Point { x: r.x, y: r.y }
}

pub fn gui_pointer_move(x: i32, y: i32) {
    let r = POINTER.get();

    gui_fb_mark_dirty(*r);
    r.x = x;
    r.y = y;
}

pub fn gui_pointer_init() {
    let si = system_info();

    *POINTER.get() = Rect::new(
        si.fb_width / 2,
        si.fb_height / 2,
        BITMAP_POINTER.size.width,
        BITMAP_POINTER.size.height,
    );
}

// Dragging windows by their title bar. Only an outline follows the
// pointer, the window moves when it's let go.

struct Drag {
    window: *mut super::Window,
    outline: Rect,
    outline_drawn: bool,
    origin_rect: Rect,
    origin: Point,
    current: Point,
}

static DRAG: AppState<Drag> = AppState::new(Drag {
    window: null_mut(),
    outline: Rect::new(0, 0, 0, 0),
    outline_drawn: false,
    origin_rect: Rect::new(0, 0, 0, 0),
    origin: Point { x: 0, y: 0 },
    current: Point { x: 0, y: 0 },
});

fn drag_target_rect() -> Rect {
    let d = DRAG.get();
    let delta = Point { x: d.current.x - d.origin.x, y: d.current.y - d.origin.y };
    let r = d.origin_rect.translate(delta).limit(wm_container());

    if fb_planar() {
        r.snap_window_pos()
    } else {
        r
    }
}

fn event_pos(event: Event) -> Point {
    Point { x: event.pointer_x(), y: event.pointer_y() }
}

pub unsafe fn gui_drag_start(window: *mut super::Window, event: Event) {
    let d = DRAG.get();

    d.origin = event_pos(event);
    d.current = d.origin;
    d.origin_rect = (*window).rect;
    d.window = window;
    d.outline_drawn = false;
}

pub fn gui_drag_move(event: Event) {
    let d = DRAG.get();

    if !d.window.is_null() {
        d.current = event_pos(event);
    }
}

pub fn gui_drag_end() {
    let d = DRAG.get();

    if d.window.is_null() {
        return;
    }

    let final_rect = drag_target_rect();

    unsafe { (*d.window).rect = final_rect };
    d.window = null_mut();

    gui_wm_render_desktop_region(d.origin_rect, null_mut());
    gui_wm_render_desktop_region(final_rect, null_mut());
}

fn drag_draw_outline() {
    if DRAG.get().window.is_null() {
        return;
    }

    let r = drag_target_rect();
    let d = DRAG.get();

    d.outline = r;
    draw_outline(r);
    d.outline_drawn = true;
}

fn drag_clear_outline() {
    let d = DRAG.get();

    if !d.outline_drawn {
        return;
    }

    if fb_planar() {
        planar_xor_corners(d.outline);
    } else {
        gui_fb_mark_dirty(d.outline);
    }

    d.outline_drawn = false;
}
