/*
 * Copyright (c) 2025-2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: panel.c - Bottom taskbar
 */

#include <gui.h>

enum {
    BUTTON_Y = 2,
    BUTTON_HEIGHT = PANEL_HEIGHT - 3,

    LOGO_CELL = 5,
    LOGO_SIZE = 2 * LOGO_CELL + 2,
    LOGO_X = 8,
    APPS_LABEL_X = LOGO_X + LOGO_SIZE + 6,

    APPS_X = 2,
    APPS_WIDTH = APPS_LABEL_X + 4 * 8 + 8,

    CLOCK_LEN = 12, /* "16 Dec 21:06" */
    CLOCK_WIDTH = CLOCK_LEN * 8 + 16,

    TASK_GAP = 2,
    TASKS_X = APPS_X + APPS_WIDTH + 6,
    TASK_MAX_WIDTH = 112,
    TASK_PADDING = 6,

    WIDGETS_COUNT = 2 + GUI_WINDOWS_MAX,
};

static surface_st window_surface;
static window_st window;

static widget_st apps_button;
static widget_st clock_button;
static widget_st task_buttons[GUI_WINDOWS_MAX];
static widget_st *widgets[WIDGETS_COUNT];

/* Open windows in the order in which they were opened */
static window_st *tasks[GUI_WINDOWS_MAX];
static int tasks_count = 0;

static char clock_text[CLOCK_LEN + 1];

static int
is_button_pressed(widget_st *widget)
{
    return widget == widget->window->pressed_widget || widget->active;
}

/* Draw the background of a button and return its color */
static uint8_t
draw_button_bg(widget_st *widget, int is_highlighted)
{
    surface_st *surface = widget->window->surface;
    uint8_t bg = COLOR_WIDGET_BG;

    if (is_button_pressed(widget)) {
        bg = COLOR_PRESS_BG;
    } else if (widget->hovered || is_highlighted) {
        bg = COLOR_HOVER_BG;
    }

    gui_surface_draw_rect(surface, widget->rect, COLOR_WIDGET_BG);
    gui_surface_draw_round_rect(surface, widget->rect, bg, -1);

    return bg;
}

static void
draw_apps_button(widget_st *widget)
{
    surface_st *surface = widget->window->surface;
    uint8_t bg = draw_button_bg(widget, 0);
    int is_pressed = is_button_pressed(widget);
    uint8_t fg = is_pressed ? COLOR_PRESS_FG : COLOR_WIDGET_FG;
    uint8_t logo_color = is_pressed ? COLOR_PRESS_FG : COLOR_ICON_FG;
    int x = widget->rect.x + LOGO_X;
    int y = widget->rect.y + (widget->rect.height - LOGO_SIZE) / 2;
    int i;

    for (i = 0; i < 4; ++i) {
        gui_surface_draw_rect(surface,
            gui_rect_make(x + (i % 2) * (LOGO_CELL + 2), y + (i / 2) * (LOGO_CELL + 2),
                LOGO_CELL, LOGO_CELL),
            logo_color);
    }

    gui_surface_draw_str_cl(surface, widget->rect, APPS_LABEL_X, font_8x16, "Apps", fg, bg);
    gui_wm_render_window_region(widget->window, widget->rect);
}

static void
draw_task_button(widget_st *widget)
{
    surface_st *surface = widget->window->surface;
    window_st *task = tasks[widget->tag1];
    rect_st rect = widget->rect;
    rect_st label_rect = rect;
    uint8_t bg = draw_button_bg(widget, task->active);
    uint8_t fg = is_button_pressed(widget) ? COLOR_PRESS_FG : COLOR_WIDGET_FG;

    label_rect.width -= TASK_PADDING;
    gui_surface_draw_str_cl(surface, label_rect, TASK_PADDING, font_8x16, task->title, fg, bg);

    /* Underline all the open windows, and the active one with a longer line */
    if (task->active) {
        rect.x += 2;
        rect.width -= 4;
    } else {
        rect.x += rect.width / 2 - 6;
        rect.width = 12;
    }

    gui_surface_draw_rect(surface,
        gui_rect_make(rect.x, rect.y + rect.height - 2, rect.width, 2),
        task->active ? COLOR_ACCENT : COLOR_BORDER);

    gui_wm_render_window_region(widget->window, widget->rect);
}

static void
draw_window(window_st *window)
{
    gui_surface_draw_rect(window->surface, gui_window_area(window), COLOR_WIDGET_BG);
    gui_surface_draw_h_seg(window->surface, 0, 0, window->rect.width, COLOR_BORDER);

    gui_window_draw_widgets(window);
}

static void
on_apps_pointer_up(widget_st *widget, event_st event, point_st pos)
{
    window_st *launcher = app_launcher.main_window;

    gui_button_on_pointer_up(widget, event, pos);

    if (launcher) {
        launcher->on_close(launcher);
    } else {
        gui_launch_app(&app_launcher);
    }
}

