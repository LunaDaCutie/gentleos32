// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/widget.rs - Widgets and windows (was gui/widget.c, button.c,
// close_button.c, title_bar.c, window.c, grid.c, listwgt.c and progbar.c)

use super::fb::{gui_drag_end, gui_drag_move, gui_drag_start};
use super::surface::*;
use super::wm::{gui_wm_render_window_region, wm_container};
use super::*;
use crate::data::{sprite_caret_l, sprite_caret_r};
use crate::kernel::event::Event;
use core::ptr::null_mut;

pub unsafe extern "C" fn gui_widget_draw(widget: *mut Widget) {
    if (*widget).hidden != 0 {
        return;
    }

    if let Some(draw) = (*widget).draw {
        draw(widget);
    }
}

fn is_pressed(widget: &Widget) -> bool {
    unsafe { core::ptr::eq(widget, (*widget.window).pressed_widget) || widget.active != 0 }
}

// Buttons

pub unsafe extern "C" fn gui_button_init(widget: *mut Widget) {
    let w = &mut *widget;

    w.on_pointer_down = Some(gui_button_on_pointer_down);
    w.on_pointer_up = Some(gui_button_on_pointer_up);
    w.on_pointer_out = Some(gui_button_on_pointer_out);
    w.draw = Some(gui_button_draw);
    w.hoverable = 1;
}

pub unsafe extern "C" fn gui_button_on_pointer_down(widget: *mut Widget, _: Event, _: Point) {
    gui_widget_draw(widget);
}

pub unsafe extern "C" fn gui_button_on_pointer_up(widget: *mut Widget, _: Event, _: Point) {
    gui_widget_draw(widget);
}

pub unsafe extern "C" fn gui_button_on_pointer_out(widget: *mut Widget, _: Event, _: Point) {
    (*(*widget).window).pressed_widget = null_mut();
    gui_widget_draw(widget);
}

pub unsafe extern "C" fn gui_button_draw(widget: *mut Widget) {
    let w = &*widget;
    let t = theme();
    let surface = (*w.window).surface;
    let font = if w.font.is_null() { font_8x16() } else { w.font };
    let rect = w.rect;
    let mut icon_rect = rect;
    let mut label_rect = rect;
    let pressed = is_pressed(w);
    let bg = if pressed {
        t.press_bg
    } else if w.hovered != 0 {
        t.hover_bg
    } else {
        t.widget_bg
    };
    let fg = if pressed { t.press_fg } else { t.widget_fg };

    gui_surface_draw_round_rect(surface, rect, bg, if w.hide_border != 0 { -1 } else { t.border as i32 });

    if !w.bitmap.is_null() && !w.label.is_null() {
        // An icon with a caption below
        label_rect.height = (*font).size.height + 8;
        label_rect.y = rect.y + rect.height - label_rect.height;
        icon_rect.height -= label_rect.height - 4;
    }

    if !w.bitmap.is_null() {
        let fill = if !w.label.is_null() && !pressed { t.icon_fg } else { fg };
        gui_surface_draw_bitmap_centered(surface, icon_rect, w.bitmap, fill);
    }

    if !w.label.is_null() {
        gui_surface_draw_str_cc(surface, label_rect, font, w.label, fg, bg);
    }

    gui_wm_render_window_region(w.window, rect);
}

// The close button of a window

const CROSS_SIZE: i32 = 8;

