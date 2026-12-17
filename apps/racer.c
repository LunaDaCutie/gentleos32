/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: racer.c - Racing game on the pseudo 3D road of the Road demo
 *
 * Drive as far as possible, avoiding the road blocks. Like the Demos app,
 * the frame is drawn in shades and dithered to 10 colors, using the palette
 * slots of the wallpaper while the window is active.
 */

#include <gui.h>

enum {
    VIEW_W = 320,
    VIEW_H = 200,
    HEADER_H = 20,

    HEADER_Y = TITLE_BAR_HEIGHT,
    VIEW_X = 1,
    VIEW_Y = HEADER_Y + HEADER_H,

    WINDOW_WIDTH = VIEW_X + VIEW_W + 1,
    WINDOW_HEIGHT = VIEW_Y + VIEW_H + 1,

    LEVELS = 10,
    SHADE_MAX = (LEVELS - 1) * 8,
    DITHER_SIZE = SHADE_MAX + 8,

    FRAME_MSECS = 20,
    MAX_FRAME_MSECS = 60,
    HEADER_MSECS = 200,

    /* The world, in units where the road is 2000 wide */
    HORIZON_Y = VIEW_H * 3 / 8,
    FOCAL = VIEW_W,
    CAM_HEIGHT = 1000,
    ROAD_WIDTH = 1000,
    LANE_X = ROAD_WIDTH * 2 / 3,
    CAR_Z = CAM_HEIGHT * FOCAL / (VIEW_H - HORIZON_Y),
    CAR_HALF = 280,
    MAX_X = ROAD_WIDTH + 150,  /* off the road, but still in the way of the outer lanes */

    SIGN_SPACING = 2400,
    SIGN_COUNT = 12,

    BLOCK_COUNT = 16,
    BLOCK_HALF = 300,
    BLOCK_VISIBLE = 30000,

    /* Speeds are in 1/256 world units per msec */
    SPEED_START_MAX = 7 * 256,
    SPEED_TOP_MAX = 12 * 256,
    SPEED_GRASS_MAX = 3 * 256,
    ACCEL = 2,
    BRAKE = 12,
    COAST = 1,

    LIVES = 3,
    CRASH_MSECS = 2000,
    BEEP_MSECS = 250,
};

typedef enum {
    STATE_READY,
    STATE_PLAYING,
    STATE_PAUSED,
    STATE_OVER,
} state_et;

typedef struct {
    int active;
    uint32_t z;     /* position along the road */
    int x;          /* position across the road */
} block_st;

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];

    uint8_t buf[VIEW_W * VIEW_H];
    uint8_t dither[16][DITHER_SIZE];

    state_et state;
    uint32_t last_msecs;
    uint32_t header_msecs;
    uint32_t t;
    uint32_t seed;

    int key_left;
    int key_right;
    int key_up;
    int key_down;

    uint32_t pos;
    uint32_t scroll;
    int speed;
    int player_x;
    int lives;
    int crash_msecs;
    int beep_msecs;
    uint32_t best;

    block_st blocks[BLOCK_COUNT];
    uint32_t next_block_z;
} app_state_st;

static app_state_st *app_state = NULL;

static int16_t sin_table[256];

static const int16_t sin_quarter[65] = {
    0, 6, 13, 19, 25, 31, 38, 44, 50, 56, 62, 68, 74, 80, 86, 92, 98,
    104, 109, 115, 121, 126, 132, 137, 142, 147, 152, 157, 162, 167, 172,
    177, 181, 185, 190, 194, 198, 202, 206, 209, 213, 216, 220, 223, 226,
    229, 231, 234, 237, 239, 241, 243, 245, 247, 248, 250, 251, 252, 253,
    254, 255, 255, 256, 256, 256,
};

static const uint8_t level_slots[LEVELS] = {
    0x00, 0x01, 0x02, 0x05, 0x06, 0x09, 0x0c, 0x0d, 0x0e, 0x0f,
};

/* Grass dark and light, road dark and light, red, sky top and bottom, hills */
static const uint32_t colors[LEVELS - 2] = {
    0x2a7a1a, 0x3fa02a, 0x606068, 0x74747c,
    0xd02020, 0x2050c0, 0x90c8f0, 0x6a5a9a,
};

