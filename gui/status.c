/*
 * Copyright (c) 2025-2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: status.c - Top bar with status and system name
 */

#include <gui.h>

enum {
    FONT_WIDTH = 8,
    FONT_HEIGHT = 16,

    TEXT_X = FONT_WIDTH,
    TEXT_Y = (STATUS_HEIGHT - FONT_HEIGHT) / 2 + 1,

    BRAND_LEN = sizeof(GUI_VERSION) - 1,
    BRAND_WIDTH = (BRAND_LEN + 2) * FONT_WIDTH,

    STATUS_TEXT_BUF_SIZE = (GUI_MIN_WIDTH - BRAND_WIDTH) / FONT_WIDTH - 2 + 1,
};

static surface_st window_surface;
static window_st window;

static widget_st brand_button;
static widget_st *widgets[1];

static char status_text_tmp[STATUS_TEXT_BUF_SIZE];
static char status_text[STATUS_TEXT_BUF_SIZE];

static size_t status_text_len = 0;

static void
gui_status_set_text(const char *text)
{
    font_st *font = font_8x16;
    size_t len;

    if (!text || !text[0]) {
        text = "Ready";
    }

    /* Redrawing passes the current text itself */
    if (text != status_text) {
        strncpy(status_text, text, sizeof(status_text) - 1);
    }

    status_text[sizeof(status_text) - 1] = 0;

    len = strlen(status_text);

    gui_surface_draw_str_at(window.surface, TEXT_X, TEXT_Y, font, status_text, COLOR_WIDGET_FG,
        COLOR_WIDGET_BG);

    /* If the new text is shorter than previous, clear the remaining space */
    if (len < status_text_len) {
        rect_st clear_rect = {
            .x = TEXT_X + len * font->size.width,
            .y = TEXT_Y,
            .width = (status_text_len - len) * font->size.width,
            .height = font->size.height,
        };

        gui_surface_draw_rect(window.surface, clear_rect, COLOR_WIDGET_BG);
    }

    rect_st text_rect = {
        .x = TEXT_X,
        .y = TEXT_Y,
        .width = (STATUS_TEXT_BUF_SIZE - 1) * FONT_WIDTH,
        .height = font->size.height,
    };

    gui_wm_render_window_region(&window, text_rect);

    status_text_len = len;
}

global void
gui_status_set(const char *fmt, ...)
{
    va_list args;

    va_start(args, fmt);
    (void) vsnprintf(status_text_tmp, sizeof(status_text_tmp), fmt, args);
    va_end(args);

    gui_status_set_text(status_text_tmp);
}

global void
gui_status_set_error(int err)
{
    const char *msg = error_message_for(err);

    if (msg) {
        gui_status_set("Error: %s", msg);
    }
}

global void
gui_status_set_alert(const char *fmt, ...)
{
    va_list args;

    va_start(args, fmt);
    (void) vsnprintf(status_text_tmp, sizeof(status_text_tmp), fmt, args);
    va_end(args);

    gui_status_set_text(status_text_tmp);

    /* Flush immediately on alerts */
    gui_fb_flush();
}

static void
draw_window(window_st *window)
{
    gui_surface_draw_h_seg(window->surface, 0, STATUS_HEIGHT - 1, window->rect.width,
        COLOR_BORDER);

    rect_st bg = { .x = 0, .y = 0, .width = window->rect.width, .height = STATUS_HEIGHT - 1 };
    gui_surface_draw_rect(window->surface, bg, COLOR_WIDGET_BG);

    status_text_len = 0;
    gui_status_set_text(status_text);

    gui_window_draw_widgets(window);
}

static void
on_brand_pointer_up(widget_st *widget, event_st event, point_st pos)
{
    gui_button_on_pointer_up(widget, event, pos);
    gui_launch_app(&app_about);
}

global void
gui_status_init(void)
{
    system_info_st *si = &krn_system_info;
    int width = si->fb_width;

    window_surface.size.width = width;
    window_surface.size.height = STATUS_HEIGHT;
    window_surface.pitch = width;
    window_surface.pixels = heap_alloc(width * STATUS_HEIGHT, "Status pixels", 1);

    window.rect.x = 0;
    window.rect.y = 0;
    window.rect.width = width;
    window.rect.height = STATUS_HEIGHT;
    window.surface = &window_surface;
    window.visible = 1;
    window.draw = draw_window;
    window.widgets = widgets;
    window.widgets_capacity = sizeof(widgets) / sizeof(widgets[0]);

    gui_button_init(&brand_button);
    brand_button.label = GUI_VERSION;
    brand_button.rect = gui_rect_make(width - BRAND_WIDTH - 2, 1, BRAND_WIDTH, STATUS_HEIGHT - 3);
    brand_button.hide_border = 1;
    brand_button.on_pointer_up = on_brand_pointer_up;
    gui_window_add_widget(&window, &brand_button);

    gui_wm_set_status_window(&window);
}
