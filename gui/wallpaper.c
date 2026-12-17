/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: wallpaper.c - Wallpapers drawn in code, each with its own OS colors
 */

#include <gui.h>

#define ABS(a) ((a) < 0 ? -(a) : (a))

/*
 * Scenes are described in virtual coordinates and scaled to the actual size,
 * which is also how the small preview in the Wallpaper app is made
 */
enum {
    SCENE_WIDTH = 640,
    SCENE_HEIGHT = 432,
    SKY_STEPS = 4,
    LAYERS_MAX = 4,
    LEVELS = 64,
    GLOW_MAX = 100,
    WHITE = 15,
};

enum {
    LAYER_NONE = 0,
    LAYER_HILLS,
    LAYER_PEAKS,
    LAYER_PINES,
    LAYER_CLOUDS,
    LAYER_AURORA,
    LAYER_SEA,
    LAYER_GRID,
};

typedef struct {
    uint8_t type;
    uint8_t color;      /* at the top edge */
    uint8_t color2;     /* reached after "fade" rows */
    uint8_t shift;      /* log2 of the distance between the bumps */
    int16_t base;
    int16_t height;
    int16_t fade;
    uint16_t seed;
} layer_st;

typedef struct {
    const char *name;
    uint8_t light;
    uint8_t classic;
    uint8_t stars;
    uint8_t disc_color;
    uint8_t disc_stripes;
    int16_t disc_x, disc_y, disc_r, glow_r;
    int16_t horizon;

    uint32_t muted, surface, raised, border, accent;
    uint32_t colors[WALLPAPER_COLORS];   /* the first 5 make the sky, top to bottom */

    layer_st layers[LAYERS_MAX];
} wallpaper_st;