static const uint8_t bayer[16] = {
    0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5,
};

#define SIN(a) (sin_table[(a) & 255])
#define SHADE(level) ((level) * 8)
#define ABS(a) ((a) < 0 ? -(a) : (a))

static uint32_t
next_random(void)
{
    app_state_st *a = app_state;

    a->seed ^= a->seed << 13;
    a->seed ^= a->seed >> 17;
    a->seed ^= a->seed << 5;

    return a->seed;
}

static void
fill_span(uint8_t *row, int x0, int x1, int shade)
{
    x0 = MAX(0, x0);
    x1 = MIN(VIEW_W, x1);

    if (x0 < x1) {
        memset(row + x0, shade, (size_t)(x1 - x0));
    }
}

static void
fill_rect(int x0, int y0, int x1, int y1, int shade)
{
    int y;

    y0 = MAX(0, y0);
    y1 = MIN(VIEW_H, y1);

    for (y = y0; y < y1; ++y) {
        fill_span(app_state->buf + y * VIEW_W, x0, x1, shade);
    }
}

/* How much the road bends, from -64 to 64 */
static int
road_curve(void)
{
    return SIN(app_state->pos >> 13) / 4;
}

/* Screen position of the point at distance z and x across the road */
static int
screen_x(int curve, int z, int x)
{
    int r = CAM_HEIGHT * FOCAL / z;

    return VIEW_W / 2 + ((curve * ((z - CAR_Z) >> 4) * VIEW_W) >> 16)
        + (x - app_state->player_x) * r / CAM_HEIGHT;
}

static void
draw_road(int curve)
{
    app_state_st *a = app_state;
    int x, y;

    for (y = 0; y < HORIZON_Y; ++y) {
        memset(a->buf + y * VIEW_W, SHADE(6) + y * 8 / HORIZON_Y, VIEW_W);
    }

    for (x = 0; x < VIEW_W; ++x) {
        int xs = x + (int)(a->scroll >> 11);
        int mh = VIEW_H / 9 + ((SIN(xs) + (SIN(xs * 3 + 40) >> 1)) * (VIEW_H / 12) >> 8);

        for (y = MAX(0, HORIZON_Y - mh); y < HORIZON_Y; ++y) {
            a->buf[y * VIEW_W + x] = SHADE(8);
        }
    }

    for (y = HORIZON_Y; y < VIEW_H; ++y) {
        int r = y - HORIZON_Y + 1;
        int z = CAM_HEIGHT * FOCAL / r;
        int center = screen_x(curve, z, 0);
        int half = ROAD_WIDTH * r / CAM_HEIGHT;
        int rumble = half / 6 + 1;
        int line = half / 24;
        int stripe = ((uint32_t)z + a->pos) >> 9 & 1;
        uint8_t *row = a->buf + y * VIEW_W;

        memset(row, stripe ? SHADE(1) : SHADE(2), VIEW_W);
        fill_span(row, center - half - rumble, center + half + rumble,
            stripe ? SHADE(5) : SHADE(9));
        fill_span(row, center - half, center + half, stripe ? SHADE(3) : SHADE(4));

        if (stripe) {
            fill_span(row, center - half / 3 - line, center - half / 3 + line + 1, SHADE(9));
            fill_span(row, center + half / 3 - line, center + half / 3 + line + 1, SHADE(9));
        }
    }
}

static void
draw_signs(int curve)
{
    app_state_st *a = app_state;
    int k;

    for (k = SIGN_COUNT; k > 0; --k) {
        int z = k * SIGN_SPACING - (int)(a->pos % SIGN_SPACING);
        int side = ((a->pos / SIGN_SPACING + (uint32_t)k) & 1) ? 1 : -1;
        int r, ground, sx, height, half, board, post;

        if (z < 300) {
            continue;
        }

        r = CAM_HEIGHT * FOCAL / z;
        ground = HORIZON_Y + r;
        sx = screen_x(curve, z, side * ROAD_WIDTH * 3 / 2);
        height = 1300 * r / CAM_HEIGHT;
        half = 500 * r / CAM_HEIGHT;
        board = 550 * r / CAM_HEIGHT;
        post = MAX(1, half / 8);

        fill_rect(sx - half * 2 / 3 - post, ground - height, sx - half * 2 / 3, ground, 0);
        fill_rect(sx + half * 2 / 3, ground - height, sx + half * 2 / 3 + post, ground, 0);
        fill_rect(sx - half, ground - height - board, sx + half, ground - height, SHADE(9));
        fill_rect(sx - half + post, ground - height - board + post,
            sx + half - post, ground - height - post, SHADE(5));
    }
}

