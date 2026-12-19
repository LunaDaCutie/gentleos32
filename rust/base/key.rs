// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/key.rs - Helper functions for keyboard keys (was lib/key.c)

/// The key codes, as in include/lib.h. RCTRL and RALT are sent after
/// 0xe0 (escaped), so they have the 0xe000 bit, in a u16.
#[allow(dead_code)]
pub mod code {
    pub const UP: u8 = 0x48;
    pub const DOWN: u8 = 0x50;
    pub const LEFT: u8 = 0x4b;
    pub const RIGHT: u8 = 0x4d;
    pub const ENTER: u8 = 0x1c;
    pub const SPACE: u8 = 0x39;
    pub const ESC: u8 = 0x01;
    pub const TAB: u8 = 0x0f;
    pub const BKSP: u8 = 0x0e;
    pub const CAPS: u8 = 0x3a;
    pub const INS: u8 = 0x52;
    pub const HOME: u8 = 0x47;
    pub const END: u8 = 0x4f;
    pub const PGUP: u8 = 0x49;
    pub const PGDN: u8 = 0x51;
    pub const DEL: u8 = 0x53;
    pub const LSHIFT: u8 = 0x2a;
    pub const RSHIFT: u8 = 0x36;
    pub const CTRL: u8 = 0x1d;
    pub const ALT: u8 = 0x38;
    pub const RCTRL: u16 = 0xe01d;
    pub const RALT: u16 = 0xe038;
    pub const F1: u8 = 0x3b;
    pub const F2: u8 = 0x3c;
    pub const F3: u8 = 0x3d;
    pub const F4: u8 = 0x3e;
    pub const F5: u8 = 0x3f;
    pub const F6: u8 = 0x40;
    pub const F7: u8 = 0x41;
    pub const F8: u8 = 0x42;
    pub const F9: u8 = 0x43;
    pub const F10: u8 = 0x44;
    pub const F11: u8 = 0x57;
    pub const F12: u8 = 0x58;
    pub const N1: u8 = 0x02;
    pub const N2: u8 = 0x03;
    pub const N3: u8 = 0x04;
    pub const N4: u8 = 0x05;
    pub const N5: u8 = 0x06;
    pub const N6: u8 = 0x07;
    pub const N7: u8 = 0x08;
    pub const N8: u8 = 0x09;
    pub const N9: u8 = 0x0a;
    pub const N0: u8 = 0x0b;
    pub const A: u8 = 0x1e;
    pub const B: u8 = 0x30;
    pub const C: u8 = 0x2e;
    pub const D: u8 = 0x20;
    pub const E: u8 = 0x12;
    pub const F: u8 = 0x21;
    pub const G: u8 = 0x22;
    pub const H: u8 = 0x23;
    pub const I: u8 = 0x17;
    pub const J: u8 = 0x24;
    pub const K: u8 = 0x25;
    pub const L: u8 = 0x26;
    pub const M: u8 = 0x32;
    pub const N: u8 = 0x31;
    pub const O: u8 = 0x18;
    pub const P: u8 = 0x19;
    pub const Q: u8 = 0x10;
    pub const R: u8 = 0x13;
    pub const S: u8 = 0x1f;
    pub const T: u8 = 0x14;
    pub const U: u8 = 0x16;
    pub const V: u8 = 0x2f;
    pub const W: u8 = 0x11;
    pub const X: u8 = 0x2d;
    pub const Y: u8 = 0x15;
    pub const Z: u8 = 0x2c;
    pub const BKTICK: u8 = 0x29;
    pub const MINUS: u8 = 0x0c;
    pub const EQUAL: u8 = 0x0d;
    pub const LBRCKT: u8 = 0x1a;
    pub const RBRCKT: u8 = 0x1b;
    pub const BKSLASH: u8 = 0x2b;
    pub const SEMICOL: u8 = 0x27;
    pub const QUOTE: u8 = 0x28;
    pub const COMMA: u8 = 0x33;
    pub const PERIOD: u8 = 0x34;
    pub const SLASH: u8 = 0x35;
}

pub const KEY_MOD_ESC: u8 = 1 << 0;
pub const KEY_MOD_SHIFT: u8 = 1 << 1;
pub const KEY_MOD_CTRL: u8 = 1 << 2;
pub const KEY_MOD_ALT: u8 = 1 << 3;

use code::{N0 as KEY_0, N1 as KEY_1, N9 as KEY_9};

static MAP_DEFAULT: &[u8; 90] = b"\0\x1b1234567890-=\x08\
\tqwertyuiop[]\n\
\0asdfghjkl;'`\0\\\
zxcvbnm,./\0\
*\0 \0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\
-\0\0\0+\0\0\0\0\0\0\0\0\0\0\0";

static MAP_SHIFTED: &[u8; 90] = b"\0\x1b!@#$%^&*()_+\x08\
\tQWERTYUIOP{}\n\
\0ASDFGHJKL:\"~\0|\
ZXCVBNM<>?\0\
*\0 \0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\
-\0\0\0+\0\0\0\0\0\0\0\0\0\0\0";

#[no_mangle]
pub extern "C" fn key_char_for_code(code: u8, mods: u8) -> u8 {
    let map = if mods & KEY_MOD_SHIFT != 0 { MAP_SHIFTED } else { MAP_DEFAULT };

    map.get(code as usize).copied().unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn key_number_for_code(code: u8) -> i32 {
    match code {
        KEY_0 => 0,
        KEY_1..=KEY_9 => (code - KEY_1 + 1) as i32,
        _ => -1,
    }
}
