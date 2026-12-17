/*
 * Copyright (c) 2025-2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: close_button.c - Window close button widget
 */

#include <gui.h>

enum {
    CROSS_SIZE = 8,
};

static void
gui_close_button_draw(widget_st *widget)
{
    window_st *win = widget->window;
    rect_st rect = widget->rect;
    int is_pressed = (widget == widget->window->pressed_widget) || widget->active;
    int bg_col, fg_col, i, x, y;

    if (is_pressed || widget->hovered) {
        bg_col = COLOR_TITLE_SEL_BG;
        fg_col = COLOR_TITLE_SEL_FG;
    } else if (win->active) {
        bg_col = COLOR_TITLE_ACT_BG;
        fg_col = COLOR_TITLE_ACT_FG;
    } else {
        bg_col = COLOR_WIDGET_BG;
        fg_col = COLOR_TITLE_INACT_FG;
    }

    gui_surface_draw_rect(win->surface, rect, bg_col);
    gui_surface_draw_h_seg(win->surface, rect.x, rect.y, rect.width, COLOR_BORDER);
    gui_surface_draw_h_seg(win->surface, rect.x, rect.y + rect.height - 1, rect.width,
        COLOR_BORDER);
    gui_surface_draw_v_seg(win->surface, rect.x + rect.width - 1, rect.y, rect.height,
        COLOR_BORDER);

    x = rect.x + (rect.width - CROSS_SIZE - 1) / 2;
    y = rect.y + (rect.height - CROSS_SIZE) / 2;

    for (i = 0; i < CROSS_SIZE; ++i) {
        gui_surface_draw_h_seg(win->surface, x + i, y + i, 2, fg_col);
        gui_surface_draw_h_seg(win->surface, x + CROSS_SIZE - 1 - i, y + i, 2, fg_col);
    }

    gui_wm_render_window_region(widget->window, widget->rect);
}

static void
gui_close_button_on_pointer_up(widget_st *widget, event_st event, point_st pos)
{
    window_st *window = widget->window;

    gui_button_on_pointer_up(widget, event, pos);

    if (window && window->on_close) {
        window->on_close(window);
    }
}

global void
gui_close_button_init(widget_st *button, window_st *window)
{
    gui_button_init(button);
    button->rect.x = window->rect.width - TITLE_BAR_HEIGHT;
    button->rect.y = 0;
    button->rect.width = TITLE_BAR_HEIGHT;
    button->rect.height = TITLE_BAR_HEIGHT;
    button->draw = gui_close_button_draw;
    button->on_pointer_up = gui_close_button_on_pointer_up;
}
