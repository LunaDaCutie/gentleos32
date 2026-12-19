// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/fonts.rs - Font browser app (was apps/fonts.c)

use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;

const TOOL_BAR_Y: i32 = TITLE_BAR_HEIGHT - 1;
const TOOL_BAR_HEIGHT: i32 = 30;

const CELL: i32 = 18;
const GRID_ROWS: i32 = 8;
const GRID_COLS: i32 = 16;
const CELLS: usize = (GRID_ROWS * GRID_COLS) as usize;
const GRID_BORDER: i32 = 1;
const GRID_Y: i32 = TOOL_BAR_Y + TOOL_BAR_HEIGHT - 1;

const WIDTH: i32 = grid_size_spaced(CELL, GRID_COLS, GRID_BORDER);
const HEIGHT: i32 = GRID_Y + grid_size_spaced(CELL, GRID_ROWS, GRID_BORDER);

const FONT_COUNT: usize = 3;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { CELLS + 4 }>,
    prev_button: Widget,
    next_button: Widget,
    char_buttons: [Widget; CELLS],

    active: *mut Widget,
    current_font: usize,
    grid: Grid,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_fonts: Bitmap;
}

#[no_mangle]
pub static app_fonts: AppState<App> = app(c"Fonts", &raw const icon_fonts, init_app);

fn font(a: &State) -> *mut Font {
    unsafe { core::ptr::addr_of_mut!(fonts[a.current_font]) }
}

fn update_status(a: &State) {
    unsafe {
        match a.active.as_ref() {
            None => gui_status_set(c"".as_ptr()),
            Some(w) => {
                let n = w.tag2 as u32;
                gui_status_set(c"Char:%c  Hex:%02x  Dec:%d".as_ptr(), if n != 0 { n } else { b' ' as u32 }, n, n);
            }
        }
    }
}

unsafe extern "C" fn draw_char_button(widget: *mut Widget) {
    let a = STATE.get();
    let t = theme();
    let w = &*widget;
    let ch = if w.tag2 != 0 { w.tag2 as u8 } else { b' ' };
    let text = [ch, 0];
    let (fg, bg) = if widget == a.active { (t.widget_sel_fg, t.widget_sel_bg) } else { (t.widget_fg, t.widget_bg) };
    let mut rect = w.rect;

    a.win.rect(rect, bg);
    rect.height -= 1;
    gui_surface_draw_str_cc(a.win.sf(), rect, font(a), text.as_ptr() as _, fg, bg);
    gui_wm_render_window_region(w.window, w.rect);
}

fn draw_all_char_buttons(a: &mut State) {
    for i in 0..CELLS {
        unsafe { draw_char_button(&mut a.char_buttons[i]) };
    }
}

fn draw_font_label(a: &mut State) {
    let t = theme();
    let r = Rect::new(TOOL_BAR_HEIGHT - 1, TOOL_BAR_Y, WIDTH - 2 * TOOL_BAR_HEIGHT + 2, TOOL_BAR_HEIGHT);
    let name = unsafe { cstr((*font(a)).name) };

    a.win.border(r, t.border);
    a.win.rect(unsafe { gui_rect_shrink(r, 1) }, t.widget_bg);
    a.win.text_cc(r, font_8x16(), name, t.widget_fg, t.widget_bg);
    a.win.render(r);
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().border);
    draw_font_label(a);
}

unsafe extern "C" fn on_prev_button(widget: *mut Widget, event: Event, pos: Point) {
    let a = STATE.get();

    gui_button_on_pointer_up(widget, event, pos);
    a.current_font = (a.current_font + FONT_COUNT - 1) % FONT_COUNT;

    draw_font_label(a);
    draw_all_char_buttons(a);
}

unsafe extern "C" fn on_next_button(widget: *mut Widget, event: Event, pos: Point) {
    let a = STATE.get();

    gui_button_on_pointer_up(widget, event, pos);
    a.current_font = (a.current_font + 1) % FONT_COUNT;

    draw_font_label(a);
    draw_all_char_buttons(a);
}

unsafe extern "C" fn on_char_press(widget: *mut Widget, _: Event, _: Point) {
    let a = STATE.get();
    let prev = a.active;

    a.active = widget;

    if prev == widget {
        return;
    }

    if !prev.is_null() {
        gui_widget_draw(prev);
    }

    gui_widget_draw(widget);
    update_status(a);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        update_status(STATE.get());
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_fonts);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Fonts app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Fonts");
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);

    gui_button_init(&mut a.prev_button);
    a.prev_button.rect = Rect::new(0, TOOL_BAR_Y, TOOL_BAR_HEIGHT, TOOL_BAR_HEIGHT);
    a.prev_button.label = c"<".as_ptr();
    a.prev_button.on_pointer_up = Some(on_prev_button);

    gui_button_init(&mut a.next_button);
    a.next_button.rect = Rect::new(WIDTH - TOOL_BAR_HEIGHT, TOOL_BAR_Y, TOOL_BAR_HEIGHT, TOOL_BAR_HEIGHT);
    a.next_button.label = c">".as_ptr();
    a.next_button.on_pointer_up = Some(on_next_button);

    a.win.add(&mut a.prev_button);
    a.win.add(&mut a.next_button);

    a.grid = Grid { cell_width: CELL, cell_height: CELL, cols: GRID_COLS, rows: GRID_ROWS, border: GRID_BORDER, x: 0, y: GRID_Y };

    for i in 0..CELLS {
        let b = &mut a.char_buttons[i];

        gui_button_init(b);
        b.rect = gui_grid_cell_rect(&mut a.grid, i as i32 % GRID_COLS, i as i32 / GRID_COLS);
        b.tag2 = i as i32;
        b.draw = Some(draw_char_button);
        b.on_pointer_down = Some(on_char_press);
        b.press_on_move_in = 1;

        a.win.add(b);
    }

    app_fonts.get().main_window = a.win.win();

    E_OK
}
