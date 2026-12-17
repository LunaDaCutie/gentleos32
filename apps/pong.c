/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: pong.c - Pong game
 */

#include <gui.h>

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
    PADDLE_MAX_Y = COURT_HEIGHT - PADDLE_HEIGHT,
    PADDLE_START_Y = PADDLE_MAX_Y / 2,

    PLAYER_X = PADDLE_MARGIN,
    CPU_X = COURT_WIDTH - PADDLE_MARGIN - PADDLE_WIDTH,

    NET_WIDTH = 2,
    NET_DASH = 8,
    NET_X = (COURT_WIDTH - NET_WIDTH) / 2,

    STEP_TICKS = TICK_FREQUENCY * 2 / 100, /* 0.02s */
    SERVE_STEPS = 40, /* 0.8s */

    /* Ball position and velocity are stored in 1/16ths of a pixel */
    FP = 16,
    BALL_MAX_X = (COURT_WIDTH - BALL_SIZE) * FP,
    BALL_MAX_Y = (COURT_HEIGHT - BALL_SIZE) * FP,
    BALL_START_SPEED = 3 * FP,
    BALL_MAX_SPEED = 6 * FP,
    BALL_SPEEDUP = 3,

    /* Paddle speeds are in pixels per step */
    PLAYER_SPEED = 4,
    CPU_SPEED = 2,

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
    int serve_steps;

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
            a->player_score > a->cpu_score ? "You win!" : "Computer wins!");
        break;
    }
}

static rect_st
ball_rect(void)
{
    app_state_st *a = app_state;

    return gui_rect_make(COURT_X + a->ball_x / FP, COURT_Y + a->ball_y / FP,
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

    snprintf(buf, sizeof(buf), "You: %d", a->player_score);
    gui_surface_draw_str_cl(a->window.surface, rect, PADDLE_MARGIN, font_8x16, buf,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);

    snprintf(buf, sizeof(buf), "Computer: %d", a->cpu_score);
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

    gui_surface_draw_rect(surface, paddle_rect(PLAYER_X, a->player_y), COLOR_WIDGET_FG);
    gui_surface_draw_rect(surface, paddle_rect(CPU_X, a->cpu_y), COLOR_WIDGET_FG);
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
    rect_st player = paddle_rect(PLAYER_X, a->player_y);
    rect_st cpu = paddle_rect(CPU_X, a->cpu_y);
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
serve_ball(int dir)
{
    app_state_st *a = app_state;

    a->ball_x = BALL_MAX_X / 2;
    a->ball_y = BALL_MAX_Y / 2;
    a->ball_vx = dir * BALL_START_SPEED;
    a->ball_vy = (int)(rand() % (2 * FP + 1)) - FP;
    a->serve_steps = SERVE_STEPS;
}

static void
reset_game(void)
{
    app_state_st *a = app_state;

    a->player_score = 0;
    a->cpu_score = 0;
    a->player_y = PADDLE_START_Y;
    a->cpu_y = PADDLE_START_Y;

    serve_ball((rand() & 1) ? 1 : -1);
}

static void
start_game(void)
{
    reset_game();
    app_state->state = STATE_PLAYING;

    draw_header();
    draw_court();
    update_status();
}

static void
score_point(int player_scored)
{
    app_state_st *a = app_state;

    if (player_scored) {
        ++a->player_score;
    } else {
        ++a->cpu_score;
    }

    /* Serve towards the side that lost the point */
    serve_ball(player_scored ? 1 : -1);

    if (a->player_score >= WIN_SCORE || a->cpu_score >= WIN_SCORE) {
        a->state = STATE_OVER;
        update_status();
    }

    draw_header();
}

static void
move_player(void)
{
    app_state_st *a = app_state;

    a->player_y += (a->key_down - a->key_up) * PLAYER_SPEED;
    a->player_y = MAX(0, MIN(PADDLE_MAX_Y, a->player_y));
}

static void
move_cpu(void)
{
    app_state_st *a = app_state;
    int target, diff;

    /* To stay beatable, only react once the ball enters the right half */
    if (a->ball_vx < 0 || a->ball_x < BALL_MAX_X / 2) {
        return;
    }

    target = a->ball_y / FP + BALL_SIZE / 2 - PADDLE_HEIGHT / 2;
    diff = MAX(-CPU_SPEED, MIN(CPU_SPEED, target - a->cpu_y));

    a->cpu_y = MAX(0, MIN(PADDLE_MAX_Y, a->cpu_y + diff));
}

static int
is_ball_at_paddle(int paddle_y)
{
    int y = app_state->ball_y / FP;

    return y + BALL_SIZE > paddle_y && y < paddle_y + PADDLE_HEIGHT;
}

static void
bounce_off_paddle(int paddle_y)
{
    app_state_st *a = app_state;
    int speed = a->ball_vx < 0 ? -a->ball_vx : a->ball_vx;
    int offset = (a->ball_y / FP + BALL_SIZE / 2) - (paddle_y + PADDLE_HEIGHT / 2);

    speed = MIN(BALL_MAX_SPEED, speed + BALL_SPEEDUP);
    a->ball_vx = a->ball_vx < 0 ? speed : -speed;

    /* The further from the paddle center, the steeper the angle. The random
     * part prevents endless rallies along the same line. */
    a->ball_vy = offset * 2 + (int)(rand() % 9) - 4;
}

static void
move_ball(void)
{
    app_state_st *a = app_state;
    const int left_x = (PLAYER_X + PADDLE_WIDTH) * FP;
    const int right_x = (CPU_X - BALL_SIZE) * FP;
    int old_x = a->ball_x;

    if (a->serve_steps > 0) {
        --a->serve_steps;
        return;
    }

    a->ball_x += a->ball_vx;
    a->ball_y += a->ball_vy;

    if (a->ball_y < 0) {
        a->ball_y = -a->ball_y;
        a->ball_vy = -a->ball_vy;
    } else if (a->ball_y > BALL_MAX_Y) {
        a->ball_y = 2 * BALL_MAX_Y - a->ball_y;
        a->ball_vy = -a->ball_vy;
    }

    /* Only bounce at the moment of crossing the front edge of a paddle */
    if (old_x >= left_x && a->ball_x < left_x && is_ball_at_paddle(a->player_y)) {
        a->ball_x = left_x;
        bounce_off_paddle(a->player_y);
    } else if (old_x <= right_x && a->ball_x > right_x && is_ball_at_paddle(a->cpu_y)) {
        a->ball_x = right_x;
        bounce_off_paddle(a->cpu_y);
    } else if (a->ball_x < 0) {
        score_point(0);
    } else if (a->ball_x > BALL_MAX_X) {
        score_point(1);
    }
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

    old_player = paddle_rect(PLAYER_X, a->player_y);
    old_cpu = paddle_rect(CPU_X, a->cpu_y);
    old_ball = ball_rect();

    move_player();
    move_cpu();
    move_ball();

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

    init_window();
    reset_game();

    app_pong.main_window = &app_state->window;

    return E_OK;
}

global app_st app_pong = {
    .name = "Pong",
    .icon = &icon_pong,
    .init = init_app,
};
