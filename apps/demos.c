/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: demos.c - Graphics demos, in the style of the old demoscene and of
 *                 the pseudo 3D arcade games
 *
 * Everything is done with integers and lookup tables, so that the demos stay
 * watchable even on an old Pentium, using integer math only. The demos draw shades
 * into a small buffer, which is then dithered to 10 colors: black, white, and
 * the 8 palette slots of the wallpaper, borrowed while the window is active.
 */

#include <gui.h>

enum {
    VIEW_W = 256,
    VIEW_H = 160,
    HEADER_H = 20,

    HEADER_Y = TITLE_BAR_HEIGHT,
    VIEW_X = 1,
    VIEW_Y = HEADER_Y + HEADER_H,

    WINDOW_WIDTH = VIEW_X + VIEW_W + 1,
    WINDOW_HEIGHT = VIEW_Y + VIEW_H + 1,

    /* A shade is level * 8 + fraction, the fraction is dithered */
    LEVELS = 10,
    SHADE_MAX = (LEVELS - 1) * 8,
    DITHER_SIZE = SHADE_MAX + 8,

    FRAME_MSECS = 20,       /* at most 50 frames per second */
    MAX_FRAME_MSECS = 100,  /* slow machines get slow motion instead of jumps */
    AUTO_MSECS = 15000,     /* time of each demo in the auto mode */

    STAR_COUNT = 320,
    STAR_FAR = 1024,
    TEX_SIZE = 64,
    TEXT_W = 64,
    TEXT_H = 16,
    NOISE_SIZE = 1024,
};

typedef struct {
    int x;
    int y;
    int z;
} star_st;

typedef struct {
    const char *name;
    uint32_t colors[LEVELS - 2];
    void (*render)(int w, int h, int sh, int dt);
} demo_st;

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];

    /* Shades of the current frame, VIEW_W x VIEW_H or half of it */
    uint8_t buf[VIEW_W * VIEW_H];

    /* Palette slot for each pixel position in a 4x4 cell, and shade */
    uint8_t dither[16][DITHER_SIZE];

    int demo;
    int low_detail;
    int paused;
    int auto_mode;

    uint32_t last_msecs;
    uint32_t t;
    uint32_t demo_msecs;
    uint32_t fps_msecs;
    int frames;
    int fps;
    uint32_t seed;

    uint8_t plasma_ramp[256];

    uint8_t fire[VIEW_W * (VIEW_H + 2)];
    uint8_t fire_shade[256];
    uint8_t fire_text[TEXT_W * TEXT_H];
    uint8_t noise[NOISE_SIZE];
    int fire_clear;

    star_st stars[STAR_COUNT];

    uint8_t tex[TEX_SIZE * TEX_SIZE];

    uint8_t tunnel_angle[VIEW_W * VIEW_H];
    uint8_t tunnel_depth[VIEW_W * VIEW_H];
    uint8_t tunnel_light[256];
    uint8_t tunnel_shade[8][32];

    int16_t span_left[VIEW_H];
    int16_t span_right[VIEW_H];

    uint32_t road_pos;
    uint32_t road_scroll;
    uint32_t floor_pos;
} app_state_st;

static app_state_st *app_state = NULL;

static int16_t sin_table[256];

/* sin(x) * 256 for x in 0..90 degrees, in 1/256 of a full circle */
static const int16_t sin_quarter[65] = {
    0, 6, 13, 19, 25, 31, 38, 44, 50, 56, 62, 68, 74, 80, 86, 92, 98,
    104, 109, 115, 121, 126, 132, 137, 142, 147, 152, 157, 162, 167, 172,
    177, 181, 185, 190, 194, 198, 202, 206, 209, 213, 216, 220, 223, 226,
    229, 231, 234, 237, 239, 241, 243, 245, 247, 248, 250, 251, 252, 253,
    254, 255, 255, 256, 256, 256,
};

/* atan(i / 32), in 1/256 of a full circle */
static const uint8_t atan_table[33] = {
    0, 1, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 15, 16, 17, 18, 19, 20, 21,
    22, 23, 24, 25, 25, 26, 27, 28, 29, 29, 30, 31, 31, 32,
};

/* Palette slots of the 10 levels, from the darkest */
static const uint8_t level_slots[LEVELS] = {
    0x00, 0x01, 0x02, 0x05, 0x06, 0x09, 0x0c, 0x0d, 0x0e, 0x0f,
};

static const uint8_t bayer[16] = {
    0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5,
};

#define SIN(a) (sin_table[(a) & 255])
#define COS(a) (sin_table[((a) + 64) & 255])
#define SHADE(level) ((level) * 8)
#define ABS(a) ((a) < 0 ? -(a) : (a))

static void render_plasma(int w, int h, int sh, int dt);
static void render_fire(int w, int h, int sh, int dt);
static void render_stars(int w, int h, int sh, int dt);
static void render_zoomer(int w, int h, int sh, int dt);
static void render_tunnel(int w, int h, int sh, int dt);
static void render_cube(int w, int h, int sh, int dt);
static void render_road(int w, int h, int sh, int dt);
static void render_floor(int w, int h, int sh, int dt);

