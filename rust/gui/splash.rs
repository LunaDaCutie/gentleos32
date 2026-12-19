// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/splash.rs - Animated boot screen with the rainbow logo (was
// gui/splash.c)
//
// The logo is drawn only once, with stripes of 12 palette slots. The rainbow
// flows by changing the colors of those slots, which costs almost nothing,
// so the animation is smooth even on an old Pentium.

use super::fb::{gui_fb_draw_rect, gui_fb_draw_surface, gui_fb_present, screen_rect};
use super::surface::{gui_surface_draw_border, gui_surface_draw_str_at, gui_surface_draw_str_cc};
use super::{font_8x16, font_8x8, Rect, Size, Surface};
use crate::base::heap::{heap_alloc, heap_free};
use crate::kernel::event::{krn_event_count, krn_event_pop, Event};
use crate::kernel::timer::krn_timer_get_msecs;
use crate::kernel::vga::krn_vga_set_color;

const SPLASH_MSECS: u32 = 10000;
const FADE_MSECS: u32 = 800;
const FRAME_MSECS: u32 = 20;
const HUE_MSECS: u32 = 110; // Time for the rainbow to move by one stripe

const HUES: usize = 12;
const STRIPE: i32 = 9; // Width of a stripe of one color, in pixels
const SHADOW_OFFSET: i32 = 3;

// Palette slots, 1 to HUES are the rainbow
const BLACK: u8 = 0x00;
const SHADOW: u8 = 0x0d;
const DIM: u8 = 0x0e;
const WHITE: u8 = 0x0f;

const SCALE: i32 = 3;
const TEXT_LEN: i32 = 11; // "GentleOS/32"

const IMAGE_W: i32 = 352;
const IMAGE_H: i32 = 152;
const IMAGE_SIZE: usize = (IMAGE_W * IMAGE_H) as usize;

const MOON_X: i32 = 36;
const MOON_Y: i32 = 36;
const MOON_R: i32 = 34;
const MOON_CUT_X: i32 = MOON_X + 16;
const MOON_CUT_Y: i32 = MOON_Y - 14;
const MOON_CUT_R: i32 = 29;

const TEXT_X: i32 = 84;
const TEXT_Y: i32 = 12;

const BYLINE_Y: i32 = 86;

const BAR_W: i32 = 240;
const BAR_H: i32 = 10;
const BAR_X: i32 = (IMAGE_W - BAR_W) / 2;
const BAR_Y: i32 = 118;

const HINT_Y: i32 = 136;

const HUE_COLORS: [u32; HUES] = [
    0xff3b3b, 0xff8a1f, 0xffd21f, 0xb8f01f, 0x3ce05a, 0x1fe0b0, //
    0x1fc8ff, 0x3b7bff, 0x6a4bff, 0xa64bff, 0xff4bd8, 0xff4b8a,
];

/// Mix two colors, f is from 0 to 256, then scale by brightness 0 to 256
fn mix(a: u32, b: u32, f: i32, bright: i32) -> u32 {
    let mut ret = 0;

    for shift in [0, 8, 16] {
        let ca = ((a >> shift) & 0xff) as i32;
        let cb = ((b >> shift) & 0xff) as i32;
        let c = ca + ((cb - ca) * f >> 8);

        ret |= ((c * bright >> 8) as u32) << shift;
    }

    ret
}

fn set_palette(t: u32, bright: i32) {
    let pos = t * 256 / HUE_MSECS;
    let step = (pos >> 8) as usize % HUES;
    let f = (pos & 255) as i32;

    for i in 0..HUES {
        let color = mix(HUE_COLORS[(i + step) % HUES], HUE_COLORS[(i + step + 1) % HUES], f, bright);
        krn_vga_set_color(1 + i as i32, color);
    }

    krn_vga_set_color(BLACK as i32, 0x000000);
    krn_vga_set_color(SHADOW as i32, mix(0x2a2a40, 0, 0, bright));
    krn_vga_set_color(DIM as i32, mix(0x8088a8, 0, 0, bright));
    krn_vga_set_color(WHITE as i32, mix(0xffffff, 0, 0, bright));
}

fn rainbow_slot(x: i32, y: i32) -> u8 {
    1 + ((x + y) / STRIPE) as u8 % HUES as u8
}

