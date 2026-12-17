/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: pong.c - Pong game
 *
 * The physics are written in Rust (rust/pong.rs), this file draws the
 * court and handles the keys.
 */

#include <gui.h>
#include <rust.h>

enum {
    COURT_WIDTH = 320,
    COURT_HEIGHT = 200,
    HEADER_HEIGHT = 24,

    HEADER_X = 1,
    HEADER_Y = TITLE_BAR_HEIGHT,
    COURT_X = 1,
    COURT_Y = HEADER_Y + HEADER_HEIGHT,

    WINDOW_WIDTH = COURT_X + COURT_WIDTH + 1,
    WINDOW_HEIGHT = COURT_Y + COURT_HEIGHT + 1,

    BALL_SIZE = 8,
    PADDLE_WIDTH = 8,
    PADDLE_HEIGHT = 40,
    PADDLE_MARGIN = 8,

    PLAYER_X = PADDLE_MARGIN,
    CPU_X = COURT_WIDTH - PADDLE_MARGIN - PADDLE_WIDTH,

    NET_WIDTH = 2,
    NET_DASH = 8,
    NET_X = (COURT_WIDTH - NET_WIDTH) / 2,

    STEP_TICKS = TICK_FREQUENCY * 2 / 100, /* 0.02s */

    /* What rust_pong_step() returns */
    STEP_POINT = 1,
    STEP_OVER = 2,

    WIN_SCORE = 11,
};

typedef enum {
    STATE_READY,
    STATE_PLAYING,
    STATE_PAUSED,
    STATE_OVER,
} state_et;

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];

    state_et state;
    int step_ticks;

    int key_up;
    int key_down;

    int player_y;
    int cpu_y;
    int player_score;
    int cpu_score;

    int ball_x;
    int ball_y;
    int ball_vx;
    int ball_vy;
} app_state_st;

static app_state_st *app_state = NULL;

static void
update_status(void)
{
    app_state_st *a = app_state;

    switch (a->state) {
    case STATE_READY:
        gui_status_set("Press space to start  \xb3  Move with up/down or w/s");
        break;
    case STATE_PLAYING:
        gui_status_set("First to %d wins  \xb3  Press 'p' to pause", WIN_SCORE);
        break;
    case STATE_PAUSED:
        gui_status_set("Paused  \xb3  Press 'p' to resume");
        break;
    case STATE_OVER:
        gui_status_set("%s  \xb3  Press space to play again",
            rust_pong_score(0) > rust_pong_score(1) ? "You win!" : "Computer wins!");
        break;
    }
}

static rect_st
ball_rect(void)
{
    return gui_rect_make(COURT_X + rust_pong_pos(2), COURT_Y + rust_pong_pos(3),
        BALL_SIZE, BALL_SIZE);
}

static rect_st
paddle_rect(int x, int y)
{
    return gui_rect_make(COURT_X + x, COURT_Y + y, PADDLE_WIDTH, PADDLE_HEIGHT);
}

static void
draw_header(void)
{
    app_state_st *a = app_state;
    rect_st rect = gui_rect_make(HEADER_X, HEADER_Y, COURT_WIDTH, HEADER_HEIGHT);
    char buf[16];

    gui_surface_draw_rect(a->window.surface, rect, COLOR_WIDGET_BG);
    gui_surface_draw_h_seg(a->window.surface, HEADER_X, COURT_Y - 1, COURT_WIDTH, COLOR_BORDER);

    snprintf(buf, sizeof(buf), "You: %d", rust_pong_score(0));
    gui_surface_draw_str_cl(a->window.surface, rect, PADDLE_MARGIN, font_8x16, buf,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);

    snprintf(buf, sizeof(buf), "Computer: %d", rust_pong_score(1));
    gui_surface_draw_str_cr(a->window.surface, rect, PADDLE_MARGIN, font_8x16, buf,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);

    gui_wm_render_window_region(&a->window, rect);
}

/* Draw the net, paddles and ball to the window surface, without rendering it */
static void
draw_objects(void)
{
    app_state_st *a = app_state;
    surface_st *surface = a->window.surface;
    int y;

    for (y = NET_DASH / 2; y < COURT_HEIGHT; y += NET_DASH * 2) {
        gui_surface_draw_rect(surface,
            gui_rect_make(COURT_X + NET_X, COURT_Y + y, NET_WIDTH,
                MIN(NET_DASH, COURT_HEIGHT - y)),
            COLOR_BORDER);
    }

    gui_surface_draw_rect(surface, paddle_rect(PLAYER_X, rust_pong_pos(0)), COLOR_WIDGET_FG);
    gui_surface_draw_rect(surface, paddle_rect(CPU_X, rust_pong_pos(1)), COLOR_WIDGET_FG);
    gui_surface_draw_rect(surface, ball_rect(), COLOR_WIDGET_FG);
}

