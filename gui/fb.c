/*
 * Copyright (c) 2025-2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: fb.c - Framebuffer routines
 */

#include <gui.h>

static surface_st _gui_fb_vram_surface = { 0 };
global surface_st *gui_fb_vram_surface = &_gui_fb_vram_surface;
static surface_st gui_fb_surface;
global rect_st gui_fb_screen_rect = { 0 };

enum {
    DIRTY_RECTS_MAX = 8,
};

static rect_st dirty_rects[DIRTY_RECTS_MAX];
static int dirty_rects_count = 0;

global void
gui_fb_draw_start(void)
{
}

global void
gui_fb_draw_end(void)
{
}

global void
gui_fb_mark_dirty(rect_st rect)
{
    int i, absorbed, growth, min_growth, min_growth_idx;

    rect = gui_rect_clip(rect, gui_fb_screen_rect);

    if (gui_rect_is_empty(rect)) {
        return;
    }

    while (1) {
        /* Keep absorbing existing slots that the rect touches */
        do {
            absorbed = 0;

            for (i = 0; i < dirty_rects_count; ++i) {
                if (gui_rect_touches(rect, dirty_rects[i])) {
                    rect = gui_rect_enclose(rect, dirty_rects[i]);
                    dirty_rects[i] = dirty_rects[--dirty_rects_count];
                    absorbed = 1;
                }
            }
        } while (absorbed);

        /* Break if there is an empty slot to use */
        if (dirty_rects_count < DIRTY_RECTS_MAX) {
            break;
        }

        /* Otherwise find slot that will cause minimal growth when absorbed */
        min_growth_idx = 0;
        min_growth = 0;
        for (i = 0; i < dirty_rects_count; ++i) {
            growth = gui_rect_area(gui_rect_enclose(dirty_rects[i], rect))
                - gui_rect_area(dirty_rects[i]);

            if (i == 0 || growth < min_growth) {
                min_growth_idx = i;
                min_growth = growth;
            }
        }

        /* Absorb it and repeat the process in case the new rect touches existing ones */
        rect = gui_rect_enclose(rect, dirty_rects[min_growth_idx]);
        dirty_rects[min_growth_idx] = dirty_rects[--dirty_rects_count];
    }

    dirty_rects[dirty_rects_count++] = rect;
}

global void
gui_fb_draw_rect(rect_st rect, uint8_t color, int mark_dirty)
{
    if (krn_system_info.fb_planar) {
        gui_planar_draw_rect(rect, color);
    } else {
        gui_surface_draw_rect(&gui_fb_surface, rect, color);
    }

    if (mark_dirty) {
        gui_fb_mark_dirty(rect);
    }
}

global void
gui_fb_draw_pattern(rect_st rect, bitmap_st *pattern, uint8_t c1, uint8_t c2)
{
    if (krn_system_info.fb_planar) {
        gui_planar_draw_pattern_abs(rect, pattern, c1, c2);
    } else {
        gui_surface_draw_pattern_abs(&gui_fb_surface, rect, pattern, c1, c2);
    }

    gui_fb_mark_dirty(rect);
}

/* Draw a vertical gradient over the desktop by dithering two colors */
global void
gui_fb_draw_gradient(rect_st rect, uint8_t top, uint8_t bottom)
{
    static const uint8_t bayer[8][8] = {
        {  0, 32,  8, 40,  2, 34, 10, 42 },
        { 48, 16, 56, 24, 50, 18, 58, 26 },
        { 12, 44,  4, 36, 14, 46,  6, 38 },
        { 60, 28, 52, 20, 62, 30, 54, 22 },
        {  3, 35, 11, 43,  1, 33,  9, 41 },
        { 51, 19, 59, 27, 49, 17, 57, 25 },
        { 15, 47,  7, 39, 13, 45,  5, 37 },
        { 63, 31, 55, 23, 61, 29, 53, 21 },
    };
    uint8_t bits;
    bitmap_st pattern = {
        .size = { .width = 8, .height = 1 },
        .bpp = 1,
        .pitch = 1,
        .pixels = &bits,
    };
    int x, y, level;

    for (y = rect.y; y < rect.y + rect.height; ++y) {
        level = (y - gui_wm_container.y) * 64 / gui_wm_container.height;
        bits = 0;

        for (x = 0; x < 8; ++x) {
            bits = (bits << 1) | (bayer[y & 7][x] < level);
        }

        gui_fb_draw_pattern(gui_rect_make(rect.x, y, rect.width, 1), &pattern, bottom, top);
    }
}

global void
gui_fb_draw_surface(int dst_x, int dst_y, surface_st *src_sf, rect_st src_rect, int mark_dirty)
{
    if (krn_system_info.fb_planar) {
        gui_planar_draw_surface(dst_x, dst_y, src_sf, src_rect);
    } else {
        gui_surface_copy(&gui_fb_surface, dst_x, dst_y, src_sf, src_rect);
    }

    if (mark_dirty) {
        gui_fb_mark_dirty(gui_rect_make(dst_x, dst_y, src_rect.width, src_rect.height));
    }
}

