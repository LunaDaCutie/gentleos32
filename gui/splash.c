/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: splash.c - Animated boot screen with the rainbow logo
 *
 * The logo is drawn only once, with stripes of 12 palette slots. The rainbow
 * flows by changing the colors of those slots, which costs almost nothing,
 * so the animation is smooth even on a 386.
 */

#include <gui.h>

enum {
    SPLASH_MSECS = 15000,
    FADE_MSECS = 800,
    FRAME_MSECS = 20,
    HUE_MSECS = 110,        /* time for the rainbow to move by one stripe */

    HUES = 12,
    STRIPE = 9,             /* width of a stripe of one color, in pixels */
    SHADOW_OFFSET = 3,

    /* Palette slots, 1 to HUES are the rainbow */
    BLACK = 0x00,
    SHADOW = 0x0d,
    DIM = 0x0e,
    WHITE = 0x0f,

    SCALE = 3,
    TEXT_LEN = 11,          /* "GentleOS/32" */

    IMAGE_W = 352,
    IMAGE_H = 152,

    MOON_X = 36,
    MOON_Y = 36,
    MOON_R = 34,
    MOON_CUT_X = MOON_X + 16,
    MOON_CUT_Y = MOON_Y - 14,
    MOON_CUT_R = 29,

    TEXT_X = 84,
    TEXT_Y = 12,

    BYLINE_Y = 86,

    BAR_W = 240,
    BAR_H = 10,
    BAR_X = (IMAGE_W - BAR_W) / 2,
    BAR_Y = 118,

    HINT_Y = 136,
};

static const uint32_t hues[HUES] = {
    0xff3b3b, 0xff8a1f, 0xffd21f, 0xb8f01f, 0x3ce05a, 0x1fe0b0,
    0x1fc8ff, 0x3b7bff, 0x6a4bff, 0xa64bff, 0xff4bd8, 0xff4b8a,
};

/* Mix two colors, f is from 0 to 256, then scale by brightness 0 to 256 */
static uint32_t
mix(uint32_t a, uint32_t b, int f, int bright)
{
    uint32_t ret = 0;
    int shift;

    for (shift = 0; shift <= 16; shift += 8) {
        int ca = (a >> shift) & 0xff;
        int cb = (b >> shift) & 0xff;
        int c = ca + ((cb - ca) * f >> 8);

        ret |= (uint32_t)(c * bright >> 8) << shift;
    }

    return ret;
}

static void
set_palette(uint32_t t, int bright)
{
    uint32_t pos = t * 256 / HUE_MSECS;
    int step = (int)(pos >> 8) % HUES;
    int f = (int)(pos & 255);
    int i;

    for (i = 0; i < HUES; ++i) {
        krn_vga_set_color(1 + i, mix(hues[(i + step) % HUES],
            hues[(i + step + 1) % HUES], f, bright));
    }

    krn_vga_set_color(BLACK, 0x000000);
    krn_vga_set_color(SHADOW, mix(0x2a2a40, 0, 0, bright));
    krn_vga_set_color(DIM, mix(0x8088a8, 0, 0, bright));
    krn_vga_set_color(WHITE, mix(0xffffff, 0, 0, bright));
}

static int
rainbow_slot(int x, int y)
{
    return 1 + ((x + y) / STRIPE) % HUES;
}

/* Draw the logo and everything around it, the rainbow parts are left black */
static void
build_image(uint8_t *image, uint8_t *mask)
{
    static uint8_t text[16 * TEXT_LEN * 8];
    surface_st text_sf = { .size = { .width = TEXT_LEN * 8, .height = 16 },
        .pitch = TEXT_LEN * 8, .pixels = text };
    surface_st image_sf = { .size = { .width = IMAGE_W, .height = IMAGE_H },
        .pitch = IMAGE_W, .pixels = image };
    int x, y;

    memset(image, BLACK, IMAGE_W * IMAGE_H);
    memset(mask, 0, IMAGE_W * IMAGE_H);
    memset(text, 0, sizeof(text));

    gui_surface_draw_str_at(&text_sf, 0, 0, font_8x16, "GentleOS/32", 1, 0);

    for (y = 0; y < 16 * SCALE; ++y) {
        for (x = 0; x < TEXT_LEN * 8 * SCALE; ++x) {
            mask[(TEXT_Y + y) * IMAGE_W + TEXT_X + x] =
                text[(y / SCALE) * TEXT_LEN * 8 + x / SCALE];
        }
    }

    for (y = MOON_Y - MOON_R; y <= MOON_Y + MOON_R; ++y) {
        for (x = MOON_X - MOON_R; x <= MOON_X + MOON_R; ++x) {
            int ax = x - MOON_X, ay = y - MOON_Y;
            int bx = x - MOON_CUT_X, by = y - MOON_CUT_Y;

            if (ax * ax + ay * ay <= MOON_R * MOON_R
                && bx * bx + by * by > MOON_CUT_R * MOON_CUT_R) {
                mask[y * IMAGE_W + x] = 1;
            }
        }
    }

    /* Shadow first, then the logo over it */
    for (y = 0; y < IMAGE_H - SHADOW_OFFSET; ++y) {
        for (x = 0; x < IMAGE_W - SHADOW_OFFSET; ++x) {
            if (mask[y * IMAGE_W + x]) {
                image[(y + SHADOW_OFFSET) * IMAGE_W + x + SHADOW_OFFSET] = SHADOW;
            }
        }
    }

    for (y = 0; y < IMAGE_H; ++y) {
        for (x = 0; x < IMAGE_W; ++x) {
            if (mask[y * IMAGE_W + x]) {
                image[y * IMAGE_W + x] = (uint8_t)rainbow_slot(x, y);
            }
        }
    }

    gui_surface_draw_str_cc(&image_sf, gui_rect_make(0, BYLINE_Y, IMAGE_W, 16),
        font_8x16, "by Luna", WHITE, BLACK);
    gui_surface_draw_border(&image_sf, gui_rect_make(BAR_X, BAR_Y, BAR_W, BAR_H), DIM);
    gui_surface_draw_str_cc(&image_sf, gui_rect_make(0, HINT_Y, IMAGE_W, 8),
        font_8x8, "Starting up...", DIM, BLACK);
}

