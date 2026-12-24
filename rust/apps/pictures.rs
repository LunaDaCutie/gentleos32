// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/pictures.rs - Pictures app: shows .bmp files
//
// A picture opened in Files is made smaller to fit, if it's big. With
// more than 256 colors it's shown with all its colors (see TRUE_PICTURE
// in gui/fb.rs), else with the nearest of the colors there are.

use crate::base::heap::{heap_alloc, heap_free};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::kernel::vga::COLORS;
use crate::os::AppState;
use crate::text;
use core::ffi::CStr;
use core::ptr::null_mut;

const PADDING: i32 = 6;
const MAX_WIDTH: i32 = 600;
const MAX_HEIGHT: i32 = 400;
const MIN_WIDTH: i32 = 200;
const EMPTY_HEIGHT: i32 = 40;
const PIXELS_MAX: usize = ((MAX_WIDTH + 2 * PADDING) * (TITLE_BAR_HEIGHT + MAX_HEIGHT + 2 * PADDING)) as usize;
const SIZE_MAX: i32 = 8192;

struct State {
    win: AppWindow<PIXELS_MAX, 2>,
    picture: Picture,
}

/// A picture, made to fit: its 0xRRGGBB pixels on the heap, its size,
/// and the size and name of the file's
#[derive(Clone, Copy)]
struct Picture {
    pixels: *mut u32,
    width: i32,
    height: i32,
    file_width: i32,
    file_height: i32,
    name: [u8; 32],
}

const NO_PICTURE: Picture = Picture { pixels: null_mut(), width: 0, height: 0, file_width: 0, file_height: 0, name: [0; 32] };

static STATE: AppSlot<State> = AppSlot::new();

/// The picture for the window about to open
static NEXT: AppState<Picture> = AppState::new(NO_PICTURE);

use crate::data::icon_pictures;

pub static app_pictures: AppState<App> = app(c"Pictures", &raw const icon_pictures, init_app);

fn le16(d: &[u8], at: usize) -> u32 {
    d[at] as u32 | (d[at + 1] as u32) << 8
}

fn le32(d: &[u8], at: usize) -> u32 {
    le16(d, at) | le16(d, at + 2) << 16
}

/// An uncompressed .bmp file, with 1, 4, 8, 16, 24 or 32 bits per pixel
struct Bmp<'a> {
    data: &'a [u8],
    width: usize,
    height: usize,
    bpp: usize,
    offset: usize,
    stride: usize,
    bottom_up: bool,
    palette: usize,
    colors: usize,
    green_6: bool,
}

impl Bmp<'_> {
    fn parse(d: &[u8]) -> Result<Bmp<'_>, &'static CStr> {
        if d.len() < 54 || &d[0..2] != b"BM" || le32(d, 14) < 40 {
            return Err(c"%s is not a .bmp file");
        }

        let (width, height) = (le32(d, 18) as i32, le32(d, 22) as i32);
        let bpp = le16(d, 28) as usize;
        let compression = le32(d, 30);

        if !matches!(bpp, 1 | 4 | 8 | 16 | 24 | 32) || !(compression == 0 || (compression == 3 && bpp >= 16)) {
            return Err(c"%s: only uncompressed pictures are shown");
        }

        if width <= 0 || height == 0 || width > SIZE_MAX || height.unsigned_abs() > SIZE_MAX as u32 {
            return Err(c"%s is too big to show");
        }

        let (w, h) = (width as usize, height.unsigned_abs() as usize);
        let stride = (w * bpp).div_ceil(32) * 4;
        let offset = le32(d, 10) as usize;

        if offset > d.len() || stride * h > d.len() - offset {
            return Err(c"%s is cut short");
        }

        let used = le32(d, 46) as usize;
        let green_6 = compression == 3 && bpp == 16 && d.len() >= 62 && le32(d, 58) == 0x7e0;

        Ok(Bmp {
            data: d,
            width: w,
            height: h,
            bpp,
            offset,
            stride,
            bottom_up: height > 0,
            palette: (le32(d, 14) as usize).min(d.len()) + 14,
            colors: if used == 0 { 1 << bpp.min(8) } else { used.min(256) },
            green_6,
        })
    }

    fn color(&self, index: usize) -> u32 {
        let at = self.palette + 4 * index;

        if index >= self.colors || at + 3 > self.data.len() {
            return 0;
        }

        (self.data[at + 2] as u32) << 16 | (self.data[at + 1] as u32) << 8 | self.data[at] as u32
    }

    fn pixel(&self, x: usize, y: usize) -> u32 {
        let row = if self.bottom_up { self.height - 1 - y } else { y };
        let p = self.offset + row * self.stride;
        let d = self.data;

        match self.bpp {
            1 => self.color((d[p + x / 8] >> (7 - x % 8)) as usize & 1),
            4 => self.color((d[p + x / 2] >> if x % 2 == 0 { 4 } else { 0 }) as usize & 15),
            8 => self.color(d[p + x] as usize),
            16 => {
                let v = le16(d, p + 2 * x);
                let (r, g, b) = if self.green_6 {
                    ((v >> 11) & 31, (v >> 5) & 63, v & 31)
                } else {
                    ((v >> 10) & 31, ((v >> 5) & 31) << 1, v & 31)
                };
                (r << 3 | r >> 2) << 16 | (g << 2 | g >> 4) << 8 | (b << 3 | b >> 2)
            }
            _ => {
                let i = p + x * self.bpp / 8;
                (d[i + 2] as u32) << 16 | (d[i + 1] as u32) << 8 | d[i] as u32
            }
        }
    }
}