/* Draw the road blocks, from the farthest one */
static void
draw_blocks(int curve)
{
    app_state_st *a = app_state;
    int drawn[BLOCK_COUNT];
    int i, n;

    for (i = 0; i < BLOCK_COUNT; ++i) {
        drawn[i] = 0;
    }

    for (n = 0; n < BLOCK_COUNT; ++n) {
        int far = -1, far_z = 0;
        int z, r, ground, sx, half, height, legs, stripe, x;

        for (i = 0; i < BLOCK_COUNT; ++i) {
            block_st *b = &a->blocks[i];
            z = (int)(b->z - a->pos);

            if (b->active && !drawn[i] && z > far_z) {
                far = i;
                far_z = z;
            }
        }

        if (far < 0) {
            break;
        }

        drawn[far] = 1;
        z = far_z;

        if (z > BLOCK_VISIBLE || z < CAR_Z / 2) {
            continue;
        }

        r = CAM_HEIGHT * FOCAL / z;
        ground = HORIZON_Y + r;
        sx = screen_x(curve, z, a->blocks[far].x);
        half = BLOCK_HALF * r / CAM_HEIGHT + 1;
        height = 320 * r / CAM_HEIGHT + 1;
        legs = height / 3;
        stripe = MAX(1, half / 3);

        fill_rect(sx - half * 3 / 4, ground - legs, sx - half * 3 / 4 + MAX(1, half / 8), ground, 0);
        fill_rect(sx + half * 3 / 4 - MAX(1, half / 8), ground - legs, sx + half * 3 / 4, ground, 0);

        for (x = -half; x < half; x += stripe) {
            int shade = (((x + half) / stripe) & 1) ? SHADE(9) : SHADE(5);
            fill_rect(sx + x, ground - height, sx + MIN(x + stripe, half), ground - legs, shade);
        }
    }
}

static void
draw_car(int curve)
{
    app_state_st *a = app_state;
    int cw = VIEW_W / 4, ch = cw * 5 / 12;
    int car_x = VIEW_W / 2 - cw / 2 - curve * VIEW_W / 1024;
    int car_y = VIEW_H - ch - 2;
    int tire = cw / 6;

    /* Blink after a crash */
    if (a->crash_msecs > 0 && (a->crash_msecs / 100) & 1) {
        return;
    }

    if (a->speed > 0 && ((a->t / 70) & 1)) {
        car_y -= 1;
    }

    fill_rect(car_x - 2, VIEW_H - 4, car_x + cw + 2, VIEW_H, 0);
    fill_rect(car_x, car_y + ch / 2, car_x + tire, car_y + ch + 1, 0);
    fill_rect(car_x + cw - tire, car_y + ch / 2, car_x + cw, car_y + ch + 1, 0);
    fill_rect(car_x + tire / 2, car_y + ch / 3, car_x + cw - tire / 2, car_y + ch - 1, SHADE(5));
    fill_rect(car_x + cw / 4, car_y, car_x + cw * 3 / 4, car_y + ch / 3, SHADE(5));
    fill_rect(car_x + cw / 4 + 2, car_y + 1, car_x + cw * 3 / 4 - 2, car_y + ch / 3, SHADE(7));
    fill_rect(car_x + tire / 2 + 1, car_y + ch / 2, car_x + tire + 2, car_y + ch / 2 + 2, SHADE(9));
    fill_rect(car_x + cw - tire - 2, car_y + ch / 2, car_x + cw - tire / 2 - 1, car_y + ch / 2 + 2, SHADE(9));
}

