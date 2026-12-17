/*
 * Copyright (c) 2025-2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: button.c - Button widget
 */

#include <gui.h>

global void
gui_button_init(widget_st *widget)
{
    widget->on_pointer_down = gui_button_on_pointer_down;
    widget->on_pointer_up = gui_button_on_pointer_up;
    widget->on_pointer_out = gui_button_on_pointer_out;
    widget->draw = gui_button_draw;
    widget->hoverable = 1;
}

global void
gui_button_on_pointer_down(widget_st *widget, event_st event _unsd, point_st pos _unsd)
{
    gui_widget_draw(widget);
}

global void
gui_button_on_pointer_up(widget_st *widget, event_st event _unsd, point_st pos _unsd)
{
    gui_widget_draw(widget);
}

global void
gui_button_on_pointer_out(widget_st *widget, event_st event _unsd, point_st pos _unsd)
{
    widget->window->pressed_widget = NULL;
    gui_widget_draw(widget);
}

global void
gui_button_draw(widget_st *widget)
{
    surface_st *surface = widget->window->surface;
    font_st *font = widget->font ? widget->font : font_8x16;
    rect_st rect = widget->rect;
    rect_st icon_rect = rect;
    rect_st label_rect = rect;
    int is_pressed = (widget == widget->window->pressed_widget) || widget->active;
    uint8_t bg = is_pressed ? COLOR_PRESS_BG : widget->hovered ? COLOR_HOVER_BG : COLOR_WIDGET_BG;
    uint8_t fg = is_pressed ? COLOR_PRESS_FG : COLOR_WIDGET_FG;

    gui_surface_draw_round_rect(surface, rect, bg, widget->hide_border ? -1 : COLOR_BORDER);

    if (widget->bitmap && widget->label) {
        /* Icon with a caption below */
        label_rect.height = font->size.height + 8;
        label_rect.y = rect.y + rect.height - label_rect.height;
        icon_rect.height -= label_rect.height - 4;
    }

    if (widget->bitmap) {
        gui_surface_draw_bitmap_centered(surface, icon_rect, widget->bitmap,
            (widget->label && !is_pressed) ? COLOR_ICON_FG : fg);
    }

    if (widget->label) {
        gui_surface_draw_str_cc(surface, label_rect, font, widget->label, fg, bg);
    }

    gui_wm_render_window_region(widget->window, rect);
}
