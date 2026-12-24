// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/mod.rs - The GUI (was gui/ in C)
//
// The structs of the GUI, which keep the layout they had in C, and helpers
// for what every app does the same way: a window with a title bar and a
// close button, its state on the heap, and short texts to show. The rest
// is in the modules below.

#![allow(dead_code)]

pub mod config;
mod fb;
pub mod main;
mod panel;
mod rect;
mod splash;
pub mod status;
mod surface;
mod theme;
pub mod wallpaper;
mod widget;
mod wm;

pub use main::{app_at, app_count, gui_launch_app, gui_main};
pub use rect::*;
pub use surface::*;
pub use theme::{gui_theme_set, gui_theme_set_classic};
pub use wallpaper::*;
pub use widget::*;
pub use fb::{gui_fb_set_picture, gui_fb_true_color, TRUE_PICTURE};
pub use wm::{gui_wm_add_window, gui_wm_redraw_all, gui_wm_remove_window, gui_wm_render_window_region, gui_wm_top_window, wm_container};

use crate::kernel::event::Event;
use crate::os::AppState;
use core::ffi::{c_char, CStr};
use core::ptr::{null, null_mut};

pub const TITLE_BAR_HEIGHT: i32 = 24;
pub const PANEL_HEIGHT: i32 = 24;
pub const STATUS_HEIGHT: i32 = 24;
pub const TICK_FREQUENCY: u32 = 100;

pub const E_OK: i32 = 0;
pub const E_NOT_ENOUGH_MEMORY: i32 = 1;
pub const E_TOO_MANY_WINDOWS: i32 = 2;

pub const VERSION: &CStr = c"R0.0.11b";
pub const CREDIT_NAME: &str = "Luna";
pub const CREDIT_ORIGINAL: &str = "luke8086";

/// Width of a grid of cells with 1 pixel between them, and a border
pub const fn grid_size_spaced(cell: i32, count: i32, border: i32) -> i32 {
    cell * count + count - 1 + 2 * border
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect { x, y, width, height }
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.x + self.width && p.y < self.y + self.height
    }

    pub fn pos(&self) -> Point {
        Point { x: self.x, y: self.y }
    }
}

#[repr(C)]
pub struct Font {
    pub size: Size,
    pub name: *const c_char,
    pub pixels: *const u8,
}

#[repr(C)]
pub struct Bitmap {
    pub size: Size,
    pub bpp: i32,
    pub pitch: i32,
    pub foreground: i32,
    pub alpha: i32,
    pub pixels: *const u8,
}

// Fonts and bitmaps are only read, see build/data.rs
unsafe impl Sync for Font {}
unsafe impl Sync for Bitmap {}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Surface {
    pub size: Size,
    pub pitch: i32,
    pub pixels: *mut u8,
}

pub type WidgetFn = Option<unsafe extern "C" fn(*mut Widget)>;
pub type WidgetPointerFn = Option<unsafe extern "C" fn(*mut Widget, Event, Point)>;
pub type WindowFn = Option<unsafe extern "C" fn(*mut Window)>;
pub type WindowEventFn = Option<unsafe extern "C" fn(*mut Window, Event)>;

#[repr(C)]
pub struct Widget {
    pub window: *mut Window,
    pub rect: Rect,

    pub tag1: i32,
    pub tag2: i32,
    pub data: *mut u8,

    pub active: i32,
    pub press_on_move_in: i32,
    pub press_sticky: i32,
    pub hidden: i32,
    pub hide_border: i32,
    pub hoverable: i32,
    pub hovered: i32,

    pub draw: WidgetFn,
    pub on_pointer_down: WidgetPointerFn,
    pub on_pointer_up: WidgetPointerFn,
    pub on_pointer_out: WidgetPointerFn,
    pub on_pointer_move: WidgetPointerFn,
    pub on_pointer_alt: WidgetPointerFn,

    pub label: *const c_char,
    pub font: *mut Font,
    pub bitmap: *mut Bitmap,
}

#[repr(C)]
pub struct Window {
    pub rect: Rect,
    pub surface: *mut Surface,

    pub visible: i32,
    pub active: i32,

    pub title: *const c_char,

    pub widgets: *mut *mut Widget,
    pub widgets_count: usize,
    pub widgets_capacity: usize,
    pub pressed_widget: *mut Widget,

