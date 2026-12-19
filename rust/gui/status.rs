// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/status.rs - Top bar with the status and the version (was
// gui/status.c)
//
// Apps set the status with status!(), which takes a printf-style format,
// like gui_status_set() did in C:
//
//     status!(c"Score: %d  Best: %d", score, best);

use super::fb::gui_fb_flush;
use super::main::gui_launch_app;
use super::surface::{gui_surface_draw_h_seg, gui_surface_draw_rect, gui_surface_draw_str_at};
use super::widget::{gui_button_init, gui_button_on_pointer_up, gui_window_add_widget, gui_window_draw_widgets};
use super::wm::{gui_wm_render_window_region, gui_wm_set_status_window};
use super::{font_8x16, theme, Point, Rect, Size, Surface, Widget, Window, STATUS_HEIGHT, VERSION};
use crate::apps::about::app_about;
use crate::base::errors::error_message_for;
use crate::base::heap::heap_alloc;
use crate::base::printf::{format, VaList};
use crate::kernel::event::Event;
use crate::os::{system_info, AppState};
use core::ffi::CStr;

const FONT_WIDTH: i32 = 8;
const FONT_HEIGHT: i32 = 16;
const TEXT_X: i32 = FONT_WIDTH;
const TEXT_Y: i32 = (STATUS_HEIGHT - FONT_HEIGHT) / 2 + 1;
const BRAND_WIDTH: i32 = (VERSION.count_bytes() as i32 + 2) * FONT_WIDTH;

/// What fits left of the version on the smallest screen, with the final 0
const TEXT_SIZE: usize = ((640 - BRAND_WIDTH) / FONT_WIDTH - 2 + 1) as usize;

struct Status {
    surface: Surface,
    window: Window,
    brand_button: Widget,
    widgets: [*mut Widget; 1],
    text: [u8; TEXT_SIZE],
    tmp: [u8; TEXT_SIZE],
    len: usize,
}

static STATUS: AppState<Status> = AppState::new(unsafe { core::mem::zeroed() });

/// Show the text, or "Ready" when it's empty
unsafe fn set_text(text: *const u8) {
    let s = STATUS.get();
    let t = theme();
    let font = font_8x16();
    let text = if text.is_null() || *text == 0 { c"Ready".as_ptr() as *const u8 } else { text };

    // Drawing the window again passes the current text itself
    if text != s.text.as_ptr() {
        let mut ended = false;

        for i in 0..TEXT_SIZE - 1 {
            ended = ended || *text.add(i) == 0;
            s.text[i] = if ended { 0 } else { *text.add(i) };
        }
    }

    s.text[TEXT_SIZE - 1] = 0;

    let len = s.text.iter().position(|&c| c == 0).unwrap_or(0);

    gui_surface_draw_str_at(&mut s.surface, TEXT_X as u16, TEXT_Y as u16, font, s.text.as_ptr() as _, t.widget_fg, t.widget_bg);

    // Clear what's left of a longer text from before
    if len < s.len {
        let width = (*font).size.width;
        let clear = Rect::new(TEXT_X + len as i32 * width, TEXT_Y, (s.len - len) as i32 * width, (*font).size.height);

        gui_surface_draw_rect(&mut s.surface, clear, t.widget_bg);
    }

    let text_rect = Rect::new(TEXT_X, TEXT_Y, (TEXT_SIZE as i32 - 1) * FONT_WIDTH, (*font).size.height);

    gui_wm_render_window_region(&mut s.window, text_rect);
    s.len = len;
}

/// Show a text as it is
pub fn set(text: &CStr) {
    unsafe { set_text(text.as_ptr() as *const u8) };
}

unsafe fn format_tmp(fmt: *const u8, args: *const u32) -> *const u8 {
    let tmp = &mut STATUS.get().tmp;

    format(tmp.as_mut_ptr(), tmp.len(), fmt, VaList::new(args));
    tmp.as_ptr()
}

/// Set the status bar with a printf-style format, which is a C string:
/// status!(c"Score: %d", score). Call it where unsafe code is allowed.
#[macro_export]
macro_rules! status {
    ($fmt:expr $(, $arg:expr)* $(,)?) => {
        $crate::gui::status::set_fmt($fmt, &$crate::va_args!($($arg),*))
    };
}

/// Show a text made from a printf-style format, see status!()
pub unsafe fn set_fmt(fmt: &CStr, args: &[u32]) {
    set_text(format_tmp(fmt.as_ptr() as *const u8, args.as_ptr()));
}

/// Show an alert from the kernel, on the screen right away
pub unsafe fn set_alert(fmt: *const u8, args: *const u32) {
    set_text(format_tmp(fmt, args));
    gui_fb_flush();
}

pub fn set_error(err: i32) {
    let msg = error_message_for(err);

    if !msg.is_null() {
        unsafe { crate::status!(c"Error: %s", msg) };
    }
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let t = theme();
    let sf = (*window).surface;
    let width = (*window).rect.width;

    gui_surface_draw_h_seg(sf, 0, STATUS_HEIGHT - 1, width, t.border);
    gui_surface_draw_rect(sf, Rect::new(0, 0, width, STATUS_HEIGHT - 1), t.widget_bg);

    STATUS.get().len = 0;
    set_text(STATUS.get().text.as_ptr());

    gui_window_draw_widgets(window);
}

unsafe extern "C" fn on_brand_pointer_up(widget: *mut Widget, event: Event, pos: Point) {
    gui_button_on_pointer_up(widget, event, pos);
    gui_launch_app(app_about.get());
}

pub fn init() {
    let s = STATUS.get();
    let width = system_info().fb_width;

    s.surface = Surface {
        size: Size { width, height: STATUS_HEIGHT },
        pitch: width,
        pixels: unsafe { heap_alloc((width * STATUS_HEIGHT) as usize, c"Status pixels".as_ptr() as _, 1) },
    };

    s.window.rect = Rect::new(0, 0, width, STATUS_HEIGHT);
    s.window.surface = &mut s.surface;
    s.window.visible = 1;
    s.window.draw = Some(draw_window);
    s.window.widgets = s.widgets.as_mut_ptr();
    s.window.widgets_capacity = s.widgets.len();

    unsafe {
        gui_button_init(&mut s.brand_button);
        s.brand_button.label = VERSION.as_ptr();
        s.brand_button.rect = Rect::new(width - BRAND_WIDTH - 2, 1, BRAND_WIDTH, STATUS_HEIGHT - 3);
        s.brand_button.hide_border = 1;
        s.brand_button.on_pointer_up = Some(on_brand_pointer_up);
        gui_window_add_widget(&mut s.window, &mut s.brand_button);

        gui_wm_set_status_window(&mut s.window);
    }
}
