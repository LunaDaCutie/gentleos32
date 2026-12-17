/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: settings.c - Settings app
 */

#include <gui.h>

enum {
    PADDING = 12,
    LABEL_HEIGHT = 8,
    LABEL_SPACING = 5,

    BUTTON_WIDTH = 248,
    BUTTON_HEIGHT = 28,

    LABEL_Y = TITLE_BAR_HEIGHT + PADDING,
    BUTTON_Y = LABEL_Y + LABEL_HEIGHT + LABEL_SPACING,
    HINT_Y = BUTTON_Y + BUTTON_HEIGHT + 8,

    WINDOW_WIDTH = PADDING + BUTTON_WIDTH + PADDING,
    WINDOW_HEIGHT = HINT_Y + LABEL_HEIGHT + PADDING,
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st logo_button;
    widget_st *widgets[3];
} app_state_st;

static app_state_st *app_state = NULL;

static void
update_logo_button(void)
{
    widget_st *button = &app_state->logo_button;

    button->active = gui_logo_visible;
    button->label = gui_logo_visible ? "Desktop logo: On" : "Desktop logo: Off";
}

static void
on_logo_button_down(widget_st *widget, event_st event, point_st pos)
{
    gui_logo_visible = !gui_logo_visible;
    update_logo_button();

    gui_status_set("Desktop logo %s", gui_logo_visible ? "shown" : "hidden");
    gui_button_on_pointer_down(widget, event, pos);
    gui_wm_redraw_all();
}

static void
draw_window(window_st *window)
{
    gui_window_draw_frame(window, COLOR_WIDGET_BG);

    gui_surface_draw_str_at(window->surface, PADDING, LABEL_Y, font_8x8,
        "Desktop", COLOR_WIDGET_FG, COLOR_WIDGET_BG);
    gui_surface_draw_str_at(window->surface, PADDING, HINT_Y, font_8x8,
        "GentleOS/32 logo, top left", COLOR_TITLE_INACT_FG, COLOR_WIDGET_BG);

    gui_window_draw_widgets(window);
}

static void
close_window(window_st *window)
{
    gui_wm_remove_window(window);
    app_settings.main_window = NULL;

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
    a->window.title = "Settings";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_close = close_window;

    gui_window_init_frame(&a->window, &a->title_bar, &a->close_button);

    gui_button_init(&a->logo_button);
    a->logo_button.rect = gui_rect_make(PADDING, BUTTON_Y, BUTTON_WIDTH, BUTTON_HEIGHT);
    a->logo_button.on_pointer_down = on_logo_button_down;
    gui_window_add_widget(&a->window, &a->logo_button);

    update_logo_button();
}

static int
init_app(void)
{
    ASSERT(!app_state);

    app_state = heap_alloc(sizeof(app_state_st), "Settings app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    memset(app_state, 0, sizeof(app_state_st));
    init_window();

    app_settings.main_window = &app_state->window;

    return E_OK;
}

global app_st app_settings = {
    .name = "Settings",
    .icon = &icon_settings,
    .init = init_app,
};
