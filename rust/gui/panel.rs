// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/panel.rs - Bottom taskbar (was gui/panel.c)

use super::main::gui_launch_app;
use super::surface::{gui_surface_draw_h_seg, gui_surface_draw_rect, gui_surface_draw_round_rect, gui_surface_draw_str_cl};
use super::widget::{gui_button_init, gui_button_on_pointer_up, gui_widget_draw, gui_window_add_widget, gui_window_area, gui_window_draw_widgets};
use super::wm::{gui_wm_raise_window, gui_wm_render_window_region, gui_wm_set_panel_window, gui_wm_top_window, gui_wm_window_at_index, GUI_WINDOWS_MAX};
use super::{cstr, font_8x16, theme, Point, Rect, Size, Surface, Widget, Window, PANEL_HEIGHT, TICK_FREQUENCY};
use crate::apps::calendar::app_calendar;
use crate::apps::launcher::app_launcher;
use crate::base::heap::heap_alloc;
use crate::base::time::{time_get, Time, TIME_MONTH_NAMES_SHORT};
use crate::kernel::event::Event;
use crate::os::{system_info, AppState};

const BUTTON_Y: i32 = 2;
const BUTTON_HEIGHT: i32 = PANEL_HEIGHT - 3;

const LOGO_CELL: i32 = 5;
const LOGO_SIZE: i32 = 2 * LOGO_CELL + 2;
const LOGO_X: i32 = 8;
const APPS_LABEL_X: i32 = LOGO_X + LOGO_SIZE + 6;

const APPS_X: i32 = 2;
const APPS_WIDTH: i32 = APPS_LABEL_X + 4 * 8 + 8;

const CLOCK_LEN: usize = 12; // "16 Dec 21:06"
const CLOCK_WIDTH: i32 = CLOCK_LEN as i32 * 8 + 16;

const TASK_GAP: i32 = 2;
const TASKS_X: i32 = APPS_X + APPS_WIDTH + 6;
const TASK_MAX_WIDTH: i32 = 112;
const TASK_PADDING: i32 = 6;

const WIDGETS_COUNT: usize = 2 + GUI_WINDOWS_MAX;

struct Panel {
    surface: Surface,
    window: Window,
    apps_button: Widget,
    clock_button: Widget,
    task_buttons: [Widget; GUI_WINDOWS_MAX],
    widgets: [*mut Widget; WIDGETS_COUNT],

    /// Open windows, in the order in which they were opened
    tasks: [*mut Window; GUI_WINDOWS_MAX],
    tasks_count: usize,

    clock_text: [u8; CLOCK_LEN + 1],
    ticks: u32,
}

static PANEL: AppState<Panel> = AppState::new(unsafe { core::mem::zeroed() });

fn launcher_window() -> *mut Window {
    app_launcher.get().main_window
}

unsafe fn is_pressed(widget: *mut Widget) -> bool {
    widget == (*(*widget).window).pressed_widget || (*widget).active != 0
}

/// Draw the background of a button and return its color
unsafe fn draw_button_bg(widget: *mut Widget, highlighted: bool) -> u8 {
    let t = theme();
    let surface = (*(*widget).window).surface;
    let bg = if is_pressed(widget) {
        t.press_bg
    } else if (*widget).hovered != 0 || highlighted {
        t.hover_bg
    } else {
        t.widget_bg
    };

    gui_surface_draw_rect(surface, (*widget).rect, t.widget_bg);
    gui_surface_draw_round_rect(surface, (*widget).rect, bg, -1);

    bg
}

