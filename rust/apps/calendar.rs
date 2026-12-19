// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/calendar.rs - Calendar app (was apps/calendar.c)

use crate::base::time::*;
use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;
use crate::text;

const CELL: i32 = 32;

const TOOL_BAR_Y: i32 = TITLE_BAR_HEIGHT - 1;
const TOOL_BAR_HEIGHT: i32 = CELL + 2;

const WEEK_BAR_Y: i32 = TOOL_BAR_Y + TOOL_BAR_HEIGHT - 1;
const WEEK_BAR_HEIGHT: i32 = 24;

const GRID_ROWS: i32 = 6;
const GRID_COLS: i32 = 7;
const CELLS: usize = (GRID_ROWS * GRID_COLS) as usize;
const GRID_BORDER: i32 = 1;
const GRID_Y: i32 = WEEK_BAR_Y + WEEK_BAR_HEIGHT - 1;

const WIDTH: i32 = grid_size_spaced(CELL, GRID_COLS, GRID_BORDER);
const HEIGHT: i32 = GRID_Y + grid_size_spaced(CELL, GRID_ROWS, GRID_BORDER);

const MIN_YEAR: i32 = 1900;
const MAX_YEAR: i32 = 2099;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { CELLS + 4 }>,
    prev_button: Widget,
    next_button: Widget,
    day_buttons: [Widget; CELLS],

    current_month: i32,
    current_year: i32,
    current_day: i32,

    selected_month: i32,
    selected_year: i32,

    grid: Grid,
    ticks: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_calendar: Bitmap;
}

#[no_mangle]
pub static app_calendar: AppState<App> = app(c"Calendar", &raw const icon_calendar, init_app);

fn draw_month_label(a: &mut State) {
    let t = theme();
    let month = unsafe { cstr(TIME_MONTH_NAMES_SHORT[(a.selected_month - 1) as usize].0 as _) };
    let label = text!(16, "{} {}", month.to_str().unwrap_or(""), a.selected_year);
    let rect = Rect::new(TOOL_BAR_HEIGHT - 1, TOOL_BAR_Y, WIDTH - 2 * TOOL_BAR_HEIGHT + 2, TOOL_BAR_HEIGHT);

    a.win.border(rect, t.border);
    a.win.text_cc(rect, font_8x16(), label.as_cstr(), t.widget_fg, t.widget_bg);
    a.win.render(rect);
}

unsafe extern "C" fn draw_day_button(widget: *mut Widget) {
    let a = STATE.get();
    let t = theme();
    let w = &mut *widget;
    let window = &mut *w.window;
    let day = w.tag1;
    let num_days = time_get_days_in_month(a.selected_month, a.selected_year);

    if day < 0 || day >= num_days {
        gui_surface_draw_rect(window.surface, w.rect, t.widget_bg);
        gui_wm_render_window_region(window, w.rect);
        return;
    }

    let is_current = day == a.current_day - 1 && a.selected_month == a.current_month && a.selected_year == a.current_year;
    let is_pressed = window.pressed_widget == widget || w.active != 0;

    let (fg, bg) = if is_pressed {
        (t.widget_sel_fg, t.widget_sel_bg)
    } else if is_current {
        (t.accent_fg, t.accent)
    } else {
        (t.widget_fg, t.widget_bg)
    };

    let font = if w.font.is_null() { font_8x16() } else { w.font };
    let label = text!(3, "{}", day + 1);

    gui_surface_draw_rect(window.surface, w.rect, bg);
    gui_surface_draw_str_cc(window.surface, w.rect, font, label.ptr(), fg, bg);
    gui_wm_render_window_region(window, w.rect);
}

fn draw_selected_month(a: &mut State) {
    let first = time_get_day_of_week(1, a.selected_month, a.selected_year);

    for i in 0..CELLS {
        a.day_buttons[i].tag1 = i as i32 - first;
        unsafe { gui_widget_draw(&mut a.day_buttons[i]) };
    }

    draw_month_label(a);
}

fn draw_week_bar(a: &mut State) {
    let t = theme();

    for d in 0..7 {
        let rect = Rect::new(d * (CELL + 2) - d, WEEK_BAR_Y, CELL + 2, WEEK_BAR_HEIGHT);
        let name = unsafe { cstr(TIME_DAY_NAMES_SHORT[d as usize].0 as _) };

        a.win.border(rect, t.border);
        a.win.text_cc(rect, font_8x16(), name, t.widget_fg, t.widget_bg);
    }
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    gui_grid_fill(&mut a.grid, window, theme().border);
    draw_week_bar(a);
    draw_selected_month(a);
}

unsafe extern "C" fn on_prev_button(widget: *mut Widget, event: Event, pos: Point) {
    let a = STATE.get();

    gui_button_on_pointer_up(widget, event, pos);

    if a.selected_month > 1 {
        a.selected_month -= 1;
    } else if a.selected_year > MIN_YEAR {
        a.selected_year -= 1;
        a.selected_month = 12;
    } else {
        return;
    }

    draw_selected_month(a);
}

unsafe extern "C" fn on_next_button(widget: *mut Widget, event: Event, pos: Point) {
    let a = STATE.get();

    gui_button_on_pointer_up(widget, event, pos);

    if a.selected_month < 12 {
        a.selected_month += 1;
    } else if a.selected_year < MAX_YEAR {
        a.selected_year += 1;
        a.selected_month = 1;
    } else {
        return;
    }

    draw_selected_month(a);
}

fn today() -> Time {
    let mut t = Time { second: 0, minute: 0, hour: 0, day: 0, month: 0, year: 0 };
    unsafe { time_get(&mut t) };
    t
}

/// Highlight the new day after midnight
unsafe extern "C" fn on_tick(_: *mut Window) {
    let a = STATE.get();

    a.ticks += 1;

    if a.ticks < TICK_FREQUENCY {
        return;
    }

    a.ticks = 0;
    let t = today();

    if t.day as i32 == a.current_day && t.month as i32 == a.current_month && t.year as i32 == a.current_year {
        return;
    }

    a.current_day = t.day as i32;
    a.current_month = t.month as i32;
    a.current_year = t.year as i32;

    draw_selected_month(a);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_calendar);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Calendar app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Calendar");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_tick = Some(on_tick);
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
        let b = &mut a.day_buttons[i];

        gui_button_init(b);
        b.rect = gui_grid_cell_rect(&mut a.grid, i as i32 % GRID_COLS, i as i32 / GRID_COLS);
        b.draw = Some(draw_day_button);
        b.font = font_8x16();
        b.press_on_move_in = 1;

        a.win.add(b);
    }

    let t = today();
    a.current_month = t.month as i32;
    a.current_year = t.year as i32;
    a.current_day = t.day as i32;
    a.selected_month = a.current_month;
    a.selected_year = a.current_year;

    app_calendar.get().main_window = a.win.win();

    E_OK
}