    pub render_region: Option<unsafe extern "C" fn(*mut Window, Rect)>,
    pub draw: WindowFn,
    pub on_pointer: WindowEventFn,
    pub on_key_down: WindowEventFn,
    pub on_key_up: WindowEventFn,
    pub on_tick: WindowFn,
    pub on_active_change: WindowFn,
    pub on_close: WindowFn,
    /// The mouse wheel turned over the window, by steps, more than 0 toward the user
    pub on_wheel: Option<unsafe extern "C" fn(*mut Window, i32)>,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Grid {
    pub cell_width: i32,
    pub cell_height: i32,
    pub cols: i32,
    pub rows: i32,
    pub border: i32,
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GridPos {
    pub col: i32,
    pub row: i32,
}

#[repr(C)]
pub struct ListWidget {
    pub widget: Widget,
    pub grid: Grid,

    pub item_count: i32,
    pub page_size: i32,
    pub page_count: i32,
    pub cur_page: i32,
    pub cur_index: i32,

    pub get_label: Option<unsafe extern "C" fn(*mut ListWidget, i32) -> *const c_char>,
    pub get_right_label: Option<unsafe extern "C" fn(*mut ListWidget, i32) -> *const c_char>,
    pub on_select: Option<unsafe extern "C" fn(*mut ListWidget, i32)>,
}

#[repr(C)]
pub struct ProgressBar {
    pub widget: Widget,

    pub max_value: i32,
    pub cur_value: i32,

    pub _last_fill_width: i32,

    pub on_pointer_down: Option<unsafe extern "C" fn(*mut ProgressBar, i32)>,
}

/// app_st in C, what the launcher knows about an app
#[repr(C)]
pub struct App {
    pub name: *const c_char,
    pub icon: *const Bitmap,
    pub main_window: *mut Window,
    pub init: Option<unsafe extern "C" fn() -> i32>,
}

/// gui_theme_st in C, the colors of the current theme
#[repr(C)]
pub struct Theme {
    pub widget_bg: u8,
    pub widget_fg: u8,
    pub widget_sel_bg: u8,
    pub widget_sel_fg: u8,
    pub title_act_bg: u8,
    pub title_act_fg: u8,
    pub title_inact_fg: u8,
    pub title_sel_bg: u8,
    pub title_sel_fg: u8,
    pub alert_fg: u8,
    pub border: u8,
    pub card_front_bg: u8,
    pub hover_bg: u8,
    pub press_bg: u8,
    pub press_fg: u8,
    pub accent: u8,
    pub accent_fg: u8,
    pub icon_fg: u8,

    pub card_back_bg_1: u8,
    pub card_back_bg_2: u8,
    pub card_red_fg: u8,
    pub card_black_fg: u8,
    pub card_sel_bg: u8,
    pub card_sel_fg: u8,
    pub mj_face_bg: u8,
    pub mj_face_fg: u8,
    pub mj_face_sel_bg: u8,
    pub mj_face_sel_fg: u8,
    pub mj_edge: u8,
    pub snake_floor: u8,
    pub snake_wall: u8,
    pub snake_snake: u8,
    pub snake_fruit: u8,
    pub tetris_block: u8,
    pub piano_key_black: u8,
    pub piano_key_white: u8,
    pub piano_key_sel: u8,
}

/// The colors of the current theme
pub fn theme() -> &'static Theme {
    theme::THEME.get()
}

/// The fonts, from build/data.rs. They are never changed, the pointer is
/// mutable only because the structs of the widgets have it so.
pub fn font(index: usize) -> *mut Font {
    &crate::data::fonts[index] as *const Font as *mut Font
}

pub fn font_8x16() -> *mut Font {
    font(0)
}

pub fn font_8x8() -> *mut Font {
    font(1)
}

pub fn font_5x8() -> *mut Font {
    font(2)
}

pub fn fb_planar() -> bool {
    crate::os::system_info().fb_planar != 0
}

/// An app, as a static the launcher finds by name, e.g. app_clock
pub const fn app(name: &'static CStr, icon: *const Bitmap, init: unsafe extern "C" fn() -> i32) -> AppState<App> {
    AppState::new(App { name: name.as_ptr(), icon, main_window: null_mut(), init: Some(init) })
}

/// A window with a title bar and a close button, and its own pixels.
/// P is width times height, N how many widgets it can have.
#[repr(C)]
pub struct AppWindow<const P: usize, const N: usize> {
    pub pixels: [u8; P],
    pub surface: Surface,
    pub window: Window,
    pub title_bar: Widget,
    pub close_button: Widget,
    pub widgets: [*mut Widget; N],
}

impl<const P: usize, const N: usize> AppWindow<P, N> {
    /// Set up a window of this size, centered, with the title bar and the
    /// close button as its first two widgets. The memory must be zeroed.
    pub fn init(&mut self, width: i32, height: i32, title: &'static CStr) {
        crate::kassert!((width * height) as usize <= P);

        self.surface = Surface { size: Size { width, height }, pitch: width, pixels: self.pixels.as_mut_ptr() };
        self.window.surface = &mut self.surface;
        self.window.title = title.as_ptr();
        self.window.widgets = self.widgets.as_mut_ptr();
        self.window.widgets_capacity = N;

        unsafe { gui_window_init_frame(&mut self.window, &mut self.title_bar, &mut self.close_button) };
    }