unsafe extern "C" fn draw_apps_button(widget: *mut Widget) {
    let t = theme();
    let surface = (*(*widget).window).surface;
    let rect = (*widget).rect;
    let bg = draw_button_bg(widget, false);
    let pressed = is_pressed(widget);
    let fg = if pressed { t.press_fg } else { t.widget_fg };
    let logo_color = if pressed { t.press_fg } else { t.icon_fg };
    let x = rect.x + LOGO_X;
    let y = rect.y + (rect.height - LOGO_SIZE) / 2;

    for i in 0..4 {
        let cell = Rect::new(x + (i % 2) * (LOGO_CELL + 2), y + (i / 2) * (LOGO_CELL + 2), LOGO_CELL, LOGO_CELL);
        gui_surface_draw_rect(surface, cell, logo_color);
    }

    gui_surface_draw_str_cl(surface, rect, APPS_LABEL_X, font_8x16(), c"Apps".as_ptr(), fg, bg);
    gui_wm_render_window_region((*widget).window, rect);
}

unsafe extern "C" fn draw_task_button(widget: *mut Widget) {
    let t = theme();
    let task = PANEL.get().tasks[(*widget).tag1 as usize];
    let surface = (*(*widget).window).surface;
    let mut rect = (*widget).rect;
    let mut label_rect = rect;
    let active = (*task).active != 0;
    let bg = draw_button_bg(widget, active);
    let fg = if is_pressed(widget) { t.press_fg } else { t.widget_fg };

    label_rect.width -= TASK_PADDING;
    gui_surface_draw_str_cl(surface, label_rect, TASK_PADDING, font_8x16(), (*task).title, fg, bg);

    // Underline all the open windows, and the active one with a longer line
    if active {
        rect.x += 2;
        rect.width -= 4;
    } else {
        rect.x += rect.width / 2 - 6;
        rect.width = 12;
    }

    let line = Rect::new(rect.x, rect.y + rect.height - 2, rect.width, 2);
    gui_surface_draw_rect(surface, line, if active { t.accent } else { t.border });

    gui_wm_render_window_region((*widget).window, (*widget).rect);
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let t = theme();
    let sf = (*window).surface;

    gui_surface_draw_rect(sf, gui_window_area(window), t.widget_bg);
    gui_surface_draw_h_seg(sf, 0, 0, (*window).rect.width, t.border);
    gui_window_draw_widgets(window);
}

unsafe extern "C" fn on_apps_pointer_up(widget: *mut Widget, event: Event, pos: Point) {
    let launcher = launcher_window();

    gui_button_on_pointer_up(widget, event, pos);

    if launcher.is_null() {
        gui_launch_app(app_launcher.get());
    } else if let Some(on_close) = (*launcher).on_close {
        on_close(launcher);
    }
}

unsafe extern "C" fn on_clock_pointer_up(widget: *mut Widget, event: Event, pos: Point) {
    gui_button_on_pointer_up(widget, event, pos);
    gui_launch_app(app_calendar.get());
}

unsafe extern "C" fn on_task_pointer_up(widget: *mut Widget, event: Event, pos: Point) {
    gui_button_on_pointer_up(widget, event, pos);
    gui_wm_raise_window(PANEL.get().tasks[(*widget).tag1 as usize]);
}

fn is_window_open(w: *mut Window) -> bool {
    (0..GUI_WINDOWS_MAX).any(|i| gui_wm_window_at_index(i) == w)
}

fn layout_tasks(p: &mut Panel) {
    let avail = p.clock_button.rect.x - 6 - TASKS_X;
    let count = p.tasks_count as i32;
    let width = if count > 0 { TASK_MAX_WIDTH.min(avail / count - TASK_GAP) } else { 0 };

    for (i, button) in p.task_buttons.iter_mut().enumerate() {
        button.hidden = (i >= p.tasks_count) as i32;
        button.rect = Rect::new(TASKS_X + i as i32 * (width + TASK_GAP), BUTTON_Y, width, BUTTON_HEIGHT);
    }
}