static void
draw_court(void)
{
    app_state_st *a = app_state;
    rect_st rect = gui_rect_make(COURT_X, COURT_Y, COURT_WIDTH, COURT_HEIGHT);

    gui_surface_draw_rect(a->window.surface, rect, COLOR_WIDGET_BG);
    draw_objects();
    gui_wm_render_window_region(&a->window, rect);
}

/* Redraw only the objects that have moved from the given positions */
static void
draw_moved(rect_st old_player, rect_st old_cpu, rect_st old_ball)
{
    app_state_st *a = app_state;
    surface_st *surface = a->window.surface;
    rect_st player = paddle_rect(PLAYER_X, rust_pong_pos(0));
    rect_st cpu = paddle_rect(CPU_X, rust_pong_pos(1));
    rect_st ball = ball_rect();

    gui_surface_draw_rect(surface, old_player, COLOR_WIDGET_BG);
    gui_surface_draw_rect(surface, old_cpu, COLOR_WIDGET_BG);
    gui_surface_draw_rect(surface, old_ball, COLOR_WIDGET_BG);
    draw_objects();

    if (player.y != old_player.y) {
        gui_wm_render_window_region(&a->window, gui_rect_enclose(player, old_player));
    }

    if (cpu.y != old_cpu.y) {
        gui_wm_render_window_region(&a->window, gui_rect_enclose(cpu, old_cpu));
    }

    if (ball.x != old_ball.x || ball.y != old_ball.y) {
        gui_wm_render_window_region(&a->window, old_ball);
        gui_wm_render_window_region(&a->window, ball);
    }
}

/* Put the ball in the center, to be launched in the given direction after a delay */
static void
start_game(void)
{
    rust_pong_reset();
    app_state->state = STATE_PLAYING;
    draw_header();
    draw_court();
    update_status();
}

static void
draw_window(window_st *window)
{
    gui_window_draw(window, COLOR_WIDGET_BG);
    draw_header();
    draw_court();
}

static void
on_tick(window_st *window)
{
    app_state_st *a = app_state;
    rect_st old_player, old_cpu, old_ball;

    if (!window->visible || a->state != STATE_PLAYING) {
        return;
    }

    if (++a->step_ticks < STEP_TICKS) {
        return;
    }

    a->step_ticks = 0;

    old_player = paddle_rect(PLAYER_X, rust_pong_pos(0));
    old_cpu = paddle_rect(CPU_X, rust_pong_pos(1));
    old_ball = ball_rect();

    switch (rust_pong_step(a->key_up, a->key_down)) {
    case STEP_OVER:
        a->state = STATE_OVER;
        update_status();
        /* fall through */
    case STEP_POINT:
        draw_header();
        break;
    }

    draw_moved(old_player, old_cpu, old_ball);
}

static void
on_key_down(window_st *window _unsd, event_st event)
{
    app_state_st *a = app_state;

    switch (event.key_code) {
    case KEY_UP:
    case KEY_W:
        a->key_up = 1;
        break;
    case KEY_DOWN:
    case KEY_S:
        a->key_down = 1;
        break;
    case KEY_SPACE:
        if (a->state == STATE_READY || a->state == STATE_OVER) {
            start_game();
        }
        break;
    case KEY_P:
        if (a->state == STATE_PLAYING) {
            a->state = STATE_PAUSED;
        } else if (a->state == STATE_PAUSED) {
            a->state = STATE_PLAYING;
        }
        update_status();
        break;
    }
}

static void
on_key_up(window_st *window _unsd, event_st event)
{
    app_state_st *a = app_state;

    switch (event.key_code) {
    case KEY_UP:
    case KEY_W:
        a->key_up = 0;
        break;
    case KEY_DOWN:
    case KEY_S:
        a->key_down = 0;
        break;
    }
}

static void
on_active_change(window_st *window)
{
    app_state_st *a = app_state;

    if (window->active) {
        update_status();
        return;
    }

    /* Key releases are only sent to the active window */
    a->key_up = 0;
    a->key_down = 0;

    if (a->state == STATE_PLAYING) {
        a->state = STATE_PAUSED;
    }
}

static void
close_window(window_st *window)
{
    gui_wm_remove_window(window);
    app_pong.main_window = NULL;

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
    a->window.title = "Pong";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_key_down = on_key_down;
    a->window.on_key_up = on_key_up;
    a->window.on_active_change = on_active_change;
    a->window.on_tick = on_tick;
    a->window.on_close = close_window;

    gui_window_init_frame(&a->window, &a->title_bar, &a->close_button);
}

static int
init_app(void)
{
    ASSERT(!app_state);

    app_state = heap_alloc(sizeof(app_state_st), "Pong app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    memset(app_state, 0, sizeof(app_state_st));
    init_window();
    rust_pong_reset();

    app_pong.main_window = &app_state->window;

    return E_OK;
}

global app_st app_pong = {
    .name = "Pong",
    .icon = &icon_pong,
    .init = init_app,
};
