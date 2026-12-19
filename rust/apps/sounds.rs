// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/sounds.rs - Sound playing app, a piano (was apps/sounds.c)

use crate::base::key::{code::*, KEY_MOD_ALT, KEY_MOD_CTRL, KEY_MOD_ESC};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::kernel::speaker::{krn_speaker_play_freq, krn_speaker_stop};
use crate::os::AppState;

const KEY_W_WIDTH: i32 = 30;
const KEY_W_HEIGHT: i32 = 130;
const KEY_W_COUNT: usize = 15;

const KEY_B_WIDTH: i32 = 17;
const KEY_B_HEIGHT: i32 = 80;
const KEY_B_COUNT: usize = 10;

const KEYBOARD_Y: i32 = TITLE_BAR_HEIGHT - 1;

const WIDTH: i32 = KEY_W_COUNT as i32 * KEY_W_WIDTH - (KEY_W_COUNT as i32 - 1);
const HEIGHT: i32 = KEYBOARD_Y + KEY_W_HEIGHT;

const TAG_KEY_W: i32 = 1;
const TAG_KEY_B: i32 = 2;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { KEY_W_COUNT + KEY_B_COUNT + 2 }>,
    keys_w: [Widget; KEY_W_COUNT],
    keys_b: [Widget; KEY_B_COUNT],
    kbd_pressed_key: *mut Widget,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_sounds: Bitmap;
}

#[no_mangle]
pub static app_sounds: AppState<App> = app(c"Sounds", &raw const icon_sounds, init_app);

/// The speaker knows which app plays by this pointer
fn owner() -> *mut u8 {
    &app_sounds as *const _ as *mut u8
}

fn pressed_key(a: &State) -> *mut Widget {
    if a.win.window.pressed_widget.is_null() {
        a.kbd_pressed_key
    } else {
        a.win.window.pressed_widget
    }
}

unsafe extern "C" fn draw_key_w(widget: *mut Widget) {
    let a = STATE.get();
    let t = theme();
    let w = &*widget;
    let base = gui_rect_shrink(w.rect, 1);
    let color = if widget == pressed_key(a) { t.piano_key_sel } else { t.piano_key_white };
    let octave = w.tag2 / 7;
    let ofs = w.tag2 % 7;

    // The top part is narrower where black keys are next to it
    let mut top = base;

    if matches!(ofs, 1 | 2 | 4 | 5 | 6) {
        top.x += KEY_B_WIDTH / 2;
        top.width -= KEY_B_WIDTH / 2;
    }

    if (ofs == 0 && octave < 2) || matches!(ofs, 1 | 3 | 4 | 5) {
        top.width -= KEY_B_WIDTH / 2;
    }

    gui_surface_draw_rect((*w.window).surface, top, color);

    let mut bottom = base;
    bottom.y += KEY_B_HEIGHT;
    bottom.height -= KEY_B_HEIGHT;
    gui_surface_draw_rect((*w.window).surface, bottom, color);

    gui_wm_render_window_region(w.window, w.rect);
}

unsafe extern "C" fn draw_key_b(widget: *mut Widget) {
    let a = STATE.get();
    let t = theme();
    let w = &*widget;
    let color = if widget == pressed_key(a) { t.piano_key_sel } else { t.piano_key_black };

    gui_surface_draw_rect((*w.window).surface, w.rect, color);
    gui_wm_render_window_region(w.window, w.rect);
}

fn key_frequency(w: &Widget) -> u32 {
    const FREQS_W: [u32; 7] = [131, 147, 165, 175, 196, 220, 247];
    const FREQS_B: [u32; 5] = [139, 156, 185, 208, 233];

    let n = w.tag2 as usize;

    if w.tag1 == TAG_KEY_W {
        FREQS_W[n % 7] << (n / 7)
    } else {
        FREQS_B[n % 5] << (n / 5)
    }
}

fn key_for_key_code(a: &mut State, code: u8) -> *mut Widget {
    let white = |i: usize, a: &mut State| &mut a.keys_w[i] as *mut Widget;
    let black = |i: usize, a: &mut State| &mut a.keys_b[i] as *mut Widget;

    match code {
        Z => white(0, a),
        X => white(1, a),
        C => white(2, a),
        V => white(3, a),
        B => white(4, a),
        N => white(5, a),
        M => white(6, a),
        COMMA | W => white(7, a),
        E => white(8, a),
        R => white(9, a),
        T => white(10, a),
        Y => white(11, a),
        U => white(12, a),
        I => white(13, a),
        O => white(14, a),
        S => black(0, a),
        D => black(1, a),
        G => black(2, a),
        H => black(3, a),
        J => black(4, a),
        N3 => black(5, a),
        N4 => black(6, a),
        N6 => black(7, a),
        N7 => black(8, a),
        N8 => black(9, a),
        _ => core::ptr::null_mut(),
    }
}

