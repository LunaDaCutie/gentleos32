// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/keyboard.rs - Driver for PS/2 keyboard (was kernel/keyboard.c)

use super::cpu::outb;
use super::event::*;
use super::intr::IsrStack;
use super::mouse::krn_mouse_handle_rel_packet;
use crate::krn_print;
use crate::os::{system_info, AppState};

const KEY_ESC_MOD: u8 = 1 << 0;
const KEY_MOD_SHIFT: u8 = 1 << 1;
const KEY_MOD_CTRL: u8 = 1 << 2;
const KEY_MOD_ALT: u8 = 1 << 3;

const KEY_UP: u8 = 0x48;
const KEY_DOWN: u8 = 0x50;
const KEY_LEFT: u8 = 0x4b;
const KEY_RIGHT: u8 = 0x4d;
const KEY_SPACE: u8 = 0x39;
const KEY_R: u8 = 0x13;
const KEY_DEL: u8 = 0x53;
const KEY_LSHIFT: u8 = 0x2a;
const KEY_RSHIFT: u8 = 0x36;
const KEY_CTRL: u8 = 0x1d;
const KEY_ALT: u8 = 0x38;

struct Keyboard {
    lshift: bool,
    rshift: bool,
    ctrl: bool,
    alt: bool,
    last_scan_was_e0: bool,

    // The mouse moved with the arrow keys, while Ctrl and Shift are held
    vmouse_left: bool,
    vmouse_right: bool,
}

static KEYBOARD: AppState<Keyboard> = AppState::new(Keyboard {
    lshift: false,
    rshift: false,
    ctrl: false,
    alt: false,
    last_scan_was_e0: false,
    vmouse_left: false,
    vmouse_right: false,
});

/// Move the mouse with the keyboard. Returns true when the key was used.
fn handle_virtual_mouse(k: &mut Keyboard, code: u8, down: bool, active: bool) -> bool {
    const STEP: i32 = 10;
    let d = down as i32;

    if !active {
        if k.vmouse_left || k.vmouse_right {
            k.vmouse_left = false;
            k.vmouse_right = false;
            krn_mouse_handle_rel_packet(0, 0, 0, 0);
        }

        return false;
    }

    let (dx, dy) = match code {
        KEY_LEFT => (-STEP * d, 0),
        KEY_RIGHT => (STEP * d, 0),
        KEY_UP => (0, STEP * d),
        KEY_DOWN => (0, -STEP * d),
        KEY_SPACE => {
            k.vmouse_left = down;
            (0, 0)
        }
        KEY_R => {
            k.vmouse_right = down;
            (0, 0)
        }
        _ => return false,
    };

    krn_mouse_handle_rel_packet(dx, dy, k.vmouse_left as i32, k.vmouse_right as i32);

    // Always report released keys, they could be pressed before
    down
}

fn handle_scancode(scancode: u8) {
    let k = KEYBOARD.get();
    let down = scancode & 0x80 == 0;
    let escaped = k.last_scan_was_e0;

    if scancode == 0xe0 {
        k.last_scan_was_e0 = true;
        return;
    }

    if down {
        crate::base::rand::rand_add_entropy(super::timer::krn_timer_get_counter_0() as u32);
    }

    k.last_scan_was_e0 = false;

    let code = scancode & 0x7f;

    // Keyboards wrap arrows and similar keys in fake shifts, depending on
    // num lock
    if escaped && (code == KEY_LSHIFT || code == KEY_RSHIFT) {
        return;
    }

    let modifier = match code {
        KEY_LSHIFT => Some(&mut k.lshift),
        KEY_RSHIFT => Some(&mut k.rshift),
        KEY_CTRL => Some(&mut k.ctrl),
        KEY_ALT => Some(&mut k.alt),
        _ => None,
    };

    if let Some(held) = modifier {
        // Ignore repeated presses of modifiers
        if *held == down {
            return;
        }

        *held = down;
    }

    let shift = k.lshift || k.rshift;
    let mods = (KEY_ESC_MOD * escaped as u8)
        | (KEY_MOD_SHIFT * shift as u8)
        | (KEY_MOD_CTRL * k.ctrl as u8)
        | (KEY_MOD_ALT * k.alt as u8);

    if system_info().debug_keyboard != 0 {
        let state = if down { b"down\0".as_ptr() } else { b"up\0".as_ptr() };
        krn_print!("Key %s: code=%02X mods=%02X\n", state, code as u32, mods as u32);
    }

    if code == KEY_DEL && k.ctrl && k.alt && down {
        super::ps2::krn_ps2_reboot();
    }

    let active = k.ctrl && shift;

    if handle_virtual_mouse(k, code, down, active) {
        return;
    }

    krn_event_ipush(Event::key(if down { EVENT_KEY_DOWN } else { EVENT_KEY_UP }, code, mods));
}

/// For USB keyboards, which turn their keys into the same scancodes
pub fn krn_keyboard_handle_scancode(scancode: u8) {
    handle_scancode(scancode);
}

extern "C" fn handle_intr(_: *mut IsrStack) {
    let scan = (super::ps2::krn_ps2_read_data_with_timeout(0) >> 8) as u8;

    handle_scancode(scan);

    outb(0x20, 0x20);
}

#[no_mangle]
pub extern "C" fn krn_keyboard_init() {
    krn_print!("Initializing keyboard... ");

    super::intr::krn_intr_set_handler(0x21, Some(handle_intr));

    krn_print!("ok\n");
}