static void
blit(void)
{
    app_state_st *a = app_state;
    int x, y;

    for (y = 0; y < VIEW_H; ++y) {
        const uint8_t *src = a->buf + y * VIEW_W;
        uint8_t *dst = a->window_pixels + (VIEW_Y + y) * WINDOW_WIDTH + VIEW_X;
        const uint8_t *d0 = a->dither[(y & 3) * 4];
        const uint8_t *d1 = a->dither[(y & 3) * 4 + 1];
        const uint8_t *d2 = a->dither[(y & 3) * 4 + 2];
        const uint8_t *d3 = a->dither[(y & 3) * 4 + 3];

        for (x = 0; x < VIEW_W; x += 4, src += 4) {
            dst[x] = d0[src[0]];
            dst[x + 1] = d1[src[1]];
            dst[x + 2] = d2[src[2]];
            dst[x + 3] = d3[src[3]];
        }
    }
}

static rect_st
view_rect(void)
{
    return gui_rect_make(VIEW_X, VIEW_Y, VIEW_W, VIEW_H);
}

static uint32_t
score(void)
{
    return app_state->pos / 100;
}

static void
draw_message(const char *line1, const char *line2)
{
    app_state_st *a = app_state;
    rect_st box = gui_rect_make(VIEW_X + VIEW_W / 2 - 112, VIEW_Y + 36, 224, 48);

    gui_surface_draw_rect(a->window.surface, box, COLOR_WIDGET_BG);
    gui_surface_draw_border(a->window.surface, box, COLOR_BORDER);
    gui_surface_draw_str_cc(a->window.surface, gui_rect_make(box.x, box.y + 6, box.width, 16),
        font_8x16, line1, COLOR_WIDGET_FG, COLOR_WIDGET_BG);
    gui_surface_draw_str_cc(a->window.surface, gui_rect_make(box.x, box.y + 26, box.width, 16),
        font_8x16, line2, COLOR_WIDGET_FG, COLOR_WIDGET_BG);
}

static void
draw_view(void)
{
    app_state_st *a = app_state;
    int curve = road_curve();
    char buf[32];

    if (!a->window.active) {
        gui_surface_draw_rect(a->window.surface, view_rect(), COLOR_WIDGET_BG);
        gui_surface_draw_str_cc(a->window.surface, view_rect(), font_8x16,
            "Click to continue", COLOR_WIDGET_FG, COLOR_WIDGET_BG);
        gui_wm_render_window_region(&a->window, view_rect());
        return;
    }

    draw_road(curve);
    draw_signs(curve);
    draw_blocks(curve);
    draw_car(curve);
    blit();

    switch (a->state) {
    case STATE_READY:
        draw_message("Avoid the road blocks!", "Press space to start");
        break;
    case STATE_PAUSED:
        draw_message("Paused", "Press 'p' to resume");
        break;
    case STATE_OVER:
        snprintf(buf, sizeof(buf), "Score %lu - Space to retry", (unsigned long)score());
        draw_message("Game over!", buf);
        break;
    default:
        break;
    }

    gui_wm_render_window_region(&a->window, view_rect());
}

static void
draw_header(void)
{
    app_state_st *a = app_state;
    rect_st rect = gui_rect_make(VIEW_X, HEADER_Y, VIEW_W, HEADER_H - 1);
    char buf[48];
    int i, n = 0;

    gui_surface_draw_rect(a->window.surface, rect, COLOR_WIDGET_BG);
    gui_surface_draw_h_seg(a->window.surface, VIEW_X, VIEW_Y - 1, VIEW_W, COLOR_BORDER);

    for (i = 0; i < LIVES; ++i) {
        buf[n++] = i < a->lives ? '\x03' : '-';
    }

    snprintf(buf + n, sizeof(buf) - (size_t)n, "  Score: %lu", (unsigned long)score());
    gui_surface_draw_str_cl(a->window.surface, rect, 6, font_8x16, buf,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);

    snprintf(buf, sizeof(buf), "Best: %lu  %3d km/h", (unsigned long)a->best,
        a->speed * 25 / 256);
    gui_surface_draw_str_cr(a->window.surface, rect, 6, font_8x16, buf,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);

    gui_wm_render_window_region(&a->window, rect);
}

static void
update_status(void)
{
    if (!app_state->window.active) {
        return;
    }

    gui_status_set("\x1b\x1a: Steer  \xb3  \x18: Gas  \xb3  \x19: Brake  \xb3  P: Pause");
}

