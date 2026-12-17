/*
 * Copyright (c) 2025-2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: wm.c - Window manager
 */

#include <gui.h>

enum {
    WINDOWS_COUNT_MAX = GUI_WINDOWS_MAX,
};

global rect_st gui_wm_container = { 0 };

static window_st *gui_wm_panel_window = NULL;
static window_st *gui_wm_status_window = NULL;
static window_st *gui_wm_windows[WINDOWS_COUNT_MAX];

global bitmap_st *gui_wm_wallpaper = NULL;

static widget_st *gui_wm_hovered_widget = NULL;

/* Horizontal distance of the rounded window edge for the outermost rows */
static const uint8_t gui_wm_corner_insets[] = { 4, 2, 1, 1 };

enum {
    CORNER_SIZE = sizeof(gui_wm_corner_insets) / sizeof(gui_wm_corner_insets[0]),
};

global void
gui_wm_toggle_window_active(window_st *w, int active)
{
    if (w->active == active) {
        return;
    }

    w->active = active;

    if (active) {
        gui_status_set("");
    }

    gui_window_on_active_change(w);
}

/* Render what's visible behind the rounded corners of a window */
static void
gui_wm_render_corners(rect_st r)
{
    int right = r.x + r.width - CORNER_SIZE;
    int bottom = r.y + r.height - CORNER_SIZE;

    gui_wm_render_desktop_region(gui_rect_make(r.x, r.y, CORNER_SIZE, CORNER_SIZE), NULL);
    gui_wm_render_desktop_region(gui_rect_make(right, r.y, CORNER_SIZE, CORNER_SIZE), NULL);
    gui_wm_render_desktop_region(gui_rect_make(r.x, bottom, CORNER_SIZE, CORNER_SIZE), NULL);
    gui_wm_render_desktop_region(gui_rect_make(right, bottom, CORNER_SIZE, CORNER_SIZE), NULL);
}

global void
gui_wm_raise_window(struct window *w)
{
    unsigned i;

    for (i = 0; i < WINDOWS_COUNT_MAX; ++i) {
        if (gui_wm_windows[i] == w) {
            break;
        }
    }

    if (i == WINDOWS_COUNT_MAX) {
        return;
    }

    if (i > 0) {
        for (; i > 0; --i) {
            gui_wm_windows[i] = gui_wm_windows[i - 1];
            gui_wm_toggle_window_active(gui_wm_windows[i], 0);
        }
    }

    gui_wm_windows[0] = w;
    gui_wm_toggle_window_active(w, 1);

    gui_wm_render_desktop_region(w->rect, w);
    gui_wm_render_corners(w->rect);

    gui_panel_update();
}

global int
gui_wm_free_slots(void)
{
    unsigned i;
    int count = 0;

    for (i = 0; i < WINDOWS_COUNT_MAX; ++i) {
        if (gui_wm_windows[i] == NULL) {
            ++count;
        }
    }

    return count;
}

global int
gui_wm_add_window(struct window *w)
{
    unsigned i;

    w->draw(w);

    for (i = 0; i < WINDOWS_COUNT_MAX; ++i) {
        if (gui_wm_windows[i] == w) {
            gui_wm_raise_window(w);
            return E_OK;
        }

        if (gui_wm_windows[i] == NULL) {
            gui_wm_windows[i] = w;
            w->visible = 1;
            gui_wm_raise_window(w);
            return E_OK;
        }
    }

    return E_TOO_MANY_WINDOWS;
}

global void
gui_wm_remove_window(struct window *w)
{
    unsigned i;

    /* The window is usually freed right after */
    if (gui_wm_hovered_widget && gui_wm_hovered_widget->window == w) {
        gui_wm_hovered_widget = NULL;
    }

    for (i = 0; i < WINDOWS_COUNT_MAX; ++i) {
        if (gui_wm_windows[i] == w) {
            w->visible = 0;
            gui_wm_windows[i] = NULL;
            gui_wm_toggle_window_active(w, 0);

            break;
        }
    }

    for (; i < WINDOWS_COUNT_MAX; ++i) {
        gui_wm_windows[i] = (i + 1 < WINDOWS_COUNT_MAX) ? gui_wm_windows[i + 1] : NULL;
    }

    if (gui_wm_windows[0]) {
        gui_wm_toggle_window_active(gui_wm_windows[0], 1);
    } else {
        gui_status_set("");
    }

    gui_wm_render_desktop_region(w->rect, NULL);

    gui_panel_update();
}