static const wallpaper_st wallpapers[] = {
    {
        .name = "Luna",
        .stars = 1, .disc_color = WHITE,
        .disc_x = 470, .disc_y = 120, .disc_r = 46, .glow_r = 210, .horizon = 400,
        .muted = 0x98a2c4, .surface = 0x171b2e, .raised = 0x2a3154,
        .border = 0x454e7c, .accent = 0x5b86ff,
        .colors = { 0x070a1c, 0x0e1536, 0x1a2658, 0x2d3f85, 0x5068b8, 0x27336a, 0x18214a, 0x0b1029 },
        .layers = {
            { LAYER_PEAKS, 5, 4, 7, 330, 130, 190, 11 },
            { LAYER_PEAKS, 6, 5, 6, 375, 85, 150, 29 },
            { LAYER_PINES, 7, 7, 7, 420, 40, 1, 5 },
        },
    },
    {
        .name = "Sunset",
        .disc_color = WHITE,
        .disc_x = 300, .disc_y = 262, .disc_r = 50, .glow_r = 260, .horizon = 330,
        .muted = 0xc49aa8, .surface = 0x2b1a2e, .raised = 0x4b2a48,
        .border = 0x744562, .accent = 0xf2683c,
        .colors = { 0x2e1a4a, 0x6b2a68, 0xb83f6a, 0xf0705a, 0xffc46b, 0x7a3360, 0x4a2350, 0x22122e },
        .layers = {
            { LAYER_PEAKS, 5, 3, 7, 350, 90, 190, 77 },
            { LAYER_HILLS, 6, 5, 7, 390, 70, 170, 8 },
            { LAYER_HILLS, 7, 7, 6, 428, 45, 1, 31 },
        },
    },
    {
        .name = "Aurora",
        .stars = 1, .disc_color = WHITE, .horizon = 420,
        .muted = 0x8fb5b0, .surface = 0x0f2226, .raised = 0x1b3b40,
        .border = 0x2f5f63, .accent = 0x12a37c,
        .colors = { 0x040d18, 0x071a2a, 0x0c2b3c, 0x134452, 0x1d6468, 0x38e0a0, 0x7a6cf0, 0x050f14 },
        .layers = {
            { LAYER_AURORA, 6, 6, 7, 200, 110, 130, 15 },
            { LAYER_AURORA, 5, 5, 8, 310, 190, 170, 9 },
            { LAYER_PEAKS, 2, 3, 7, 375, 90, 170, 42 },
            { LAYER_PINES, 7, 7, 7, 420, 40, 1, 63 },
        },
    },
    {
        .name = "Ocean",
        .disc_color = WHITE,
        .disc_x = 190, .disc_y = 150, .disc_r = 34, .glow_r = 230, .horizon = 250,
        .muted = 0x8fb4cc, .surface = 0x0e2438, .raised = 0x17405f,
        .border = 0x2b6488, .accent = 0x0e94c8,
        .colors = { 0x0f4c81, 0x2273ab, 0x4a9ecb, 0x86c8e0, 0xd2f0f2, 0x2a8ab0, 0x135a86, 0x0a2f52 },
        .layers = {
            { LAYER_CLOUDS, 4, 3, 6, 215, 70, 70, 9 },
            { LAYER_SEA, 5, 6, 8, 250, 0, 130, 3 },
            { LAYER_HILLS, 6, 7, 7, 372, 34, 70, 21 },
            { LAYER_HILLS, 7, 7, 7, 415, 34, 1, 50 },
        },
    },
    {
        .name = "Forest",
        .disc_color = WHITE,
        .disc_x = 420, .disc_y = 130, .disc_r = 34, .glow_r = 260, .horizon = 330,
        .muted = 0x9db89c, .surface = 0x16251b, .raised = 0x284230,
        .border = 0x42664c, .accent = 0x4c9a3c,
        .colors = { 0x4f8a7c, 0x74a88c, 0x9dc29a, 0xc8daa8, 0xf2efc0, 0x5c937a, 0x2f6250, 0x12301f },
        .layers = {
            { LAYER_HILLS, 2, 3, 7, 270, 90, 120, 17 },
            { LAYER_PINES, 5, 2, 7, 310, 70, 110, 6 },
            { LAYER_PINES, 6, 5, 7, 370, 70, 120, 33 },
            { LAYER_PINES, 7, 7, 7, 428, 60, 1, 90 },
        },
    },
    {
        .name = "Neon",
        .stars = 1, .disc_color = 4, .disc_stripes = 1,
        .disc_x = 320, .disc_y = 190, .disc_r = 92, .glow_r = 0, .horizon = 290,
        .muted = 0xb48ad0, .surface = 0x1c0f33, .raised = 0x3a1a5e,
        .border = 0x6a2f98, .accent = 0xe0309a,
        .colors = { 0x0d0524, 0x220a48, 0x4a1272, 0x8f1f8c, 0xff9a5c, 0x12062c, 0x22e0f0, 0x2a0f55 },
        .layers = {
            { LAYER_PEAKS, 7, 5, 6, 272, 70, 80, 14 },
            { LAYER_GRID, 5, 6, 0, 272, 0, 0, 0 },
        },
    },
    {
        .name = "Daylight",
        .light = 1, .disc_color = WHITE,
        .disc_x = 510, .disc_y = 95, .disc_r = 34, .glow_r = 170, .horizon = 340,
        .muted = 0x5c6f88, .surface = 0xf4f8fd, .raised = 0xd5e5f6,
        .border = 0x9db8d4, .accent = 0x1f78d8,
        .colors = { 0x4a9be8, 0x73b4f0, 0x9dcdf6, 0xc8e4fa, 0xeef8fe, 0x8cc98c, 0x5cac64, 0x35854a },
        .layers = {
            { LAYER_CLOUDS, WHITE, 3, 6, 190, 90, 80, 2 },
            { LAYER_HILLS, 5, 4, 7, 335, 80, 190, 12 },
            { LAYER_HILLS, 6, 5, 7, 375, 70, 150, 70 },
            { LAYER_PINES, 7, 7, 8, 425, 40, 1, 25 },
        },
    },
    {
        .name = "Blossom",
        .light = 1, .disc_color = WHITE,
        .disc_x = 200, .disc_y = 130, .disc_r = 48, .glow_r = 220, .horizon = 350,
        .muted = 0x8a6478, .surface = 0xfdf4f8, .raised = 0xf6d9e6,
        .border = 0xd6a4ba, .accent = 0xd8447e,
        .colors = { 0xe88fb0, 0xf0a9c0, 0xf7c4d2, 0xfcdde2, 0xfff3ec, 0xdb94b4, 0xb8688f, 0x7c3f68 },
        .layers = {
            { LAYER_CLOUDS, 4, 3, 6, 235, 70, 70, 19 },
            { LAYER_PEAKS, 5, 3, 7, 340, 120, 170, 52 },
            { LAYER_HILLS, 6, 5, 7, 385, 70, 150, 38 },
            { LAYER_HILLS, 7, 7, 7, 425, 50, 1, 10 },
        },
    },
    {
        /* Plain desktop and the colors of the original GentleOS/32 */
        .name = "Classic",
        .light = 1, .classic = 1, .horizon = SCENE_HEIGHT,
        .muted = 0x333333, .surface = 0xaaaaaa, .raised = 0x555555,
        .border = 0x000000, .accent = 0xffcc00,
        .colors = { 0x3366aa, 0x3366aa, 0x3366aa, 0x3366aa, 0x3366aa, 0x002041, 0x00aa00, 0xaa5500 },
    },
};

