// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/wallpaper.rs - Wallpaper app, changes the wallpaper and the
// OS colors (was apps/wallpaper.c)

use crate::gui::*;
use crate::os::AppState;
use core::ffi::c_char;

const PADDING: i32 = 12;
const LABEL_HEIGHT: i32 = 8;
const LABEL_SPACING: i32 = 5;

const LIST_ROWS: i32 = 9;
const LIST_CELL_WIDTH: i32 = 128;
const LIST_CELL_HEIGHT: i32 = 20;
const LIST_WIDTH: i32 = grid_size_spaced(LIST_CELL_WIDTH, 1, 1);
const LIST_HEIGHT: i32 = grid_size_spaced(LIST_CELL_HEIGHT, LIST_ROWS, 1);

const LABEL_Y: i32 = TITLE_BAR_HEIGHT + PADDING;
const CONTENT_Y: i32 = LABEL_Y + LABEL_HEIGHT + LABEL_SPACING;

// A miniature of the whole screen
const PREVIEW_X: i32 = PADDING + LIST_WIDTH + PADDING;
const PREVIEW_WIDTH: i32 = 224;
const PREVIEW_HEIGHT: i32 = LIST_HEIGHT;
const PREVIEW_BAR_HEIGHT: i32 = 10;

const WIDTH: i32 = PREVIEW_X + PREVIEW_WIDTH + PADDING;
const HEIGHT: i32 = CONTENT_Y + LIST_HEIGHT + PADDING;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 3>,
    list: ListWidget,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_wallpaper;

pub static app_wallpaper: AppState<App> = app(c"Wallpaper", &raw const icon_wallpaper, init_app);

unsafe extern "C" fn get_label(_: *mut ListWidget, index: i32) -> *const c_char {
    gui_wallpaper_name(index)
}

unsafe extern "C" fn on_select(_: *mut ListWidget, index: i32) {
    if index != gui_wallpaper_index {
        gui_wallpaper_set(index);
        crate::gui::config::config_save();
        gui_wm_redraw_all();
    }
}

fn draw_preview(a: &mut State) {
    let t = theme();
    let frame = Rect::new(PREVIEW_X, CONTENT_Y, PREVIEW_WIDTH, PREVIEW_HEIGHT);
    let mut r = gui_rect_shrink(frame, 1);
    let mut bar = Rect::new(r.x, r.y, r.width, PREVIEW_BAR_HEIGHT);
    let win = Rect::new(r.x + 24, r.y + 34, 100, 64);

    r.y += PREVIEW_BAR_HEIGHT;
    r.height -= 2 * PREVIEW_BAR_HEIGHT;

    let pitch = a.win.surface.pitch;
    let size = Size { width: r.width, height: r.height };

    for y in 0..r.height {
        let row = unsafe { a.win.pixels.as_mut_ptr().add(((r.y + y) * pitch + r.x) as usize) };
        unsafe { gui_wallpaper_draw_row(row, 0, y, r.width, size, false) };
    }

    // Status bar and taskbar
    a.win.rect(bar, t.widget_bg);
    bar.y = r.y + r.height;
    a.win.rect(bar, t.widget_bg);
    a.win.rect(Rect::new(bar.x + 4, bar.y + 2, 6, 6), t.icon_fg);
    a.win.rect(Rect::new(bar.x + 16, bar.y + 1, 36, 8), t.title_act_bg);

    // A window with a few lines of text and a button
    a.win.round_rect(win, t.widget_bg, t.border as i32);
    a.win.rect(Rect::new(win.x + 2, win.y + 2, win.width - 4, 10), t.title_act_bg);
    a.win.rect(Rect::new(win.x + 10, win.y + 21, 70, 2), t.widget_fg);
    a.win.rect(Rect::new(win.x + 10, win.y + 29, 52, 2), t.title_inact_fg);
    a.win.round_rect(Rect::new(win.x + 56, win.y + 43, 34, 13), t.accent, -1);

    a.win.border(frame, t.border);
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let a = STATE.get();
    let t = theme();

    gui_window_draw_frame(window, t.widget_bg);

    a.win.text_at(PADDING, LABEL_Y, font_8x8(), c"Choose one", t.widget_fg, t.widget_bg);
    a.win.text_at(PREVIEW_X, LABEL_Y, font_8x8(), c"Preview", t.widget_fg, t.widget_bg);

    draw_preview(a);

    gui_window_draw_widgets(window);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_wallpaper);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Wallpaper app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Wallpaper");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);

    a.list.grid = Grid {
        cell_width: LIST_CELL_WIDTH,
        cell_height: LIST_CELL_HEIGHT,
        cols: 1,
        rows: LIST_ROWS,
        border: 1,
        x: PADDING,
        y: CONTENT_Y,
    };
    a.list.get_label = Some(get_label);
    a.list.on_select = Some(on_select);

    gui_list_widget_init(&mut a.list);
    a.win.add(&mut a.list.widget);

    gui_list_widget_set_item_count(&mut a.list, gui_wallpaper_count());
    gui_list_widget_set_index(&mut a.list, gui_wallpaper_index);

    app_wallpaper.get().main_window = a.win.win();

    E_OK
}