/// The picture at the size which fits, each pixel the average of the
/// ones it covers (at most 4 by 4 of them)
fn scale(b: &Bmp, max_w: i32, max_h: i32) -> Option<(*mut u32, i32, i32)> {
    let (w, h) = (b.width as i32, b.height as i32);
    let (dw, dh) = if w <= max_w && h <= max_h {
        (w, h)
    } else if w * max_h > h * max_w {
        (max_w, (h * max_w / w).max(1))
    } else {
        ((w * max_h / h).max(1), max_h)
    };

    let pixels = unsafe { heap_alloc((dw * dh * 4) as usize, c"Picture".as_ptr() as *const u8, 0) } as *mut u32;

    if pixels.is_null() {
        return None;
    }

    for oy in 0..dh {
        let (y0, y1) = (oy * h / dh, ((oy + 1) * h / dh).max(oy * h / dh + 1));
        let ys = ((y1 - y0) / 4).max(1);

        for ox in 0..dw {
            let (x0, x1) = (ox * w / dw, ((ox + 1) * w / dw).max(ox * w / dw + 1));
            let xs = ((x1 - x0) / 4).max(1);
            let (mut r, mut g, mut bl, mut n) = (0, 0, 0, 0);

            for y in (y0..y1).step_by(ys as usize) {
                for x in (x0..x1).step_by(xs as usize) {
                    let c = b.pixel(x as usize, y as usize);
                    r += c >> 16;
                    g += (c >> 8) & 0xff;
                    bl += c & 0xff;
                    n += 1;
                }
            }

            unsafe { *pixels.add((oy * dw + ox) as usize) = (r / n) << 16 | (g / n) << 8 | bl / n };
        }
    }

    Some((pixels, dw, dh))
}

/// The nearest of the colors there are: those the VGA card starts with,
/// with 256 colors, as the first 16 change with the wallpaper
pub fn nearest(rgb: u32, cache: &mut [u8; 32768]) -> u8 {
    let key = ((rgb >> 9) & 0x7c00 | (rgb >> 6) & 0x3e0 | (rgb >> 3) & 0x1f) as usize;

    if cache[key] != 0 {
        return cache[key];
    }

    let range = if fb_planar() { 1..16 } else { 16..248 };
    let colors = COLORS.get();
    let dist = |c: u32| {
        let d = |sh: u32| ((rgb >> sh) & 0xff) as i32 - ((c >> sh) & 0xff) as i32;
        let (r, g, b) = (d(16), d(8), d(0));
        3 * r * r + 6 * g * g + b * b
    };

    let best = range.min_by_key(|&i| dist(colors[i])).unwrap_or(15) as u8;
    let best = if best == 0 { 16 } else { best };
    cache[key] = best;
    best
}

fn image_rect(a: &State) -> Rect {
    let x = (a.win.surface.size.width - a.picture.width) / 2;
    Rect::new(x, TITLE_BAR_HEIGHT + PADDING, a.picture.width, a.picture.height)
}

