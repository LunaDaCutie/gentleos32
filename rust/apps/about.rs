// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/about.rs - System info app (was apps/about.c)

use crate::gui::*;
use crate::kernel::{system, timer};
use crate::os::{system_info, AppState};
use crate::text;
use core::ffi::CStr;

const PADDING: i32 = 16;
const CONTENT_X: i32 = PADDING;
const CONTENT_WIDTH: i32 = 272;

const NAME_Y: i32 = TITLE_BAR_HEIGHT + 14;
const VERSION_Y: i32 = NAME_Y + 20;
const AUTHOR_Y: i32 = VERSION_Y + 20;
const ORIGINAL_Y: i32 = AUTHOR_Y + 22;
const LICENSE_Y: i32 = ORIGINAL_Y + 14;
const SEPARATOR_Y: i32 = LICENSE_Y + 18;

const LINE_DISPLAY: i32 = 0;
const LINE_CPU_USAGE: i32 = 1;
const LINE_MEM_TOTAL: i32 = 2;
const LINE_MEM_USED: i32 = 3;
const LINE_MEM_AVAIL: i32 = 4;
const LINE_COUNT: i32 = 5;

const LINES_Y: i32 = SEPARATOR_Y + 12;
const LINE_HEIGHT: i32 = 15;
const VALUE_X: i32 = CONTENT_X + 12 * 8;
const VALUE_LEN: i32 = 16;

const WIDTH: i32 = CONTENT_WIDTH + 2 * PADDING;
const HEIGHT: i32 = LINES_Y + LINE_COUNT * LINE_HEIGHT + 8;

const REFRESH_TICKS: u32 = TICK_FREQUENCY; // 1s

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    ticks: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_about;

pub static app_about: AppState<App> = app(c"About", &raw const icon_about, init_app);

fn draw_label(a: &mut State, line: i32, text: &CStr) {
    let t = theme();
    a.win.text_at(CONTENT_X, LINES_Y + line * LINE_HEIGHT, font_8x8(), text, t.widget_fg, t.widget_bg);
}

fn draw_value(a: &mut State, line: i32, text: &CStr) {
    let t = theme();
    let r = Rect::new(VALUE_X, LINES_Y + line * LINE_HEIGHT, VALUE_LEN * 8, 8);

    a.win.rect(r, t.widget_bg);
    a.win.text_cl(r, 0, font_8x8(), text, t.widget_fg, t.widget_bg);
    a.win.render(r);
}

fn draw_mem_value(a: &mut State, line: i32, bytes: u32) {
    draw_value(a, line, text!(17, "{} KB", bytes >> 10).as_cstr());
}

fn draw_usage(a: &mut State) {
    let usage = timer::krn_timer_get_cpu_usage();

    // The speed is measured with the CPU's cycle counter, soon after boot
    match timer::krn_timer_cpu_mhz() {
        0 => draw_value(a, LINE_CPU_USAGE, text!(17, "{}%", usage).as_cstr()),
        mhz => draw_value(a, LINE_CPU_USAGE, text!(17, "{}% of {} MHz", usage, mhz).as_cstr()),
    }
    draw_mem_value(a, LINE_MEM_USED, system::krn_system_get_used_mem());
    draw_mem_value(a, LINE_MEM_AVAIL, system::krn_system_get_avail_mem());
}

fn draw_centered(a: &mut State, y: i32, font: *mut Font, text: &CStr, fg: u8) {
    let height = unsafe { (*font).size.height };
    a.win.text_cc(Rect::new(CONTENT_X, y, CONTENT_WIDTH, height), font, text, fg, theme().widget_bg);
}

fn draw_info(a: &mut State) {
    let t = theme();
    let si = system_info();

    draw_centered(a, NAME_Y, font_8x16(), c"GentleOS/32", t.icon_fg);
    draw_centered(a, VERSION_Y, font_8x8(), text!(24, "Version {}", VERSION.to_str().unwrap_or("")).as_cstr(), t.widget_fg);
    draw_centered(a, AUTHOR_Y, font_8x16(), text!(24, "Rust Edition by {}", CREDIT_NAME).as_cstr(), t.widget_fg);
    draw_centered(a, ORIGINAL_Y, font_8x8(), text!(40, "Original version by {}", CREDIT_ORIGINAL).as_cstr(), t.widget_fg);
    draw_centered(a, LICENSE_Y, font_8x8(), c"Free software, GPLv2 license", t.widget_fg);

    a.win.h_seg(CONTENT_X, SEPARATOR_Y, CONTENT_WIDTH, t.border);

    draw_label(a, LINE_DISPLAY, c"Display");
    draw_label(a, LINE_CPU_USAGE, c"CPU");
    draw_label(a, LINE_MEM_TOTAL, c"Memory");
    draw_label(a, LINE_MEM_USED, c"Used");
    draw_label(a, LINE_MEM_AVAIL, c"Available");

    let display = match si.fb_bpp {
        4 | 8 => text!(17, "{}x{}x{}", si.fb_width, si.fb_height, 1 << si.fb_bpp),
        15 | 16 => text!(17, "{}x{}x64K", si.fb_width, si.fb_height),
        _ => text!(17, "{}x{}x16M", si.fb_width, si.fb_height),
    };
    draw_value(a, LINE_DISPLAY, display.as_cstr());
    draw_mem_value(a, LINE_MEM_TOTAL, system::krn_system_get_total_mem());
    draw_usage(a);

    a.win.render_all();
}

unsafe extern "C" fn on_tick(window: *mut Window) {
    let a = STATE.get();

    if (*window).visible == 0 {
        return;
    }

    a.ticks += 1;

    if a.ticks >= REFRESH_TICKS {
        a.ticks = 0;
        draw_usage(a);
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    draw_info(a);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_about);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"About app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"About");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    app_about.get().main_window = a.win.win();

    E_OK
}
