// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/wm.rs - Window manager (was gui/wm.c)
//
// The windows are kept from the top one to the bottom one. A part of the
// desktop is drawn by drawing the wallpaper, and then the windows from the
// bottom up.

use super::fb::{gui_fb_draw_rect, gui_fb_draw_surface, gui_fb_draw_wallpaper};
use super::widget::{gui_widget_draw, gui_window_area, gui_window_find_widget_at, gui_window_on_active_change};
use super::{fb_planar, panel, status, theme, Point, Rect, Widget, Window, E_OK, E_TOO_MANY_WINDOWS, PANEL_HEIGHT, STATUS_HEIGHT};
use crate::os::{system_info, AppState};
use core::ptr::null_mut;

pub const GUI_WINDOWS_MAX: usize = 10;

/// Horizontal distance of the rounded window edge, for the outermost rows
const CORNER_INSETS: [i32; 4] = [4, 2, 1, 1];
const CORNER_SIZE: i32 = CORNER_INSETS.len() as i32;

struct Wm {
    container: Rect,
    panel: *mut Window,
    status: *mut Window,
    windows: [*mut Window; GUI_WINDOWS_MAX],
    hovered: *mut Widget,
}

static WM: AppState<Wm> = AppState::new(Wm {
    container: Rect::new(0, 0, 0, 0),
    panel: null_mut(),
    status: null_mut(),
    windows: [null_mut(); GUI_WINDOWS_MAX],
    hovered: null_mut(),
});

/// The part of the screen between the status bar and the panel
pub fn wm_container() -> Rect {
    WM.get().container
}

unsafe fn toggle_window_active(w: *mut Window, active: bool) {
    if ((*w).active != 0) == active {
        return;
    }

    (*w).active = active as i32;

    if active {
        status::set(c"");
    }

    gui_window_on_active_change(w);
}

/// Draw what's visible behind the rounded corners of a window
fn render_corners(r: Rect) {
    let right = r.x + r.width - CORNER_SIZE;
    let bottom = r.y + r.height - CORNER_SIZE;

    for (x, y) in [(r.x, r.y), (right, r.y), (r.x, bottom), (right, bottom)] {
        gui_wm_render_desktop_region(Rect::new(x, y, CORNER_SIZE, CORNER_SIZE), null_mut());
    }
}

/// Bring the window to the top and make it the active one
///
/// The apps are told about the change while this runs, so the list is read
/// again after each of them instead of being held.
pub unsafe fn gui_wm_raise_window(w: *mut Window) {
    let Some(mut i) = WM.get().windows.iter().position(|&x| x == w) else {
        return;
    };

    while i > 0 {
        let below = WM.get().windows[i - 1];

        WM.get().windows[i] = below;
        toggle_window_active(below, false);
        i -= 1;
    }

    WM.get().windows[0] = w;
    toggle_window_active(w, true);

    gui_wm_render_desktop_region((*w).rect, w);
    render_corners((*w).rect);

    panel::update();
}

pub fn gui_wm_free_slots() -> usize {
    WM.get().windows.iter().filter(|w| w.is_null()).count()
}

/// Show the window, on the top
pub unsafe extern "C" fn gui_wm_add_window(w: *mut Window) -> i32 {
    if let Some(draw) = (*w).draw {
        draw(w);
    }

    for i in 0..GUI_WINDOWS_MAX {
        let slot = WM.get().windows[i];

        if slot == w {
            gui_wm_raise_window(w);
            return E_OK;
        }

        if slot.is_null() {
            WM.get().windows[i] = w;
            (*w).visible = 1;
            gui_wm_raise_window(w);
            return E_OK;
        }
    }

    E_TOO_MANY_WINDOWS
}

pub unsafe extern "C" fn gui_wm_remove_window(w: *mut Window) {
    let hovered = WM.get().hovered;

    // The window is usually freed right after
    if !hovered.is_null() && (*hovered).window == w {
        WM.get().hovered = null_mut();
    }

    let mut i = 0;

    while i < GUI_WINDOWS_MAX {
        if WM.get().windows[i] == w {
            (*w).visible = 0;
            WM.get().windows[i] = null_mut();
            toggle_window_active(w, false);
            break;
        }

        i += 1;
    }

    let windows = &mut WM.get().windows;

    while i < GUI_WINDOWS_MAX {
        windows[i] = if i + 1 < GUI_WINDOWS_MAX { windows[i + 1] } else { null_mut() };
        i += 1;
    }

    let top = windows[0];

    if !top.is_null() {
        toggle_window_active(top, true);
    } else {
        status::set(c"");
    }

    gui_wm_render_desktop_region((*w).rect, null_mut());

    panel::update();
}

/// Draw a part of the window, from the desktop region inside it
unsafe fn render_window_part(window: *mut Window, desktop_reg: Rect, part: Rect) {
    let desktop_reg = desktop_reg.clip(part);

    if desktop_reg.is_empty() {
        return;
    }

    let window_reg = desktop_reg.translate_back((*window).rect.pos());
    gui_fb_draw_surface(desktop_reg.x, desktop_reg.y, (*window).surface, window_reg, true);
}

fn render_border_part(desktop_reg: Rect, x: i32, y: i32, width: i32) {
    let rect = Rect::new(x, y, width, 1).clip(desktop_reg);

    if !rect.is_empty() {
        gui_fb_draw_rect(rect, theme().border, true);
    }
}