unsafe extern "C" fn close_button_draw(widget: *mut Widget) {
    let w = &*widget;
    let t = theme();
    let win = &*w.window;
    let sf = win.surface;
    let rect = w.rect;

    let (bg, fg) = if is_pressed(w) || w.hovered != 0 {
        (t.title_sel_bg, t.title_sel_fg)
    } else if win.active != 0 {
        (t.title_act_bg, t.title_act_fg)
    } else {
        (t.widget_bg, t.title_inact_fg)
    };

    gui_surface_draw_rect(sf, rect, bg);
    gui_surface_draw_h_seg(sf, rect.x, rect.y, rect.width, t.border);
    gui_surface_draw_h_seg(sf, rect.x, rect.y + rect.height - 1, rect.width, t.border);
    gui_surface_draw_v_seg(sf, rect.x + rect.width - 1, rect.y, rect.height, t.border);

    let x = rect.x + (rect.width - CROSS_SIZE - 1) / 2;
    let y = rect.y + (rect.height - CROSS_SIZE) / 2;

    for i in 0..CROSS_SIZE {
        gui_surface_draw_h_seg(sf, x + i, y + i, 2, fg);
        gui_surface_draw_h_seg(sf, x + CROSS_SIZE - 1 - i, y + i, 2, fg);
    }

    gui_wm_render_window_region(w.window, rect);
}

unsafe extern "C" fn close_button_on_pointer_up(widget: *mut Widget, event: Event, pos: Point) {
    let window = (*widget).window;

    gui_button_on_pointer_up(widget, event, pos);

    if !window.is_null() {
        if let Some(on_close) = (*window).on_close {
            on_close(window);
        }
    }
}

unsafe fn close_button_init(button: *mut Widget, window: *mut Window) {
    gui_button_init(button);

    let b = &mut *button;
    b.rect = Rect::new((*window).rect.width - TITLE_BAR_HEIGHT, 0, TITLE_BAR_HEIGHT, TITLE_BAR_HEIGHT);
    b.draw = Some(close_button_draw);
    b.on_pointer_up = Some(close_button_on_pointer_up);
}

// The title bar of a window, which moves it

unsafe extern "C" fn title_bar_on_pointer_down(widget: *mut Widget, event: Event, _: Point) {
    gui_drag_start((*widget).window, event);
}

unsafe extern "C" fn title_bar_on_pointer_move(_: *mut Widget, event: Event, _: Point) {
    gui_drag_move(event);
}

unsafe extern "C" fn title_bar_on_pointer_up(_: *mut Widget, _: Event, _: Point) {
    gui_drag_end();
}

unsafe extern "C" fn title_bar_draw(widget: *mut Widget) {
    let w = &*widget;
    let t = theme();
    let win = &*w.window;
    let sf = win.surface;
    let rect = w.rect;
    let fg = if win.active != 0 { t.title_act_fg } else { t.title_inact_fg };
    let bg = if win.active != 0 { t.title_act_bg } else { t.widget_bg };
    let mut title = Text::<64>::new();

    let _ = core::fmt::Write::write_str(&mut title, "   ");
    for &c in cstr(win.title).to_bytes() {
        title.push(c);
    }

    // There's no right border, so it looks connected to the close button
    gui_surface_draw_rect(sf, rect, bg);
    gui_surface_draw_h_seg(sf, rect.x, rect.y, rect.width, t.border);
    gui_surface_draw_h_seg(sf, rect.x, rect.y + rect.height - 1, rect.width, t.border);
    gui_surface_draw_v_seg(sf, rect.x, rect.y, rect.height, t.border);
    gui_surface_draw_str_cc(sf, rect, font_8x16(), title.ptr(), fg, bg);

    gui_wm_render_window_region(w.window, rect);
}

unsafe fn title_bar_init(bar: *mut Widget, window: *mut Window) {
    let b = &mut *bar;

    b.rect = Rect::new(0, 0, (*(*window).surface).size.width - TITLE_BAR_HEIGHT, TITLE_BAR_HEIGHT);
    b.press_sticky = 1;
    b.draw = Some(title_bar_draw);
    b.on_pointer_down = Some(title_bar_on_pointer_down);
    b.on_pointer_move = Some(title_bar_on_pointer_move);
    b.on_pointer_up = Some(title_bar_on_pointer_up);
}

// Windows

pub unsafe extern "C" fn gui_window_area(window: *mut Window) -> Rect {
    Rect::new(0, 0, (*window).rect.width, (*window).rect.height)
}