/// Draw the logo and everything around it, the rainbow parts are left black
unsafe fn build_image(image: &mut [u8], mask: &mut [u8]) {
    let mut text = [0u8; (16 * TEXT_LEN * 8) as usize];
    let mut text_sf = Surface { size: Size { width: TEXT_LEN * 8, height: 16 }, pitch: TEXT_LEN * 8, pixels: text.as_mut_ptr() };
    let mut image_sf = Surface { size: Size { width: IMAGE_W, height: IMAGE_H }, pitch: IMAGE_W, pixels: image.as_mut_ptr() };

    image.fill(BLACK);
    mask.fill(0);

    gui_surface_draw_str_at(&mut text_sf, 0, 0, font_8x16(), c"GentleOS/32".as_ptr(), 1, 0);

    for y in 0..16 * SCALE {
        for x in 0..TEXT_LEN * 8 * SCALE {
            mask[((TEXT_Y + y) * IMAGE_W + TEXT_X + x) as usize] = text[((y / SCALE) * TEXT_LEN * 8 + x / SCALE) as usize];
        }
    }

    for y in MOON_Y - MOON_R..=MOON_Y + MOON_R {
        for x in MOON_X - MOON_R..=MOON_X + MOON_R {
            let (ax, ay) = (x - MOON_X, y - MOON_Y);
            let (bx, by) = (x - MOON_CUT_X, y - MOON_CUT_Y);

            if ax * ax + ay * ay <= MOON_R * MOON_R && bx * bx + by * by > MOON_CUT_R * MOON_CUT_R {
                mask[(y * IMAGE_W + x) as usize] = 1;
            }
        }
    }

    // The shadow first, then the logo over it
    for y in 0..IMAGE_H - SHADOW_OFFSET {
        for x in 0..IMAGE_W - SHADOW_OFFSET {
            if mask[(y * IMAGE_W + x) as usize] != 0 {
                image[((y + SHADOW_OFFSET) * IMAGE_W + x + SHADOW_OFFSET) as usize] = SHADOW;
            }
        }
    }

    for y in 0..IMAGE_H {
        for x in 0..IMAGE_W {
            if mask[(y * IMAGE_W + x) as usize] != 0 {
                image[(y * IMAGE_W + x) as usize] = rainbow_slot(x, y);
            }
        }
    }

    gui_surface_draw_str_cc(&mut image_sf, Rect::new(0, BYLINE_Y, IMAGE_W, 16), font_8x16(), c"Rust Edition by Luna".as_ptr(), WHITE, BLACK);
    gui_surface_draw_border(&mut image_sf, Rect::new(BAR_X, BAR_Y, BAR_W, BAR_H), DIM);
    gui_surface_draw_str_cc(&mut image_sf, Rect::new(0, HINT_Y, IMAGE_W, 8), font_8x8(), c"Starting up...".as_ptr(), DIM, BLACK);
}

/// Throw away the keys and clicks, the boot screen always plays in full
fn drain_events() {
    let mut event = Event::EMPTY;

    while krn_event_count() > 0 {
        unsafe { krn_event_pop(&mut event) };
    }
}

pub fn gui_splash() {
    let screen = screen_rect();
    let image = unsafe { heap_alloc(IMAGE_SIZE, c"Splash image".as_ptr() as _, 0) };
    let mask = unsafe { heap_alloc(IMAGE_SIZE, c"Splash mask".as_ptr() as _, 0) };

    if image.is_null() || mask.is_null() {
        unsafe {
            heap_free(image);
            heap_free(mask);
        }
        return;
    }

    set_palette(0, 0);

    unsafe {
        let (image_px, mask_px) = (core::slice::from_raw_parts_mut(image, IMAGE_SIZE), core::slice::from_raw_parts_mut(mask, IMAGE_SIZE));
        build_image(image_px, mask_px);
    }

    let area = Rect::new((screen.width - IMAGE_W) / 2, (screen.height - IMAGE_H) / 2, IMAGE_W, IMAGE_H);
    let mut image_sf = Surface { size: Size { width: IMAGE_W, height: IMAGE_H }, pitch: IMAGE_W, pixels: image };

    gui_fb_draw_rect(screen, BLACK, false);
    unsafe { gui_fb_draw_surface(area.x, area.y, &mut image_sf, Rect::new(0, 0, IMAGE_W, IMAGE_H), false) };
    gui_fb_present(screen);

    let start = krn_timer_get_msecs();
    let mut last = 0;
    let mut bar_drawn = 0;

    loop {
        let t = krn_timer_get_msecs().wrapping_sub(start);

        if t >= SPLASH_MSECS {
            break;
        }

        drain_events();

        if t.wrapping_sub(last) < FRAME_MSECS && last != 0 {
            crate::os::hlt();
            continue;
        }

        last = t;

        let bright = if t < FADE_MSECS {
            (t * 256 / FADE_MSECS) as i32
        } else if t > SPLASH_MSECS - FADE_MSECS {
            ((SPLASH_MSECS - t) * 256 / FADE_MSECS) as i32
        } else {
            256
        };

        set_palette(t, bright);

        // The bar fills up with the rainbow, which flows inside it too
        let fill = ((t * (BAR_W - 4) as u32 / (SPLASH_MSECS - FADE_MSECS)) as i32).min(BAR_W - 4);

        if fill > bar_drawn {
            for x in bar_drawn..fill {
                gui_fb_draw_rect(Rect::new(area.x + BAR_X + 2 + x, area.y + BAR_Y + 2, 1, BAR_H - 4), rainbow_slot(x, 0), false);
            }

            gui_fb_present(Rect::new(area.x + BAR_X + 2 + bar_drawn, area.y + BAR_Y + 2, fill - bar_drawn, BAR_H - 4));
            bar_drawn = fill;
        }
    }

    // Leave a black screen, so that the desktop colors don't flash on the logo
    gui_fb_draw_rect(screen, BLACK, false);
    gui_fb_present(screen);
    drain_events();

    unsafe {
        heap_free(image);
        heap_free(mask);
    }

}
