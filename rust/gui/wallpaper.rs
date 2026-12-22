// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/wallpaper.rs - Wallpapers drawn in code, each with its own OS
// colors (was gui/wallpaper.c)
//
// Scenes are described in virtual coordinates and scaled to the actual
// size, which is also how the small preview in the Wallpaper app is made.

use super::surface::gui_surface_draw_str_at;
use super::theme::{gui_theme_set, gui_theme_set_classic};
use super::{font_8x16, font_8x8, theme, Size, Surface};
use crate::kernel::vga::krn_vga_set_color;
use crate::os::AppState;
use core::ffi::{c_char, CStr};

const SCENE_WIDTH: i32 = 640;
const SCENE_HEIGHT: i32 = 432;
const SKY_STEPS: i32 = 4;
const LAYERS_MAX: usize = 4;
const LEVELS: i32 = 64;
const GLOW_MAX: i32 = 100;
const WHITE: u8 = 15;

pub const WALLPAPER_COLORS: usize = 8;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    None,
    Hills,
    Peaks,
    Pines,
    Clouds,
    Aurora,
    Sea,
    Grid,
}

#[derive(Clone, Copy)]
struct Layer {
    kind: Kind,
    color: u8,  // At the top edge
    color2: u8, // Reached after "fade" rows
    shift: u8,  // log2 of the distance between the bumps
    base: i16,
    height: i16,
    fade: i16,
    seed: u16,
}

const fn layer(kind: Kind, color: u8, color2: u8, shift: u8, base: i16, height: i16, fade: i16, seed: u16) -> Layer {
    Layer { kind, color, color2, shift, base, height, fade, seed }
}

const NO_LAYER: Layer = layer(Kind::None, 0, 0, 0, 0, 0, 0, 0);

struct Wallpaper {
    name: &'static CStr,
    light: bool,
    classic: bool,
    stars: bool,
    disc_color: u8,
    disc_stripes: bool,
    disc_x: i32,
    disc_y: i32,
    disc_r: i32,
    glow_r: i32,
    horizon: i32,

    muted: u32,
    surface: u32,
    raised: u32,
    border: u32,
    accent: u32,
    /// The first 5 make the sky, top to bottom
    colors: [u32; WALLPAPER_COLORS],

    layers: [Layer; LAYERS_MAX],
}

const BASE: Wallpaper = Wallpaper {
    name: c"",
    light: false,
    classic: false,
    stars: false,
    disc_color: 0,
    disc_stripes: false,
    disc_x: 0,
    disc_y: 0,
    disc_r: 0,
    glow_r: 0,
    horizon: 0,
    muted: 0,
    surface: 0,
    raised: 0,
    border: 0,
    accent: 0,
    colors: [0; WALLPAPER_COLORS],
    layers: [NO_LAYER; LAYERS_MAX],
};

pub const WALLPAPER_COUNT: i32 = 9;