/// Center the window on the desktop, and add its title bar and close button
pub unsafe extern "C" fn gui_window_init_frame(window: *mut Window, title_bar: *mut Widget, close_button: *mut Widget) {
    let size = (*(*window).surface).size;
    let mut rect = Rect::new(0, 0, size.width, size.height).center(wm_container());

    if fb_planar() {
        rect = rect.snap_window_pos();
    }

    (*window).rect = rect;

    title_bar_init(title_bar, window);
    gui_window_add_widget(window, title_bar);

    close_button_init(close_button, window);
    gui_window_add_widget(window, close_button);
}

pub unsafe extern "C" fn gui_window_draw_frame(window: *mut Window, bg_color: u8) {
    let sf = (*window).surface;
    let size = (*sf).size;

    gui_surface_draw_border(sf, gui_window_area(window), theme().border);
    gui_surface_draw_rect(sf, Rect::new(1, TITLE_BAR_HEIGHT, size.width - 2, size.height - TITLE_BAR_HEIGHT - 1), bg_color);
}

pub unsafe extern "C" fn gui_window_draw_widgets(window: *mut Window) {
    for i in 0..(*window).widgets_count {
        gui_widget_draw(*(*window).widgets.add(i));
    }
}

pub unsafe extern "C" fn gui_window_add_widget(window: *mut Window, widget: *mut Widget) -> i32 {
    let w = &mut *window;

    if w.widgets_count >= w.widgets_capacity {
        return -1;
    }

    (*widget).window = window;
    *w.widgets.add(w.widgets_count) = widget;
    w.widgets_count += 1;

    0
}

pub unsafe extern "C" fn gui_window_draw(window: *mut Window, bg_color: u8) {
    gui_window_draw_frame(window, bg_color);
    gui_window_draw_widgets(window);
}

/// The first visible widget at this position in the window
pub unsafe fn gui_window_find_widget_at(window: *mut Window, pos: Point) -> *mut Widget {
    for i in 0..(*window).widgets_count {
        let widget = *(*window).widgets.add(i);

        if (*widget).hidden == 0 && (*widget).rect.contains(pos) {
            return widget;
        }
    }

    null_mut()
}

fn pos_in_window(window: *mut Window, event: Event) -> Point {
    let r = unsafe { (*window).rect };

    Point { x: event.pointer_x() - r.x, y: event.pointer_y() - r.y }
}

unsafe fn on_pointer_out(window: *mut Window, event: Event, pos: Point) {
    let pressed = (*window).pressed_widget;

    if !pressed.is_null() {
        (*window).pressed_widget = null_mut();

        if let Some(f) = (*pressed).on_pointer_out {
            f(pressed, event, pos);
        }
    }
}

pub unsafe extern "C" fn gui_window_on_pointer_down(window: *mut Window, event: Event) {
    let pos = pos_in_window(window, event);

    // Just in case, release the widget which was pressed before
    on_pointer_out(window, event, pos);

    let pointed = gui_window_find_widget_at(window, pos);

    if !pointed.is_null() {
        (*window).pressed_widget = pointed;

        if let Some(f) = (*pointed).on_pointer_down {
            f(pointed, event, pos);
        }
    }
}

pub unsafe extern "C" fn gui_window_on_pointer_move(window: *mut Window, event: Event) {
    let pos = pos_in_window(window, event);
    let pressed = (*window).pressed_widget;
    let pointed = gui_window_find_widget_at(window, pos);

    if pressed.is_null() && pointed.is_null() {
        return;
    }

    if !pressed.is_null() && (pressed == pointed || (*pressed).press_sticky != 0) {
        if let Some(f) = (*pressed).on_pointer_move {
            f(pressed, event, pos);
        }

        return;
    }

    // If a widget which isn't sticky is pressed, release it
    on_pointer_out(window, event, pos);

    if !pointed.is_null() && (*pointed).press_on_move_in != 0 {
        (*window).pressed_widget = pointed;

        if let Some(f) = (*pointed).on_pointer_down {
            f(pointed, event, pos);
        }
    }
}