global void
gui_fb_draw_tiles(rect_st rect, bitmap_st *bmp)
{
    surface_st surface;
    rect_st bmp_rect;
    int bmp_w = bmp->size.width;
    int bmp_h = bmp->size.height;
    int x, y;

    surface.size = bmp->size;
    surface.pitch = bmp->pitch;
    surface.pixels = (uint8_t *)bmp->pixels;

    for (y = rect.y; y < rect.y + rect.height; y += bmp_rect.height) {
        bmp_rect.y = y % bmp_h;
        bmp_rect.height = MIN(bmp_h - bmp_rect.y, rect.y + rect.height - y);

        for (x = rect.x; x < rect.x + rect.width; x += bmp_rect.width) {
            bmp_rect.x = x % bmp_w;
            bmp_rect.width = MIN(bmp_w - bmp_rect.x, rect.x + rect.width - x);

            gui_fb_draw_surface(x, y, &surface, bmp_rect, 0);
        }
    }

    gui_fb_mark_dirty(rect);
}

global void
gui_fb_draw_pixelart(rect_st rect, bitmap_st *bitmap)
{
    rect_st cell;
    int row, first_row, last_row;
    int col, first_col, last_col;
    int y, row_h;

    /* Draw grid lines in advance */
    gui_fb_draw_rect(rect, 0, 0);

    /* Iterate over all rows since they have different heights, but break early */
    first_row = 0;
    last_row = bitmap->size.height - 1;

    /* Iterate only over relevant columns */
    first_col = (rect.x - gui_wm_container.x) / PIXELART_SCALE;
    first_col = MAX(first_col, 0);
    last_col = (rect.x + rect.width - 1 - gui_wm_container.x) / PIXELART_SCALE;
    last_col = MIN(last_col, bitmap->size.width - 1);

    y = gui_wm_container.y;

    for (row = first_row; row <= last_row; ++row) {
        row_h = PIXELART_SCALE + (row == 0) + (row == last_row);

        if (y >= rect.y + rect.height) {
            break;
        }

        if (y + row_h <= rect.y) {
            y += row_h;
            continue;
        }

        cell.y = y;
        cell.height = row_h;

        /* Skip top grid line in all rows except first */
        if (row > 0) {
            ++cell.y;
            --cell.height;
        }

        for (col = first_col; col <= last_col; ++col) {
            cell.x = gui_wm_container.x + col * PIXELART_SCALE;
            cell.width = PIXELART_SCALE;

            /* Skip left grid line in all columns except first */
            if (col > 0) {
                ++cell.x;
                --cell.width;
            }

            gui_fb_draw_rect(
                gui_rect_clip(cell, rect),
                bitmap->pixels[row * bitmap->pitch + col],
                0
            );
        }

        y += row_h;
    }

    gui_fb_mark_dirty(rect);
}

global void
gui_fb_draw_outline(rect_st rect)
{
    if (krn_system_info.fb_planar) {
        gui_planar_xor_corners(rect);
    } else {
        gui_surface_draw_border(gui_fb_vram_surface, rect, COLOR_BORDER);
    }
}

global void
gui_fb_flush(void)
{
    rect_st rects[DIRTY_RECTS_MAX];
    int count = dirty_rects_count;

    if (count == 0) {
        return;
    }

    gui_drag_clear_outline();

    /* Reset the list before flushing - gui_status_set_alert() may re-enter */
    memcpy(rects, dirty_rects, count * sizeof(rects[0]));
    dirty_rects_count = 0;

    for (int i = 0; i < count; ++i) {
        if (krn_system_info.fb_planar) {
            gui_planar_flush(rects[i]);
        } else {
            gui_surface_copy(gui_fb_vram_surface, rects[i].x, rects[i].y,
                &gui_fb_surface, rects[i]);
        }
    }

    gui_pointer_draw();
    gui_drag_draw_outline();
}

global void
gui_fb_init(void)
{
    system_info_st *si = &krn_system_info;

    ASSERT(si->fb_width >= GUI_MIN_WIDTH && si->fb_height >= GUI_MIN_HEIGHT);

    gui_fb_screen_rect.width = si->fb_width;
    gui_fb_screen_rect.height = si->fb_height;

    gui_fb_vram_surface->size = gui_fb_screen_rect.size;
    gui_fb_vram_surface->pitch = si->fb_pitch;
    gui_fb_vram_surface->pixels = si->fb_addr;

    if (!krn_system_info.fb_planar) {
        gui_fb_surface.size = gui_fb_screen_rect.size;
        gui_fb_surface.pitch = si->fb_width;
        gui_fb_surface.pixels = heap_alloc(si->fb_width * si->fb_height,
            "linear pixels", 1);
    }
}