static WALLPAPERS: [Wallpaper; WALLPAPER_COUNT as usize] = [
    Wallpaper {
        name: c"Luna",
        stars: true,
        disc_color: WHITE,
        disc_x: 470,
        disc_y: 120,
        disc_r: 46,
        glow_r: 210,
        horizon: 400,
        muted: 0x98a2c4,
        surface: 0x171b2e,
        raised: 0x2a3154,
        border: 0x454e7c,
        accent: 0x5b86ff,
        colors: [0x070a1c, 0x0e1536, 0x1a2658, 0x2d3f85, 0x5068b8, 0x27336a, 0x18214a, 0x0b1029],
        layers: [
            layer(Kind::Peaks, 5, 4, 7, 330, 130, 190, 11),
            layer(Kind::Peaks, 6, 5, 6, 375, 85, 150, 29),
            layer(Kind::Pines, 7, 7, 7, 420, 40, 1, 5),
            NO_LAYER,
        ],
        ..BASE
    },
    Wallpaper {
        name: c"Sunset",
        disc_color: WHITE,
        disc_x: 300,
        disc_y: 262,
        disc_r: 50,
        glow_r: 260,
        horizon: 330,
        muted: 0xc49aa8,
        surface: 0x2b1a2e,
        raised: 0x4b2a48,
        border: 0x744562,
        accent: 0xf2683c,
        colors: [0x2e1a4a, 0x6b2a68, 0xb83f6a, 0xf0705a, 0xffc46b, 0x7a3360, 0x4a2350, 0x22122e],
        layers: [
            layer(Kind::Peaks, 5, 3, 7, 350, 90, 190, 77),
            layer(Kind::Hills, 6, 5, 7, 390, 70, 170, 8),
            layer(Kind::Hills, 7, 7, 6, 428, 45, 1, 31),
            NO_LAYER,
        ],
        ..BASE
    },
    Wallpaper {
        name: c"Aurora",
        stars: true,
        disc_color: WHITE,
        horizon: 420,
        muted: 0x8fb5b0,
        surface: 0x0f2226,
        raised: 0x1b3b40,
        border: 0x2f5f63,
        accent: 0x12a37c,
        colors: [0x040d18, 0x071a2a, 0x0c2b3c, 0x134452, 0x1d6468, 0x38e0a0, 0x7a6cf0, 0x050f14],
        layers: [
            layer(Kind::Aurora, 6, 6, 7, 200, 110, 130, 15),
            layer(Kind::Aurora, 5, 5, 8, 310, 190, 170, 9),
            layer(Kind::Peaks, 2, 3, 7, 375, 90, 170, 42),
            layer(Kind::Pines, 7, 7, 7, 420, 40, 1, 63),
        ],
        ..BASE
    },
    Wallpaper {
        name: c"Ocean",
        disc_color: WHITE,
        disc_x: 190,
        disc_y: 150,
        disc_r: 34,
        glow_r: 230,
        horizon: 250,
        muted: 0x8fb4cc,
        surface: 0x0e2438,
        raised: 0x17405f,
        border: 0x2b6488,
        accent: 0x0e94c8,
        colors: [0x0f4c81, 0x2273ab, 0x4a9ecb, 0x86c8e0, 0xd2f0f2, 0x2a8ab0, 0x135a86, 0x0a2f52],
        layers: [
            layer(Kind::Clouds, 4, 3, 6, 215, 70, 70, 9),
            layer(Kind::Sea, 5, 6, 8, 250, 0, 130, 3),
            layer(Kind::Hills, 6, 7, 7, 372, 34, 70, 21),
            layer(Kind::Hills, 7, 7, 7, 415, 34, 1, 50),
        ],
        ..BASE
    },
    Wallpaper {
        name: c"Forest",
        disc_color: WHITE,
        disc_x: 420,
        disc_y: 130,
        disc_r: 34,
        glow_r: 260,
        horizon: 330,
        muted: 0x9db89c,
        surface: 0x16251b,
        raised: 0x284230,
        border: 0x42664c,
        accent: 0x4c9a3c,
        colors: [0x4f8a7c, 0x74a88c, 0x9dc29a, 0xc8daa8, 0xf2efc0, 0x5c937a, 0x2f6250, 0x12301f],
        layers: [
            layer(Kind::Hills, 2, 3, 7, 270, 90, 120, 17),
            layer(Kind::Pines, 5, 2, 7, 310, 70, 110, 6),
            layer(Kind::Pines, 6, 5, 7, 370, 70, 120, 33),
            layer(Kind::Pines, 7, 7, 7, 428, 60, 1, 90),
        ],
        ..BASE
    },
    Wallpaper {
        name: c"Neon",
        stars: true,
        disc_color: 4,
        disc_stripes: true,
        disc_x: 320,
        disc_y: 190,
        disc_r: 92,
        glow_r: 0,
        horizon: 290,
        muted: 0xb48ad0,
        surface: 0x1c0f33,
        raised: 0x3a1a5e,
        border: 0x6a2f98,
        accent: 0xe0309a,
        colors: [0x0d0524, 0x220a48, 0x4a1272, 0x8f1f8c, 0xff9a5c, 0x12062c, 0x22e0f0, 0x2a0f55],
        layers: [layer(Kind::Peaks, 7, 5, 6, 272, 70, 80, 14), layer(Kind::Grid, 5, 6, 0, 272, 0, 0, 0), NO_LAYER, NO_LAYER],
        ..BASE
    },
    Wallpaper {
        name: c"Daylight",
        light: true,
        disc_color: WHITE,
        disc_x: 510,
        disc_y: 95,
        disc_r: 34,
        glow_r: 170,
        horizon: 340,
        muted: 0x5c6f88,
        surface: 0xf4f8fd,
        raised: 0xd5e5f6,
        border: 0x9db8d4,
        accent: 0x1f78d8,
        colors: [0x4a9be8, 0x73b4f0, 0x9dcdf6, 0xc8e4fa, 0xeef8fe, 0x8cc98c, 0x5cac64, 0x35854a],
        layers: [
            layer(Kind::Clouds, WHITE, 3, 6, 190, 90, 80, 2),
            layer(Kind::Hills, 5, 4, 7, 335, 80, 190, 12),
            layer(Kind::Hills, 6, 5, 7, 375, 70, 150, 70),
            layer(Kind::Pines, 7, 7, 8, 425, 40, 1, 25),
        ],
        ..BASE
    },
    Wallpaper {
        name: c"Blossom",
        light: true,
        disc_color: WHITE,
        disc_x: 200,
        disc_y: 130,
        disc_r: 48,
        glow_r: 220,
        horizon: 350,
        muted: 0x8a6478,
        surface: 0xfdf4f8,
        raised: 0xf6d9e6,
        border: 0xd6a4ba,
        accent: 0xd8447e,
        colors: [0xe88fb0, 0xf0a9c0, 0xf7c4d2, 0xfcdde2, 0xfff3ec, 0xdb94b4, 0xb8688f, 0x7c3f68],
        layers: [
            layer(Kind::Clouds, 4, 3, 6, 235, 70, 70, 19),
            layer(Kind::Peaks, 5, 3, 7, 340, 120, 170, 52),
            layer(Kind::Hills, 6, 5, 7, 385, 70, 150, 38),
            layer(Kind::Hills, 7, 7, 7, 425, 50, 1, 10),
        ],
        ..BASE
    },
    // A plain desktop with the colors of the original GentleOS/32
    Wallpaper {
        name: c"Classic",
        light: true,
        classic: true,
        horizon: SCENE_HEIGHT,
        muted: 0x333333,
        surface: 0xaaaaaa,
        raised: 0x555555,
        border: 0x000000,
        accent: 0xffcc00,
        colors: [0x3366aa, 0x3366aa, 0x3366aa, 0x3366aa, 0x3366aa, 0x002041, 0x00aa00, 0xaa5500],
        ..BASE
    },
];

