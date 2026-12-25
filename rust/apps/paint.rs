// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/paint.rs - Paint, a simple drawing app, part of GentleWorks
//
// A canvas of 480 x 300 pixels with 16 colors and 4 tools: a brush, lines,
// boxes and filling. Pictures are saved as 24-bit .bmp files, which most
// programs open. Like Pictures, the canvas has all its colors with 65536
// colors or more (see TRUE_PICTURE in gui/fb.rs); with 256 colors the 16
// colors are among them, with 16 they're only near.

use super::files::{self, SaveFor};
use crate::base::fat;
use crate::base::heap::{heap_alloc, heap_free};
use crate::base::key::{code, KEY_MOD_CTRL};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;
use crate::text;
use core::ffi::CStr;
use core::ptr::null_mut;

const CANVAS_W: i32 = 480;
const CANVAS_H: i32 = 300;
const CANVAS_PIXELS: usize = (CANVAS_W * CANVAS_H) as usize;

const PADDING: i32 = 6;
const BAR_Y: i32 = TITLE_BAR_HEIGHT + PADDING;
const BAR_H: i32 = 22;
const CANVAS_X: i32 = PADDING;
const CANVAS_Y: i32 = BAR_Y + BAR_H + PADDING;
const INFO_Y: i32 = CANVAS_Y + CANVAS_H + PADDING;
const INFO_H: i32 = 8;
const WIDTH: i32 = CANVAS_W + 2 * PADDING;
const HEIGHT: i32 = INFO_Y + INFO_H + PADDING;

const TOOL_W: i32 = 46;
const SIZE_W: i32 = 20;
const GAP: i32 = 2;
const SIZES_X: i32 = CANVAS_X + 4 * (TOOL_W + GAP) + 4;
const SWATCHES_X: i32 = SIZES_X + 3 * (SIZE_W + GAP) + 4;
const SWATCH_W: i32 = 13;

const TOOLS: [&CStr; 4] = [c"Brush", c"Line", c"Box", c"Fill"];
const TOOL_KEYS: [u8; 4] = [code::B, code::L, code::R, code::F];
const SIZES: [&CStr; 3] = [c"S", c"M", c"L"];
const RADIUS: [i32; 3] = [0, 2, 5];

const BRUSH: usize = 0;
const LINE: usize = 1;
const BOX: usize = 2;
const FILL: usize = 3;

const COLORS: [u32; 16] = [
    0x000000, 0x808080, 0xc0c0c0, 0xffffff, 0x800000, 0xff0000, 0xff8000, 0xffff00, //
    0x008000, 0x00ff00, 0x008080, 0x00ffff, 0x000080, 0x0000ff, 0x800080, 0xff00ff,
];

const WHITE: u32 = 0xffffff;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 12>,
    tools: [Widget; 4],
    sizes: [Widget; 3],
    swatches: Widget,
    canvas: Widget,

    /// 0xRRGGBB, and a copy while a line or box is drawn
    pixels: *mut u32,
    backup: *mut u32,
    /// The nearest color index of each color, without 65536 colors or more
    cache: *mut [u8; 32768],

    tool: usize,
    size: usize,
    color: usize,

    drawing: bool,
    start: Point,
    last: Point,
    /// The part of the canvas a line or box covers, to put back
    preview: Option<Rect>,

    file_vol: i32,
    file_dir: u32,
    file_name: Text<64>,
    saved: bool,
    warning: files::Warning,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_paint;

pub static app_paint: AppState<App> = app(c"Paint", &raw const icon_paint, init_app);

fn canvas_rect() -> Rect {
    Rect::new(CANVAS_X, CANVAS_Y, CANVAS_W, CANVAS_H)
}

fn whole() -> Rect {
    Rect::new(0, 0, CANVAS_W, CANVAS_H)
}