    pub fn win(&mut self) -> *mut Window {
        &mut self.window
    }

    pub fn sf(&mut self) -> *mut Surface {
        &mut self.surface
    }

    pub fn add(&mut self, widget: *mut Widget) {
        let err = unsafe { gui_window_add_widget(&mut self.window, widget) };

        // N counts the title bar and the close button too
        crate::kassert!(err == 0);
    }

    /// Draw the frame, the background and the widgets
    pub fn draw_frame(&mut self, bg: u8) {
        unsafe { gui_window_draw(&mut self.window, bg) };
    }

    /// Show a changed part of the window on the screen
    pub fn render(&mut self, r: Rect) {
        unsafe { gui_wm_render_window_region(&mut self.window, r) };
    }

    pub fn render_all(&mut self) {
        let r = self.area();
        self.render(r);
    }

    pub fn area(&self) -> Rect {
        Rect::new(0, 0, self.window.rect.width, self.window.rect.height)
    }

    pub fn rect(&mut self, r: Rect, color: u8) {
        unsafe { gui_surface_draw_rect(&mut self.surface, r, color) };
    }

    pub fn border(&mut self, r: Rect, color: u8) {
        unsafe { gui_surface_draw_border(&mut self.surface, r, color) };
    }

    pub fn h_seg(&mut self, x: i32, y: i32, w: i32, color: u8) {
        unsafe { gui_surface_draw_h_seg(&mut self.surface, x, y, w, color) };
    }

    pub fn v_seg(&mut self, x: i32, y: i32, h: i32, color: u8) {
        unsafe { gui_surface_draw_v_seg(&mut self.surface, x, y, h, color) };
    }

    pub fn text_at(&mut self, x: i32, y: i32, font: *mut Font, s: &CStr, fg: u8, bg: u8) {
        unsafe { gui_surface_draw_str_at(&mut self.surface, x as u16, y as u16, font, s.as_ptr(), fg, bg) };
    }

    pub fn text_cc(&mut self, r: Rect, font: *mut Font, s: &CStr, fg: u8, bg: u8) {
        unsafe { gui_surface_draw_str_cc(&mut self.surface, r, font, s.as_ptr(), fg, bg) };
    }

    pub fn text_cl(&mut self, r: Rect, padding: i32, font: *mut Font, s: &CStr, fg: u8, bg: u8) {
        unsafe { gui_surface_draw_str_cl(&mut self.surface, r, padding, font, s.as_ptr(), fg, bg) };
    }

    pub fn text_cr(&mut self, r: Rect, padding: i32, font: *mut Font, s: &CStr, fg: u8, bg: u8) {
        unsafe { gui_surface_draw_str_cr(&mut self.surface, r, padding, font, s.as_ptr(), fg, bg) };
    }

    pub fn char_at(&mut self, x: i32, y: i32, font: *mut Font, ch: u8, fg: u8, bg: u8) {
        unsafe { gui_surface_draw_char(&mut self.surface, x as u16, y as u16, font, ch, fg, bg) };
    }

    pub fn char_2x_at(&mut self, x: i32, y: i32, font: *mut Font, ch: u8, fg: u8, bg: u8) {
        unsafe { surface::gui_surface_draw_char_2x(&mut self.surface, x as u16, y as u16, font, ch, fg, bg) };
    }

