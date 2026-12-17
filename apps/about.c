/*
 * Copyright (c) 2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: about.c - System info app
 */

#include <gui.h>

enum {
    PADDING = 16,
    CONTENT_X = PADDING,
    CONTENT_WIDTH = 272,

    NAME_Y = TITLE_BAR_HEIGHT + 14,
    VERSION_Y = NAME_Y + 20,
    AUTHOR_Y = VERSION_Y + 20,
    ORIGINAL_Y = AUTHOR_Y + 22,
    LICENSE_Y = ORIGINAL_Y + 14,
    SEPARATOR_Y = LICENSE_Y + 18,

    LINE_DISPLAY = 0,
    LINE_CPU_USAGE,
    LINE_MEM_TOTAL,
    LINE_MEM_USED,
    LINE_MEM_AVAIL,
    LINE_COUNT,

    LINES_Y = SEPARATOR_Y + 12,
    LINE_HEIGHT = 15,
    VALUE_X = CONTENT_X + 12 * 8,
    VALUE_LEN = 16,

    WINDOW_WIDTH = CONTENT_WIDTH + 2 * PADDING,
    WINDOW_HEIGHT = LINES_Y + LINE_COUNT * LINE_HEIGHT + 8,

    REFRESH_TICKS = TICK_FREQUENCY, /* 1s */
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];
} app_state_st;

static app_state_st *app_state = NULL;

static void
draw_label(int line, const char *text)
{
    gui_surface_draw_str_at(app_state->window.surface, CONTENT_X, LINES_Y + line * LINE_HEIGHT,
        font_8x8, text, COLOR_WIDGET_FG, COLOR_WIDGET_BG);
}

static void
draw_value(int line, const char *text)
{
    app_state_st *a = app_state;
    rect_st r = gui_rect_make(VALUE_X, LINES_Y + line * LINE_HEIGHT, VALUE_LEN * 8, 8);

    gui_surface_draw_rect(a->window.surface, r, COLOR_WIDGET_BG);
    gui_surface_draw_str_cl(a->window.surface, r, 0, font_8x8, text,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);

    gui_wm_render_window_region(&a->window, r);
}

static void
draw_mem_value(int line, uint32_t bytes)
{
    char buf[VALUE_LEN + 1];

    snprintf(buf, sizeof(buf), "%u KB", bytes >> 10);
    draw_value(line, buf);
}

static void
draw_usage(void)
{
    char buf[VALUE_LEN + 1];

    snprintf(buf, sizeof(buf), "%u%%", krn_timer_get_cpu_usage());
    draw_value(LINE_CPU_USAGE, buf);

    draw_mem_value(LINE_MEM_USED, krn_system_get_used_mem());
    draw_mem_value(LINE_MEM_AVAIL, krn_system_get_avail_mem());
}

static void
draw_centered(int y, font_st *font, const char *text, uint8_t fg)
{
    gui_surface_draw_str_cc(app_state->window.surface,
        gui_rect_make(CONTENT_X, y, CONTENT_WIDTH, font->size.height),
        font, text, fg, COLOR_WIDGET_BG);
}

static void
draw_info(void)
{
    app_state_st *a = app_state;
    system_info_st *si = &krn_system_info;
    char buf[VALUE_LEN + 1];

    draw_centered(NAME_Y, font_8x16, "GentleOS/32", COLOR_ICON_FG);
    draw_centered(VERSION_Y, font_8x8, "Version " GUI_VERSION, COLOR_WIDGET_FG);
    draw_centered(AUTHOR_Y, font_8x16, "by " GUI_CREDIT_NAME, COLOR_WIDGET_FG);
    draw_centered(ORIGINAL_Y, font_8x8, "Original version by " GUI_CREDIT_ORIGINAL,
        COLOR_WIDGET_FG);
    draw_centered(LICENSE_Y, font_8x8, "Free software, GPLv2 license", COLOR_WIDGET_FG);

    gui_surface_draw_h_seg(a->window.surface, CONTENT_X, SEPARATOR_Y, CONTENT_WIDTH,
        COLOR_BORDER);

    draw_label(LINE_DISPLAY, "Display");
    draw_label(LINE_CPU_USAGE, "CPU");
    draw_label(LINE_MEM_TOTAL, "Memory");
    draw_label(LINE_MEM_USED, "Used");
    draw_label(LINE_MEM_AVAIL, "Available");

    snprintf(buf, sizeof(buf), "%dx%dx%d", si->fb_width, si->fb_height, 1 << si->fb_bpp);
    draw_value(LINE_DISPLAY, buf);
    draw_mem_value(LINE_MEM_TOTAL, krn_system_get_total_mem());
    draw_usage();

    gui_wm_render_window_region(&a->window, gui_window_area(&a->window));
}

static void
on_tick(window_st *window)
{
    static unsigned count = 0;

    if (!window->visible) {
        return;
    }

    ++count;

    if (count < REFRESH_TICKS) {
        return;
    }

    count = 0;
    draw_usage();
}

static void
draw_window(window_st *window)
{
    gui_window_draw(window, COLOR_WIDGET_BG);
    draw_info();
}

static void
close_window(window_st *window _unsd)
{
    gui_wm_remove_window(window);
    app_about.main_window = NULL;

    heap_free(app_state);
    app_state = NULL;
}

static void
init_window(void)
{
    app_state_st *a = app_state;

    a->window_surface.size.width = WINDOW_WIDTH;
    a->window_surface.size.height = WINDOW_HEIGHT;
    a->window_surface.pitch = WINDOW_WIDTH;
    a->window_surface.pixels = a->window_pixels;

    a->window.surface = &a->window_surface;
    a->window.title = "About";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_tick = on_tick;
    a->window.on_close = close_window;

    gui_window_init_frame(&a->window, &a->title_bar, &a->close_button);
}

static int
init_app(void)
{
    ASSERT(!app_state);

    app_state = heap_alloc(sizeof(app_state_st), "About app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    init_window();

    app_about.main_window = &app_state->window;

    return E_OK;
}

global app_st app_about = {
    .name = "About",
    .icon = &icon_about,
    .init = init_app,
};