global int gui_wallpaper_index = 0;

/* Palette slots of the scene colors, the rest is used by the windows */
static const uint8_t color_slots[16] = {
    0x01, 0x02, 0x05, 0x06, 0x09, 0x0c, 0x0d, 0x0e, 0, 0, 0, 0, 0, 0, 0, 0x0f,
};

static const uint8_t dither[8][8] = {
    {  0, 32,  8, 40,  2, 34, 10, 42 },
    { 48, 16, 56, 24, 50, 18, 58, 26 },
    { 12, 44,  4, 36, 14, 46,  6, 38 },
    { 60, 28, 52, 20, 62, 30, 54, 22 },
    {  3, 35, 11, 43,  1, 33,  9, 41 },
    { 51, 19, 59, 27, 49, 17, 57, 25 },
    { 15, 47,  7, 39, 13, 45,  5, 37 },
    { 63, 31, 55, 23, 61, 29, 53, 21 },
};

/*
 * Logo in the top left corner of the desktop, drawn over the wallpaper.
 * Its colors are picked for each wallpaper, see logo_set_colors().
 */
enum {
    LOGO_X = 12,
    LOGO_Y = 10,
    LOGO_W = 212,
    LOGO_H = 46,
    LOGO_MIN_WIDTH = 400,   /* no logo in the small preview */

    LOGO_NONE = 0,
    LOGO_TEXT,
    LOGO_ACCENT,
    LOGO_OUTLINE,
    LOGO_TYPES,
};

global int gui_logo_visible = 1;

static uint8_t logo_mask[LOGO_H][LOGO_W];
static uint8_t logo_colors[LOGO_TYPES];
static int logo_ready = 0;

/* Top edge of every layer, in virtual coordinates */
static int16_t layer_tops[LAYERS_MAX][SCENE_WIDTH];

static uint32_t
hash(uint32_t a, uint32_t b)
{
    uint32_t h = a * 0x9e3779b1 ^ b * 0x85ebca77;

    h = (h ^ (h >> 15)) * 0x2c1b3c6d;
    h = (h ^ (h >> 12)) * 0x297a2d39;

    return h ^ (h >> 15);
}

/* One-dimensional noise, returns 0..255 */
static int
noise(int x, int shift, int seed, int smooth)
{
    int size = 1 << shift;
    int cell = x >> shift;
    int pos = ((x & (size - 1)) << 8) >> shift;
    int a = hash(cell, seed) & 0xff;
    int b = hash(cell + 1, seed) & 0xff;

    if (smooth) {
        pos = (pos * pos * (768 - 2 * pos)) >> 16;
    }

    return a + (((b - a) * pos) >> 8);
}

static int
pine_height(int x, int seed)
{
    int spacing = 13;
    int cell = x / spacing;
    int best = 0;

    for (int i = cell - 1; i <= cell + 1; ++i) {
        uint32_t h = hash(i, seed + 1000);
        int center = i * spacing + (h & 7);
        int dist = ABS(x - center);
        int height = 18 + ((h >> 8) & 15) - dist * 4 + (dist & 2) * 2;

        best = MAX(best, height);
    }

    return best;
}

static int
layer_top(const layer_st *layer, int x)
{
    int shift = layer->shift;
    int seed = layer->seed;
    int n;

    switch (layer->type) {
    case LAYER_PEAKS:
        n = (noise(x, shift, seed, 0) * 5 + noise(x, shift - 2, seed + 1, 0) * 2
            + noise(x, shift - 4, seed + 2, 0)) / 8;
        return layer->base - n * layer->height / 256;

    case LAYER_PINES:
        n = noise(x, shift, seed, 1);
        return layer->base - n * layer->height / 256 - pine_height(x, seed);

    case LAYER_CLOUDS:
        n = (noise(x, shift + 1, seed, 1) * 5 + noise(x, shift - 1, seed + 1, 1) * 2
            + noise(x, shift - 2, seed + 2, 1)) / 8;
        n = MAX(0, n - 100) * 2;
        return layer->base - n * layer->height / 256;

    case LAYER_HILLS:
    case LAYER_AURORA:
        n = (noise(x, shift, seed, 1) * 6 + noise(x, shift - 1, seed + 1, 1) * 2) / 8;
        return layer->base - n * layer->height / 256;

    default:
        return layer->base;
    }
}