pub unsafe extern "C" fn gui_window_on_pointer_up(window: *mut Window, event: Event) {
    let pos = pos_in_window(window, event);
    let pressed = (*window).pressed_widget;

    if !pressed.is_null() {
        (*window).pressed_widget = null_mut();

        if let Some(f) = (*pressed).on_pointer_up {
            f(pressed, event, pos);
        }
    }
}

pub unsafe extern "C" fn gui_window_on_pointer_alt(window: *mut Window, event: Event) {
    let pos = pos_in_window(window, event);

    if !(*window).pressed_widget.is_null() {
        return;
    }

    let pointed = gui_window_find_widget_at(window, pos);

    if !pointed.is_null() {
        if let Some(f) = (*pointed).on_pointer_alt {
            f(pointed, event, pos);
        }
    }
}

/// Redraw the title bar and the close button, and tell the app
pub unsafe fn gui_window_on_active_change(window: *mut Window) {
    for i in 0..(*window).widgets_count {
        let widget = *(*window).widgets.add(i);

        if (*widget).rect.y == 0 {
            gui_widget_draw(widget);
        }
    }

    if let Some(f) = (*window).on_active_change {
        f(window);
    }
}

// Grids of cells with 1 pixel between them

pub unsafe extern "C" fn gui_grid_rect(grid: *mut Grid) -> Rect {
    let g = &*grid;

    Rect::new(
        g.x,
        g.y,
        grid_size_spaced(g.cell_width, g.cols, g.border),
        grid_size_spaced(g.cell_height, g.rows, g.border),
    )
}

pub unsafe extern "C" fn gui_grid_cell_rect(grid: *mut Grid, col: i32, row: i32) -> Rect {
    let g = &*grid;

    Rect::new(
        g.x + g.border + col * g.cell_width + col,
        g.y + g.border + row * g.cell_height + row,
        g.cell_width,
        g.cell_height,
    )
}

/// The cell at this position, or the nearest one
pub unsafe extern "C" fn gui_grid_cell_at(grid: *mut Grid, pos: Point) -> GridPos {
    let g = &*grid;
    let x = pos.x - g.x - g.border;
    let y = pos.y - g.y - g.border;

    GridPos {
        col: (x / (g.cell_width + 1)).min(g.cols - 1).max(0),
        row: (y / (g.cell_height + 1)).min(g.rows - 1).max(0),
    }
}

pub unsafe extern "C" fn gui_grid_fill(grid: *mut Grid, window: *mut Window, color: u8) {
    let rect = gui_grid_rect(grid);

    gui_surface_draw_rect((*window).surface, rect, color);
    gui_wm_render_window_region(window, rect);
}

// Lists of items, in pages

const LABEL_H_PADDING: i32 = 4;

pub unsafe extern "C" fn gui_list_widget_init(list: *mut ListWidget) {
    let l = &mut *list;

    l.page_size = l.grid.cols * l.grid.rows;
    l.page_count = 1;
    l.item_count = 0;
    l.cur_page = 0;
    l.cur_index = 0;

    l.widget.rect = gui_grid_rect(&mut l.grid);
    l.widget.data = list as *mut u8;
    l.widget.draw = Some(gui_list_widget_draw);
    l.widget.on_pointer_down = Some(gui_list_widget_on_pointer_down);
}

pub unsafe extern "C" fn gui_list_widget_set_item_count(list: *mut ListWidget, item_count: i32) {
    let l = &mut *list;

    l.item_count = item_count.max(0);
    l.page_count = ((l.item_count + l.page_size - 1) / l.page_size).max(1);
    l.cur_page = l.cur_page.min(l.page_count - 1).max(0);
    l.cur_index = l.cur_index.min(l.item_count - 1).max(0);

    gui_widget_draw(&mut l.widget);
}

pub unsafe extern "C" fn gui_list_widget_set_page(list: *mut ListWidget, page: i32) {
    let l = &mut *list;
    let page = page.min(l.page_count - 1).max(0);

    if page == l.cur_page {
        return;
    }

    l.cur_page = page;
    gui_widget_draw(&mut l.widget);
}