global int
gui_wm_is_valid_pattern(bitmap_st *b)
{
    return b->bpp == 1 && b->size.width % 8 == 0;
}

global int
gui_wm_is_valid_pixelart(bitmap_st *b)
{
    return b->bpp == 8 && b->size.width == 64 && b->size.height == 43;
}

global int
gui_wm_is_valid_tile(bitmap_st *b)
{
    return b->bpp == 8 && b->size.width > 0 && b->size.height > 0;
}

global int
gui_wm_is_valid_wallpaper(bitmap_st *b)
{
    return 0
        || gui_wm_is_valid_pattern(b)
        || gui_wm_is_valid_pixelart(b)
        || gui_wm_is_valid_tile(b);
}

static void
gui_wm_render_wallpaper(rect_st rect)
{
    gui_fb_draw_start();

    if (!gui_wm_wallpaper && gui_theme.gradient) {
        gui_fb_draw_gradient(rect, COLOR_DESKTOP, COLOR_DESKTOP_ALT);
    } else if (!gui_wm_wallpaper) {
        gui_fb_draw_rect(rect, COLOR_DESKTOP, 1);
    } else if (gui_wm_is_valid_pattern(gui_wm_wallpaper)) {
        gui_fb_draw_pattern(rect, gui_wm_wallpaper, COLOR_DESKTOP_ALT, COLOR_DESKTOP);
    } else if (gui_wm_is_valid_pixelart(gui_wm_wallpaper)) {
        gui_fb_draw_pixelart(rect, gui_wm_wallpaper);
    } else if (gui_wm_is_valid_tile(gui_wm_wallpaper)) {
        gui_fb_draw_tiles(rect, gui_wm_wallpaper);
    }

    gui_fb_draw_end();
}

static void
gui_wm_render_window_part(window_st *window, rect_st desktop_reg, rect_st part)
{
    rect_st window_reg;

    desktop_reg = gui_rect_clip(desktop_reg, part);

    if (gui_rect_is_empty(desktop_reg)) {
        return;
    }

    window_reg = gui_rect_translate_back(desktop_reg, window->rect.pos);
    gui_fb_draw_surface(desktop_reg.x, desktop_reg.y, window->surface, window_reg, 1);
}

static void
gui_wm_render_border_part(rect_st desktop_reg, int x, int y, int width)
{
    rect_st rect = gui_rect_clip(gui_rect_make(x, y, width, 1), desktop_reg);

    if (!gui_rect_is_empty(rect)) {
        gui_fb_draw_rect(rect, COLOR_BORDER, 1);
    }
}

/* Render a row of the window which is affected by its rounded corners */
static void
gui_wm_render_corner_row(window_st *window, rect_st desktop_reg, int row, int y)
{
    rect_st r = window->rect;
    int inset = gui_wm_corner_insets[row];
    int width = row > 0 ? MAX(1, gui_wm_corner_insets[row - 1] - inset) : 0;

    gui_wm_render_window_part(window, desktop_reg,
        gui_rect_make(r.x + inset, y, r.width - 2 * inset, 1));

    if (width > 0) {
        gui_wm_render_border_part(desktop_reg, r.x + inset, y, width);
        gui_wm_render_border_part(desktop_reg, r.x + r.width - inset - width, y, width);
    }
}

global void
gui_wm_render_window_surface(window_st *window, rect_st desktop_reg)
{
    rect_st r = window->rect;
    int i;

    gui_fb_draw_start();

    if (window == gui_wm_panel_window || window == gui_wm_status_window) {
        gui_wm_render_window_part(window, desktop_reg, r);
    } else {
        gui_wm_render_window_part(window, desktop_reg,
            gui_rect_make(r.x, r.y + CORNER_SIZE, r.width, r.height - 2 * CORNER_SIZE));

        for (i = 0; i < CORNER_SIZE; ++i) {
            gui_wm_render_corner_row(window, desktop_reg, i, r.y + i);
            gui_wm_render_corner_row(window, desktop_reg, i, r.y + r.height - 1 - i);
        }
    }

    gui_fb_draw_end();
}

/*
 * Re-render a specified region of the desktop to the screen,
 * by rendering that region in all windows from the bottom up,
 * starting from a specified bottom window
 */