static int
is_star(int x, int y)
{
    uint32_t h = hash(x >> 4, (y >> 4) + 500);

    return (h & 3) == 0 && (x & 15) == (int)((h >> 4) & 15) && (y & 15) == (int)((h >> 8) & 15);
}

static int
grid_color(const layer_st *layer, int x, int y)
{
    int depth = y - layer->base + 12;
    int dx = (x - SCENE_WIDTH / 2) * 64;
    int row = 18000 / depth;

    /* Lines are where the neighbor pixel belongs to another cell */
    if (row / 90 != 18000 / (depth + 1) / 90
        || (dx / depth + 6400) / 64 != ((dx + 64) / depth + 6400) / 64) {
        return layer->color2;
    }

    return layer->color;
}

/* Return index of the scene color, the threshold comes from the dither matrix */
static int
scene_color(const wallpaper_st *w, int x, int y, int threshold)
{
    int ret, level, dx, dy, dist, i;

    dx = x - w->disc_x;
    dy = y - w->disc_y;
    dist = dx * dx + dy * dy;

    level = y * (SKY_STEPS * LEVELS) / w->horizon;

    if (dist < w->glow_r * w->glow_r) {
        level += GLOW_MAX - dist / (w->glow_r * w->glow_r / GLOW_MAX);
    }

    level = MIN(level, SKY_STEPS * LEVELS);
    ret = level / LEVELS + (threshold < level % LEVELS);

    if (w->stars && y < 260 && is_star(x, y)) {
        ret = WHITE;
    }

    if (dist < w->disc_r * w->disc_r) {
        if (!w->disc_stripes) {
            ret = w->disc_color;
        } else if (dy < 0 || dy % 16 >= 2 + dy / 10) {
            level = (dy + w->disc_r) * LEVELS / (2 * w->disc_r);
            ret = threshold < level ? 3 : w->disc_color;
        }
    }

    for (i = 0; i < LAYERS_MAX; ++i) {
        const layer_st *layer = &w->layers[i];
        int depth = y - layer_tops[i][x];

        if (layer->type == LAYER_NONE) {
            break;
        }

        if (layer->type == LAYER_AURORA) {
            level = LEVELS * 3 / 4 + depth * LEVELS / layer->fade
                - noise(x, 3, layer->seed + 7, 1) / 12;
            if (depth < 0 && threshold < level) {
                ret = layer->color;
            }
            continue;
        }

        if (depth < 0 || (layer->type == LAYER_CLOUDS && y >= layer->base)) {
            continue;
        }

        if (layer->type == LAYER_GRID) {
            ret = grid_color(layer, x, y);
            continue;
        }

        ret = threshold < depth * LEVELS / layer->fade ? layer->color2 : layer->color;

        /* Reflection of the sun */
        if (layer->type == LAYER_SEA && ABS(dx) < 20 + depth / 2
            && hash(x >> 3, (y >> 1) + 900) % 100 < 45 - (unsigned)(ABS(dx) / 3)) {
            ret = 4;
        }
    }

    return ret;
}

