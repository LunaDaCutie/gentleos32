// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/settings.rs - Settings app (was apps/settings.c)

use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;

const PADDING: i32 = 12;
const LABEL_HEIGHT: i32 = 8;
const LABEL_SPACING: i32 = 5;

const BUTTON_WIDTH: i32 = 248;
const BUTTON_HEIGHT: i32 = 28;

const LABEL_Y: i32 = TITLE_BAR_HEIGHT + PADDING;
const BUTTON_Y: i32 = LABEL_Y + LABEL_HEIGHT + LABEL_SPACING;
const HINT_Y: i32 = BUTTON_Y + BUTTON_HEIGHT + 8;

// The Display section: the video mode, a hint and a restart button
const DISPLAY_Y: i32 = HINT_Y + LABEL_HEIGHT + PADDING + 4;
const MODE_Y: i32 = DISPLAY_Y + LABEL_HEIGHT + LABEL_SPACING;
const MODE_HINT_Y: i32 = MODE_Y + LABEL_HEIGHT + LABEL_SPACING;
const RESTART_Y: i32 = MODE_HINT_Y + LABEL_HEIGHT * 2 + LABEL_SPACING + 8;

const WIDTH: i32 = PADDING + BUTTON_WIDTH + PADDING;
const HEIGHT: i32 = RESTART_Y + BUTTON_HEIGHT + PADDING;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 4>,
    logo_button: Widget,
    restart_button: Widget,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_settings;

pub static app_settings: AppState<App> = app(c"Settings", &raw const icon_settings, init_app);

fn logo_visible() -> bool {
    unsafe { gui_logo_visible != 0 }
}

fn update_logo_button(a: &mut State) {
    let on = logo_visible();

    a.logo_button.active = on as i32;
    a.logo_button.label = if on { c"Desktop logo: On" } else { c"Desktop logo: Off" }.as_ptr();
}

unsafe extern "C" fn on_logo_button_down(widget: *mut Widget, event: Event, pos: Point) {
    gui_logo_visible = !logo_visible() as i32;
    update_logo_button(STATE.get());

    let state = if logo_visible() { c"shown" } else { c"hidden" };
    crate::status!(c"Desktop logo %s", state.as_ptr());
    gui_button_on_pointer_down(widget, event, pos);
    gui_wm_redraw_all();
}

unsafe extern "C" fn on_restart_button_down(_: *mut Widget, _: Event, _: Point) {
    crate::kernel::ps2::krn_ps2_reboot();
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let a = STATE.get();
    let t = theme();

    gui_window_draw_frame(window, t.widget_bg);

    a.win.text_at(PADDING, LABEL_Y, font_8x8(), c"Desktop", t.widget_fg, t.widget_bg);
    a.win.text_at(PADDING, HINT_Y, font_8x8(), c"Rust Edition logo, top left", t.title_inact_fg, t.widget_bg);

    let si = crate::os::system_info();
    let colors = if si.fb_planar != 0 { 16 } else { 1u32 << si.fb_bpp };
    let mode = crate::text!(32, "Screen: {}x{}, {} colors", si.fb_width, si.fb_height, colors);
    a.win.text_at(PADDING, DISPLAY_Y, font_8x8(), c"Display", t.widget_fg, t.widget_bg);
    a.win.text_at(PADDING, MODE_Y, font_8x8(), mode.as_cstr(), t.widget_fg, t.widget_bg);
    a.win.text_at(PADDING, MODE_HINT_Y, font_8x8(), c"Restart, press M while booting", t.title_inact_fg, t.widget_bg);
    a.win.text_at(PADDING, MODE_HINT_Y + LABEL_HEIGHT + 2, font_8x8(), c"and pick another. It's saved.", t.title_inact_fg, t.widget_bg);

    gui_window_draw_widgets(window);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_settings);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Settings app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Settings");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);

    gui_button_init(&mut a.logo_button);
    a.logo_button.rect = Rect::new(PADDING, BUTTON_Y, BUTTON_WIDTH, BUTTON_HEIGHT);
    a.logo_button.on_pointer_down = Some(on_logo_button_down);
    a.win.add(&mut a.logo_button);

    update_logo_button(a);

    gui_button_init(&mut a.restart_button);
    a.restart_button.rect = Rect::new(PADDING, RESTART_Y, BUTTON_WIDTH, BUTTON_HEIGHT);
    a.restart_button.label = c"Restart".as_ptr();
    a.restart_button.on_pointer_down = Some(on_restart_button_down);
    a.win.add(&mut a.restart_button);

    app_settings.get().main_window = a.win.win();

    E_OK
}