fn union(a: Rect, b: Rect) -> Rect {
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    let (x1, y1) = ((a.x + a.width).max(b.x + b.width), (a.y + a.height).max(b.y + b.height));
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Clip a rect to the canvas
fn clip(r: Rect) -> Rect {
    let (x0, y0) = (r.x.max(0), r.y.max(0));
    let (x1, y1) = ((r.x + r.width).min(CANVAS_W), (r.y + r.height).min(CANVAS_H));
    Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
}

impl State {
    fn px(&self) -> &mut [u32] {
        unsafe { core::slice::from_raw_parts_mut(self.pixels, CANVAS_PIXELS) }
    }

    fn color_rgb(&self) -> u32 {
        COLORS[self.color]
    }

    fn index_of(&self, rgb: u32) -> u8 {
        super::pictures::nearest(rgb, unsafe { &mut *self.cache })
    }
}

/// Put a part of the canvas on the screen
fn show(a: &mut State, r: Rect) {
    let r = clip(r);

    if r.width == 0 || r.height == 0 {
        return;
    }

    // With all the colors, the screen takes them from the pixels
    if !gui_fb_true_color() {
        for y in r.y..r.y + r.height {
            for x in r.x..r.x + r.width {
                let rgb = a.px()[(y * CANVAS_W + x) as usize];
                let index = a.index_of(rgb);
                a.win.pixel(CANVAS_X + x, CANVAS_Y + y, index);
            }
        }
    }

    a.win.render(Rect::new(CANVAS_X + r.x, CANVAS_Y + r.y, r.width, r.height));
}

fn draw_canvas(a: &mut State) {
    let r = canvas_rect();

    if gui_fb_true_color() {
        a.win.rect(r, TRUE_PICTURE);
        gui_fb_set_picture(a.win.win(), r.x, r.y, CANVAS_W, CANVAS_H, a.pixels);
    }

    show(a, whole());
}

fn draw_swatches(a: &mut State) {
    let t = theme();

    for (i, &rgb) in COLORS.iter().enumerate() {
        let r = Rect::new(SWATCHES_X + i as i32 * SWATCH_W, BAR_Y, SWATCH_W - 1, BAR_H);
        let selected = i == a.color;
        let index = a.index_of(rgb);

        a.win.rect(r, if selected { t.widget_fg } else { t.border });
        a.win.rect(Rect::new(r.x + 2, r.y + 2, r.width - 4, r.height - 4), index);
    }

    a.win.render(Rect::new(SWATCHES_X, BAR_Y, 16 * SWATCH_W, BAR_H));
}

fn draw_info(a: &mut State) {
    let t = theme();
    let r = Rect::new(CANVAS_X, INFO_Y, CANVAS_W, INFO_H);
    let name = if a.file_name.as_bytes().is_empty() { "New picture" } else { core::str::from_utf8(a.file_name.as_bytes()).unwrap_or("") };
    let mark = if a.saved { "" } else { "*" };
    let info = text!(80, "{}{}   B L R F: Tools  1 2 3: Sizes  Ctrl+N: New", name, mark);

    a.win.rect(r, t.widget_bg);
    a.win.text_cl(r, 0, font_8x8(), info.as_cstr(), t.widget_fg, t.widget_bg);
    a.win.render(r);
}

fn select(a: &mut State) {
    for (i, w) in a.tools.iter_mut().enumerate() {
        w.active = (i == a.tool) as i32;
    }

    for (i, w) in a.sizes.iter_mut().enumerate() {
        w.active = (i == a.size) as i32;
    }

    unsafe {
        for w in a.tools.iter_mut().chain(a.sizes.iter_mut()) {
            gui_widget_draw(w);
        }
    }
}

// Drawing on the canvas

fn stamp(a: &mut State, cx: i32, cy: i32, rgb: u32) {
    let r = RADIUS[a.size];
    let px = a.px();

    for y in (cy - r).max(0)..=(cy + r).min(CANVAS_H - 1) {
        for x in (cx - r).max(0)..=(cx + r).min(CANVAS_W - 1) {
            let (dx, dy) = (x - cx, y - cy);

            if dx * dx + dy * dy <= r * r + r {
                px[(y * CANVAS_W + x) as usize] = rgb;
            }
        }
    }
}

/// A line of stamps, return the part of the canvas it covers
fn line(a: &mut State, p: Point, q: Point, rgb: u32) -> Rect {
    let (dx, dy) = ((q.x - p.x).abs(), -(q.y - p.y).abs());
    let (sx, sy) = (if p.x < q.x { 1 } else { -1 }, if p.y < q.y { 1 } else { -1 });
    let (mut x, mut y, mut err) = (p.x, p.y, dx + dy);

    loop {
        stamp(a, x, y, rgb);

        if x == q.x && y == q.y {
            break;
        }

        let e2 = 2 * err;

        if e2 >= dy {
            err += dy;
            x += sx;
        }

        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }

    let r = RADIUS[a.size];
    Rect::new(p.x.min(q.x) - r, p.y.min(q.y) - r, (p.x - q.x).abs() + 2 * r + 1, (p.y - q.y).abs() + 2 * r + 1)
}

fn draw_box(a: &mut State, p: Point, q: Point, rgb: u32) -> Rect {
    let (c, d) = (Point { x: q.x, y: p.y }, Point { x: p.x, y: q.y });

    line(a, p, c, rgb);
    line(a, c, q, rgb);
    line(a, q, d, rgb);
    line(a, d, p, rgb);

    let r = RADIUS[a.size];
    Rect::new(p.x.min(q.x) - r, p.y.min(q.y) - r, (p.x - q.x).abs() + 2 * r + 1, (p.y - q.y).abs() + 2 * r + 1)
}

/// Fill the area of one color around a point, a row at a time
fn fill(a: &mut State, p: Point, rgb: u32) {
    let px = a.px();
    let old = px[(p.y * CANVAS_W + p.x) as usize];

    if old == rgb {
        return;
    }

    const STACK_MAX: usize = 16384;
    let stack = unsafe { heap_alloc(STACK_MAX * 4, c"Paint fill".as_ptr() as *const u8, 0) } as *mut u32;

    if stack.is_null() {
        return;
    }

    let stack = unsafe { core::slice::from_raw_parts_mut(stack, STACK_MAX) };
    let mut n = 1;
    stack[0] = (p.y as u32) << 16 | p.x as u32;

    while n > 0 {
        n -= 1;
        let (x, y) = ((stack[n] & 0xffff) as i32, (stack[n] >> 16) as i32);
        let row = (y * CANVAS_W) as usize;

        if px[row + x as usize] != old {
            continue;
        }

        let mut x0 = x;

        while x0 > 0 && px[row + x0 as usize - 1] == old {
            x0 -= 1;
        }

        let mut x1 = x;

        while x1 < CANVAS_W - 1 && px[row + x1 as usize + 1] == old {
            x1 += 1;
        }

        for xx in x0..=x1 {
            px[row + xx as usize] = rgb;
        }

        // The rows above and below, once for each run of the old color
        for ny in [y - 1, y + 1] {
            if !(0..CANVAS_H).contains(&ny) {
                continue;
            }

            let nrow = (ny * CANVAS_W) as usize;
            let mut in_run = false;

            for xx in x0..=x1 {
                let same = px[nrow + xx as usize] == old;

                if same && !in_run && n < STACK_MAX {
                    stack[n] = (ny as u32) << 16 | xx as u32;
                    n += 1;
                }

                in_run = same;
            }
        }
    }

    unsafe { heap_free(stack.as_mut_ptr() as *mut u8) };
}

fn to_canvas(pos: Point) -> Point {
    Point { x: (pos.x - CANVAS_X).clamp(0, CANVAS_W - 1), y: (pos.y - CANVAS_Y).clamp(0, CANVAS_H - 1) }
}

/// Put back the canvas under the last line or box
fn undo_preview(a: &mut State) -> Option<Rect> {
    let r = clip(a.preview.take()?);

    for y in r.y..r.y + r.height {
        let at = (y * CANVAS_W + r.x) as usize;
        unsafe { core::ptr::copy_nonoverlapping(a.backup.add(at), a.pixels.add(at), r.width as usize) };
    }

    Some(r)
}

fn shape(a: &mut State, to: Point) {
    let old = undo_preview(a);
    let rgb = a.color_rgb();
    let r = if a.tool == LINE { line(a, a.start, to, rgb) } else { draw_box(a, a.start, to, rgb) };

    a.preview = Some(r);
    show(a, old.map_or(r, |o| union(o, r)));
}

fn changed(a: &mut State) {
    a.warning.clear();

    if a.saved {
        a.saved = false;
        draw_info(a);
    }
}

unsafe extern "C" fn on_canvas_down(_: *mut Widget, _: Event, pos: Point) {
    let a = STATE.get();
    let p = to_canvas(pos);
    let rgb = a.color_rgb();

    a.drawing = true;
    a.start = p;
    a.last = p;

    match a.tool {
        BRUSH => {
            let r = line(a, p, p, rgb);
            show(a, r);
        }
        LINE | BOX => {
            core::ptr::copy_nonoverlapping(a.pixels, a.backup, CANVAS_PIXELS);
            a.preview = None;
            shape(a, p);
        }
        FILL => {
            fill(a, p, rgb);
            show(a, whole());
        }
        _ => {}
    }

    changed(a);
}

unsafe extern "C" fn on_canvas_move(_: *mut Widget, _: Event, pos: Point) {
    let a = STATE.get();

    if !a.drawing {
        return;
    }

    let p = to_canvas(pos);

    match a.tool {
        BRUSH => {
            let r = line(a, a.last, p, a.color_rgb());
            show(a, r);
        }
        LINE | BOX => shape(a, p),
        _ => {}
    }

    a.last = p;
}

unsafe extern "C" fn on_canvas_up(_: *mut Widget, _: Event, _: Point) {
    let a = STATE.get();
    a.drawing = false;
    a.preview = None;
}

unsafe extern "C" fn on_swatch_down(_: *mut Widget, _: Event, pos: Point) {
    let a = STATE.get();
    a.color = ((pos.x - SWATCHES_X) / SWATCH_W).clamp(0, 15) as usize;
    draw_swatches(a);
}

unsafe extern "C" fn on_tool_up(widget: *mut Widget, event: Event, pos: Point) {
    let a = STATE.get();
    gui_button_on_pointer_up(widget, event, pos);
    a.tool = (*widget).tag1 as usize;
    select(a);
}

unsafe extern "C" fn on_size_up(widget: *mut Widget, event: Event, pos: Point) {
    let a = STATE.get();
    gui_button_on_pointer_up(widget, event, pos);
    a.size = (*widget).tag1 as usize;
    select(a);
}

// Files

/// The canvas as a 24-bit .bmp, bottom row first
fn to_bmp(a: &State, out: &mut [u8]) {
    let row = (CANVAS_W * 3) as usize;
    let size = 54 + row * CANVAS_H as usize;
    let put32 = |out: &mut [u8], at: usize, v: u32| out[at..at + 4].copy_from_slice(&v.to_le_bytes());

    out[..54].fill(0);
    out[0..2].copy_from_slice(b"BM");
    put32(out, 2, size as u32);
    put32(out, 10, 54);
    put32(out, 14, 40);
    put32(out, 18, CANVAS_W as u32);
    put32(out, 22, CANVAS_H as u32);
    out[26] = 1; // Planes
    out[28] = 24; // Bits per pixel
    put32(out, 34, (row * CANVAS_H as usize) as u32);
    put32(out, 38, 2835); // 72 dpi
    put32(out, 42, 2835);

    for y in 0..CANVAS_H as usize {
        let dst = 54 + (CANVAS_H as usize - 1 - y) * row;

        for x in 0..CANVAS_W as usize {
            let rgb = a.px()[y * CANVAS_W as usize + x];
            out[dst + 3 * x] = rgb as u8;
            out[dst + 3 * x + 1] = (rgb >> 8) as u8;
            out[dst + 3 * x + 2] = (rgb >> 16) as u8;
        }
    }
}

/// Returns whether it was saved
fn save(a: &mut State, vol: usize, dir: u32, name: &[u8]) -> bool {
    let size = 54 + (CANVAS_W * 3 * CANVAS_H) as usize;
    let buf = unsafe { heap_alloc(size, c"Paint file".as_ptr() as *const u8, 0) };

    if buf.is_null() {
        unsafe { crate::status!(c"Not enough memory to save") };
        return false;
    }

    let out = unsafe { core::slice::from_raw_parts_mut(buf, size) };
    to_bmp(a, out);

    let result = fat::write_file(vol, dir, name, out);
    unsafe { heap_free(buf) };

    let saved = result.is_ok();

    match result {
        Ok(()) => {
            a.saved = true;
            a.file_vol = vol as i32;
            a.file_dir = dir;
            a.file_name.clear();
            name.iter().for_each(|&c| a.file_name.push(c));

            let msg = text!(80, "Saved {}", core::str::from_utf8(name).unwrap_or("the file"));
            unsafe { crate::status!(c"%s", msg.ptr()) };
            unsafe { files::refresh() };
        }
        Err(why) => {
            let msg = text!(80, "Not saved: {}", why);
            unsafe { crate::status!(c"%s", msg.ptr()) };
        }
    }

    draw_info(a);
    saved
}

/// Called by the Save dialog, .bmp is added to a name without extension
pub fn save_as(vol: usize, dir: u32, name: &[u8]) -> bool {
    if !STATE.is_open() {
        unsafe { crate::status!(c"Paint was closed, there is nothing to save") };
        return false;
    }

    let a = STATE.get();
    let mut full = Text::<72>::new();

    name.iter().for_each(|&c| full.push(c));

    if !name.contains(&b'.') {
        b".bmp".iter().for_each(|&c| full.push(c));
    }

    save(a, vol, dir, full.as_bytes())
}

/// Edit a picture from Pictures: Paint opens with it at the top left,
/// made smaller if it's bigger than the canvas
pub unsafe fn edit(pixels: *const u32, width: i32, height: i32) {
    if STATE.is_open() {
        let a = STATE.get();

        // Pictures is still on top, for the second E
        if !a.saved && !a.warning.again(files::LOSE_OPEN, c"Paint has an unsaved drawing  \xb3  E again to lose it") {
            return;
        }
    }

    gui_launch_app(app_paint.get());

    if !STATE.is_open() {
        return;
    }

    let a = STATE.get();

    // Keep the shape: the side which is too big the most decides
    let (w, h) = if width <= CANVAS_W && height <= CANVAS_H {
        (width, height)
    } else if width * CANVAS_H > height * CANVAS_W {
        (CANVAS_W, (height * CANVAS_W / width).max(1))
    } else {
        ((width * CANVAS_H / height).max(1), CANVAS_H)
    };

    let px = a.px();
    px.fill(WHITE);

    for y in 0..h {
        for x in 0..w {
            px[(y * CANVAS_W + x) as usize] = *pixels.add(((y * height / h) * width + x * width / w) as usize);
        }
    }

    a.file_vol = -1;
    a.file_name.clear();
    a.saved = false;
    draw_info(a);
    show(a, whole());
}

// The window

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();
    let key = event.key_code();
    let mods = event.key_mods();

    if key == code::F12 {
        if fat::drives() == 0 {
            crate::status!(c"Not saved: no FAT disk found");
        } else {
            files::save_dialog(a.file_name.as_bytes(), SaveFor::Paint);
        }

        return;
    }

    if mods & KEY_MOD_CTRL != 0 {
        match key {
            code::S if a.file_vol < 0 => {
                if fat::drives() == 0 {
                    crate::status!(c"Not saved: no FAT disk found");
                } else {
                    files::save_dialog(a.file_name.as_bytes(), SaveFor::Paint);
                }
            }
            code::S => {
                let name = a.file_name;
                save(a, a.file_vol as usize, a.file_dir, name.as_bytes());
            }
            code::O => gui_launch_app(files::app_files.get()),
            code::N if a.saved || a.warning.again(files::LOSE_NEW, c"The drawing is not saved  \xb3  Ctrl+N again to lose it") => {
                a.px().fill(WHITE);
                a.file_vol = -1;
                a.file_name.clear();
                a.saved = true;
                draw_info(a);
                show(a, whole());
                crate::status!(c"New picture");
            }
            _ => {}
        }

        return;
    }

    if let Some(t) = TOOL_KEYS.iter().position(|&k| k == key) {
        a.tool = t;
        select(a);
    } else if (code::N1..=code::N3).contains(&key) {
        a.size = (key - code::N1) as usize;
        select(a);
    }
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        let hint = if fb_planar() { c"Ctrl+S: Save  F12: Save as .bmp - best with 256 colors or more" } else { c"Ctrl+S: Save  F12: Save as .bmp" };
        crate::status!(c"%s", hint.as_ptr());
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    draw_swatches(a);
    draw_canvas(a);
    draw_info(a);
    a.win.render_all();
}

