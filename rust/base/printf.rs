// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/printf.rs - Basic implementation of snprintf (was lib/printf.c)
//
// Supports %c, %s, %d, %u, %x and %X, the flags 0 and -, a width, and the
// lengths h and l. Stable Rust cannot define a C function with "...", so
// the arguments are passed as an array of 4-byte values instead, which is
// what a va_list on the i386 points to. See va_args!() and snprintf!().

use super::c_strlen;

/// The arguments of a C variadic call
pub struct VaList(*const u32);

impl VaList {
    pub fn new(args: *const u32) -> VaList {
        VaList(args)
    }

    fn next(&mut self) -> u32 {
        unsafe {
            let v = *self.0;
            self.0 = self.0.add(1);
            v
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum State {
    Default,
    Flags,
    Width,
    Length,
    Conv,
}

#[derive(PartialEq, Clone, Copy)]
enum Len {
    None,
    H,
    L,
}

/// Where the output goes, a buffer that may be too short
struct Out {
    buf: *mut u8,
    nbyte: usize,
    i: usize,
    error: bool,
}

impl Out {
    fn emit(&mut self, ch: u8) {
        if self.error {
            return;
        }

        if self.i < self.nbyte {
            unsafe { *self.buf.add(self.i) = ch };
        }

        self.i += 1;
    }

    fn pad(&mut self, count: i32, ch: u8) {
        for _ in 0..count.max(0) {
            self.emit(ch);
        }
    }
}

struct Spec {
    zpad: bool,
    rpad: bool,
    width: i32,
    length: Len,
}

fn emit_str(o: &mut Out, s: &Spec, text: &[u8]) {
    let pad = s.width - text.len() as i32;

    if !s.rpad {
        o.pad(pad, b' ');
    }

    for &ch in text {
        o.emit(ch);
    }

    if s.rpad {
        o.pad(pad, b' ');
    }
}

fn emit_uint(o: &mut Out, s: &Spec, n: u32, neg: bool, base: u32, upper: bool) {
    let digits: &[u8; 16] = if upper { b"0123456789ABCDEF" } else { b"0123456789abcdef" };
    let mut n = if s.length == Len::H { n as u16 as u32 } else { n };
    let mut buf = [0u8; 32];
    let mut len = 0;

    // Save the digits, the lowest first
    loop {
        buf[len] = digits[(n % base) as usize];
        len += 1;
        n /= base;

        if n == 0 {
            break;
        }
    }

    let pad = s.width - len as i32 - neg as i32;

    // A zero padded negative number has '-' before the zeros
    if neg && s.zpad {
        o.emit(b'-');
    }

    if !s.rpad {
        o.pad(pad, if s.zpad { b'0' } else { b' ' });
    }

    if neg && !s.zpad {
        o.emit(b'-');
    }

    for &d in buf[..len].iter().rev() {
        o.emit(d);
    }

    if s.rpad {
        o.pad(pad, b' ');
    }
}

/// Format into buf, like vsnprintf. Returns how many characters there
/// would be given enough space, without the final 0, or -1 on error.
pub unsafe fn format(buf: *mut u8, nbyte: usize, fmt: *const u8, mut args: VaList) -> i32 {
    let mut o = Out { buf, nbyte, i: 0, error: false };
    let mut s = Spec { zpad: false, rpad: false, width: 0, length: Len::None };
    let mut state = State::Default;
    let mut f = fmt;

    while *f != 0 {
        let ch = *f;
        f = f.add(1);

        if state == State::Default {
            if ch == b'%' {
                state = State::Flags;
                s = Spec { zpad: false, rpad: false, width: 0, length: Len::None };
            } else {
                o.emit(ch);
            }

            continue;
        }

        if state == State::Flags {
            match ch {
                b'%' => {
                    o.emit(b'%');
                    state = State::Default;
                    continue;
                }
                b'0' => {
                    s.zpad = true;
                    continue;
                }
                b'-' => {
                    s.rpad = true;
                    continue;
                }
                _ => state = State::Width,
            }
        }

        if state == State::Width {
            if ch.is_ascii_digit() {
                s.width = s.width * 10 + (ch - b'0') as i32;
                continue;
            }

            state = State::Length;
        }

        if state == State::Length {
            if s.length == Len::None && ch == b'h' {
                s.length = Len::H;
                continue;
            }

            if s.length == Len::None && ch == b'l' {
                s.length = Len::L;
                continue;
            }

            state = State::Conv;
        }

        match ch {
            b'd' => {
                let v = args.next() as i32;
                emit_uint(&mut o, &s, v.unsigned_abs(), v < 0, 10, false);
            }
            b'u' => emit_uint(&mut o, &s, args.next(), false, 10, false),
            b'x' => emit_uint(&mut o, &s, args.next(), false, 16, false),
            b'X' => emit_uint(&mut o, &s, args.next(), false, 16, true),
            b'c' if s.length == Len::None => emit_str(&mut o, &s, &[args.next() as u8]),
            b's' if s.length == Len::None => {
                let p = args.next() as *const u8;
                emit_str(&mut o, &s, core::slice::from_raw_parts(p, c_strlen(p)));
            }
            _ => {
                // Invalid format
                o.error = true;
                continue;
            }
        }

        state = State::Default;
    }

    let error = o.error;
    o.error = false;
    o.emit(0);

    // When the text did not fit, make sure it still ends with a 0
    if o.i > nbyte && nbyte > 0 {
        *buf.add(nbyte - 1) = 0;
    }

    if error {
        -1
    } else {
        (o.i - 1) as i32
    }
}

/// A value for a printf-style format, as the 4 bytes it takes on the i386
/// stack. This lets Rust pass arguments to format() without the "..." of
/// C, see va_args!().
pub trait Arg {
    fn arg(self) -> u32;
}

macro_rules! impl_arg {
    ($($t:ty),*) => {
        $(impl Arg for $t {
            fn arg(self) -> u32 {
                self as u32
            }
        })*
    };
}

impl_arg!(u8, i8, u16, i16, u32, i32, usize, isize);

impl<T> Arg for *const T {
    fn arg(self) -> u32 {
        self as u32
    }
}

impl<T> Arg for *mut T {
    fn arg(self) -> u32 {
        self as u32
    }
}

/// The arguments of a printf-style format, as an array for VaList::new().
/// It has a 0 at the end, so that it's never empty.
#[macro_export]
macro_rules! va_args {
    ($($arg:expr),* $(,)?) => {
        [$($crate::base::printf::Arg::arg($arg),)* 0u32]
    };
}

/// snprintf for Rust: snprintf!(buf, size, fmt, args...)
#[macro_export]
macro_rules! snprintf {
    ($buf:expr, $nbyte:expr, $fmt:expr $(, $arg:expr)* $(,)?) => {
        $crate::base::printf::format($buf, $nbyte, $fmt, $crate::base::printf::VaList::new($crate::va_args!($($arg),*).as_ptr()))
    };
}

/// Like krn_print!(), with a format which is already a C string
#[macro_export]
macro_rules! debug_printf {
    ($fmt:expr $(, $arg:expr)* $(,)?) => {
        $crate::kernel::debug::krn_debug_vprintf($fmt, $crate::va_args!($($arg),*).as_ptr())
    };
}
