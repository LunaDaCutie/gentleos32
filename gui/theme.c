/*
 * Copyright (c) 2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: theme.c - Color themes
 */

#include <gui.h>

global gui_theme_st gui_theme;

/*
 * Colors of the windows, the ones which aren't listed here are either constant
 * or belong to the wallpaper
 */
enum {
    BLACK = 0x00,
    ACCENT = 0x03,
    RED = 0x04,
    MUTED = 0x07,
    SURFACE = 0x08,
    RAISED = 0x0a,
    BORDER = 0x0b,
    WHITE = 0x0f,
};

/* Set colors of all the windows, see wallpaper.c for the available sets */
global void
gui_theme_set(int light, uint32_t muted, uint32_t surface, uint32_t raised,
    uint32_t border, uint32_t accent)
{
    uint8_t fg = light ? BLACK : WHITE;

    krn_vga_set_color(BLACK, 0x000000);
    krn_vga_set_color(ACCENT, accent);
    krn_vga_set_color(RED, 0xaa0000);
    krn_vga_set_color(MUTED, muted);
    krn_vga_set_color(SURFACE, surface);
    krn_vga_set_color(RAISED, raised);
    krn_vga_set_color(BORDER, border);
    krn_vga_set_color(WHITE, 0xffffff);

    gui_theme.widget_bg = SURFACE;
    gui_theme.widget_fg = fg;
    gui_theme.widget_sel_bg = RAISED;
    gui_theme.widget_sel_fg = fg;
    gui_theme.title_act_bg = RAISED;
    gui_theme.title_act_fg = fg;
    gui_theme.title_inact_fg = MUTED;
    gui_theme.title_sel_bg = RED;
    gui_theme.title_sel_fg = WHITE;
    gui_theme.alert_fg = RED;
    gui_theme.border = BORDER;
    gui_theme.hover_bg = RAISED;
    gui_theme.press_bg = ACCENT;
    gui_theme.press_fg = WHITE;
    gui_theme.accent = ACCENT;
    gui_theme.accent_fg = WHITE;
    gui_theme.icon_fg = ACCENT;

    gui_theme.card_front_bg = WHITE;
    gui_theme.card_back_bg_1 = WHITE;
    gui_theme.card_back_bg_2 = ACCENT;
    gui_theme.card_red_fg = RED;
    gui_theme.card_black_fg = BLACK;
    gui_theme.card_sel_bg = ACCENT;
    gui_theme.card_sel_fg = WHITE;

    gui_theme.mj_face_bg = WHITE;
    gui_theme.mj_face_fg = BLACK;
    gui_theme.mj_face_sel_bg = ACCENT;
    gui_theme.mj_face_sel_fg = WHITE;
    gui_theme.mj_edge = BORDER;

    gui_theme.snake_floor = SURFACE;
    gui_theme.snake_wall = BORDER;
    gui_theme.snake_snake = fg;
    gui_theme.snake_fruit = ACCENT;

    gui_theme.tetris_block = fg;

    gui_theme.piano_key_black = BLACK;
    gui_theme.piano_key_white = WHITE;
    gui_theme.piano_key_sel = ACCENT;
}

/* Use the colors the way the original GentleOS/32 did, after gui_theme_set */
global void
gui_theme_set_classic(void)
{
    gui_theme.widget_sel_fg = WHITE;
    gui_theme.title_act_bg = ACCENT;
    gui_theme.title_sel_bg = RAISED;
    gui_theme.hover_bg = WHITE;
    gui_theme.press_bg = RAISED;
    gui_theme.accent_fg = BLACK;
    gui_theme.icon_fg = BLACK;

    gui_theme.card_back_bg_1 = SURFACE;
    gui_theme.card_back_bg_2 = RAISED;
    gui_theme.card_sel_bg = RAISED;
    gui_theme.mj_face_sel_bg = RAISED;
}