static const demo_st demos[] = {
    { "Plasma", { 0x1a0a40, 0x3a1070, 0x701890, 0xb02080,
        0xe04060, 0xff7040, 0xffa830, 0xffe070 }, render_plasma },
    { "Fire", { 0x300000, 0x600400, 0x981000, 0xc82800,
        0xe85000, 0xf88000, 0xffb020, 0xffe060 }, render_fire },
    { "Starfield", { 0x101830, 0x203058, 0x384878, 0x506898,
        0x7088b8, 0x90a8d0, 0xb0c8e8, 0xd8e4f8 }, render_stars },
    { "Rotozoom", { 0x0c1a2c, 0x10364e, 0x185870, 0x207c90,
        0x30a0a0, 0x58c0a0, 0x90dc98, 0xd0f0b0 }, render_zoomer },
    { "Tunnel", { 0x200a30, 0x401060, 0x601a90, 0x8030b0,
        0xa050d0, 0xc078e8, 0xe0a0f8, 0xf8d0ff }, render_tunnel },
    { "3D Cube", { 0x101040, 0x182070, 0x2040a0, 0x3060c8,
        0x4080e0, 0x60a8f0, 0x88c8f8, 0xb8e4ff }, render_cube },
    { "Road", { 0x2a7a1a, 0x3fa02a, 0x606068, 0x74747c,
        0xd02020, 0x2050c0, 0x90c8f0, 0x6a5a9a }, render_road },
    { "Floor", { 0x7a4418, 0x1f7a2a, 0x7fa868, 0xc8d048,
        0xd09860, 0x2848c8, 0x98c0f8, 0xffe8a0 }, render_floor },
};

enum {
    DEMO_COUNT = sizeof(demos) / sizeof(demos[0]),
};

static uint32_t
next_random(void)
{
    app_state_st *a = app_state;

    a->seed ^= a->seed << 13;
    a->seed ^= a->seed >> 17;
    a->seed ^= a->seed << 5;

    return a->seed;
}