fn release_kbd_pressed_key(a: &mut State) {
    let widget = a.kbd_pressed_key;

    if widget.is_null() {
        return;
    }

    a.kbd_pressed_key = core::ptr::null_mut();

    krn_speaker_stop(owner());
    unsafe { gui_widget_draw(widget) };
}

unsafe extern "C" fn on_key_pointer_down(widget: *mut Widget, event: Event, pos: Point) {
    release_kbd_pressed_key(STATE.get());
    krn_speaker_play_freq(key_frequency(&*widget), owner());
    gui_button_on_pointer_down(widget, event, pos);
}

unsafe extern "C" fn on_key_pointer_up(widget: *mut Widget, event: Event, pos: Point) {
    krn_speaker_stop(owner());
    gui_button_on_pointer_up(widget, event, pos);
}

unsafe extern "C" fn on_key_pointer_out(widget: *mut Widget, event: Event, pos: Point) {
    krn_speaker_stop(owner());
    gui_button_on_pointer_out(widget, event, pos);
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    // Never interrupt a key held with the mouse
    if !a.win.window.pressed_widget.is_null() {
        return;
    }

    if event.key_mods() & (KEY_MOD_CTRL | KEY_MOD_ALT | KEY_MOD_ESC) != 0 {
        return;
    }

    let widget = key_for_key_code(a, event.key_code());

    if widget.is_null() || widget == a.kbd_pressed_key {
        return;
    }

    release_kbd_pressed_key(a);
    a.kbd_pressed_key = widget;

    krn_speaker_play_freq(key_frequency(&*widget), owner());
    gui_widget_draw(widget);
}

unsafe extern "C" fn on_key_up(_: *mut Window, event: Event) {
    let a = STATE.get();

    if key_for_key_code(a, event.key_code()) == a.kbd_pressed_key {
        release_kbd_pressed_key(a);
    }
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        gui_status_set(c"Z-,: Wh/Lo  S-J: Bl/Lo  W-O: Wh/Hi  3-8: Bl/Hi".as_ptr());
    } else {
        release_kbd_pressed_key(STATE.get());
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    STATE.get().win.draw_frame(theme().border);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_sounds);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Sounds app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Sounds");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_key_up = Some(on_key_up);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_close = Some(close_window);

    // Black keys first, so they are found first under the pointer
    for i in 0..KEY_B_COUNT {
        let ofs = i as i32 % 5;
        let white = (i as i32 / 5) * 7 + ofs + 1 + (ofs > 1) as i32;
        let k = &mut a.keys_b[i];

        k.rect = Rect::new(white * KEY_W_WIDTH - white - KEY_B_WIDTH / 2, TITLE_BAR_HEIGHT, KEY_B_WIDTH, KEY_B_HEIGHT);
        k.draw = Some(draw_key_b);
        k.tag1 = TAG_KEY_B;
        k.tag2 = i as i32;
        k.press_on_move_in = 1;
        k.on_pointer_down = Some(on_key_pointer_down);
        k.on_pointer_up = Some(on_key_pointer_up);
        k.on_pointer_out = Some(on_key_pointer_out);
        a.win.add(k);
    }

    for i in 0..KEY_W_COUNT {
        let k = &mut a.keys_w[i];

        k.rect = Rect::new(i as i32 * KEY_W_WIDTH - i as i32, KEYBOARD_Y, KEY_W_WIDTH, KEY_W_HEIGHT);
        k.draw = Some(draw_key_w);
        k.tag1 = TAG_KEY_W;
        k.tag2 = i as i32;
        k.press_on_move_in = 1;
        k.on_pointer_down = Some(on_key_pointer_down);
        k.on_pointer_up = Some(on_key_pointer_up);
        k.on_pointer_out = Some(on_key_pointer_out);
        a.win.add(k);
    }

    app_sounds.get().main_window = a.win.win();

    E_OK
}
