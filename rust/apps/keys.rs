// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/keys.rs - Keyboard map (was apps/keys.c)

use crate::base::key::{code::*, key_char_for_code, KEY_MOD_ESC};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;
use core::ffi::CStr;

const CELL_W: i32 = 28;
const CELL_H: i32 = 28;

const KEYS_Y: i32 = TITLE_BAR_HEIGHT - 1;
const WIDTH: i32 = 525;
const HEIGHT: i32 = KEYS_Y + 169;

/// The keys row by row, with their width. A key with a position starts a
/// new row or group, the others follow the key before them.
const KEYS: [(u16, i32, &CStr); 81] = [
    (ESC as u16, CELL_W + 3, c"Esc"),
    (F1 as u16, CELL_W + 5, c"F1"),
    (F2 as u16, CELL_W + 5, c"F2"),
    (F3 as u16, CELL_W + 5, c"F3"),
    (F4 as u16, CELL_W + 5, c"F4"),
    (F5 as u16, CELL_W + 5, c"F5"),
    (F6 as u16, CELL_W + 5, c"F6"),
    (F7 as u16, CELL_W + 5, c"F7"),
    (F8 as u16, CELL_W + 5, c"F8"),
    (F9 as u16, CELL_W + 5, c"F9"),
    (F10 as u16, CELL_W + 5, c"F10"),
    (F11 as u16, CELL_W + 5, c"F11"),
    (F12 as u16, CELL_W + 5, c"F12"),
    (BKTICK as u16, CELL_W, c"`"),
    (N1 as u16, CELL_W, c"1"),
    (N2 as u16, CELL_W, c"2"),
    (N3 as u16, CELL_W, c"3"),
    (N4 as u16, CELL_W, c"4"),
    (N5 as u16, CELL_W, c"5"),
    (N6 as u16, CELL_W, c"6"),
    (N7 as u16, CELL_W, c"7"),
    (N8 as u16, CELL_W, c"8"),
    (N9 as u16, CELL_W, c"9"),
    (N0 as u16, CELL_W, c"0"),
    (MINUS as u16, CELL_W, c"-"),
    (EQUAL as u16, CELL_W, c"="),
    (BKSP as u16, 63, c"Bksp"),
    (TAB as u16, 43, c"Tab"),
    (Q as u16, CELL_W, c"Q"),
    (W as u16, CELL_W, c"W"),
    (E as u16, CELL_W, c"E"),
    (R as u16, CELL_W, c"R"),
    (T as u16, CELL_W, c"T"),
    (Y as u16, CELL_W, c"Y"),
    (U as u16, CELL_W, c"U"),
    (I as u16, CELL_W, c"I"),
    (O as u16, CELL_W, c"O"),
    (P as u16, CELL_W, c"P"),
    (LBRCKT as u16, CELL_W, c"["),
    (RBRCKT as u16, CELL_W, c"]"),
    (BKSLASH as u16, 48, c"\\"),
    (CAPS as u16, 50, c"Caps"),
    (A as u16, CELL_W, c"A"),
    (S as u16, CELL_W, c"S"),
    (D as u16, CELL_W, c"D"),
    (F as u16, CELL_W, c"F"),
    (G as u16, CELL_W, c"G"),
    (H as u16, CELL_W, c"H"),
    (J as u16, CELL_W, c"J"),
    (K as u16, CELL_W, c"K"),
    (L as u16, CELL_W, c"L"),
    (SEMICOL as u16, CELL_W, c";"),
    (QUOTE as u16, CELL_W, c"'"),
    (ENTER as u16, 69, c"Enter"),
    (LSHIFT as u16, 65, c"Shift"),
    (Z as u16, CELL_W, c"Z"),
    (X as u16, CELL_W, c"X"),
    (C as u16, CELL_W, c"C"),
    (V as u16, CELL_W, c"V"),
    (B as u16, CELL_W, c"B"),
    (N as u16, CELL_W, c"N"),
    (M as u16, CELL_W, c"M"),
    (COMMA as u16, CELL_W, c","),
    (PERIOD as u16, CELL_W, c"."),
    (SLASH as u16, CELL_W, c"/"),
    (RSHIFT as u16, 82, c"Shift"),
    (CTRL as u16, 47, c"Ctrl"),
    (ALT as u16, 49, c"Alt"),
    (SPACE as u16, 235, c"Space"),
    (RALT, 49, c"Alt"),
    (RCTRL, 47, c"Ctrl"),
    (INS as u16, CELL_W, c"Ins"),
    (HOME as u16, CELL_W, c"Hom"),
    (PGUP as u16, CELL_W, c"PgU"),
    (DEL as u16, CELL_W, c"Del"),
    (END as u16, CELL_W, c"End"),
    (PGDN as u16, CELL_W, c"PgD"),
    (UP as u16, CELL_W, c"\x18"),
    (LEFT as u16, CELL_W, c"\x1b"),
    (DOWN as u16, CELL_W, c"\x19"),
    (RIGHT as u16, CELL_W, c"\x1a"),
];