unsafe fn list_draw_cell(list: *mut ListWidget, index: i32, rect: Rect) {
    let l = &*list;
    let t = theme();
    let surface = (*l.widget.window).surface;
    let font = if l.widget.font.is_null() { font_8x8() } else { l.widget.font };
    let selected = index == l.cur_index;
    let fg = if selected { t.press_fg } else { t.widget_fg };
    let bg = if selected { t.press_bg } else { t.widget_bg };

    gui_surface_draw_rect(surface, rect, bg);

    if let Some(get_label) = l.get_label {
        let label = get_label(list, index);

        if !label.is_null() {
            gui_surface_draw_str_cl(surface, rect, LABEL_H_PADDING, font, label, fg, bg);
        }
    }

    if let Some(get_right_label) = l.get_right_label {
        let label = get_right_label(list, index);

        if !label.is_null() {
            gui_surface_draw_str_cr(surface, rect, LABEL_H_PADDING, font, label, fg, bg);
        }
    }
}

unsafe fn list_draw_item(list: *mut ListWidget, index: i32) {
    let l = &mut *list;
    let cell = index - l.cur_page * l.page_size;

    if l.widget.window.is_null() || index >= l.item_count || cell < 0 || cell >= l.page_size {
        return;
    }

    let cols = l.grid.cols;
    let rect = gui_grid_cell_rect(&mut l.grid, cell % cols, cell / cols);

    list_draw_cell(list, index, rect);
    gui_wm_render_window_region((*list).widget.window, rect);
}

pub unsafe extern "C" fn gui_list_widget_set_index(list: *mut ListWidget, index: i32) {
    let l = &mut *list;
    let prev_index = l.cur_index;
    let index = index.min(l.item_count - 1).max(0);
    let page = index / l.page_size;

    if index == l.cur_index && page == l.cur_page {
        return;
    }

    l.cur_index = index;

    if page == l.cur_page {
        list_draw_item(list, prev_index);
        list_draw_item(list, index);
    } else {
        l.cur_page = page;
        gui_widget_draw(&mut l.widget);
    }
}

pub unsafe extern "C" fn gui_list_widget_draw(widget: *mut Widget) {
    let list = (*widget).data as *mut ListWidget;
    let window = (*widget).window;

    if window.is_null() {
        return;
    }

    let surface = (*window).surface;
    let l = &mut *list;

    gui_surface_draw_rect(surface, l.widget.rect, theme().widget_bg);
    gui_surface_draw_border(surface, l.widget.rect, theme().border);

    for cell in 0..l.page_size {
        let rect = gui_grid_cell_rect(&mut l.grid, cell % l.grid.cols, cell / l.grid.cols);
        let index = l.cur_page * l.page_size + cell;

        if index < l.item_count {
            list_draw_cell(list, index, rect);
        }
    }

    gui_wm_render_window_region(window, (*widget).rect);
}

pub unsafe extern "C" fn gui_list_widget_on_pointer_down(widget: *mut Widget, _: Event, pos: Point) {
    let list = (*widget).data as *mut ListWidget;
    let l = &mut *list;
    let gpos = gui_grid_cell_at(&mut l.grid, pos);
    let index = l.cur_page * l.page_size + gpos.row * l.grid.cols + gpos.col;

    if index >= l.item_count {
        return;
    }

    gui_list_widget_set_index(list, index);

    if let Some(on_select) = (*list).on_select {
        on_select(list, index);
    }
}

unsafe extern "C" fn list_on_page_button_down(widget: *mut Widget, event: Event, pos: Point) {
    let list = (*widget).data as *mut ListWidget;

    gui_list_widget_set_page(list, (*list).cur_page + (*widget).tag1);
    gui_button_on_pointer_down(widget, event, pos);
}