static void
on_clock_pointer_up(widget_st *widget, event_st event, point_st pos)
{
    gui_button_on_pointer_up(widget, event, pos);
    gui_launch_app(&app_calendar);
}

static void
on_task_pointer_up(widget_st *widget, event_st event, point_st pos)
{
    gui_button_on_pointer_up(widget, event, pos);
    gui_wm_raise_window(tasks[widget->tag1]);
}

static int
find_task(window_st *w)
{
    int i;

    for (i = 0; i < tasks_count; ++i) {
        if (tasks[i] == w) {
            return i;
        }
    }

    return -1;
}

static int
is_window_open(window_st *w)
{
    int i;

    for (i = 0; i < GUI_WINDOWS_MAX; ++i) {
        if (gui_wm_window_at_index(i) == w) {
            return 1;
        }
    }

    return 0;
}

static void
layout_tasks(void)
{
    int avail = clock_button.rect.x - 6 - TASKS_X;
    int width = tasks_count ? MIN(TASK_MAX_WIDTH, avail / tasks_count - TASK_GAP) : 0;
    int i;

    for (i = 0; i < GUI_WINDOWS_MAX; ++i) {
        task_buttons[i].hidden = i >= tasks_count;
        task_buttons[i].rect = gui_rect_make(TASKS_X + i * (width + TASK_GAP), BUTTON_Y,
            width, BUTTON_HEIGHT);
    }
}

/* Synchronize the buttons with the list of open windows */
global void
gui_panel_update(void)
{
    window_st *w;
    int i, count = 0;

    if (!window.surface) {
        return;
    }

    /* Closed windows may be already freed, so only compare their pointers */
    for (i = 0; i < tasks_count; ++i) {
        if (is_window_open(tasks[i])) {
            tasks[count++] = tasks[i];
        }
    }

    tasks_count = count;

    for (i = 0; i < GUI_WINDOWS_MAX; ++i) {
        w = gui_wm_window_at_index(i);

        if (w && w != app_launcher.main_window && find_task(w) < 0) {
            tasks[tasks_count++] = w;
        }
    }

    w = gui_wm_top_window();
    apps_button.active = w && w == app_launcher.main_window;

    layout_tasks();
    draw_window(&window);
    gui_wm_render_window_region(&window, gui_window_area(&window));
}

static int
update_clock(void)
{
    char text[CLOCK_LEN + 1];
    time_st t;

    time_get(&t);
    snprintf(text, sizeof(text), "%2d %s %02d:%02d",
        t.day, TIME_MONTH_NAMES_SHORT[t.month - 1], t.hour, t.minute);

    if (strcmp(text, clock_text) == 0) {
        return 0;
    }

    strncpy(clock_text, text, sizeof(clock_text));

    return 1;
}

global void
gui_panel_on_tick(void)
{
    static unsigned count = 0;

    if (++count < TICK_FREQUENCY) {
        return;
    }

    count = 0;

    if (update_clock()) {
        gui_widget_draw(&clock_button);
    }
}

static void
init_window(void)
{
    system_info_st *si = &krn_system_info;
    int width = si->fb_width;

    window_surface.size.width = width;
    window_surface.size.height = PANEL_HEIGHT;
    window_surface.pitch = width;
    window_surface.pixels = heap_alloc(width * PANEL_HEIGHT, "Panel pixels", 1);

    window.rect.x = 0;
    window.rect.y = si->fb_height - PANEL_HEIGHT;
    window.rect.width = width;
    window.rect.height = PANEL_HEIGHT;
    window.surface = &window_surface;
    window.widgets = widgets;
    window.widgets_capacity = sizeof(widgets) / sizeof(widgets[0]);
    window.visible = 1;
    window.draw = draw_window;
}

static void
init_buttons(void)
{
    int i;

    gui_button_init(&apps_button);
    apps_button.rect = gui_rect_make(APPS_X, BUTTON_Y, APPS_WIDTH, BUTTON_HEIGHT);
    apps_button.draw = draw_apps_button;
    apps_button.on_pointer_up = on_apps_pointer_up;
    gui_window_add_widget(&window, &apps_button);

    update_clock();

    gui_button_init(&clock_button);
    clock_button.rect = gui_rect_make(window.rect.width - CLOCK_WIDTH - 2, BUTTON_Y,
        CLOCK_WIDTH, BUTTON_HEIGHT);
    clock_button.label = clock_text;
    clock_button.hide_border = 1;
    clock_button.on_pointer_up = on_clock_pointer_up;
    gui_window_add_widget(&window, &clock_button);

    for (i = 0; i < GUI_WINDOWS_MAX; ++i) {
        gui_button_init(&task_buttons[i]);
        task_buttons[i].tag1 = i;
        task_buttons[i].hidden = 1;
        task_buttons[i].draw = draw_task_button;
        task_buttons[i].on_pointer_up = on_task_pointer_up;
        gui_window_add_widget(&window, &task_buttons[i]);
    }
}

global void
gui_panel_init(void)
{
    init_window();
    init_buttons();

    gui_wm_set_panel_window(&window);
}