#[allow(non_upper_case_globals)]
pub static mut gui_wallpaper_index: i32 = 0;

#[allow(non_upper_case_globals)]
pub static mut gui_logo_visible: i32 = 1;

/// Palette slots of the scene colors, the others are for the windows
const COLOR_SLOTS: [u8; 16] = [0x01, 0x02, 0x05, 0x06, 0x09, 0x0c, 0x0d, 0x0e, 0, 0, 0, 0, 0, 0, 0, 0x0f];

const DITHER: [[u8; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

// The logo in the top left corner of the desktop, drawn over the wallpaper.
// Its colors are picked for each wallpaper, see logo_set_colors().
const LOGO_X: i32 = 12;
const LOGO_Y: i32 = 10;
const LOGO_W: usize = 212;
const LOGO_H: usize = 46;
const LOGO_MIN_WIDTH: i32 = 400; // No logo in the small preview

const LOGO_NONE: u8 = 0;
const LOGO_TEXT: u8 = 1;
const LOGO_ACCENT: u8 = 2;
const LOGO_OUTLINE: u8 = 3;

struct State {
    logo_mask: [[u8; LOGO_W]; LOGO_H],
    logo_colors: [u8; 4],
    logo_ready: bool,
    /// The top edge of every layer, in virtual coordinates
    layer_tops: [[i16; SCENE_WIDTH as usize]; LAYERS_MAX],
}

static STATE: AppState<State> = AppState::new(State {
    logo_mask: [[0; LOGO_W]; LOGO_H],
    logo_colors: [0; 4],
    logo_ready: false,
    layer_tops: [[0; SCENE_WIDTH as usize]; LAYERS_MAX],
});

fn current() -> &'static Wallpaper {
    unsafe { &WALLPAPERS[gui_wallpaper_index as usize] }
}

fn hash(a: u32, b: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9e3779b1) ^ b.wrapping_mul(0x85ebca77);

    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a2d39);

    h ^ (h >> 15)
}

/// One-dimensional noise, from 0 to 255
fn noise(x: i32, shift: i32, seed: i32, smooth: bool) -> i32 {
    let size = 1 << shift;
    let cell = x >> shift;
    let mut pos = ((x & (size - 1)) << 8) >> shift;
    let a = (hash(cell as u32, seed as u32) & 0xff) as i32;
    let b = (hash((cell + 1) as u32, seed as u32) & 0xff) as i32;

    if smooth {
        pos = (pos * pos * (768 - 2 * pos)) >> 16;
    }

    a + (((b - a) * pos) >> 8)
}

