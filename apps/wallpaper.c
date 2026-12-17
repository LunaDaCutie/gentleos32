/*
 * Copyright (c) 2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: wallpaper.c - Wallpaper app, changes the wallpaper and the OS colors
 */

#include <gui.h>

enum {
    PADDING = 12,
    LABEL_HEIGHT = 8,
    LABEL_SPACING = 5,

    LIST_ROWS = 9,
    LIST_CELL_WIDTH = 128,
    LIST_CELL_HEIGHT = 20,
    LIST_WIDTH = GRID_WIDTH_SPACED(LIST_CELL_WIDTH, 1, 1),
    LIST_HEIGHT = GRID_HEIGHT_SPACED(LIST_CELL_HEIGHT, LIST_ROWS, 1),

    LABEL_Y = TITLE_BAR_HEIGHT + PADDING,
    CONTENT_Y = LABEL_Y + LABEL_HEIGHT + LABEL_SPACING,

    /* Miniature of the whole screen */
    PREVIEW_X = PADDING + LIST_WIDTH + PADDING,
    PREVIEW_WIDTH = 224,
    PREVIEW_HEIGHT = LIST_HEIGHT,
    PREVIEW_BAR_HEIGHT = 10,

    WINDOW_WIDTH = PREVIEW_X + PREVIEW_WIDTH + PADDING,
    WINDOW_HEIGHT = CONTENT_Y + LIST_HEIGHT + PADDING,
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    list_widget_st list;
    widget_st *widgets[3];
} app_state_st;

static app_state_st *app_state = NULL;

static const char *
get_label(list_widget_st *list _unsd, int index)
{
    return gui_wallpaper_name(index);
}

static void
on_select(list_widget_st *list _unsd, int index)
{
    if (index != gui_wallpaper_index) {
        gui_wallpaper_set(index);
        gui_wm_redraw_all();
    }
}

static void
draw_preview(surface_st *sf)
{
    rect_st frame = gui_rect_make(PREVIEW_X, CONTENT_Y, PREVIEW_WIDTH, PREVIEW_HEIGHT);
    rect_st r = gui_rect_shrink(frame, 1);
    rect_st bar = gui_rect_make(r.x, r.y, r.width, PREVIEW_BAR_HEIGHT);
    rect_st win = gui_rect_make(r.x + 24, r.y + 34, 100, 64);

    r.y += PREVIEW_BAR_HEIGHT;
    r.height -= 2 * PREVIEW_BAR_HEIGHT;

    for (int y = 0; y < r.height; ++y) {
        gui_wallpaper_draw_row(sf->pixels + (r.y + y) * sf->pitch + r.x, 0, y, r.width, r.size);
    }

    /* Status bar and taskbar */
    gui_surface_draw_rect(sf, bar, COLOR_WIDGET_BG);
    bar.y = r.y + r.height;
    gui_surface_draw_rect(sf, bar, COLOR_WIDGET_BG);
    gui_surface_draw_rect(sf, gui_rect_make(bar.x + 4, bar.y + 2, 6, 6), COLOR_ICON_FG);
    gui_surface_draw_rect(sf, gui_rect_make(bar.x + 16, bar.y + 1, 36, 8), COLOR_TITLE_ACT_BG);

    /* Window with a few lines of text and a button */
    gui_surface_draw_round_rect(sf, win, COLOR_WIDGET_BG, COLOR_BORDER);
    gui_surface_draw_rect(sf, gui_rect_make(win.x + 2, win.y + 2, win.width - 4, 10),
        COLOR_TITLE_ACT_BG);
    gui_surface_draw_rect(sf, gui_rect_make(win.x + 10, win.y + 21, 70, 2), COLOR_WIDGET_FG);
    gui_surface_draw_rect(sf, gui_rect_make(win.x + 10, win.y + 29, 52, 2), COLOR_TITLE_INACT_FG);
    gui_surface_draw_round_rect(sf, gui_rect_make(win.x + 56, win.y + 43, 34, 13),
        COLOR_ACCENT, -1);

    gui_surface_draw_border(sf, frame, COLOR_BORDER);
}

static void
draw_window(window_st *window)
{
    gui_window_draw_frame(window, COLOR_WIDGET_BG);

    gui_surface_draw_str_at(window->surface, PADDING, LABEL_Y, font_8x8,
        "Choose one", COLOR_WIDGET_FG, COLOR_WIDGET_BG);
    gui_surface_draw_str_at(window->surface, PREVIEW_X, LABEL_Y, font_8x8,
        "Preview", COLOR_WIDGET_FG, COLOR_WIDGET_BG);

    draw_preview(window->surface);

    gui_window_draw_widgets(window);
}

static void
close_window(window_st *window _unsd)
{
    gui_wm_remove_window(window);
    app_wallpaper.main_window = NULL;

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
    a->window.title = "Wallpaper";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_close = close_window;

    gui_window_init_frame(&a->window, &a->title_bar, &a->close_button);
}

static void
init_list(void)
{
    app_state_st *a = app_state;

    a->list.grid.cell_width = LIST_CELL_WIDTH;
    a->list.grid.cell_height = LIST_CELL_HEIGHT;
    a->list.grid.cols = 1;
    a->list.grid.rows = LIST_ROWS;
    a->list.grid.border = 1;
    a->list.grid.x = PADDING;
    a->list.grid.y = CONTENT_Y;

    a->list.get_label = get_label;
    a->list.on_select = on_select;

    gui_list_widget_init(&a->list);
    gui_window_add_widget(&a->window, &a->list.widget);

    gui_list_widget_set_item_count(&a->list, gui_wallpaper_count());
    gui_list_widget_set_index(&a->list, gui_wallpaper_index);
}

static int
init_app(void)
{
    ASSERT(!app_state);

    app_state = heap_alloc(sizeof(app_state_st), "Wallpaper app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    init_window();
    init_list();

    app_wallpaper.main_window = &app_state->window;

    return E_OK;
}

global app_st app_wallpaper = {
    .name = "Wallpaper",
    .icon = &icon_wallpaper,
    .init = init_app,
};
