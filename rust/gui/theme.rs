// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/theme.rs - Color themes (was gui/theme.c)

use super::Theme;
use crate::kernel::vga::krn_vga_set_color;
use crate::os::AppState;

/// The colors of the current theme, see theme()
pub static THEME: AppState<Theme> = AppState::new(unsafe { core::mem::zeroed() });

// Palette slots of the windows. The ones which aren't listed here are
// either constant or belong to the wallpaper.
const BLACK: u8 = 0x00;
const ACCENT: u8 = 0x03;
const RED: u8 = 0x04;
const MUTED: u8 = 0x07;
const SURFACE: u8 = 0x08;
const RAISED: u8 = 0x0a;
const BORDER: u8 = 0x0b;
const WHITE: u8 = 0x0f;

/// Set the colors of all the windows, see wallpaper.rs for the sets
pub fn gui_theme_set(light: bool, muted: u32, surface: u32, raised: u32, border: u32, accent: u32) {
    let fg = if light { BLACK } else { WHITE };
    let t = THEME.get();

    for (slot, rgb) in [
        (BLACK, 0x000000),
        (ACCENT, accent),
        (RED, 0xaa0000),
        (MUTED, muted),
        (SURFACE, surface),
        (RAISED, raised),
        (BORDER, border),
        (WHITE, 0xffffff),
    ] {
        krn_vga_set_color(slot as i32, rgb);
    }

    t.widget_bg = SURFACE;
    t.widget_fg = fg;
    t.widget_sel_bg = RAISED;
    t.widget_sel_fg = fg;
    t.title_act_bg = RAISED;
    t.title_act_fg = fg;
    t.title_inact_fg = MUTED;
    t.title_sel_bg = RED;
    t.title_sel_fg = WHITE;
    t.alert_fg = RED;
    t.border = BORDER;
    t.hover_bg = RAISED;
    t.press_bg = ACCENT;
    t.press_fg = WHITE;
    t.accent = ACCENT;
    t.accent_fg = WHITE;
    t.icon_fg = ACCENT;

    t.card_front_bg = WHITE;
    t.card_back_bg_1 = WHITE;
    t.card_back_bg_2 = ACCENT;
    t.card_red_fg = RED;
    t.card_black_fg = BLACK;
    t.card_sel_bg = ACCENT;
    t.card_sel_fg = WHITE;

    t.mj_face_bg = WHITE;
    t.mj_face_fg = BLACK;
    t.mj_face_sel_bg = ACCENT;
    t.mj_face_sel_fg = WHITE;
    t.mj_edge = BORDER;

    t.snake_floor = SURFACE;
    t.snake_wall = BORDER;
    t.snake_snake = fg;
    t.snake_fruit = ACCENT;

    t.tetris_block = fg;

    t.piano_key_black = BLACK;
    t.piano_key_white = WHITE;
    t.piano_key_sel = ACCENT;
}

/// Use the colors the way the original GentleOS/32 did, after gui_theme_set
pub fn gui_theme_set_classic() {
    let t = THEME.get();

    t.widget_sel_fg = WHITE;
    t.title_act_bg = ACCENT;
    t.title_sel_bg = RAISED;
    t.hover_bg = WHITE;
    t.press_bg = RAISED;
    t.accent_fg = BLACK;
    t.icon_fg = BLACK;

    t.card_back_bg_1 = SURFACE;
    t.card_back_bg_2 = RAISED;
    t.card_sel_bg = RAISED;
    t.mj_face_sel_bg = RAISED;
}
