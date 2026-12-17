/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: life.c - Conway's Game of Life, the first app with Rust code
 *
 * The rules and the random start are written in Rust (rust/lib.rs), this
 * file only draws the window and the cells.
 */

#include <gui.h>
#include <rust.h>

enum {
    CELL = 6,
    PADDING = 6,
    HEADER_H = 16,

    HEADER_Y = TITLE_BAR_HEIGHT + PADDING,
    GRID_X = PADDING,
    GRID_Y = HEADER_Y + HEADER_H + PADDING,
    GRID_W = RUST_LIFE_W * CELL,
    GRID_H = RUST_LIFE_H * CELL,

    WINDOW_WIDTH = PADDING + GRID_W + PADDING,
    WINDOW_HEIGHT = GRID_Y + GRID_H + PADDING,

    STEP_MSECS = 120,
    CELLS = RUST_LIFE_W * RUST_LIFE_H,
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];

    uint8_t cells[CELLS];
    uint8_t next[CELLS];
    uint32_t generation;
    uint32_t alive;
    uint32_t last_msecs;
    int paused;
} app_state_st;

static app_state_st *app_state = NULL;

static void
draw_header(void)
{
    app_state_st *a = app_state;
    rect_st rect = gui_rect_make(PADDING, HEADER_Y, GRID_W, HEADER_H);
    char buf[48];

    gui_surface_draw_rect(a->window.surface, rect, COLOR_WIDGET_BG);
    snprintf(buf, sizeof(buf), "Gen %lu  Alive %lu%s", (unsigned long)a->generation,
        (unsigned long)a->alive, a->paused ? "  Paused" : "");
    gui_surface_draw_str_at(a->window.surface, PADDING, HEADER_Y, font_8x16, buf,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);
    gui_surface_draw_str_cr(a->window.surface, rect, 0, font_8x16, rust_hello(),
        COLOR_ACCENT, COLOR_WIDGET_BG);
    gui_wm_render_window_region(&a->window, rect);
}

static void
draw_grid(void)
{
    app_state_st *a = app_state;
    rect_st rect = gui_rect_make(GRID_X, GRID_Y, GRID_W, GRID_H);
    int x, y;

    gui_surface_draw_rect(a->window.surface, rect, COLOR_CARD_BLACK_FG);

    for (y = 0; y < RUST_LIFE_H; ++y) {
        for (x = 0; x < RUST_LIFE_W; ++x) {
            if (a->cells[y * RUST_LIFE_W + x]) {
                gui_surface_draw_rect(a->window.surface, gui_rect_make(GRID_X + x * CELL,
                    GRID_Y + y * CELL, CELL - 1, CELL - 1), COLOR_ACCENT);
            }
        }
    }

    gui_wm_render_window_region(&a->window, rect);
}

static void
restart(void)
{
    app_state_st *a = app_state;
    int i;

    rust_life_random(a->cells, krn_timer_get_msecs());
    a->generation = 0;
    a->alive = 0;

    for (i = 0; i < CELLS; ++i) {
        a->alive += a->cells[i];
    }
}

static void
on_tick(window_st *window)
{
    app_state_st *a = app_state;
    uint32_t now = krn_timer_get_msecs();

    if (!window->visible || a->paused || now - a->last_msecs < STEP_MSECS) {
        return;
    }

    a->last_msecs = now;
    a->alive = rust_life_step(a->cells, a->next);
    memcpy(a->cells, a->next, CELLS);
    ++a->generation;

    draw_header();
    draw_grid();
}

static void
on_key_down(window_st *window _unsd, event_st event)
{
    app_state_st *a = app_state;

    if (event.key_code == KEY_SPACE) {
        a->paused = !a->paused;
    } else if (event.key_code == KEY_R) {
        restart();
        draw_grid();
    } else {
        return;
    }

    draw_header();
}

static void
on_active_change(window_st *window)
{
    if (window->active) {
        gui_status_set("Space: Pause  \xb3  R: New random start  \xb3  Rules written in Rust");
    }
}

static void
draw_window(window_st *window)
{
    gui_window_draw(window, COLOR_WIDGET_BG);
    draw_header();
    draw_grid();
}

static void
close_window(window_st *window)
{
    gui_wm_remove_window(window);
    app_life.main_window = NULL;

    heap_free(app_state);
    app_state = NULL;
}

static int
init_app(void)
{
    app_state_st *a;

    ASSERT(!app_state);

    a = app_state = heap_alloc(sizeof(app_state_st), "Life app", 0);

    if (!a) {
        return E_NOT_ENOUGH_MEMORY;
    }

    memset(a, 0, sizeof(app_state_st));

    a->window_surface.size.width = WINDOW_WIDTH;
    a->window_surface.size.height = WINDOW_HEIGHT;
    a->window_surface.pitch = WINDOW_WIDTH;
    a->window_surface.pixels = a->window_pixels;

    a->window.surface = &a->window_surface;
    a->window.title = "Life";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_close = close_window;
    a->window.on_tick = on_tick;
    a->window.on_key_down = on_key_down;
    a->window.on_active_change = on_active_change;

    gui_window_init_frame(&a->window, &a->title_bar, &a->close_button);

    restart();
    app_life.main_window = &a->window;

    return E_OK;
}

global app_st app_life = {
    .name = "Life",
    .icon = &icon_life,
    .init = init_app,
};