static int
isqrt(int n)
{
    int root = 0, bit = 1 << 30;

    while (bit > n) {
        bit >>= 2;
    }

    while (bit) {
        if (n >= root + bit) {
            n -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }

    return root;
}

/* Angle of the vector, in 1/256 of a full circle */
static int
angle_of(int x, int y)
{
    int ax = x < 0 ? -x : x;
    int ay = y < 0 ? -y : y;
    int angle;

    if (ax == 0 && ay == 0) {
        return 0;
    }

    if (ax >= ay) {
        angle = atan_table[ay * 32 / ax];
    } else {
        angle = 64 - atan_table[ax * 32 / ay];
    }

    if (x < 0) {
        angle = 128 - angle;
    }

    if (y < 0) {
        angle = 256 - angle;
    }

    return angle & 255;
}

/* Fill pixels x0..x1-1 of the row, clipped to the width */
static void
fill_span(uint8_t *row, int x0, int x1, int w, int shade)
{
    x0 = MAX(0, x0);
    x1 = MIN(w, x1);

    if (x0 < x1) {
        memset(row + x0, shade, (size_t)(x1 - x0));
    }
}

static void
fill_rect(int x0, int y0, int x1, int y1, int w, int h, int shade)
{
    int y;

    y0 = MAX(0, y0);
    y1 = MIN(h, y1);

    for (y = y0; y < y1; ++y) {
        fill_span(app_state->buf + y * w, x0, x1, w, shade);
    }
}

/* Vertical gradient between two neighbouring levels, using the dithering */
static void
fill_gradient(int y0, int y1, int w, int level)
{
    int y;

    for (y = y0; y < y1; ++y) {
        memset(app_state->buf + y * w, SHADE(level) + (y - y0) * 8 / (y1 - y0), (size_t)w);
    }
}

/*
 * Plasma: sums of sine waves, the last one is bent by another wave
 */
static void
render_plasma(int w, int h, int sh, int dt _unsd)
{
    app_state_st *a = app_state;
    int t = (int)a->t;
    int p1 = t / 8, p2 = t / 12, p3 = t / 20;
    int col_a[VIEW_W];
    int col_b[VIEW_W];
    int x, y;

    for (x = 0; x < w; ++x) {
        int xs = x << sh;

        col_a[x] = SIN(xs * 2 + p1) + SIN(xs + p2 * 2);
        col_b[x] = xs * 3 / 2 + p3;
    }

    for (y = 0; y < h; ++y) {
        int ys = y << sh;
        int row_a = SIN(ys * 3 - p2) + SIN(ys - p3);
        int row_b = SIN(ys * 2 + p1) >> 2;
        uint8_t *dst = a->buf + y * w;

        for (x = 0; x < w; ++x) {
            int v = col_a[x] + row_a + SIN(col_b[x] + row_b);

            dst[x] = a->plasma_ramp[((v >> 3) + p3 * 2) & 255];
        }
    }
}

/*
 * Fire: each pixel is the average of the ones below it, a bit cooled down.
 * The bottom and the letters keep the fire burning.
 */
static void
render_fire(int w, int h, int sh, int dt _unsd)
{
    app_state_st *a = app_state;
    uint8_t *f = a->fire;
    const uint8_t *noise = a->noise;
    int offset = (int)(next_random() & (NOISE_SIZE - 1));
    int tx0 = (w - (TEXT_W >> sh)) / 2;
    int ty0 = h * 5 / 8;
    int x, y, s;

    if (a->fire_clear) {
        memset(a->fire, 0, sizeof(a->fire));
        a->fire_clear = 0;
    }

    for (y = h; y < h + 2; ++y) {
        for (x = 0; x < w; ++x) {
            uint32_t r = next_random();
            f[y * w + x] = (r & 255) > 64 ? 255 : (uint8_t)((r >> 8) & 127);
        }
    }

    for (y = 0; y < h; ++y) {
        uint8_t *row = f + y * w;
        uint8_t *below = row + w;
        uint8_t *below2 = below + w;
        uint8_t *dst = a->buf + y * w;

        /* Random cooling makes the flames ragged and flicker */
        for (x = 1; x < w - 1; ++x) {
            s = ((below[x - 1] + below[x] + below[x + 1] + below2[x]) >> 2)
                - ((noise[(offset + x + y * 7) & (NOISE_SIZE - 1)] & 3) << sh);
            row[x] = (uint8_t)(s < 0 ? 0 : s);
            dst[x] = a->fire_shade[row[x]];
        }

        dst[0] = dst[w - 1] = 0;
    }

    /* The letters glow, and heat up the rows above them */
    for (y = 0; y < TEXT_H >> sh; ++y) {
        for (x = 0; x < TEXT_W >> sh; ++x) {
            if (a->fire_text[(y << sh) * TEXT_W + (x << sh)]) {
                int i = (ty0 + y) * w + tx0 + x;
                f[i] = (uint8_t)(192 + (next_random() & 63));
                a->buf[i] = a->fire_shade[f[i]];
            }
        }
    }
}

static void
reset_star(star_st *s, int z)
{
    s->x = (int)(next_random() % 1536) - 768;
    s->y = (int)(next_random() % 1536) - 768;
    s->z = z;
}

static void
plot(int x, int y, int w, int h, int shade)
{
    if (x >= 0 && y >= 0 && x < w && y < h) {
        uint8_t *p = app_state->buf + y * w + x;
        *p = (uint8_t)MAX(*p, shade);
    }
}

/*
 * Starfield: 3D points flying towards the screen, while the view rolls
 */
static void
render_stars(int w, int h, int sh _unsd, int dt)
{
    app_state_st *a = app_state;
    int t = (int)a->t;
    int cx = w / 2, cy = h / 2, fov = w / 2;
    int c = COS(t / 40), s = SIN(t / 40);
    int speed = 512 + SIN(t / 37);
    int dz = dt * speed / 512;
    int i, j;

    memset(a->buf, 0, (size_t)(w * h));

    for (i = 0; i < STAR_COUNT; ++i) {
        star_st *star = &a->stars[i];
        int xr, yr, x0, y0, x1, y1, shade, steps;

        star->z -= dz;

        if (star->z <= 16) {
            reset_star(star, star->z + STAR_FAR);
        }

        xr = (star->x * c - star->y * s) >> 8;
        yr = (star->x * s + star->y * c) >> 8;

        x0 = cx + xr * fov / star->z;
        y0 = cy + yr * fov / star->z;

        if (x0 < -w || x0 > 2 * w || y0 < -h || y0 > 2 * h) {
            continue;
        }

        shade = (STAR_FAR - star->z) * SHADE_MAX / (STAR_FAR * 3 / 4);
        shade = MAX(12, MIN(SHADE_MAX, shade));

        /* A short trail towards where the star was a moment ago */
        x1 = cx + xr * fov / (star->z + 24 + dz * 2);
        y1 = cy + yr * fov / (star->z + 24 + dz * 2);
        steps = MIN(8, MAX(ABS(x1 - x0), ABS(y1 - y0)));

        for (j = steps; j > 0; --j) {
            plot(x0 + (x1 - x0) * j / steps, y0 + (y1 - y0) * j / steps, w, h,
                shade * (steps - j + 1) / (steps + 2));
        }

        plot(x0, y0, w, h, shade);

        if (star->z < STAR_FAR / 3) {
            plot(x0 + 1, y0, w, h, shade);
            plot(x0, y0 + 1, w, h, shade);
            plot(x0 + 1, y0 + 1, w, h, shade);
        }
    }
}

/*
 * Rotozoom: a texture, rotated and scaled by stepping through it at an angle
 */
static void
render_zoomer(int w, int h, int sh, int dt _unsd)
{
    app_state_st *a = app_state;
    int t = (int)a->t;
    int angle = t / 24;
    int zoom = 176 + SIN(t / 16) / 2;
    int du = (COS(angle) * zoom >> 8) << sh;
    int dv = (SIN(angle) * zoom >> 8) << sh;
    int cu = t * 8;
    int cv = SIN(t / 30) * 40;
    int u0 = cu - (w / 2) * du + (h / 2) * dv;
    int v0 = cv - (w / 2) * dv - (h / 2) * du;
    int x, y;

    for (y = 0; y < h; ++y) {
        int u = u0 - y * dv;
        int v = v0 + y * du;
        uint8_t *dst = a->buf + y * w;

        for (x = 0; x < w; ++x) {
            dst[x] = a->tex[(((v >> 8) & (TEX_SIZE - 1)) << 6) | ((u >> 8) & (TEX_SIZE - 1))];
            u += du;
            v += dv;
        }
    }
}

/*
 * Tunnel: the angle and the distance of each pixel are precomputed, and used
 * as the coordinates of a texture which scrolls and twists
 */
static void
render_tunnel(int w, int h, int sh, int dt _unsd)
{
    app_state_st *a = app_state;
    int t = (int)a->t;
    int move = t / 6;
    uint8_t twist[256];
    int x, y, d;

    for (d = 0; d < 256; ++d) {
        twist[d] = (uint8_t)(t / 24 + (SIN(d * 2 + t / 8) >> 5));
    }

    for (y = 0; y < h; ++y) {
        const uint8_t *angle = a->tunnel_angle + (y << sh) * VIEW_W;
        const uint8_t *depth = a->tunnel_depth + (y << sh) * VIEW_W;
        uint8_t *dst = a->buf + y * w;

        for (x = 0; x < w; ++x) {
            int dp = depth[x << sh];
            int u = angle[x << sh] + twist[dp];
            int v = dp + move;

            dst[x] = a->tunnel_shade[a->tunnel_light[dp]][(u ^ v) & 31];
        }
    }
}

/* Add the edge to the spans of the polygon being drawn */
static void
add_edge(int x0, int y0, int x1, int y1, int h)
{
    app_state_st *a = app_state;
    int y, x, step;

    if (y0 > y1) {
        int tmp;
        tmp = x0; x0 = x1; x1 = tmp;
        tmp = y0; y0 = y1; y1 = tmp;
    }

    x = x0 << 16;
    step = y1 > y0 ? ((x1 - x0) << 16) / (y1 - y0) : 0;

    for (y = y0; y <= y1; ++y, x += step) {
        int xi = (y == y1) ? x1 : (x >> 16);

        if (y < 0 || y >= h) {
            continue;
        }

        a->span_left[y] = (int16_t)MIN(a->span_left[y], xi);
        a->span_right[y] = (int16_t)MAX(a->span_right[y], xi);
    }
}

/*
 * 3D Cube: a solid cube with flat shading, over moving copper bars
 */
static void
render_cube(int w, int h, int sh _unsd, int dt _unsd)
{
    /* Vertex i is at -1 or +1 on each axis, given by its bits 0, 1 and 2 */
    static const uint8_t faces[6][4] = {
        { 0, 2, 6, 4 }, { 1, 3, 7, 5 },
        { 0, 1, 5, 4 }, { 2, 3, 7, 6 },
        { 0, 1, 3, 2 }, { 4, 5, 7, 6 },
    };
    static const int8_t normals[6][3] = {
        { -1, 0, 0 }, { 1, 0, 0 },
        { 0, -1, 0 }, { 0, 1, 0 },
        { 0, 0, -1 }, { 0, 0, 1 },
    };

    enum {
        SIZE = 44 * 16,
        DIST = 320 * 16,
        /* Towards the light, which is up left behind the viewer */
        LIGHT_X = -102,
        LIGHT_Y = -128,
        LIGHT_Z = -197,
    };

    app_state_st *a = app_state;
    int t = (int)a->t;
    int cx = w / 2, cy = h / 2, focal = h * 3 / 2;
    int sxa = SIN(t / 20), cxa = COS(t / 20);
    int sya = SIN(t / 27), cya = COS(t / 27);
    int sza = SIN(t / 43), cza = COS(t / 43);
    int rot[8][3];
    int screen[8][2];
    int i, j, y;

    /* Background: three bars bouncing up and down */
    for (y = 0; y < h; ++y) {
        int shade = 0;

        for (i = 0; i < 3; ++i) {
            int center = cy + (SIN(t / 10 + i * 85) * (h * 3 / 8) >> 8);
            int half = h / 10 + 1;
            int dist = ABS(y - center);

            if (dist < half) {
                shade = MAX(shade, (half - dist) * 30 / half);
            }
        }

        memset(a->buf + y * w, shade, (size_t)w);
    }

    /* Rotate the vertices and the normals around the y, x and z axes */
    for (i = 0; i < 8 + 6; ++i) {
        int x, yy, z, x1, y1, z1, z2;

        if (i < 8) {
            x = (i & 1) ? SIZE : -SIZE;
            yy = (i & 2) ? SIZE : -SIZE;
            z = (i & 4) ? SIZE : -SIZE;
        } else {
            x = normals[i - 8][0] * 256;
            yy = normals[i - 8][1] * 256;
            z = normals[i - 8][2] * 256;
        }

        x1 = (x * cya - z * sya) >> 8;
        z1 = (x * sya + z * cya) >> 8;
        y1 = (yy * cxa - z1 * sxa) >> 8;
        z2 = (yy * sxa + z1 * cxa) >> 8;

        if (i < 8) {
            rot[i][0] = (x1 * cza - y1 * sza) >> 8;
            rot[i][1] = (x1 * sza + y1 * cza) >> 8;
            rot[i][2] = z2 + DIST;
            screen[i][0] = cx + rot[i][0] * focal / rot[i][2];
            screen[i][1] = cy + rot[i][1] * focal / rot[i][2];
        } else {
            const uint8_t *face = faces[i - 8];
            int nx = (x1 * cza - y1 * sza) >> 8;
            int ny = (x1 * sza + y1 * cza) >> 8;
            int nz = z2;
            int view = 0, light, shade;

            /* Visible if the normal points towards the eye at the origin */
            for (j = 0; j < 4; ++j) {
                view += rot[face[j]][0] * nx + rot[face[j]][1] * ny + rot[face[j]][2] * nz;
            }

            if (view >= 0) {
                continue;
            }

            light = (nx * LIGHT_X + ny * LIGHT_Y + nz * LIGHT_Z) >> 8;
            shade = 14 + MAX(0, light) * (SHADE_MAX - 14) / 256;

            for (y = 0; y < h; ++y) {
                a->span_left[y] = INT16_MAX;
                a->span_right[y] = INT16_MIN;
            }

            for (j = 0; j < 4; ++j) {
                const int *p0 = screen[face[j]];
                const int *p1 = screen[face[(j + 1) & 3]];
                add_edge(p0[0], p0[1], p1[0], p1[1], h);
            }

            for (y = 0; y < h; ++y) {
                if (a->span_left[y] <= a->span_right[y]) {
                    fill_span(a->buf + y * w, a->span_left[y], a->span_right[y] + 1, w, shade);
                }
            }
        }
    }
}

/*
 * Road: each row of the screen below the horizon is a slice of the road at
 * some distance, shifted sideways more and more as the road bends
 */
static void
render_road(int w, int h, int sh, int dt)
{
    enum {
        CAM_HEIGHT = 1000,
        ROAD_WIDTH = 1000,
        SIGN_SPACING = 2400,
        SIGN_COUNT = 12,
    };

    app_state_st *a = app_state;
    int t = (int)a->t;
    int cx = w / 2, hy = h * 3 / 8;
    int focal = w;
    int z_bottom = CAM_HEIGHT * focal / (h - hy);
    int curve, x, y, k;

    a->road_pos += (uint32_t)dt * 6;
    curve = SIN(a->road_pos >> 13) / 4;
    a->road_scroll += (uint32_t)(curve * dt);

    /* Sky and mountains, which slide sideways in the bends */
    fill_gradient(0, hy, w, 6);

    for (x = 0; x < w; ++x) {
        int xs = (x << sh) + (int)(a->road_scroll >> 11);
        int mh = (h / 9) + ((SIN(xs) + (SIN(xs * 3 + 40) >> 1)) * (h / 12) >> 8);

        for (y = MAX(0, hy - mh); y < hy; ++y) {
            a->buf[y * w + x] = SHADE(8);
        }
    }

    for (y = hy; y < h; ++y) {
        int r = y - hy + 1;
        int z = CAM_HEIGHT * focal / r;
        int center = cx + ((curve * ((z - z_bottom) >> 4) * w) >> 16);
        int half = ROAD_WIDTH * r / CAM_HEIGHT;
        int rumble = half / 6 + 1;
        int line = half / 24;
        int stripe = ((uint32_t)z + a->road_pos) >> 9 & 1;
        uint8_t *row = a->buf + y * w;

        memset(row, stripe ? SHADE(1) : SHADE(2), (size_t)w);
        fill_span(row, center - half - rumble, center + half + rumble, w,
            stripe ? SHADE(5) : SHADE(9));
        fill_span(row, center - half, center + half, w, stripe ? SHADE(3) : SHADE(4));

        if (stripe) {
            fill_span(row, center - half / 3 - line, center - half / 3 + line + 1, w, SHADE(9));
            fill_span(row, center + half / 3 - line, center + half / 3 + line + 1, w, SHADE(9));
        }
    }

    /* Billboards on both sides, from the farthest one */
    for (k = SIGN_COUNT; k > 0; --k) {
        int z = k * SIGN_SPACING - (int)(a->road_pos % SIGN_SPACING);
        int side = ((a->road_pos / SIGN_SPACING + (uint32_t)k) & 1) ? 1 : -1;
        int r, ground, center, sx, height, half, board, post;

        if (z < 300) {
            continue;
        }

        r = CAM_HEIGHT * focal / z;
        ground = hy + r;
        center = cx + ((curve * ((z - z_bottom) >> 4) * w) >> 16);
        sx = center + side * (ROAD_WIDTH * 3 / 2) * r / CAM_HEIGHT;
        height = 1300 * r / CAM_HEIGHT;
        half = 500 * r / CAM_HEIGHT;
        board = 550 * r / CAM_HEIGHT;
        post = MAX(1, half / 8);

        fill_rect(sx - half * 2 / 3 - post, ground - height, sx - half * 2 / 3, ground, w, h, 0);
        fill_rect(sx + half * 2 / 3, ground - height, sx + half * 2 / 3 + post, ground, w, h, 0);
        fill_rect(sx - half, ground - height - board, sx + half, ground - height, w, h, SHADE(9));
        fill_rect(sx - half + post, ground - height - board + post,
            sx + half - post, ground - height - post, w, h, SHADE(5));
        fill_rect(sx - half + post, ground - height - board / 2 - post / 2,
            sx + half - post, ground - height - board / 2 + post / 2 + 1, w, h, SHADE(9));
    }

    /* The car, drifting a bit out of the bends */
    {
        int cw = w / 4, ch = cw * 5 / 12;
        int car_x = cx - curve * w / 512 - cw / 2;
        int car_y = h - ch - 2 - ((t / 70) & 1);
        int tire = cw / 6;

        fill_rect(car_x - 2, h - 4, car_x + cw + 2, h, w, h, 0);
        fill_rect(car_x, car_y + ch / 2, car_x + tire, car_y + ch + 1, w, h, 0);
        fill_rect(car_x + cw - tire, car_y + ch / 2, car_x + cw, car_y + ch + 1, w, h, 0);
        fill_rect(car_x + tire / 2, car_y + ch / 3, car_x + cw - tire / 2, car_y + ch - 1, w, h, SHADE(5));
        fill_rect(car_x + cw / 4, car_y, car_x + cw * 3 / 4, car_y + ch / 3, w, h, SHADE(5));
        fill_rect(car_x + cw / 4 + 2, car_y + 1, car_x + cw * 3 / 4 - 2, car_y + ch / 3, w, h, SHADE(7));
        fill_rect(car_x + tire / 2 + 1, car_y + ch / 2, car_x + tire + 2, car_y + ch / 2 + 2, w, h, SHADE(9));
        fill_rect(car_x + cw - tire - 2, car_y + ch / 2, car_x + cw - tire / 2 - 1, car_y + ch / 2 + 2, w, h, SHADE(9));
    }
}

/*
 * Floor: a checkerboard plane with fog, and pillars flying by
 */
static void
render_floor(int w, int h, int sh _unsd, int dt)
{
    enum {
        CAM_HEIGHT = 800,
        PILLAR_SPACING = 2400,
        PILLAR_COUNT = 10,
    };

    static const int pillar_x[4] = { -1500, 2000, -2800, 1100 };

    app_state_st *a = app_state;
    int t = (int)a->t;
    int cx = w / 2, hy = h * 2 / 5;
    int focal = w;
    int cam_x = SIN(t / 24) * 3;
    int fog_rows = (h - hy) / 3;
    int y, k;

    a->floor_pos += (uint32_t)dt * 5;

    fill_gradient(0, hy, w, 6);

    for (y = hy; y < h; ++y) {
        int r = y - hy + 1;
        int z = CAM_HEIGHT * focal / r;
        int du = (z << 8) / focal;
        int u = (cam_x << 8) - cx * du;
        int v = ((uint32_t)z + a->floor_pos) >> 10 & 1;
        int fog = r < fog_rows ? (fog_rows - r) * 8 / fog_rows : 0;
        uint8_t colors[2];
        uint8_t *row = a->buf + y * w;
        int x;

        colors[0] = (uint8_t)(SHADE(2) + fog);
        colors[1] = (uint8_t)(SHADE(4) - fog);

        for (x = 0; x < w; ++x) {
            row[x] = colors[((u >> 18) ^ v) & 1];
            u += du;
        }
    }

    for (k = PILLAR_COUNT; k > 0; --k) {
        int z = k * PILLAR_SPACING - (int)(a->floor_pos % PILLAR_SPACING);
        int lx = pillar_x[(a->floor_pos / PILLAR_SPACING + (uint32_t)k) & 3];
        int r, ground, sx, height, half, cap;

        if (z < 200) {
            continue;
        }

        r = CAM_HEIGHT * focal / z;
        ground = hy + r;
        sx = cx + (lx - cam_x) * r / CAM_HEIGHT;
        height = 2600 * r / CAM_HEIGHT;
        half = 260 * r / CAM_HEIGHT + 1;
        cap = MAX(1, half / 3);

        fill_rect(sx - half * 3 / 2, ground - MAX(1, half / 4), sx + half * 3 / 2, ground + 1, w, h, 0);
        fill_rect(sx - half, ground - height, sx + half / 3, ground, w, h, SHADE(5));
        fill_rect(sx + half / 3, ground - height, sx + half, ground, w, h, SHADE(1));
        fill_rect(sx - half - cap / 2, ground - height - cap, sx + half + cap / 2, ground - height, w, h, SHADE(8));
    }
}

static void
init_tables(void)
{
    app_state_st *a = app_state;
    surface_st text_surface;
    int i, x, y, s;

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

    for (i = 0; i < 256; ++i) {
        a->plasma_ramp[i] = (uint8_t)((i < 128 ? i : 255 - i) * SHADE_MAX / 127);
        a->fire_shade[i] = (uint8_t)(i < 24 ? 0 : MIN(SHADE_MAX, (i - 24) * 80 / 231));
        a->tunnel_light[i] = (uint8_t)MAX(0, MIN(7, 7 - (i - 30) * 8 / 226));
    }

    for (s = 0; s < 8; ++s) {
        for (i = 0; i < 32; ++i) {
            int base = i < 16 ? i * 2 : (31 - i) * 2;
            a->tunnel_shade[s][i] = (uint8_t)((8 + base * (SHADE_MAX - 8) / 30) * s / 7);
        }
    }

    for (y = 0; y < TEX_SIZE; ++y) {
        for (x = 0; x < TEX_SIZE; ++x) {
            int v = (SIN(x * 16) + SIN(y * 16) + 512) * SHADE_MAX / 1024;

            if (((x >> 5) ^ (y >> 5)) & 1) {
                v = v * 2 / 3;
            }

            a->tex[y * TEX_SIZE + x] = (uint8_t)v;
        }
    }

    for (y = 0; y < VIEW_H; ++y) {
        for (x = 0; x < VIEW_W; ++x) {
            /* Doubled, to keep the center between pixels */
            int dx = 2 * x + 1 - VIEW_W;
            int dy = 2 * y + 1 - VIEW_H;
            int dist = isqrt(dx * dx + dy * dy);

            a->tunnel_angle[y * VIEW_W + x] = (uint8_t)angle_of(dx, dy);
            a->tunnel_depth[y * VIEW_W + x] = (uint8_t)MIN(255, 8192 / MAX(1, dist));
        }
    }

    for (i = 0; i < NOISE_SIZE; ++i) {
        a->noise[i] = (uint8_t)next_random();
    }

    text_surface.size.width = TEXT_W;
    text_surface.size.height = TEXT_H;
    text_surface.pitch = TEXT_W;
    text_surface.pixels = a->fire_text;
    gui_surface_draw_str_at(&text_surface, 0, 0, font_8x16, "GentleOS", 1, 0);

    for (i = 0; i < STAR_COUNT; ++i) {
        reset_star(&a->stars[i], 16 + (int)(next_random() % STAR_FAR));
    }
}

static void
set_palette(void)
{
    const demo_st *demo = &demos[app_state->demo];
    int i;

    for (i = 0; i < LEVELS - 2; ++i) {
        krn_vga_set_color(level_slots[i + 1], demo->colors[i]);
    }
}

static rect_st
view_rect(void)
{
    return gui_rect_make(VIEW_X, VIEW_Y, VIEW_W, VIEW_H);
}

static void
update_status(void)
{
    app_state_st *a = app_state;

    if (!a->window.active) {
        return;
    }

    gui_status_set("\x1b\x1a: Demo  \xb3  Space: %s  \xb3  D: Detail  \xb3  A: Auto",
        a->paused ? "Play" : "Pause");
}

static void
draw_header(void)
{
    app_state_st *a = app_state;
    rect_st rect = gui_rect_make(VIEW_X, HEADER_Y, VIEW_W, HEADER_H - 1);
    char buf[32];

    gui_surface_draw_rect(a->window.surface, rect, COLOR_WIDGET_BG);
    gui_surface_draw_h_seg(a->window.surface, VIEW_X, VIEW_Y - 1, VIEW_W, COLOR_BORDER);

    snprintf(buf, sizeof(buf), "%d/%d  %s", a->demo + 1, DEMO_COUNT, demos[a->demo].name);
    gui_surface_draw_str_cl(a->window.surface, rect, 6, font_8x16, buf,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);

    if (a->paused) {
        snprintf(buf, sizeof(buf), "Paused");
    } else if (a->window.active && a->fps > 0) {
        snprintf(buf, sizeof(buf), "%s%d fps", a->auto_mode ? "Auto  " : "", a->fps);
    } else {
        snprintf(buf, sizeof(buf), "%s", a->auto_mode ? "Auto" : "");
    }

    gui_surface_draw_str_cr(a->window.surface, rect, 6, font_8x16, buf,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);

    gui_wm_render_window_region(&a->window, rect);
}

/* Dither the shades to the window, doubling the pixels in the low detail */
static void
blit(void)
{
    app_state_st *a = app_state;
    int sh = a->low_detail;
    int w = VIEW_W >> sh;
    int x, y;

    for (y = 0; y < VIEW_H; ++y) {
        const uint8_t *src = a->buf + (y >> sh) * w;
        uint8_t *dst = a->window_pixels + (VIEW_Y + y) * WINDOW_WIDTH + VIEW_X;
        const uint8_t *d0 = a->dither[(y & 3) * 4];
        const uint8_t *d1 = a->dither[(y & 3) * 4 + 1];
        const uint8_t *d2 = a->dither[(y & 3) * 4 + 2];
        const uint8_t *d3 = a->dither[(y & 3) * 4 + 3];

        if (sh) {
            for (x = 0; x < VIEW_W; x += 4, src += 2) {
                dst[x] = d0[src[0]];
                dst[x + 1] = d1[src[0]];
                dst[x + 2] = d2[src[1]];
                dst[x + 3] = d3[src[1]];
            }
        } else {
            for (x = 0; x < VIEW_W; x += 4, src += 4) {
                dst[x] = d0[src[0]];
                dst[x + 1] = d1[src[1]];
                dst[x + 2] = d2[src[2]];
                dst[x + 3] = d3[src[3]];
            }
        }
    }

    gui_wm_render_window_region(&a->window, view_rect());
}

static void
render_frame(int dt)
{
    app_state_st *a = app_state;
    int sh = a->low_detail;

    demos[a->demo].render(VIEW_W >> sh, VIEW_H >> sh, sh, dt);
    blit();
}

/* While another window is active, the palette belongs to the wallpaper */
static void
draw_inactive_view(void)
{
    app_state_st *a = app_state;
    rect_st rect = view_rect();

    gui_surface_draw_rect(a->window.surface, rect, COLOR_WIDGET_BG);
    gui_surface_draw_str_cc(a->window.surface, rect, font_8x16, "Click to watch",
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);
    gui_wm_render_window_region(&a->window, rect);
}

static void
draw_view(void)
{
    if (app_state->window.active) {
        render_frame(0);
    } else {
        draw_inactive_view();
    }
}

static void
select_demo(int index)
{
    app_state_st *a = app_state;

    a->demo = (index + DEMO_COUNT) % DEMO_COUNT;
    a->demo_msecs = 0;
    a->fire_clear = 1;

    if (a->window.active) {
        set_palette();
    }

    draw_header();
    draw_view();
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

    if (a->paused) {
        return;
    }

    a->t += dt;
    ++a->frames;

    if (now - a->fps_msecs >= 1000) {
        a->fps = a->frames * 1000 / (int)(now - a->fps_msecs);
        a->frames = 0;
        a->fps_msecs = now;
        draw_header();
    }

    if (a->auto_mode) {
        a->demo_msecs += dt;

        if (a->demo_msecs >= AUTO_MSECS) {
            select_demo(a->demo + 1);
            return;
        }
    }

    render_frame((int)dt);
}

static void
on_key_down(window_st *window _unsd, event_st event)
{
    app_state_st *a = app_state;

    switch (event.key_code) {
    case KEY_LEFT:
        select_demo(a->demo - 1);
        break;
    case KEY_RIGHT:
        select_demo(a->demo + 1);
        break;
    case KEY_SPACE:
        a->paused = !a->paused;
        /* Don't count the paused time in the frame rate */
        a->last_msecs = a->fps_msecs = krn_timer_get_msecs();
        a->frames = 0;
        draw_header();
        update_status();
        break;
    case KEY_D:
        a->low_detail = !a->low_detail;
        a->fire_clear = 1;
        draw_view();
        update_status();
        break;
    case KEY_A:
        a->auto_mode = !a->auto_mode;
        a->demo_msecs = 0;
        draw_header();
        update_status();
        break;
    }
}

static void
on_active_change(window_st *window)
{
    app_state_st *a = app_state;

    if (window->active) {
        set_palette();
        a->last_msecs = a->fps_msecs = krn_timer_get_msecs();
        a->frames = 0;
        update_status();
    } else {
        gui_wallpaper_restore_colors();
        a->fps = 0;
    }

    if (!window->visible) {
        return;
    }

    draw_header();
    draw_view();
}

static void
close_window(window_st *window)
{
    /* Removing the window makes it inactive, which restores the colors */
    gui_wm_remove_window(window);
    app_demos.main_window = NULL;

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
    a->window.title = "Demos";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_key_down = on_key_down;
    a->window.on_active_change = on_active_change;
    a->window.on_tick = on_tick;
    a->window.on_close = close_window;

    gui_window_init_frame(&a->window, &a->title_bar, &a->close_button);
}

static int
init_app(void)
{
    ASSERT(!app_state);

    app_state = heap_alloc(sizeof(app_state_st), "Demos app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    memset(app_state, 0, sizeof(app_state_st));
    app_state->seed = krn_timer_get_msecs() | 1;
    app_state->auto_mode = 1;
    app_state->fire_clear = 1;

    init_tables();
    init_window();

    app_demos.main_window = &app_state->window;

    return E_OK;
}

global app_st app_demos = {
    .name = "Demos",
    .icon = &icon_demos,
    .init = init_app,
};