/* Throw away the events, returns 1 if Esc was pressed to skip the screen */
static int
drain_events(void)
{
    event_st event;
    int skip = 0;

    while (krn_event_count() > 0) {
        if (krn_event_pop(&event) == 0 && event.type == EVENT_KEY_DOWN
            && event.key_code == KEY_ESC) {
            skip = 1;
        }
    }

    return skip;
}

global void
gui_splash(void)
{
    rect_st screen = gui_fb_screen_rect;
    rect_st area;
    uint8_t *image, *mask;
    surface_st image_sf;
    uint32_t start, now, t, last = 0;
    int bar_drawn = 0;

    image = heap_alloc(IMAGE_W * IMAGE_H, "Splash image", 0);
    mask = heap_alloc(IMAGE_W * IMAGE_H, "Splash mask", 0);

    if (!image || !mask) {
        heap_free(image);
        heap_free(mask);
        return;
    }

    set_palette(0, 0);
    build_image(image, mask);

    area = gui_rect_make((screen.width - IMAGE_W) / 2, (screen.height - IMAGE_H) / 2,
        IMAGE_W, IMAGE_H);

    image_sf.size.width = IMAGE_W;
    image_sf.size.height = IMAGE_H;
    image_sf.pitch = IMAGE_W;
    image_sf.pixels = image;

    gui_fb_draw_rect(screen, BLACK, 0);
    gui_fb_draw_surface(area.x, area.y, &image_sf,
        gui_rect_make(0, 0, IMAGE_W, IMAGE_H), 0);
    gui_fb_present(screen);

    start = krn_timer_get_msecs();

    while (1) {
        int bright, fill;

        now = krn_timer_get_msecs();
        t = now - start;

        if (t >= SPLASH_MSECS) {
            break;
        }

        if (drain_events() && t < SPLASH_MSECS - FADE_MSECS) {
            /* Skip to the fade out */
            start -= SPLASH_MSECS - FADE_MSECS - t;
            continue;
        }

        if (t - last < FRAME_MSECS && last != 0) {
            cpu_hlt();
            continue;
        }

        last = t;

        if (t < FADE_MSECS) {
            bright = (int)(t * 256 / FADE_MSECS);
        } else if (t > SPLASH_MSECS - FADE_MSECS) {
            bright = (int)((SPLASH_MSECS - t) * 256 / FADE_MSECS);
        } else {
            bright = 256;
        }

        set_palette(t, bright);

        /* The bar fills up with the rainbow, which flows inside it too */
        fill = (int)(t * (BAR_W - 4) / (SPLASH_MSECS - FADE_MSECS));
        fill = MIN(fill, BAR_W - 4);

        if (fill > bar_drawn) {
            int x;

            for (x = bar_drawn; x < fill; ++x) {
                gui_fb_draw_rect(gui_rect_make(area.x + BAR_X + 2 + x, area.y + BAR_Y + 2,
                    1, BAR_H - 4), (uint8_t)rainbow_slot(x, 0), 0);
            }

            gui_fb_present(gui_rect_make(area.x + BAR_X + 2 + bar_drawn, area.y + BAR_Y + 2,
                fill - bar_drawn, BAR_H - 4));
            bar_drawn = fill;
        }
    }

    /* Leave a black screen, so that the desktop colors don't flash on the logo */
    gui_fb_draw_rect(screen, BLACK, 0);
    gui_fb_present(screen);
    drain_events();

    heap_free(image);
    heap_free(mask);
}
