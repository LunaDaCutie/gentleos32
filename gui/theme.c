/*
 * Copyright (c) 2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: theme.c - Color themes
 */

#include <gui.h>

global gui_theme_st gui_theme;

enum {
    PALETTE_SIZE = 16,
};

static const uint32_t base_palette[PALETTE_SIZE] = {
    0x000000, 0x002041, 0x00aa00, 0x00aaaa, 0xaa0000, 0x710071, 0xaa5500, 0xaaaaaa,
    0x555555, 0x3366aa, 0x55ff55, 0x55ffff, 0xff5555, 0xff00ff, 0xffcc00, 0xffffff,
};

/*
 * The modern themes need more shades than the 16-color mode offers, so they
 * redefine the colors which are the least used by the bundled wallpapers
 */
enum {
    MODERN_SURFACE = 0x08,
    MODERN_RAISED = 0x0a,
    MODERN_BORDER = 0x0b,
    MODERN_ACCENT = 0x03,
};

static void
gui_theme_set_palette(uint32_t surface, uint32_t raised, uint32_t border, uint32_t accent)
{
    krn_vga_set_color(MODERN_SURFACE, surface);
    krn_vga_set_color(MODERN_RAISED, raised);
    krn_vga_set_color(MODERN_BORDER, border);
    krn_vga_set_color(MODERN_ACCENT, accent);
}

static void
gui_theme_set_modern(uint8_t fg, uint8_t muted_fg)
{
    gui_theme.widget_bg = MODERN_SURFACE;
    gui_theme.widget_fg = fg;
    gui_theme.widget_sel_bg = MODERN_RAISED;
    gui_theme.widget_sel_fg = fg;
    gui_theme.title_act_bg = MODERN_RAISED;
    gui_theme.title_act_fg = fg;
    gui_theme.title_inact_fg = muted_fg;
    gui_theme.title_sel_bg = 0x04;
    gui_theme.title_sel_fg = 0x0f;
    gui_theme.alert_fg = 0x04;
    gui_theme.border = MODERN_BORDER;
    gui_theme.card_front_bg = 0x0f;
    gui_theme.hover_bg = MODERN_RAISED;
    gui_theme.press_bg = MODERN_ACCENT;
    gui_theme.press_fg = 0x0f;
    gui_theme.accent = MODERN_ACCENT;
    gui_theme.accent_fg = 0x0f;
    gui_theme.icon_fg = MODERN_ACCENT;
    gui_theme.gradient = 1;
}

/* Colors which in the older themes are all derived from the widget colors */
static void
gui_theme_set_modern_derived(void)
{
    gui_theme.card_back_bg_1 = 0x0f;
    gui_theme.card_back_bg_2 = MODERN_ACCENT;
    gui_theme.card_black_fg = 0x00;
    gui_theme.card_sel_bg = MODERN_ACCENT;
    gui_theme.card_sel_fg = 0x0f;

    gui_theme.mj_face_fg = 0x00;
    gui_theme.mj_face_sel_bg = MODERN_ACCENT;
    gui_theme.mj_face_sel_fg = 0x0f;

    gui_theme.piano_key_black = 0x00;
    gui_theme.piano_key_white = 0x0f;
}