    pub fn char_bold_at(&mut self, x: i32, y: i32, font: *mut Font, ch: u8, fg: u8, bg: u8) {
        unsafe { surface::gui_surface_draw_char_bold(&mut self.surface, x as u16, y as u16, font, ch, fg, bg) };
    }

    pub fn bitmap(&mut self, x: i32, y: i32, b: *const Bitmap, fill: u8) {
        unsafe { gui_surface_draw_bitmap(&mut self.surface, x, y, b, fill) };
    }

    pub fn bitmap_centered(&mut self, r: Rect, b: *const Bitmap, fill: u8) {
        unsafe { gui_surface_draw_bitmap_centered(&mut self.surface, r, b, fill) };
    }

    pub fn round_rect(&mut self, r: Rect, fill: u8, border: i32) {
        unsafe { gui_surface_draw_round_rect(&mut self.surface, r, fill, border) };
    }

    /// Set one pixel, ignoring the ones outside
    pub fn pixel(&mut self, x: i32, y: i32, color: u8) {
        let s = &self.surface;

        if x >= 0 && y >= 0 && x < s.size.width && y < s.size.height {
            self.pixels[(y * s.pitch + x) as usize] = color;
        }
    }
}

/// The state of an open app, on the heap while its window is open
pub struct AppSlot<T>(AppState<*mut T>);

impl<T> AppSlot<T> {
    pub const fn new() -> Self {
        AppSlot(AppState::new(null_mut()))
    }

    /// The state. Only called by the window's callbacks, so it is open.
    #[allow(clippy::mut_from_ref)]
    pub fn get(&self) -> &mut T {
        unsafe { &mut **self.0.get() }
    }

    pub fn is_open(&self) -> bool {
        !self.0.get().is_null()
    }

    /// Allocate the state, all zeros, None when there is not enough memory
    pub fn open(&self, desc: &CStr) -> Option<&mut T> {
        crate::kassert!(!self.is_open());

        let p = unsafe { crate::base::heap::heap_alloc(core::mem::size_of::<T>(), desc.as_ptr() as *const u8, 0) };
        *self.0.get() = p as *mut T;

        unsafe { (p as *mut T).as_mut() }
    }

    /// Remove the window from the screen and free the state
    pub fn close(&self, window: *mut Window, app: &AppState<App>) {
        unsafe {
            gui_wm_remove_window(window);
            app.get().main_window = null_mut();
            crate::base::heap::heap_free(*self.0.get() as *mut u8);
        }

        *self.0.get() = null_mut();
    }
}

/// A short text for the screen, made with write!(). Text that doesn't
/// fit is cut off. N includes the final 0.
#[derive(Clone, Copy)]
pub struct Text<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Text<N> {
    pub const fn new() -> Self {
        Text { buf: [0; N], len: 0 }
    }

    pub fn clear(&mut self) {
        self.len = 0;
        self.buf[0] = 0;
    }

    pub fn push(&mut self, c: u8) {
        if self.len + 1 < N {
            self.buf[self.len] = c;
            self.len += 1;
            self.buf[self.len] = 0;
        }
    }

    pub fn as_cstr(&self) -> &CStr {
        unsafe { CStr::from_bytes_with_nul_unchecked(&self.buf[..=self.len]) }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    pub fn ptr(&self) -> *const c_char {
        self.buf.as_ptr() as *const c_char
    }
}

impl<const N: usize> core::fmt::Write for Text<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &c in s.as_bytes() {
            self.push(c);
        }

        Ok(())
    }
}

/// format!() for the screen: text!(16, "{} KB", n) gives a Text<16>
#[macro_export]
macro_rules! text {
    ($n:expr, $($arg:tt)*) => {{
        let mut t = $crate::gui::Text::<$n>::new();
        let _ = core::fmt::Write::write_fmt(&mut t, format_args!($($arg)*));
        t
    }};
}

/// A C string from a pointer, for C strings that come from the GUI
pub unsafe fn cstr<'a>(p: *const c_char) -> &'a CStr {
    if p.is_null() {
        c""
    } else {
        CStr::from_ptr(p)
    }
}

pub const NULL_BITMAP: *const Bitmap = null();
