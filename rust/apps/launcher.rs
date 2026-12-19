// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/launcher.rs - App launcher (was apps/launcher.c)

use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;

const MARGIN: i32 = 6;
const SCREEN_MARGIN: i32 = 8;
const BUTTON_WIDTH: i32 = 64;
const BUTTON_HEIGHT: i32 = 56;
const BUTTON_SPACING: i32 = 4;
const STRIDE_X: i32 = BUTTON_WIDTH + BUTTON_SPACING;
const STRIDE_Y: i32 = BUTTON_HEIGHT + BUTTON_SPACING;

const GRID_COLS: i32 = 6;
const GRID_ROWS: i32 = 4;
const CELLS: usize = (GRID_COLS * GRID_ROWS) as usize;
const GRID_X: i32 = 1 + MARGIN;
const GRID_Y: i32 = TITLE_BAR_HEIGHT + MARGIN;
const GRID_WIDTH: i32 = GRID_COLS * STRIDE_X - BUTTON_SPACING;
const GRID_HEIGHT: i32 = GRID_ROWS * STRIDE_Y - BUTTON_SPACING;

const WIDTH: i32 = GRID_X + GRID_WIDTH + MARGIN + 1;
const HEIGHT: i32 = GRID_Y + GRID_HEIGHT + MARGIN + 1;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { CELLS + 2 }>,
    buttons: [Widget; CELLS],
}

static STATE: AppSlot<State> = AppSlot::new();

#[no_mangle]
pub static app_launcher: AppState<App> = app(c"Apps", NULL_BITMAP, init_app);

unsafe fn app_at(index: i32) -> *mut App {
    *core::ptr::addr_of_mut!(gui_apps).cast::<*mut App>().add(index as usize)
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_launcher);
}

unsafe extern "C" fn on_button_up(widget: *mut Widget, event: Event, pos: Point) {
    let app = app_at((*widget).tag1);

    gui_button_on_pointer_up(widget, event, pos);
    close_window((*widget).window);
    gui_launch_app(app);
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    STATE.get().win.draw_frame(theme().widget_bg);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Launcher app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Apps");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);

    // Right above the button on the taskbar
    let c = wm_container();
    a.win.window.rect.x = c.x + SCREEN_MARGIN;
    a.win.window.rect.y = c.y + c.height - HEIGHT - SCREEN_MARGIN;

    if fb_planar() {
        a.win.window.rect = gui_rect_snap_window_pos(a.win.window.rect);
    }

    for i in 0..CELLS as i32 {
        let button = &mut a.buttons[i as usize];

        gui_button_init(button);
        button.rect = Rect::new(GRID_X + (i % GRID_COLS) * STRIDE_X, GRID_Y + (i / GRID_COLS) * STRIDE_Y, BUTTON_WIDTH, BUTTON_HEIGHT);
        button.on_pointer_up = Some(on_button_up);

        if (i as u32) < gui_apps_count {
            let app = &*app_at(i);
            button.bitmap = app.icon as *mut Bitmap;
            button.label = app.name;
            button.font = font_5x8();
            button.hide_border = 1;
            button.tag1 = i;
        } else {
            button.hidden = 1;
        }

        a.win.add(button);
    }

    app_launcher.get().main_window = a.win.win();

    E_OK
}