static void
stop_beep(void)
{
    if (app_state->beep_msecs > 0) {
        app_state->beep_msecs = 0;
        krn_speaker_stop(&app_racer);
    }
}

static void
reset_game(void)
{
    app_state_st *a = app_state;
    int i;

    a->pos = 0;
    a->speed = 0;
    a->player_x = 0;
    a->lives = LIVES;
    a->crash_msecs = 0;
    a->next_block_z = 12000;

    for (i = 0; i < BLOCK_COUNT; ++i) {
        a->blocks[i].active = 0;
    }
}

static void
start_game(void)
{
    reset_game();
    app_state->state = STATE_PLAYING;
    draw_header();
    draw_view();
}

/* Put new road blocks ahead, closer together the farther you get */
static void
add_blocks(void)
{
    app_state_st *a = app_state;
    int gap, lanes, free_lane, i, lane;

    while (a->next_block_z < a->pos + BLOCK_VISIBLE) {
        free_lane = (int)(next_random() % 3);
        lanes = (a->pos > 60000 && (next_random() & 3) == 0) ? 2 : 1;

        for (lane = 0; lane < 3 && lanes > 0; ++lane) {
            int l = (free_lane + 1 + lane) % 3;

            if (lanes == 1 && lane == 1) {
                break;
            }

            for (i = 0; i < BLOCK_COUNT; ++i) {
                if (!a->blocks[i].active) {
                    a->blocks[i].active = 1;
                    a->blocks[i].z = a->next_block_z;
                    a->blocks[i].x = (l - 1) * LANE_X;
                    break;
                }
            }
        }

        gap = MAX(3500, 9000 - (int)(a->pos / 100));
        a->next_block_z += (uint32_t)(gap + (int)(next_random() % 2000));
    }
}

static void
crash(void)
{
    app_state_st *a = app_state;

    --a->lives;
    a->speed = 0;
    a->crash_msecs = CRASH_MSECS;
    a->beep_msecs = BEEP_MSECS;
    krn_speaker_play_freq(110, &app_racer);

    if (a->lives <= 0) {
        a->state = STATE_OVER;
        a->best = MAX(a->best, score());
    }

    draw_header();
}

static void
move_car(int dt)
{
    app_state_st *a = app_state;
    int curve = road_curve();
    int on_grass = ABS(a->player_x) > ROAD_WIDTH;
    int top = MIN(SPEED_TOP_MAX, SPEED_START_MAX + (int)(a->pos / 400));
    uint32_t old_pos = a->pos;
    int i;

    if (on_grass) {
        top = SPEED_GRASS_MAX;
    }

    if (a->key_up) {
        a->speed += ACCEL * dt;
    } else {
        a->speed -= COAST * dt;
    }

    if (a->key_down) {
        a->speed -= BRAKE * dt;
    }

    if (a->speed > top) {
        a->speed = MAX(top, a->speed - BRAKE * dt);
    }

    a->speed = MAX(0, a->speed);

    /* Steering works better at speed, and the bends push outwards */
    a->player_x += (a->key_right - a->key_left) * dt * (256 + a->speed / 3) / 256;
    a->player_x -= curve * (a->speed >> 4) * dt / 4800;
    a->player_x = MAX(-MAX_X, MIN(MAX_X, a->player_x));

    a->pos += (uint32_t)(a->speed * dt) >> 8;
    a->scroll += (uint32_t)(curve * (a->speed >> 4) * dt / 96);

    for (i = 0; i < BLOCK_COUNT; ++i) {
        block_st *b = &a->blocks[i];

        if (!b->active) {
            continue;
        }

        /* Hit when passing the front of the car */
        if (b->z - old_pos >= CAR_Z && b->z - a->pos < CAR_Z) {
            if (a->crash_msecs <= 0 && ABS(b->x - a->player_x) < BLOCK_HALF + CAR_HALF) {
                b->active = 0;
                crash();
            }
        }

        if ((int)(b->z - a->pos) < CAR_Z / 2) {
            b->active = 0;
        }
    }

    add_blocks();
}

static void
draw_window(window_st *window)
{
    gui_window_draw(window, COLOR_WIDGET_BG);
    draw_header();
    draw_view();
}

