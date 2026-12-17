/*
 * Copyright (c) 2025-2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: snake.c - Snake game
 *
 * The rules are written in Rust (rust/snake.rs), this file draws the
 * board and passes on the arrow keys.
 */

#include <gui.h>
#include <rust.h>

enum {
    CELL_TYPE_FLOOR = 0,
    CELL_TYPE_WALL = 1,
    CELL_TYPE_SNAKE = 2,
    CELL_TYPE_FRUIT = 3,
    CELL_TYPE_COUNT = 4,

    GRID_CELL_WIDTH = 12,
    GRID_CELL_HEIGHT = 12,
    GRID_ROWS = 14,
    GRID_COLS = 24,
    GRID_COUNT = GRID_ROWS * GRID_COLS,
    GRID_BORDER = 1,
    GRID_WIDTH = GRID_WIDTH_SPACED(GRID_CELL_WIDTH, GRID_COLS, GRID_BORDER),
    GRID_HEIGHT = GRID_HEIGHT_SPACED(GRID_CELL_HEIGHT, GRID_ROWS, GRID_BORDER),
    GRID_X = 0,
    GRID_Y = TITLE_BAR_HEIGHT - 1,

    WINDOW_WIDTH = GRID_X + GRID_WIDTH,
    WINDOW_HEIGHT = GRID_Y + GRID_HEIGHT,

    MOVE_TICKS = TICK_FREQUENCY * 12 / 100, /* 0.12s */
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];

    grid_st grid;

    uint8_t shown[GRID_COLS][GRID_ROWS];  /* what is drawn on screen */
    uint8_t cell_colors[CELL_TYPE_COUNT];

    unsigned ticks;
    int game_paused;
} app_state_st;

static app_state_st *app_state = NULL;

static void
update_status(void)
{
    app_state_st *a = app_state;
    const char *msg = a->game_paused ? "  \xb3  Press 'p' to resume" : "";

    gui_status_set("Score: %d  Best: %d%s", rust_snake_score(), rust_snake_best(), msg);
}

static void
pause_game(void)
{
    app_state->game_paused = 1;
    update_status();
}

static void
resume_game(void)
{
    app_state->game_paused = 0;
    update_status();
}

static void
draw_cell(int x, int y)
{
    app_state_st *a = app_state;
    rect_st r = gui_grid_cell_rect(&a->grid, x, y);

    a->shown[x][y] = rust_snake_cell(x, y);
    gui_surface_draw_rect(a->window.surface, r, a->cell_colors[a->shown[x][y] % CELL_TYPE_COUNT]);
    gui_wm_render_window_region(&a->window, r);
}

/* Draw only the cells that changed, or all of them */
static void
draw_board(int all)
{
    for (int y = 0; y < GRID_ROWS; ++y) {
        for (int x = 0; x < GRID_COLS; ++x) {
            if (all || app_state->shown[x][y] != rust_snake_cell(x, y)) {
                draw_cell(x, y);
            }
        }
    }
}

static void
restart_game(void)
{
    rust_snake_restart();
    draw_board(0);
    resume_game();
}

static void
draw_window(window_st *window)
{
    gui_window_draw(window, COLOR_WIDGET_BG);
    draw_board(1);
}

static void
on_tick(window_st *window)
{
    app_state_st *a = app_state;

    if (!window->visible || a->game_paused) {
        return;
    }

    if (++a->ticks < MOVE_TICKS) {
        return;
    }

    a->ticks = 0;

    if (rust_snake_step() != 0) {
        update_status();
    }

    draw_board(0);
}

static void
on_keyboard(window_st *window _unsd, event_st event)
{
    app_state_st *a = app_state;

    switch (event.key_code) {
    case KEY_P:
        if (a->game_paused) {
            resume_game();
        } else {
            pause_game();
        }
        break;
    case KEY_UP: rust_snake_turn(0); break;
    case KEY_DOWN: rust_snake_turn(1); break;
    case KEY_LEFT: rust_snake_turn(2); break;
    case KEY_RIGHT: rust_snake_turn(3); break;
    }
}

static void
on_active_change(window_st *window)
{
    if (window->active) {
        update_status();
    } else {
        pause_game();
    }
}

static void
init_colors(void)
{
    app_state_st *a = app_state;

    a->cell_colors[CELL_TYPE_FLOOR] = COLOR_SNAKE_FLOOR;
    a->cell_colors[CELL_TYPE_WALL] = COLOR_SNAKE_WALL;
    a->cell_colors[CELL_TYPE_SNAKE] = COLOR_SNAKE_SNAKE;
    a->cell_colors[CELL_TYPE_FRUIT] = COLOR_SNAKE_FRUIT;
}

static void
close_window(window_st *window _unsd)
{
    gui_wm_remove_window(window);
    app_snake.main_window = NULL;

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
    a->window.title = "Snake";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_key_down = on_keyboard;
    a->window.on_active_change = on_active_change;
    a->window.on_tick = on_tick;
    a->window.on_close = close_window;

    gui_window_init_frame(&a->window, &a->title_bar, &a->close_button);
}

static void
init_grid(void)
{
    app_state_st *a = app_state;

    a->grid.cell_width = GRID_CELL_WIDTH;
    a->grid.cell_height = GRID_CELL_HEIGHT;
    a->grid.cols = GRID_COLS;
    a->grid.rows = GRID_ROWS;
    a->grid.border = GRID_BORDER;
    a->grid.x = GRID_X;
    a->grid.y = GRID_Y;
}

static int
init_app(void)
{
    ASSERT(!app_state);

    app_state = heap_alloc(sizeof(app_state_st), "Snake app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    memset(app_state, 0, sizeof(app_state_st));
    init_colors();
    init_window();
    init_grid();

    restart_game();

    app_snake.main_window = &app_state->window;

    return E_OK;
}

global app_st app_snake = {
    .name = "Snake",
    .icon = &icon_snake,
    .init = init_app,
};