fn pine_height(x: i32, seed: i32) -> i32 {
    const SPACING: i32 = 13;
    let cell = x / SPACING;
    let mut best = 0;

    for i in cell - 1..=cell + 1 {
        let h = hash(i as u32, (seed + 1000) as u32);
        let center = i * SPACING + (h & 7) as i32;
        let dist = (x - center).abs();
        let height = 18 + ((h >> 8) & 15) as i32 - dist * 4 + (dist & 2) * 2;

        best = best.max(height);
    }

    best
}

fn layer_top(layer: &Layer, x: i32) -> i32 {
    let shift = layer.shift as i32;
    let seed = layer.seed as i32;
    let base = layer.base as i32;
    let height = layer.height as i32;

    match layer.kind {
        Kind::Peaks => {
            let n = (noise(x, shift, seed, false) * 5 + noise(x, shift - 2, seed + 1, false) * 2 + noise(x, shift - 4, seed + 2, false)) / 8;
            base - n * height / 256
        }
        Kind::Pines => base - noise(x, shift, seed, true) * height / 256 - pine_height(x, seed),
        Kind::Clouds => {
            let n = (noise(x, shift + 1, seed, true) * 5 + noise(x, shift - 1, seed + 1, true) * 2 + noise(x, shift - 2, seed + 2, true)) / 8;
            base - (n - 100).max(0) * 2 * height / 256
        }
        Kind::Hills | Kind::Aurora => {
            let n = (noise(x, shift, seed, true) * 6 + noise(x, shift - 1, seed + 1, true) * 2) / 8;
            base - n * height / 256
        }
        _ => base,
    }
}

fn is_star(x: i32, y: i32) -> bool {
    let h = hash((x >> 4) as u32, ((y >> 4) + 500) as u32);

    h & 3 == 0 && (x & 15) as u32 == (h >> 4) & 15 && (y & 15) as u32 == (h >> 8) & 15
}

fn grid_color(layer: &Layer, x: i32, y: i32) -> u8 {
    let depth = y - layer.base as i32 + 12;
    let dx = (x - SCENE_WIDTH / 2) * 64;
    let row = 18000 / depth;

    // Lines are where the next pixel belongs to another cell
    if row / 90 != 18000 / (depth + 1) / 90 || (dx / depth + 6400) / 64 != ((dx + 64) / depth + 6400) / 64 {
        return layer.color2;
    }

    layer.color
}

/// The index of the scene color, the threshold comes from the dither matrix
/// dx is the distance to the disc in scene pixels of the height, so that it
/// stays round on wide screens
/// Also tells if it's the sky, nothing in front of it
fn scene_color(w: &Wallpaper, tops: &[[i16; SCENE_WIDTH as usize]; LAYERS_MAX], x: i32, y: i32, dx: i32, threshold: i32) -> (usize, bool) {
    let dy = y - w.disc_y;
    let dist = dx * dx + dy * dy;
    let mut level = y * (SKY_STEPS * LEVELS) / w.horizon;

    if dist < w.glow_r * w.glow_r {
        level += GLOW_MAX - dist / (w.glow_r * w.glow_r / GLOW_MAX);
    }

    level = level.min(SKY_STEPS * LEVELS);

    let mut ret = (level / LEVELS + (threshold < level % LEVELS) as i32) as usize;
    let sky = ret;

    if w.stars && y < 260 && is_star(x, y) {
        ret = WHITE as usize;
    }

    if dist < w.disc_r * w.disc_r {
        if !w.disc_stripes {
            ret = w.disc_color as usize;
        } else if dy < 0 || dy % 16 >= 2 + dy / 10 {
            let level = (dy + w.disc_r) * LEVELS / (2 * w.disc_r);
            ret = if threshold < level { 3 } else { w.disc_color as usize };
        }
    }

    for (i, layer) in w.layers.iter().enumerate() {
        if layer.kind == Kind::None {
            break;
        }

        let depth = y - tops[i][x as usize] as i32;

        if layer.kind == Kind::Aurora {
            let level = LEVELS * 3 / 4 + depth * LEVELS / layer.fade as i32 - noise(x, 3, layer.seed as i32 + 7, true) / 12;

            if depth < 0 && threshold < level {
                ret = layer.color as usize;
            }

            continue;
        }

        if depth < 0 || (layer.kind == Kind::Clouds && y >= layer.base as i32) {
            continue;
        }

        if layer.kind == Kind::Grid {
            ret = grid_color(layer, x, y) as usize;
            continue;
        }

        ret = if threshold < depth * LEVELS / layer.fade as i32 { layer.color2 } else { layer.color } as usize;

        // The reflection of the sun
        if layer.kind == Kind::Sea
            && dx.abs() < 20 + depth / 2
            && hash((x >> 3) as u32, ((y >> 1) + 900) as u32) % 100 < 45u32.wrapping_sub((dx.abs() / 3) as u32)
        {
            ret = 4;
        }
    }

    let only_sky = ret == sky && !(w.stars && y < 260 && is_star(x, y)) && dist >= w.disc_r * w.disc_r;
    (ret, only_sky)
}