/* Draw a moon, "GentleOS/32" twice the font size, and "by Luna" below */
static void
logo_build(void)
{
    static uint8_t text[16 * 88];
    surface_st sf = { .size = { .width = 88, .height = 16 }, .pitch = 88, .pixels = text };
    int x, y, dx, dy;

    memset(logo_mask, LOGO_NONE, sizeof(logo_mask));
    memset(text, LOGO_NONE, sizeof(text));

    gui_surface_draw_str_at(&sf, 0, 0, font_8x16, "GentleOS", LOGO_TEXT, LOGO_NONE);
    gui_surface_draw_str_at(&sf, 64, 0, font_8x16, "/32", LOGO_ACCENT, LOGO_NONE);

    for (y = 0; y < 16; ++y) {
        for (x = 0; x < 88; ++x) {
            for (dy = 0; dy < 2; ++dy) {
                for (dx = 0; dx < 2; ++dx) {
                    logo_mask[2 + 2 * y + dy][32 + 2 * x + dx] = text[y * 88 + x];
                }
            }
        }
    }

    memset(text, LOGO_NONE, sizeof(text));
    sf.size.height = 8;
    gui_surface_draw_str_at(&sf, 0, 0, font_8x8, "by Luna", LOGO_TEXT, LOGO_NONE);

    for (y = 0; y < 8; ++y) {
        for (x = 0; x < 56; ++x) {
            logo_mask[36 + y][34 + x] = text[y * 88 + x];
        }
    }

    /* Crescent moon: a disc with another one cut out of it */
    for (y = 0; y < 26; ++y) {
        for (x = 0; x < 26; ++x) {
            int ax = x - 13, ay = y - 12;
            int bx = x - 19, by = y - 7;

            if (ax * ax + ay * ay <= 144 && bx * bx + by * by > 100) {
                logo_mask[4 + y][2 + x] = LOGO_ACCENT;
            }
        }
    }

    /* Outline everything, so that it can be read on any wallpaper */
    for (y = 1; y < LOGO_H - 1; ++y) {
        for (x = 1; x < LOGO_W - 1; ++x) {
            if (logo_mask[y][x] != LOGO_NONE) {
                continue;
            }

            for (dy = -1; dy <= 1; ++dy) {
                for (dx = -1; dx <= 1; ++dx) {
                    int v = logo_mask[y + dy][x + dx];

                    if (v == LOGO_TEXT || v == LOGO_ACCENT) {
                        logo_mask[y][x] = LOGO_OUTLINE;
                    }
                }
            }
        }
    }

    logo_ready = 1;
}

/* Dark letters on light skies, and light letters on dark ones */
static void
logo_set_colors(const wallpaper_st *w)
{
    uint32_t sky = w->colors[0];
    int r = (sky >> 16) & 0xff, g = (sky >> 8) & 0xff, b = sky & 0xff;
    int light = (r * 3 + g * 6 + b) / 10 >= 150;

    logo_colors[LOGO_TEXT] = light ? 0x00 : WHITE;
    logo_colors[LOGO_OUTLINE] = light ? WHITE : 0x00;
    logo_colors[LOGO_ACCENT] = gui_theme.accent;
}

/* Draw a part of a single row of the wallpaper scaled to the given size */
global void
gui_wallpaper_draw_row(uint8_t *dst, int x, int y, int count, size_st size)
{
    const wallpaper_st *w = &wallpapers[gui_wallpaper_index];
    int scene_y = y * SCENE_HEIGHT / size.height;
    uint8_t *row = dst;
    int x0 = x, x1 = x + count;

    for (; count > 0; --count, ++x) {
        int scene_x = x * SCENE_WIDTH / size.width;

        *(dst++) = color_slots[scene_color(w, scene_x, scene_y, dither[y & 7][x & 7])];
    }

    if (!gui_logo_visible || size.width < LOGO_MIN_WIDTH
        || y < LOGO_Y || y >= LOGO_Y + LOGO_H) {
        return;
    }

    if (!logo_ready) {
        logo_build();
    }

    for (x = MAX(x0, LOGO_X); x < MIN(x1, LOGO_X + LOGO_W); ++x) {
        int v = logo_mask[y - LOGO_Y][x - LOGO_X];

        if (v != LOGO_NONE) {
            row[x - x0] = logo_colors[v];
        }
    }
}

global int
gui_wallpaper_count(void)
{
    return sizeof(wallpapers) / sizeof(wallpapers[0]);
}

global const char *
gui_wallpaper_name(int index)
{
    return wallpapers[index].name;
}

/* Put back the scene colors, after an app borrowed their palette slots */
global void
gui_wallpaper_restore_colors(void)
{
    const wallpaper_st *w = &wallpapers[gui_wallpaper_index];
    int i;

    for (i = 0; i < WALLPAPER_COLORS; ++i) {
        krn_vga_set_color(color_slots[i], w->colors[i]);
    }
}

/* Select the wallpaper and switch the whole OS to its colors */
global void
gui_wallpaper_set(int index)
{
    const wallpaper_st *w = &wallpapers[index];
    int i, x;

    gui_wallpaper_index = index;

    for (i = 0; i < LAYERS_MAX; ++i) {
        for (x = 0; x < SCENE_WIDTH; ++x) {
            layer_tops[i][x] = layer_top(&w->layers[i], x);
        }
    }

    for (i = 0; i < WALLPAPER_COLORS; ++i) {
        krn_vga_set_color(color_slots[i], w->colors[i]);
    }

    gui_theme_set(w->light, w->muted, w->surface, w->raised, w->border, w->accent);

    if (w->classic) {
        gui_theme_set_classic();
    }

    logo_set_colors(w);
}