unsafe fn free(a: &mut State) {
    for p in [a.pixels as *mut u8, a.backup as *mut u8, a.cache as *mut u8] {
        if !p.is_null() {
            heap_free(p);
        }
    }

    a.pixels = null_mut();
    a.backup = null_mut();
    a.cache = null_mut();
}

/// Whether a restart would lose the drawing
pub fn unsaved() -> bool {
    STATE.is_open() && !STATE.get().saved
}

unsafe extern "C" fn close_window(window: *mut Window) {
    let a = STATE.get();

    if !a.saved && !a.warning.again(files::LOSE_CLOSE, c"The drawing is not saved  \xb3  Close again to lose it") {
        return;
    }

    gui_fb_set_picture(window, 0, 0, 0, 0, null_mut());
    free(a);
    STATE.close(window, &app_paint);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Paint app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.pixels = heap_alloc(CANVAS_PIXELS * 4, c"Paint canvas".as_ptr() as *const u8, 0) as *mut u32;
    a.backup = heap_alloc(CANVAS_PIXELS * 4, c"Paint copy".as_ptr() as *const u8, 0) as *mut u32;
    a.cache = heap_alloc(32768, c"Paint colors".as_ptr() as *const u8, 0) as *mut [u8; 32768];

    if a.pixels.is_null() || a.backup.is_null() || a.cache.is_null() {
        free(a);
        let w = a.win.win();
        STATE.close(w, &app_paint);
        return E_NOT_ENOUGH_MEMORY;
    }

    a.px().fill(WHITE);
    a.tool = BRUSH;
    a.size = 1;
    a.color = 0;
    a.file_vol = -1;
    a.saved = true;

    a.win.init(WIDTH, HEIGHT, c"Paint");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_active_change = Some(on_active_change);

    for (i, w) in a.tools.iter_mut().enumerate() {
        gui_button_init(w);
        w.rect = Rect::new(CANVAS_X + i as i32 * (TOOL_W + GAP), BAR_Y, TOOL_W, BAR_H);
        w.label = TOOLS[i].as_ptr();
        w.font = font_8x8();
        w.tag1 = i as i32;
        w.on_pointer_up = Some(on_tool_up);
        a.win.add(w);
    }

    for (i, w) in a.sizes.iter_mut().enumerate() {
        gui_button_init(w);
        w.rect = Rect::new(SIZES_X + i as i32 * (SIZE_W + GAP), BAR_Y, SIZE_W, BAR_H);
        w.label = SIZES[i].as_ptr();
        w.font = font_8x8();
        w.tag1 = i as i32;
        w.on_pointer_up = Some(on_size_up);
        a.win.add(w);
    }

    a.swatches.rect = Rect::new(SWATCHES_X, BAR_Y, 16 * SWATCH_W, BAR_H);
    a.swatches.on_pointer_down = Some(on_swatch_down);
    a.win.add(&mut a.swatches);

    a.canvas.rect = canvas_rect();
    a.canvas.press_sticky = 1;
    a.canvas.on_pointer_down = Some(on_canvas_down);
    a.canvas.on_pointer_move = Some(on_canvas_move);
    a.canvas.on_pointer_up = Some(on_canvas_up);
    a.win.add(&mut a.canvas);

    select(a);
    app_paint.get().main_window = a.win.win();

    E_OK
}
