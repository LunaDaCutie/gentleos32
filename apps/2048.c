/*
 * Copyright (c) 2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: 2048.c - 2048 game
 *
 * The rules are written in Rust (rust/game2048.rs), this file draws the
 * board and passes on the arrow keys.
 */

#include <gui.h>
#include <rust.h>

enum {
    LINE_SIZE = 4,

    GRID_ROWS = LINE_SIZE,
    GRID_COLS = LINE_SIZE,
    GRID_CELL_WIDTH = 48,
    GRID_CELL_HEIGHT = 48,
    GRID_BORDER = 1,
    GRID_WIDTH = GRID_WIDTH_SPACED(GRID_CELL_WIDTH, GRID_COLS, GRID_BORDER),
    GRID_HEIGHT = GRID_HEIGHT_SPACED(GRID_CELL_HEIGHT, GRID_ROWS, GRID_BORDER),
    GRID_X = 0,
    GRID_Y = TITLE_BAR_HEIGHT - 1,

    WINDOW_WIDTH = GRID_X + GRID_WIDTH,
    WINDOW_HEIGHT = GRID_Y + GRID_HEIGHT,

    FLASH_TICKS = TICK_FREQUENCY * 15 / 100, /* 0.15s */
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];

    grid_st grid;

    int skip_intro;
    unsigned flash_ticks;
} app_state_st;

static app_state_st *app_state = NULL;

static void
update_status(void)
{
    static const char *restart = "R: Restart";
    static const char *prefix[] = { "", "You won!  ", "Game over!  " };

    gui_status_set("%sScore: %u  Best: %u  \xb3  %s", prefix[rust_2048_state()],
        rust_2048_score(), rust_2048_best(), restart);
}

static void
draw_cell(int col, int row)
{
    app_state_st *a = app_state;
    uint8_t exp = rust_2048_cell(col, row);
    rect_st rect = gui_grid_cell_rect(&a->grid, col, row);
    uint8_t bg, fg;
    char str[8];

    if (rust_2048_flashed(col, row)) {
        bg = COLOR_ACCENT;
        fg = COLOR_ACCENT_FG;
    } else if (exp) {
        bg = COLOR_CARD_FRONT_BG;
        fg = COLOR_CARD_BLACK_FG;
    } else {
        bg = COLOR_WIDGET_BG;
        fg = COLOR_WIDGET_FG;
    }

    gui_surface_draw_rect(a->window.surface, rect, bg);

    if (exp) {
        snprintf(str, sizeof(str), "%u", 1u << exp);
        gui_surface_draw_str_cc(a->window.surface, rect, font_8x16, str, fg, bg);
    }

    gui_wm_render_window_region(&a->window, rect);
}

static void
draw_board(void)
{
    int col, row;

    for (row = 0; row < GRID_ROWS; ++row) {
        for (col = 0; col < GRID_COLS; ++col) {
            draw_cell(col, row);
        }
    }
}

static void
clear_flash(void)
{
    app_state->flash_ticks = 0;
    rust_2048_clear_flash();
    draw_board();
}

static void
restart_game(void)
{
    app_state->flash_ticks = 0;
    rust_2048_restart();
    draw_board();
    update_status();
}

static void
make_move(int col_step, int row_step)
{
    if (!rust_2048_move(col_step, row_step)) {
        return;
    }

    app_state->flash_ticks = FLASH_TICKS;
    draw_board();
    update_status();
}

static void
draw_window(window_st *window)
{
    gui_window_draw(window, COLOR_BORDER);
    draw_board();
}

static void
on_tick(window_st *window _unsd)
{
    app_state_st *a = app_state;

    if (!a->flash_ticks) {
        return;
    }

    --a->flash_ticks;

    if (!a->flash_ticks) {
        clear_flash();
    }
}

static void
on_key_down(window_st *window _unsd, event_st event)
{
    if (event.key_code == KEY_R) {
        restart_game();
        return;
    }

    switch (event.key_code) {
    case KEY_LEFT: make_move(-1, 0); break;
    case KEY_RIGHT: make_move(1, 0); break;
    case KEY_UP: make_move(0, -1); break;
    case KEY_DOWN: make_move(0, 1); break;
    default: break;
    }
}

static void
on_active_change(window_st *window)
{
    app_state_st *a = app_state;

    if (!window->active) {
        return;
    }

    if (!a->skip_intro) {
        gui_status_set("Slide and merge tiles with arrow keys to reach 2048");
        a->skip_intro = 1;
        return;
    }

    update_status();
}

static void
close_window(window_st *window _unsd)
{
    gui_wm_remove_window(window);
    app_2048.main_window = NULL;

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
    a->window.title = "2048";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_key_down = on_key_down;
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

    app_state = heap_alloc(sizeof(app_state_st), "2048 app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    memset(app_state, 0, sizeof(app_state_st));
    init_window();
    init_grid();
    restart_game();

    app_2048.main_window = &app_state->window;

    return E_OK;
}

global app_st app_2048 = {
    .name = "2048",
    .icon = &icon_2048,
    .init = init_app,
};