global void
gui_wm_render_desktop_region(rect_st rect, window_st *bottom_window)
{
    window_st *w;
    int started = (bottom_window == NULL);

    if (!bottom_window) {
        gui_wm_render_wallpaper(rect);
    }

    for (int i = WINDOWS_COUNT_MAX - 1; i >= 0; --i) {
        w = gui_wm_windows[i];

        if (w && w == bottom_window) {
            started = 1;
        }

        if (w && started) {
            gui_wm_render_window_surface(w, rect);
        }
    }
}

global void
gui_wm_render_window_region(window_st *window, rect_st window_reg)
{
    rect_st desktop_reg;

    if (!window->visible || gui_rect_is_empty(window_reg)) {
        return;
    }

    if (krn_system_info.fb_planar) {
        window_reg = gui_rect_snap_window_reg(window_reg);
    }

    desktop_reg = gui_rect_translate(window_reg, window->rect.pos);

    if (window == gui_wm_panel_window || window == gui_wm_status_window) {
        gui_wm_render_window_surface(window, desktop_reg);
    } else {
        gui_wm_render_desktop_region(desktop_reg, window);
    }
}

global window_st *
gui_wm_find_window(uint16_t x, uint16_t y)
{
    point_st p = { .x = x, .y = y };

    if (gui_wm_panel_window && gui_rect_contains_point(gui_wm_panel_window->rect, p)) {
        return gui_wm_panel_window;
    }

    if (gui_wm_status_window && gui_rect_contains_point(gui_wm_status_window->rect, p)) {
        return gui_wm_status_window;
    }

    for (size_t i = 0; i < WINDOWS_COUNT_MAX; ++i) {
        window_st *w = gui_wm_windows[i];

        if (!w) {
            break;
        }

        if (gui_rect_contains_point(w->rect, p)) {
            return w;
        }
    }

    return NULL;
}

global window_st *
gui_wm_window_at_index(int index)
{
    return (index >= 0 && index < WINDOWS_COUNT_MAX) ? gui_wm_windows[index] : NULL;
}

global void
gui_wm_update_hover(uint16_t x, uint16_t y)
{
    window_st *window = gui_wm_find_window(x, y);
    widget_st *prev = gui_wm_hovered_widget;
    widget_st *widget = NULL;

    if (window) {
        point_st pos = { .x = x - window->rect.x, .y = y - window->rect.y };
        widget = gui_window_find_widget_at(window, pos);
    }

    if (widget && !widget->hoverable) {
        widget = NULL;
    }

    if (widget == prev) {
        return;
    }

    gui_wm_hovered_widget = widget;

    if (prev) {
        prev->hovered = 0;
        gui_widget_draw(prev);
    }

    if (widget) {
        widget->hovered = 1;
        gui_widget_draw(widget);
    }
}

global window_st *
gui_wm_top_window(void)
{
    return gui_wm_windows[0];
}

global void
gui_wm_redraw_all(void)
{
    window_st *w;

    for (int i = 0; i < WINDOWS_COUNT_MAX; ++i) {
        w = gui_wm_windows[i];

        if (w) {
            w->draw(w);
        }
    }

    gui_wm_render_desktop_region(gui_wm_container, NULL);

    w = gui_wm_panel_window;
    if (w) {
        w->draw(w);
        gui_wm_render_window_region(w, gui_window_area(w));
    }

    w = gui_wm_status_window;
    if (w) {
        w->draw(w);
        gui_wm_render_window_region(w, gui_window_area(w));
    }
}

global void
gui_wm_on_tick(void)
{
    for (size_t i = 0; i < WINDOWS_COUNT_MAX; ++i) {
        window_st *w = gui_wm_windows[i];

        if (!w) {
            break;
        }

        if (w->on_tick) {
            w->on_tick(w);
        }
    }

    gui_panel_on_tick();
}

global void
gui_wm_set_panel_window(window_st *w)
{
    w->draw(w);
    gui_wm_panel_window = w;
    gui_wm_render_window_region(w, gui_window_area(w));
}

global void
gui_wm_set_status_window(window_st *w)
{
    w->draw(w);
    gui_wm_status_window = w;
    gui_wm_render_window_region(w, gui_window_area(w));
}

global void
gui_wm_init(void)
{
    system_info_st *si = &krn_system_info;

    gui_wm_container.x = 0;
    gui_wm_container.y = STATUS_HEIGHT;
    gui_wm_container.width = si->fb_width;
    gui_wm_container.height = si->fb_height - PANEL_HEIGHT - STATUS_HEIGHT;
    gui_wm_render_wallpaper(gui_wm_container);

    gui_status_init();
    gui_panel_init();
}