/// Where the rows and groups of keys start: index, x, y
const STARTS: [(usize, i32, i32); 9] = [
    (13, 0, CELL_H),
    (27, 0, CELL_H * 2),
    (41, 0, CELL_H * 3),
    (54, 0, CELL_H * 4),
    (66, 0, CELL_H * 5),
    (71, 440, CELL_H),
    (74, 440, CELL_H * 2),
    (77, 440 + CELL_W, CELL_H * 4),
    (78, 440, CELL_H * 5),
];

const COUNT: usize = KEYS.len();

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    pos: [Point; COUNT],
    pressed: [bool; COUNT],
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_keys: Bitmap;
}

#[no_mangle]
pub static app_keys: AppState<App> = app(c"Keys", &raw const icon_keys, init_app);

fn place_keys(a: &mut State) {
    for i in 1..COUNT {
        a.pos[i] = match STARTS.iter().find(|s| s.0 == i) {
            Some(&(_, x, y)) => Point { x, y },
            None => Point { x: a.pos[i - 1].x + KEYS[i - 1].1, y: a.pos[i - 1].y },
        };
    }
}

fn draw_key(a: &mut State, i: usize, pressed: bool) {
    let t = theme();
    let (fg, bg) = if pressed { (t.widget_sel_fg, t.widget_sel_bg) } else { (t.widget_fg, t.widget_bg) };
    let rect = Rect::new(a.pos[i].x, KEYS_Y + a.pos[i].y, KEYS[i].1 + 1, CELL_H + 1);

    a.win.rect(rect, bg);
    a.win.border(rect, t.border);
    a.win.text_cc(rect, font_8x8(), KEYS[i].2, fg, bg);
    a.win.render(rect);
}

fn update_key(a: &mut State, code: u8, escaped: bool, pressed: bool) {
    let find = |c: u16| KEYS.iter().position(|k| k.0 == c);
    let found = if escaped { find(code as u16 | 0xe000) } else { None }.or_else(|| find(code as u16));

    if let Some(i) = found {
        if a.pressed[i] != pressed {
            draw_key(a, i, pressed);
            a.pressed[i] = pressed;
        }
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);

    for i in 0..COUNT {
        draw_key(a, i, a.pressed[i]);
    }
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let (code, mods) = (event.key_code(), event.key_mods());
    let ch = key_char_for_code(code, mods);

    update_key(STATE.get(), code, mods & KEY_MOD_ESC != 0, true);

    gui_status_set(
        c"Last key:%02X  Mods:%02X  Char:%02X (%c)".as_ptr(),
        code as u32,
        mods as u32,
        ch as u32,
        if ch != 0 { ch as u32 } else { b' ' as u32 },
    );
}

unsafe extern "C" fn on_key_up(_: *mut Window, event: Event) {
    update_key(STATE.get(), event.key_code(), event.key_mods() & KEY_MOD_ESC != 0, false);
}

/// Key releases only go to the active window, so let go of all keys
unsafe extern "C" fn on_active_change(window: *mut Window) {
    let a = STATE.get();

    if (*window).active == 0 {
        for i in 0..COUNT {
            if a.pressed[i] {
                a.pressed[i] = false;
                draw_key(a, i, false);
            }
        }
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_keys);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Keys app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    place_keys(a);

    a.win.init(WIDTH, HEIGHT, c"Keys");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_key_up = Some(on_key_up);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_close = Some(close_window);

    app_keys.get().main_window = a.win.win();

    E_OK
}