/// Make the two buttons which go to the previous and the next page
pub unsafe extern "C" fn gui_list_widget_init_page_buttons(list: *mut ListWidget, prev: *mut Widget, next: *mut Widget) {
    for (button, sprite, step) in [(prev, &sprite_caret_l, -1), (next, &sprite_caret_r, 1)] {
        gui_button_init(button);

        let b = &mut *button;
        b.bitmap = sprite as *const Bitmap as *mut Bitmap;
        b.data = list as *mut u8;
        b.tag1 = step;
        b.on_pointer_down = Some(list_on_page_button_down);
    }
}

// Progress bars

pub unsafe extern "C" fn gui_progress_bar_init(bar: *mut ProgressBar, max_value: i32, cur_value: i32) {
    let b = &mut *bar;

    b._last_fill_width = 0;
    b.widget.data = bar as *mut u8;
    b.widget.draw = Some(gui_progress_bar_draw);
    b.widget.on_pointer_down = Some(progress_bar_on_pointer_down);

    gui_progress_bar_set_values(bar, max_value, cur_value);
}

fn bar_inner_rect(bar: &ProgressBar) -> Rect {
    bar.widget.rect.shrink(1)
}

fn bar_fill_width(bar: &ProgressBar, total_width: i32) -> i32 {
    if bar.max_value <= 0 || total_width <= 0 {
        return 0;
    }

    let width = (total_width as u32).wrapping_mul(bar.cur_value as u32) / bar.max_value as u32;

    (width as i32).min(total_width).max(0)
}

/// Draw only the part of the bar that changed
unsafe fn bar_update_fill(bar: *mut ProgressBar) {
    let b = &mut *bar;
    let inner = bar_inner_rect(b);
    let width = bar_fill_width(b, inner.width);
    let prev = b._last_fill_width;

    if width == prev || b.widget.window.is_null() || b.widget.hidden != 0 {
        return;
    }

    let strip = Rect::new(inner.x + width.min(prev), inner.y, width.max(prev) - width.min(prev), inner.height);
    let color = if width > prev { theme().press_bg } else { theme().widget_bg };

    gui_surface_draw_rect((*b.widget.window).surface, strip, color);
    gui_wm_render_window_region(b.widget.window, strip);

    b._last_fill_width = width;
}

pub unsafe extern "C" fn gui_progress_bar_draw(widget: *mut Widget) {
    let bar = &mut *((*widget).data as *mut ProgressBar);
    let window = bar.widget.window;

    if window.is_null() || bar.widget.hidden != 0 {
        return;
    }

    let surface = (*window).surface;
    let inner = bar_inner_rect(bar);
    let mut fill = inner;
    let mut rest = inner;

    fill.width = bar_fill_width(bar, inner.width);
    rest.x += fill.width;
    rest.width = inner.width - fill.width;

    gui_surface_draw_border(surface, bar.widget.rect, theme().border);
    gui_surface_draw_rect(surface, fill, theme().press_bg);
    gui_surface_draw_rect(surface, rest, theme().widget_bg);

    gui_wm_render_window_region(window, bar.widget.rect);

    bar._last_fill_width = fill.width;
}

pub unsafe extern "C" fn gui_progress_bar_set_values(bar: *mut ProgressBar, max_value: i32, cur_value: i32) {
    let b = &mut *bar;

    b.max_value = max_value.max(0);
    b.cur_value = cur_value.min(b.max_value).max(0);

    bar_update_fill(bar);
}

/// Tell the app which value was clicked
unsafe extern "C" fn progress_bar_on_pointer_down(widget: *mut Widget, _: Event, pos: Point) {
    let bar = (*widget).data as *mut ProgressBar;
    let b = &*bar;
    let inner = bar_inner_rect(b);

    if b.max_value <= 0 || inner.width <= 0 {
        return;
    }

    let offset = (pos.x - inner.x).min(inner.width).max(0);
    let value = (offset as u32).wrapping_mul(b.max_value as u32) / inner.width as u32;

    if let Some(f) = b.on_pointer_down {
        f(bar, value as i32);
    }
}