fn draw_picture(a: &mut State) {
    let p = a.picture;
    let r = image_rect(a);

    if gui_fb_true_color() {
        a.win.rect(r, TRUE_PICTURE);
        gui_fb_set_picture(a.win.win(), r.x, r.y, p.width, p.height, p.pixels);
        return;
    }

    let cache = unsafe { heap_alloc(32768, c"Colors".as_ptr() as *const u8, 0) } as *mut [u8; 32768];

    if cache.is_null() {
        return;
    }

    // Ordered dithering, so that gradients don't become bands
    const BAYER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let spread = if fb_planar() { 0 } else { 3 };

    for y in 0..p.height {
        for x in 0..p.width {
            let rgb = unsafe { *p.pixels.add((y * p.width + x) as usize) };
            let d = (BAYER[(y & 3) as usize][(x & 3) as usize] * 2 - 15) * spread;
            let c = |sh: u32| (((rgb >> sh) & 0xff) as i32 + d).clamp(0, 255) as u32;
            a.win.pixel(r.x + x, r.y + y, nearest(c(16) << 16 | c(8) << 8 | c(0), unsafe { &mut *cache }));
        }
    }

    unsafe { heap_free(cache as *mut u8) };
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();
    let t = theme();

    a.win.draw_frame(t.widget_bg);

    if a.picture.pixels.is_null() {
        let r = Rect::new(0, TITLE_BAR_HEIGHT, a.win.surface.size.width, EMPTY_HEIGHT);
        a.win.text_cc(r, font_8x8(), c"Open a .bmp file in Files", t.widget_fg, t.widget_bg);
    } else {
        draw_picture(a);
    }

    a.win.render_all();
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    let a = STATE.get();

    if (*window).active != 0 && !a.picture.pixels.is_null() {
        let name = CStr::from_bytes_until_nul(&a.picture.name).unwrap_or(c"");
        let hint = if gui_fb_true_color() { c" - E: Edit in Paint" } else { c" - E: Edit in Paint - best with 65536 colors or more" };
        crate::status!(c"%s, %u x %u%s", name.as_ptr(), a.picture.file_width as u32, a.picture.file_height as u32, hint.as_ptr());
    }
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();
    let p = a.picture;

    if event.key_code() == crate::base::key::code::E && event.key_mods() == 0 && !p.pixels.is_null() {
        super::paint::edit(p.pixels, p.width, p.height);
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    let a = STATE.get();
    gui_fb_set_picture(window, 0, 0, 0, 0, null_mut());

    if !a.picture.pixels.is_null() {
        heap_free(a.picture.pixels as *mut u8);
    }

    STATE.close(window, &app_pictures);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Pictures app") else {
        let next = NEXT.get();

        if !next.pixels.is_null() {
            heap_free(next.pixels as *mut u8);
            *next = NO_PICTURE;
        }

        return E_NOT_ENOUGH_MEMORY;
    };

    a.picture = *NEXT.get();
    *NEXT.get() = NO_PICTURE;

    let (w, h) = if a.picture.pixels.is_null() {
        (MIN_WIDTH + 2 * PADDING, TITLE_BAR_HEIGHT + EMPTY_HEIGHT)
    } else {
        ((a.picture.width + 2 * PADDING).max(MIN_WIDTH), TITLE_BAR_HEIGHT + a.picture.height + 2 * PADDING)
    };

    a.win.init(w, h, c"Pictures");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_close = Some(close_window);
    a.win.window.on_key_down = Some(on_key_down);
    app_pictures.get().main_window = a.win.win();

    E_OK
}

/// Open a .bmp file from Files, in a window of its size
pub unsafe fn open_bmp(name: &[u8], data: &[u8]) {
    let cname = text!(32, "{}", core::str::from_utf8(&name[..name.len().min(31)]).unwrap_or("Picture"));

    let bmp = match Bmp::parse(data) {
        Ok(b) => b,
        Err(why) => {
            crate::status!(why, cname.ptr());
            return;
        }
    };

    // As big as the screen allows, below the status bar and above the panel
    let screen = wm_container();
    let max_w = MAX_WIDTH.min(screen.width - 2 * PADDING - 8);
    let max_h = MAX_HEIGHT.min(screen.height - TITLE_BAR_HEIGHT - 2 * PADDING - 8);

    let Some((pixels, width, height)) = scale(&bmp, max_w, max_h) else {
        crate::status!(c"Not enough memory to show %s", cname.ptr());
        return;
    };

    // A window of the new size: the old one goes
    if STATE.is_open() {
        close_window(STATE.get().win.win());
    }

    let mut picture = Picture { pixels, width, height, file_width: bmp.width as i32, file_height: bmp.height as i32, name: [0; 32] };
    let n = name.len().min(31);
    picture.name[..n].copy_from_slice(&name[..n]);
    *NEXT.get() = picture;

    gui_launch_app(app_pictures.get());

    let next = NEXT.get();

    if !next.pixels.is_null() {
        heap_free(next.pixels as *mut u8);
        *next = NO_PICTURE;
    }
}
