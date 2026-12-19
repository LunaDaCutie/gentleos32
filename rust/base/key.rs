// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/key.rs - Helper functions for keyboard keys (was lib/key.c)

const KEY_MOD_SHIFT: u8 = 1 << 1;
const KEY_1: u8 = 0x02;
const KEY_9: u8 = 0x0a;
const KEY_0: u8 = 0x0b;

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
