/*
 * Copyright (c) 2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: tetris.c - Tetris game
 *
 * The rules are written in Rust (rust/tetris.rs), this file draws the
 * board and passes on the keys.
 */

#include <gui.h>
#include <rust.h>

enum {
    GRID_CELL_WIDTH = 14,
    GRID_CELL_HEIGHT = 14,
    GRID_ROWS = 20,
    GRID_COLS = 10,
    GRID_BORDER = 1,
    GRID_WIDTH = GRID_WIDTH_SPACED(GRID_CELL_WIDTH, GRID_COLS, GRID_BORDER),
    GRID_HEIGHT = GRID_HEIGHT_SPACED(GRID_CELL_HEIGHT, GRID_ROWS, GRID_BORDER),
    GRID_X = 0,
    GRID_Y = TITLE_BAR_HEIGHT - 1,

    WINDOW_WIDTH = GRID_X + GRID_WIDTH,
    WINDOW_HEIGHT = GRID_Y + GRID_HEIGHT,

    DROP_TICKS = TICK_FREQUENCY * 3 / 10, /* 0.3s */
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];

    grid_st grid;

    uint8_t shown[GRID_ROWS][GRID_COLS];  /* what is drawn on screen */
    uint32_t shown_score;
    unsigned ticks;
    int game_paused;
} app_state_st;

static app_state_st *app_state = NULL;

static void
update_status(void)
{
    app_state_st *a = app_state;
    const char *paused_msg = a->game_paused ? "  \xb3  Press 'p' to resume" : "";

    a->shown_score = rust_tetris_score();

    if (rust_tetris_over()) {
        gui_status_set("Game Over!  Score: %u  Best: %u  \xb3  R: Restart",
            rust_tetris_score(), rust_tetris_best());
    } else {
        gui_status_set("Score: %u  Best: %u%s", rust_tetris_score(), rust_tetris_best(),
            paused_msg);
    }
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
draw_cell(int row, int col)
{
    app_state_st *a = app_state;
    rect_st cell = gui_grid_cell_rect(&a->grid, col, row);

    a->shown[row][col] = (uint8_t)rust_tetris_cell(row, col);
    gui_surface_draw_rect(a->window.surface, cell,
        a->shown[row][col] ? COLOR_TETRIS_BLOCK : COLOR_WIDGET_BG);
    gui_wm_render_window_region(&a->window, cell);
}

/* Draw the cells that changed, or all of them, and the score if it changed */
static void
draw_board(int all)
{
    app_state_st *a = app_state;

    for (int row = 0; row < GRID_ROWS; ++row) {
        for (int col = 0; col < GRID_COLS; ++col) {
            if (all || a->shown[row][col] != rust_tetris_cell(row, col)) {
                draw_cell(row, col);
            }
        }
    }

    if (a->shown_score != rust_tetris_score() || rust_tetris_over()) {
        update_status();
    }
}

static void
restart_game(void)
{
    rust_tetris_restart();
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

    if (!window->visible || rust_tetris_over() || a->game_paused) {
        return;
    }

    if (++a->ticks < DROP_TICKS) {
        return;
    }

    a->ticks = 0;
    rust_tetris_tick();
    draw_board(0);
}

static void
on_keyboard(window_st *w _unsd, event_st event)
{
    app_state_st *a = app_state;

    /* Don't restart with any key, since some may be still held from playing */
    if (rust_tetris_over()) {
        if (event.key_code == KEY_R) {
            restart_game();
        }

        return;
    }

    if (event.key_code == KEY_P) {
        if (a->game_paused) {
            resume_game();
        } else {
            pause_game();
        }

        return;
    }

    if (a->game_paused) {
        return;
    }

    switch (event.key_code) {
    case KEY_LEFT: rust_tetris_move(0, -1, 0); break;
    case KEY_RIGHT: rust_tetris_move(0, 1, 0); break;
    case KEY_DOWN: rust_tetris_move(1, 0, 0); break;
    case KEY_UP: rust_tetris_move(0, 0, 1); break;
    case KEY_SPACE: rust_tetris_drop(); break;
    default: return;
    }

    draw_board(0);
}

static void
on_active_change(window_st *win)
{
    if (win->active) {
        update_status();
    } else {
        pause_game();
    }
}

static void
close_window(window_st *window _unsd)
{
    gui_wm_remove_window(window);
    app_tetris.main_window = NULL;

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
    a->window.title = "Tetris";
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

    app_state = heap_alloc(sizeof(app_state_st), "Tetris app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    memset(app_state, 0, sizeof(app_state_st));
    init_window();
    init_grid();

    restart_game();

    app_tetris.main_window = &app_state->window;

    return E_OK;
}

global app_st app_tetris = {
    .name = "Tetris",
    .icon = &icon_tetris,
    .init = init_app,
};