/// Draw a moon, "GentleOS/32" twice the font size, and "Rust Edition by
/// Luna" below
const BYLINE: &str = "Rust Edition by Luna";

fn logo_build(s: &mut State) {
    const TW: usize = BYLINE.len() * 8;
    let mut text = [LOGO_NONE; 16 * TW];
    let mut sf = Surface { size: Size { width: TW as i32, height: 16 }, pitch: TW as i32, pixels: text.as_mut_ptr() };
    let mask = &mut s.logo_mask;

    *mask = [[LOGO_NONE; LOGO_W]; LOGO_H];

    unsafe {
        gui_surface_draw_str_at(&mut sf, 0, 0, font_8x16(), c"GentleOS".as_ptr(), LOGO_TEXT, LOGO_NONE);
        gui_surface_draw_str_at(&mut sf, 64, 0, font_8x16(), c"/32".as_ptr(), LOGO_ACCENT, LOGO_NONE);
    }

    for y in 0..16 {
        for x in 0..88 {
            for dy in 0..2 {
                for dx in 0..2 {
                    mask[2 + 2 * y + dy][32 + 2 * x + dx] = text[y * TW + x];
                }
            }
        }
    }

    text.fill(LOGO_NONE);
    sf.size.height = 8;
    unsafe {
        gui_surface_draw_str_at(&mut sf, 0, 0, font_8x8(), c"Rust Edition".as_ptr(), LOGO_ACCENT, LOGO_NONE);
        gui_surface_draw_str_at(&mut sf, 13 * 8, 0, font_8x8(), c"by Luna".as_ptr(), LOGO_TEXT, LOGO_NONE);
    }

    for y in 0..8 {
        for x in 0..TW {
            mask[36 + y][34 + x] = text[y * TW + x];
        }
    }

    // A crescent moon, a disc with another one cut out of it
    for y in 0..26 {
        for x in 0..26 {
            let (ax, ay) = (x as i32 - 13, y as i32 - 12);
            let (bx, by) = (x as i32 - 19, y as i32 - 7);

            if ax * ax + ay * ay <= 144 && bx * bx + by * by > 100 {
                mask[4 + y][2 + x] = LOGO_ACCENT;
            }
        }
    }

    // Outline everything, so that it can be read on any wallpaper
    for y in 1..LOGO_H - 1 {
        for x in 1..LOGO_W - 1 {
            if mask[y][x] != LOGO_NONE {
                continue;
            }

            let near = (y - 1..=y + 1).any(|ny| (x - 1..=x + 1).any(|nx| mask[ny][nx] == LOGO_TEXT || mask[ny][nx] == LOGO_ACCENT));

            if near {
                mask[y][x] = LOGO_OUTLINE;
            }
        }
    }

    s.logo_ready = true;
}

/// Dark letters on light skies, and light letters on dark ones
fn logo_set_colors(w: &Wallpaper) {
    let sky = w.colors[0];
    let (r, g, b) = ((sky >> 16) & 0xff, (sky >> 8) & 0xff, sky & 0xff);
    let light = (r * 3 + g * 6 + b) / 10 >= 150;
    let colors = &mut STATE.get().logo_colors;

    colors[LOGO_TEXT as usize] = if light { 0x00 } else { WHITE };
    colors[LOGO_OUTLINE as usize] = if light { WHITE } else { 0x00 };
    colors[LOGO_ACCENT as usize] = theme().accent;
}