/// Draw a row of the window which is cut by its rounded corners
unsafe fn render_corner_row(window: *mut Window, desktop_reg: Rect, row: usize, y: i32) {
    let r = (*window).rect;
    let inset = CORNER_INSETS[row];
    let width = if row > 0 { (CORNER_INSETS[row - 1] - inset).max(1) } else { 0 };

    render_window_part(window, desktop_reg, Rect::new(r.x + inset, y, r.width - 2 * inset, 1));

    if width > 0 {
        render_border_part(desktop_reg, r.x + inset, y, width);
        render_border_part(desktop_reg, r.x + r.width - inset - width, y, width);
    }
}

unsafe fn render_window_surface(window: *mut Window, desktop_reg: Rect) {
    let wm = WM.get();
    let r = (*window).rect;

    if window == wm.panel || window == wm.status {
        render_window_part(window, desktop_reg, r);
        return;
    }

    render_window_part(window, desktop_reg, Rect::new(r.x, r.y + CORNER_SIZE, r.width, r.height - 2 * CORNER_SIZE));

    for i in 0..CORNER_SIZE {
        render_corner_row(window, desktop_reg, i as usize, r.y + i);
        render_corner_row(window, desktop_reg, i as usize, r.y + r.height - 1 - i);
    }
}

/// Draw a region of the desktop again, with all the windows from the given
/// one up, or with the wallpaper and all the windows if it's null
pub fn gui_wm_render_desktop_region(rect: Rect, bottom_window: *mut Window) {
    let mut started = bottom_window.is_null();

    if started {
        gui_fb_draw_wallpaper(rect);
    }

    for &w in WM.get().windows.iter().rev() {
        if !w.is_null() && w == bottom_window {
            started = true;
        }

        if !w.is_null() && started {
            unsafe { render_window_surface(w, rect) };
        }
    }
}

/// Show a part of the window that changed on the screen
pub unsafe extern "C" fn gui_wm_render_window_region(window: *mut Window, window_reg: Rect) {
    let wm = WM.get();
    let mut window_reg = window_reg;

    if (*window).visible == 0 || window_reg.is_empty() {
        return;
    }

    if fb_planar() {
        window_reg = window_reg.snap_window_reg();
    }

    let desktop_reg = window_reg.translate((*window).rect.pos());

    if window == wm.panel || window == wm.status {
        render_window_surface(window, desktop_reg);
    } else {
        gui_wm_render_desktop_region(desktop_reg, window);
    }
}

/// The window at this point of the screen
pub fn gui_wm_find_window(x: i32, y: i32) -> *mut Window {
    let wm = WM.get();
    let p = Point { x, y };

    unsafe {
        for w in [wm.panel, wm.status] {
            if !w.is_null() && (*w).rect.contains(p) {
                return w;
            }
        }

        for &w in &wm.windows {
            if w.is_null() {
                break;
            }

            if (*w).rect.contains(p) {
                return w;
            }
        }
    }

    null_mut()
}

/// The open windows, from the top one
pub fn gui_wm_window_at_index(index: usize) -> *mut Window {
    WM.get().windows.get(index).copied().unwrap_or(null_mut())
}

/// Highlight the widget under the pointer, if it shows that
pub fn gui_wm_update_hover(x: i32, y: i32) {
    let wm = WM.get();
    let window = gui_wm_find_window(x, y);
    let prev = wm.hovered;
    let mut widget = null_mut();

    unsafe {
        if !window.is_null() {
            let pos = Point { x: x - (*window).rect.x, y: y - (*window).rect.y };
            widget = gui_window_find_widget_at(window, pos);
        }

        if !widget.is_null() && (*widget).hoverable == 0 {
            widget = null_mut();
        }

        if widget == prev {
            return;
        }

        wm.hovered = widget;

        if !prev.is_null() {
            (*prev).hovered = 0;
            gui_widget_draw(prev);
        }

        if !widget.is_null() {
            (*widget).hovered = 1;
            gui_widget_draw(widget);
        }
    }
}

pub fn gui_wm_top_window() -> *mut Window {
    WM.get().windows[0]
}

/// Draw all the windows again, after the colors changed
pub fn gui_wm_redraw_all() {
    let wm = WM.get();

    unsafe {
        for &w in &wm.windows {
            if !w.is_null() {
                if let Some(draw) = (*w).draw {
                    draw(w);
                }
            }
        }

        gui_wm_render_desktop_region(wm.container, null_mut());

        for w in [wm.panel, wm.status] {
            if !w.is_null() {
                if let Some(draw) = (*w).draw {
                    draw(w);
                }

                gui_wm_render_window_region(w, gui_window_area(w));
            }
        }
    }
}

pub fn gui_wm_on_tick() {
    for &w in &WM.get().windows {
        if w.is_null() {
            break;
        }

        unsafe {
            if let Some(on_tick) = (*w).on_tick {
                on_tick(w);
            }
        }
    }

    panel::on_tick();
}

/// The panel and the status bar are windows outside of the container,
/// always shown and never moved
pub unsafe fn gui_wm_set_panel_window(w: *mut Window) {
    if let Some(draw) = (*w).draw {
        draw(w);
    }

    WM.get().panel = w;
    gui_wm_render_window_region(w, gui_window_area(w));
}

pub unsafe fn gui_wm_set_status_window(w: *mut Window) {
    if let Some(draw) = (*w).draw {
        draw(w);
    }

    WM.get().status = w;
    gui_wm_render_window_region(w, gui_window_area(w));
}

pub fn gui_wm_init() {
    let si = system_info();

    WM.get().container = Rect::new(0, STATUS_HEIGHT, si.fb_width, si.fb_height - PANEL_HEIGHT - STATUS_HEIGHT);
    gui_fb_draw_wallpaper(WM.get().container);

    status::init();
    panel::init();
}