static void
on_tick(window_st *window)
{
    app_state_st *a = app_state;
    uint32_t now, dt;

    if (!window->visible || !window->active) {
        return;
    }

    now = krn_timer_get_msecs();
    dt = now - a->last_msecs;

    if (dt < FRAME_MSECS) {
        return;
    }

    a->last_msecs = now;
    dt = MIN(dt, MAX_FRAME_MSECS);

    if (a->beep_msecs > 0) {
        a->beep_msecs -= (int)dt;

        if (a->beep_msecs <= 0) {
            a->beep_msecs = 1;
            stop_beep();
        }
    }

    if (a->state != STATE_PLAYING) {
        return;
    }

    a->t += dt;

    if (a->crash_msecs > 0) {
        a->crash_msecs -= (int)dt;
    }

    move_car((int)dt);

    if (a->state == STATE_PLAYING && now - a->header_msecs >= HEADER_MSECS) {
        a->header_msecs = now;
        draw_header();
    }

    draw_view();
}

static void
set_key(event_st event, int down)
{
    app_state_st *a = app_state;

    switch (event.key_code) {
    case KEY_LEFT:
    case KEY_A:
        a->key_left = down;
        break;
    case KEY_RIGHT:
    case KEY_D:
        a->key_right = down;
        break;
    case KEY_UP:
    case KEY_W:
        a->key_up = down;
        break;
    case KEY_DOWN:
    case KEY_S:
        a->key_down = down;
        break;
    }
}

static void
on_key_down(window_st *window _unsd, event_st event)
{
    app_state_st *a = app_state;

    set_key(event, 1);

    switch (event.key_code) {
    case KEY_SPACE:
        if (a->state == STATE_READY || a->state == STATE_OVER) {
            start_game();
        }
        break;
    case KEY_P:
        if (a->state == STATE_PLAYING) {
            a->state = STATE_PAUSED;
            draw_view();
        } else if (a->state == STATE_PAUSED) {
            a->state = STATE_PLAYING;
            a->last_msecs = krn_timer_get_msecs();
            draw_view();
        }
        break;
    }
}

static void
on_key_up(window_st *window _unsd, event_st event)
{
    set_key(event, 0);
}

static void
set_palette(void)
{
    int i;

    for (i = 0; i < LEVELS - 2; ++i) {
        krn_vga_set_color(level_slots[i + 1], colors[i]);
    }
}

static void
on_active_change(window_st *window)
{
    app_state_st *a = app_state;

    if (window->active) {
        set_palette();
        a->last_msecs = krn_timer_get_msecs();
        update_status();
    } else {
        /* Key releases are only sent to the active window */
        a->key_left = a->key_right = a->key_up = a->key_down = 0;

        if (a->state == STATE_PLAYING) {
            a->state = STATE_PAUSED;
        }

        stop_beep();
        gui_wallpaper_restore_colors();
    }

    if (window->visible) {
        draw_view();
    }
}

static void
close_window(window_st *window)
{
    /* Removing the window makes it inactive, which restores the colors */
    gui_wm_remove_window(window);
    app_racer.main_window = NULL;

    heap_free(app_state);
    app_state = NULL;
}

static void
init_tables(void)
{
    app_state_st *a = app_state;
    int i, s;

    for (i = 0; i < 256; ++i) {
        int q = i & 63;
        int v = (i & 64) ? sin_quarter[64 - q] : sin_quarter[q];
        sin_table[i] = (int16_t)((i & 128) ? -v : v);
    }

    for (i = 0; i < 16; ++i) {
        int threshold = bayer[i] >> 1;

        for (s = 0; s < DITHER_SIZE; ++s) {
            int shade = MIN(s, SHADE_MAX);
            int level = (shade >> 3) + ((shade & 7) > threshold);
            a->dither[i][s] = level_slots[MIN(level, LEVELS - 1)];
        }
    }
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
    a->window.title = "Racer";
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

    app_state = heap_alloc(sizeof(app_state_st), "Racer app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    memset(app_state, 0, sizeof(app_state_st));
    app_state->seed = krn_timer_get_msecs() | 1;

    init_tables();
    init_window();
    reset_game();

    app_racer.main_window = &app_state->window;

    return E_OK;
}

global app_st app_racer = {
    .name = "Racer",
    .icon = &icon_racer,
    .init = init_app,
};
