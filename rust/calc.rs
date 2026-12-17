// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: calc.rs - The logic of the Calculator app (apps/calc.c draws it)
//
// Whole numbers only, from -2147483648 to 2147483647. Anything that would
// go outside that, or a division by zero, shows ERR until C is pressed.

struct Calc {
    current: i32,
    stored: i32,
    last_operand: i32,
    op: u8,
    last_op: u8,
    new_number: bool,
    error: bool,
}

const RESET: Calc = Calc {
    current: 0,
    stored: 0,
    last_operand: 0,
    op: 0,
    last_op: 0,
    new_number: true,
    error: false,
};

// There is only ever one Calculator window
static mut CALC: Calc = RESET;

impl Calc {
    fn exec(&mut self) {
        let a = self.stored;
        let b = self.current;

        let result = match self.op {
            b'+' => a.checked_add(b),
            b'-' => a.checked_sub(b),
            b'*' => a.checked_mul(b),
            b'/' => a.checked_div(b),
            _ => Some(b),
        };

        match result {
            Some(value) => self.current = value,
            None => self.error = true,
        }

        self.op = 0;
        self.new_number = true;
    }

    fn press(&mut self, key: u8) {
        if self.error && key != b'C' {
            return;
        }

        match key {
            b'0'..=b'9' => {
                let digit = (key - b'0') as i32;

                if self.new_number {
                    self.current = digit;
                    self.new_number = false;
                } else if let Some(value) =
                    self.current.checked_mul(10).and_then(|v| v.checked_add(digit))
                {
                    self.current = value;
                }
            }
            b'C' => *self = RESET,
            b'=' => {
                if self.op != 0 {
                    self.last_op = self.op;
                    self.last_operand = self.current;
                    self.exec();
                } else if self.last_op != 0 {
                    // Pressing = again repeats the last operation
                    self.stored = self.current;
                    self.current = self.last_operand;
                    self.op = self.last_op;
                    self.exec();
                }
            }
            b'+' | b'-' | b'*' | b'/' => {
                if self.op != 0 && !self.new_number {
                    self.exec();
                }

                self.stored = self.current;
                self.op = key;
                self.last_op = 0;
                self.new_number = true;
            }
            _ => {}
        }
    }

    // Write the display text as a C string, return its length
    fn display(&self, buf: &mut [u8]) -> usize {
        let mut digits = [0u8; 12];
        let mut n = 0;

        if self.error {
            digits[..3].copy_from_slice(b"ERR");
            n = 3;
        } else {
            // Work with the negative value, which also fits -2147483648
            let negative = self.current < 0;
            let mut v = if negative { self.current } else { -self.current };

            loop {
                digits[n] = b'0' + (-(v % 10)) as u8;
                n += 1;
                v /= 10;

                if v == 0 {
                    break;
                }
            }

            if negative {
                digits[n] = b'-';
                n += 1;
            }

            digits[..n].reverse();
        }

        let len = n.min(buf.len().saturating_sub(1));
        buf[..len].copy_from_slice(&digits[..len]);

        if len < buf.len() {
            buf[len] = 0;
        }

        len
    }
}

fn calc() -> &'static mut Calc {
    unsafe { &mut *core::ptr::addr_of_mut!(CALC) }
}

/// Start again from 0, when the window opens
#[no_mangle]
pub extern "C" fn rust_calc_reset() {
    *calc() = RESET;
}

/// A button was pressed: '0' to '9', '+', '-', '*', '/', '=' or 'C'
#[no_mangle]
pub extern "C" fn rust_calc_press(key: u8) {
    calc().press(key);
}

/// Write the text to show into buf, as a C string, and return its length
#[no_mangle]
pub extern "C" fn rust_calc_display(buf: *mut u8, size: usize) -> usize {
    if buf.is_null() || size == 0 {
        return 0;
    }

    let buf = unsafe { core::slice::from_raw_parts_mut(buf, size) };
    calc().display(buf)
}