/// Draw a part of a row of the wallpaper, scaled to the given size. With
/// true_sky, the sky is left as TRUE_SKY, for the screen to draw it with
/// all its colors (see gui_wallpaper_sky_row).
pub unsafe fn gui_wallpaper_draw_row(dst: *mut u8, x: i32, y: i32, count: i32, size: Size, true_sky: bool) {
    let w = current();
    let s = STATE.get();
    let scene_y = y * SCENE_HEIGHT / size.height;
    let disc_x = w.disc_x * size.width / SCENE_WIDTH;
    let row = core::slice::from_raw_parts_mut(dst, count.max(0) as usize);

    for (i, px) in row.iter_mut().enumerate() {
        let x = x + i as i32;
        let scene_x = x * SCENE_WIDTH / size.width;
        let threshold = DITHER[(y & 7) as usize][(x & 7) as usize] as i32;

        let dx = (x - disc_x) * SCENE_HEIGHT / size.height;

        let (color, sky) = scene_color(w, &s.layer_tops, scene_x, scene_y, dx, threshold);
        *px = if sky && true_sky { super::fb::TRUE_SKY } else { COLOR_SLOTS[color] };
    }

    if gui_logo_visible == 0 || size.width < LOGO_MIN_WIDTH || y < LOGO_Y || y >= LOGO_Y + LOGO_H as i32 {
        return;
    }

    if !s.logo_ready {
        logo_build(s);
    }

    for lx in x.max(LOGO_X)..(x + count).min(LOGO_X + LOGO_W as i32) {
        let v = s.logo_mask[(y - LOGO_Y) as usize][(lx - LOGO_X) as usize];

        if v != LOGO_NONE {
            row[(lx - x) as usize] = s.logo_colors[v as usize];
        }
    }
}

pub fn gui_wallpaper_count() -> i32 {
    WALLPAPERS.len() as i32
}

pub fn gui_wallpaper_name(index: i32) -> *const c_char {
    WALLPAPERS[index as usize].name.as_ptr()
}

/// Put back the scene colors, after an app borrowed their palette slots
pub fn gui_wallpaper_restore_colors() {
    for (i, &rgb) in current().colors.iter().enumerate() {
        krn_vga_set_color(COLOR_SLOTS[i] as i32, rgb);
    }
}

/// Select the wallpaper and switch the whole OS to its colors
pub fn gui_wallpaper_set(index: i32) {
    let w = &WALLPAPERS[index as usize];
    let s = STATE.get();

    unsafe { gui_wallpaper_index = index };

    for (i, layer) in w.layers.iter().enumerate() {
        for x in 0..SCENE_WIDTH {
            s.layer_tops[i][x as usize] = layer_top(layer, x) as i16;
        }
    }

    gui_wallpaper_restore_colors();
    gui_theme_set(w.light, w.muted, w.surface, w.raised, w.border, w.accent);

    if w.classic {
        gui_theme_set_classic();
    }

    logo_set_colors(w);
}

/// A row of the sky with all its colors: its color away from the disc,
/// and where the glow around the disc starts
pub struct SkyRow {
    level: i32,
    dy: i32,
    pixel: u32,
}

/// The sky's level (in 256ths) to its color, as a pixel value
fn sky_pixel(w: &Wallpaper, level: i32) -> u32 {
    let level = level.clamp(0, SKY_STEPS * LEVELS * 256);
    let pos = level / LEVELS;
    let (i, f) = ((pos >> 8) as usize, (pos & 255) as u32);
    let (a, b) = (w.colors[i.min(SKY_STEPS as usize)], w.colors[(i + 1).min(SKY_STEPS as usize)]);
    let mix = |sh: u32| (((a >> sh) & 0xff) * (256 - f) + ((b >> sh) & 0xff) * f) / 256;

    crate::kernel::vga::pixel_value(mix(16) << 16 | mix(8) << 8 | mix(0))
}

pub fn gui_wallpaper_sky_row(y: i32, size: Size) -> SkyRow {
    let w = current();
    let fine_y = y * SCENE_HEIGHT * 256 / size.height.max(1);
    let level = fine_y * (SKY_STEPS * LEVELS) / w.horizon.max(1);
    let dy = fine_y / 256 - w.disc_y;

    SkyRow { level, dy, pixel: sky_pixel(w, level) }
}

/// The pixel value of the sky at x of that row
pub fn gui_wallpaper_sky_at(row: &SkyRow, x: i32, size: Size) -> u32 {
    let w = current();
    let glow = w.glow_r * w.glow_r;

    if row.dy * row.dy >= glow {
        return row.pixel;
    }

    let disc_x = w.disc_x * size.width / SCENE_WIDTH;
    let dx = (x - disc_x) * SCENE_HEIGHT / size.height.max(1);
    let dist = dx * dx + row.dy * row.dy;

    if dist >= glow {
        return row.pixel;
    }

    sky_pixel(w, row.level + ((GLOW_MAX * 256) as i64 * (glow - dist) as i64 / glow as i64) as i32)
}