/// Make the buttons match the open windows
pub fn update() {
    let p = PANEL.get();

    if p.window.surface.is_null() {
        return;
    }

    // Closed windows may be freed already, so only compare their pointers
    let mut count = 0;

    for i in 0..p.tasks_count {
        if is_window_open(p.tasks[i]) {
            p.tasks[count] = p.tasks[i];
            count += 1;
        }
    }

    p.tasks_count = count;

    for i in 0..GUI_WINDOWS_MAX {
        let w = gui_wm_window_at_index(i);

        if !w.is_null() && w != launcher_window() && !p.tasks[..p.tasks_count].contains(&w) {
            p.tasks[p.tasks_count] = w;
            p.tasks_count += 1;
        }
    }

    let top = gui_wm_top_window();
    p.apps_button.active = (!top.is_null() && top == launcher_window()) as i32;

    layout_tasks(p);

    unsafe {
        draw_window(&mut p.window);
        gui_wm_render_window_region(&mut p.window, gui_window_area(&mut p.window));
    }
}

/// Update the text of the clock, true if it changed
fn update_clock() -> bool {
    let p = PANEL.get();
    let mut t = Time { second: 0, minute: 0, hour: 0, day: 0, month: 0, year: 0 };

    unsafe { time_get(&mut t) };

    let month = unsafe { cstr(TIME_MONTH_NAMES_SHORT[t.month as usize - 1].0 as _) };
    let text = crate::text!(13, "{:2} {} {:02}:{:02}", t.day, month.to_str().unwrap_or(""), t.hour, t.minute);
    let bytes = text.as_bytes();

    if p.clock_text[..bytes.len()] == *bytes && p.clock_text[bytes.len()] == 0 {
        return false;
    }

    p.clock_text = [0; CLOCK_LEN + 1];
    p.clock_text[..bytes.len()].copy_from_slice(bytes);

    true
}

pub fn on_tick() {
    let p = PANEL.get();

    p.ticks += 1;

    if p.ticks < TICK_FREQUENCY {
        return;
    }

    p.ticks = 0;

    if update_clock() {
        unsafe { gui_widget_draw(&mut PANEL.get().clock_button) };
    }
}

pub fn init() {
    let p = PANEL.get();
    let si = system_info();
    let width = si.fb_width;

    p.surface = Surface {
        size: Size { width, height: PANEL_HEIGHT },
        pitch: width,
        pixels: unsafe { heap_alloc((width * PANEL_HEIGHT) as usize, c"Panel pixels".as_ptr() as _, 1) },
    };

    p.window.rect = Rect::new(0, si.fb_height - PANEL_HEIGHT, width, PANEL_HEIGHT);
    p.window.surface = &mut p.surface;
    p.window.widgets = p.widgets.as_mut_ptr();
    p.window.widgets_capacity = WIDGETS_COUNT;
    p.window.visible = 1;
    p.window.draw = Some(draw_window);

    unsafe {
        gui_button_init(&mut p.apps_button);
        p.apps_button.rect = Rect::new(APPS_X, BUTTON_Y, APPS_WIDTH, BUTTON_HEIGHT);
        p.apps_button.draw = Some(draw_apps_button);
        p.apps_button.on_pointer_up = Some(on_apps_pointer_up);
        gui_window_add_widget(&mut p.window, &mut p.apps_button);

        update_clock();

        gui_button_init(&mut p.clock_button);
        p.clock_button.rect = Rect::new(width - CLOCK_WIDTH - 2, BUTTON_Y, CLOCK_WIDTH, BUTTON_HEIGHT);
        p.clock_button.label = p.clock_text.as_ptr() as _;
        p.clock_button.hide_border = 1;
        p.clock_button.on_pointer_up = Some(on_clock_pointer_up);
        gui_window_add_widget(&mut p.window, &mut p.clock_button);

        for i in 0..GUI_WINDOWS_MAX {
            let button: *mut Widget = &mut p.task_buttons[i];

            gui_button_init(button);
            (*button).tag1 = i as i32;
            (*button).hidden = 1;
            (*button).draw = Some(draw_task_button);
            (*button).on_pointer_up = Some(on_task_pointer_up);
            gui_window_add_widget(&mut p.window, button);
        }

        gui_wm_set_panel_window(&mut p.window);
    }

}
