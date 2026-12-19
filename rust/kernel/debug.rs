// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/debug.rs - Debug routines (was kernel/debug.c)
//
// The debug log goes to the serial port (or QEMU's debug port) and into a
// buffer of text that the Log app shows. Write to it with krn_print!().

use crate::base::printf::{format, VaList};
use crate::krn_print;
use crate::os::AppState;

pub const ROWS: usize = 34;
pub const COLS: usize = 60;

const UART_MODE_DEBUG: i32 = 2;

/// Set by the GUI, to show failed assertions in the status bar. It takes
/// a printf-style format and its arguments, see va_args!().
#[allow(non_upper_case_globals)]
pub static krn_debug_status_cb: AppState<Option<unsafe fn(*const u8, *const u32)>> = AppState::new(None);

#[no_mangle]
pub static krn_debug_buffer: AppState<[[u8; COLS]; ROWS]> = AppState::new([[0; COLS]; ROWS]);

/// Changes whenever the buffer does
#[no_mangle]
pub static krn_debug_buffer_gen: AppState<u32> = AppState::new(0);

static CURSOR: AppState<(usize, usize)> = AppState::new((0, 0));

fn buffer_newline() {
    let (row, col) = CURSOR.get();
    let buf = krn_debug_buffer.get();

    *col = 0;
    *row += 1;

    if *row == ROWS {
        buf.copy_within(1.., 0);
        buf[ROWS - 1] = [b' '; COLS];
        *row = ROWS - 1;
    }
}

fn buffer_putc(c: u8) {
    let c = if c == b'\t' { b' ' } else { c };

    match c {
        b'\n' => buffer_newline(),
        b'\r' => CURSOR.get().1 = 0,
        0x20.. => {
            let (row, col) = *CURSOR.get();
            krn_debug_buffer.get()[row][col] = c;
            CURSOR.get().1 += 1;

            if col + 1 == COLS {
                buffer_newline();
            }
        }
        _ => {}
    }
}

#[no_mangle]
pub extern "C" fn krn_debug_putc(c: u8) {
    buffer_putc(c);

    let generation = krn_debug_buffer_gen.get();
    *generation = generation.wrapping_add(1);

    if crate::os::system_info().uart_mode == UART_MODE_DEBUG {
        super::uart::krn_uart_write_data(c);
    } else {
        super::cpu::outb(c, 0xe9); // QEMU debug port
    }
}

/// Write a printf-style format to the log, see krn_print!()
pub unsafe fn krn_debug_vprintf(fmt: *const u8, args: *const u32) {
    static BUF: AppState<[u8; 128]> = AppState::new([0; 128]);
    let buf = BUF.get();

    // The count includes characters which didn't fit in the buffer
    let count = format(buf.as_mut_ptr(), buf.len(), fmt, VaList::new(args));
    let count = count.clamp(0, buf.len() as i32 - 1) as usize;

    for &c in &buf[..count] {
        krn_debug_putc(c);
    }
}

#[no_mangle]
pub unsafe extern "C" fn krn_debug_assert(expr: i32, file: *const u8, line: u32) {
    if expr != 0 {
        return;
    }

    krn_print!("Fatal: Assertion failed (%s:%u)\n", file, line);

    if let Some(cb) = *krn_debug_status_cb.get() {
        cb(b"Assert failed (%s:%u)\0".as_ptr(), crate::va_args!(file, line).as_ptr());
    }

    crate::base::sleep::halt();
}

/// Stop the OS when the Rust code panics, with the file and line
pub fn panic(info: &core::panic::PanicInfo) -> ! {
    static FILE: AppState<[u8; 64]> = AppState::new([0; 64]);
    let file = FILE.get();
    let mut line = 0;

    if let Some(location) = info.location() {
        let name = location.file().as_bytes();
        let len = name.len().min(file.len() - 1);

        file[..len].copy_from_slice(&name[..len]);
        file[len] = 0;
        line = location.line();
    }

    unsafe { krn_debug_assert(0, file.as_ptr(), line) };

    crate::base::sleep::halt()
}

#[no_mangle]
pub extern "C" fn krn_debug_beep(hz: u32, msecs: u32, count: u32) {
    static OWNER: u8 = 0;
    let owner = &OWNER as *const u8 as *mut u8;

    for _ in 0..count {
        super::speaker::krn_speaker_play_freq(hz, owner);
        crate::base::sleep::sleep(msecs);
        super::speaker::krn_speaker_stop(owner);
        crate::base::sleep::sleep(msecs);
    }
}