global void
gui_theme_set(int theme)
{
    int i;

    gui_theme.index = theme;
    gui_theme.gradient = 0;

    for (i = 0; i < PALETTE_SIZE; ++i) {
        krn_vga_set_color(i, base_palette[i]);
    }

    switch (theme) {
    case GUI_THEME_DARK:
        gui_theme_set_palette(0x1c2030, 0x30384f, 0x4a5472, 0x4c8dff);
        gui_theme_set_modern(0x0f, 0x07);
        gui_theme.desktop = 0x01;
        gui_theme.desktop_alt = 0x09;
        break;

    case GUI_THEME_LIGHT:
        gui_theme_set_palette(0xf0f3fa, 0xd4def2, 0xa4b0cc, 0x2f6fed);
        gui_theme_set_modern(0x00, 0x01);
        gui_theme.desktop = 0x09;
        gui_theme.desktop_alt = MODERN_BORDER;
        break;

    case GUI_THEME_MONO:
        gui_theme.widget_bg = 0x0f;
        gui_theme.widget_fg = 0x00;
        gui_theme.widget_sel_bg = gui_theme.widget_fg;
        gui_theme.widget_sel_fg = gui_theme.widget_bg;
        gui_theme.title_act_bg = gui_theme.widget_fg;
        gui_theme.title_act_fg = gui_theme.widget_bg;
        gui_theme.title_inact_fg = gui_theme.widget_fg;
        gui_theme.title_sel_bg = gui_theme.widget_bg;
        gui_theme.title_sel_fg = gui_theme.widget_fg;
        gui_theme.alert_fg = gui_theme.widget_sel_bg;
        gui_theme.border = 0x00;
        gui_theme.desktop = 0x0f;
        gui_theme.desktop_alt = 0x00;
        gui_theme.card_front_bg = gui_theme.widget_bg;
        gui_theme.hover_bg = gui_theme.widget_bg;
        gui_theme.press_bg = gui_theme.widget_sel_bg;
        gui_theme.press_fg = gui_theme.widget_sel_fg;
        gui_theme.accent = gui_theme.title_act_bg;
        gui_theme.accent_fg = gui_theme.title_act_fg;
        gui_theme.icon_fg = gui_theme.widget_fg;
        break;

    case GUI_THEME_NEON:
        gui_theme.widget_bg = 0x01;
        gui_theme.widget_fg = 0x0b;
        gui_theme.widget_sel_bg = 0x05;
        gui_theme.widget_sel_fg = gui_theme.widget_fg;
        gui_theme.title_act_bg = gui_theme.widget_sel_bg;
        gui_theme.title_act_fg = gui_theme.widget_fg;
        gui_theme.title_inact_fg = gui_theme.widget_fg;
        gui_theme.title_sel_bg = 0x00;
        gui_theme.title_sel_fg = gui_theme.title_act_fg;
        gui_theme.alert_fg = 0x0d;
        gui_theme.border = gui_theme.widget_fg;
        gui_theme.desktop = gui_theme.widget_sel_bg;
        gui_theme.desktop_alt = 0x00;
        gui_theme.card_front_bg = gui_theme.widget_bg;
        gui_theme.hover_bg = 0x09;
        gui_theme.press_bg = gui_theme.widget_sel_bg;
        gui_theme.press_fg = gui_theme.widget_sel_fg;
        gui_theme.accent = gui_theme.title_act_bg;
        gui_theme.accent_fg = gui_theme.title_act_fg;
        gui_theme.icon_fg = gui_theme.widget_fg;
        break;

    default:
        gui_theme.widget_bg = 0x07;
        gui_theme.widget_fg = 0x00;
        gui_theme.widget_sel_bg = 0x08;
        gui_theme.widget_sel_fg = gui_theme.widget_fg;
        gui_theme.title_act_bg = 0x0e;
        gui_theme.title_act_fg = gui_theme.widget_fg;
        gui_theme.title_inact_fg = gui_theme.widget_fg;
        gui_theme.title_sel_bg = gui_theme.widget_sel_bg;
        gui_theme.title_sel_fg = gui_theme.widget_sel_fg;
        gui_theme.alert_fg = 0x04;
        gui_theme.border = gui_theme.widget_fg;
        gui_theme.desktop = 0x09;
        gui_theme.desktop_alt = 0x01;
        gui_theme.card_front_bg = 0x0f;
        gui_theme.hover_bg = 0x0f;
        gui_theme.press_bg = gui_theme.widget_sel_bg;
        gui_theme.press_fg = gui_theme.widget_sel_fg;
        gui_theme.accent = gui_theme.title_act_bg;
        gui_theme.accent_fg = gui_theme.title_act_fg;
        gui_theme.icon_fg = gui_theme.widget_fg;
        break;
    }

    gui_theme.card_back_bg_1 = gui_theme.widget_bg;
    gui_theme.card_back_bg_2 = gui_theme.widget_sel_bg;
    gui_theme.card_red_fg = gui_theme.alert_fg;
    gui_theme.card_black_fg = gui_theme.widget_fg;
    gui_theme.card_sel_bg = gui_theme.widget_sel_bg;
    gui_theme.card_sel_fg = gui_theme.widget_sel_fg;

    gui_theme.mj_face_bg = gui_theme.card_front_bg;
    gui_theme.mj_face_fg = gui_theme.card_black_fg;
    gui_theme.mj_face_sel_bg = gui_theme.card_sel_bg;
    gui_theme.mj_face_sel_fg = gui_theme.card_sel_fg;
    gui_theme.mj_edge = gui_theme.border;

    gui_theme.snake_floor = gui_theme.widget_bg;
    gui_theme.snake_wall = gui_theme.border;
    gui_theme.snake_snake = gui_theme.widget_fg;
    gui_theme.snake_fruit = gui_theme.accent;

    gui_theme.tetris_block = gui_theme.widget_fg;

    gui_theme.piano_key_black = gui_theme.widget_fg;
    gui_theme.piano_key_white = gui_theme.widget_bg;
    gui_theme.piano_key_sel = gui_theme.accent;

    if (theme == GUI_THEME_DARK || theme == GUI_THEME_LIGHT) {
        gui_theme_set_modern_derived();
    }
}
