// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/rtc.rs - Driver for Real Time Clock (was kernel/rtc.c)

use super::cpu::{inb, outb};
use crate::base::time::{time_clear, time_init, time_set, Time};
use crate::krn_print;

const PORT_ADDR: u16 = 0x70;
const PORT_DATA: u16 = 0x71;
const MAX_GET_ATTEMPTS: usize = 100;
const MAX_UIP_ATTEMPTS: usize = 100;

fn from_bcd(bcd: u16) -> u16 {
    ((bcd >> 8) & 0x0F) * 100 + ((bcd >> 4) & 0x0F) * 10 + (bcd & 0x0F)
}

fn to_bcd(val: u8) -> u8 {
    ((val / 10) << 4) | (val % 10)
}

fn valid_bcd(val: u8, max: u8) -> bool {
    (val & 0x0F) <= 9 && (val >> 4) <= 9 && val <= max
}

fn get_reg(reg: u8) -> u8 {
    outb(reg, PORT_ADDR);
    inb(PORT_DATA)
}

fn set_reg(reg: u8, val: u8) {
    outb(reg, PORT_ADDR);
    outb(val, PORT_DATA);
}

fn wait_while_updating() {
    for _ in 0..MAX_UIP_ATTEMPTS {
        if get_reg(0x0a) & 0x80 == 0 {
            break;
        }
    }
}

fn read_raw_time() -> Time {
    Time {
        second: get_reg(0x00),
        minute: get_reg(0x02),
        hour: get_reg(0x04),
        day: get_reg(0x07),
        month: get_reg(0x08),
        year: get_reg(0x09) as u16,
    }
}

/// Read the time, return 0 and a cleared time if the RTC is not usable
#[no_mangle]
pub unsafe extern "C" fn krn_rtc_get_time(t: *mut Time) -> i32 {
    // Status register A is all ones when there is no RTC
    if get_reg(0x0a) == 0xFF {
        time_clear(t);
        return 0;
    }

    // Read until two reads in a row agree, so that a read during an update
    // of the RTC doesn't give a mix of the old and new time
    let mut t2 = Time { second: 0, minute: 0, hour: 0, day: 0, month: 0, year: 0 };
    let mut same = false;

    for _ in 0..MAX_GET_ATTEMPTS {
        wait_while_updating();
        let t1 = read_raw_time();

        wait_while_updating();
        t2 = read_raw_time();

        if t1 == t2 {
            same = true;
            break;
        }
    }

    if !same {
        krn_print!("RTC: Failed to read current time\n");
        time_clear(t);
        return 0;
    }

    let reg_b = get_reg(0x0b);
    let is_bcd = reg_b & 0x04 == 0;
    let is_12h = reg_b & 0x02 == 0;
    let is_pm = t2.hour & 0x80 != 0;

    t2.hour &= 0x7F;

    if is_bcd
        && (!valid_bcd(t2.second, 0x59)
            || !valid_bcd(t2.minute, 0x59)
            || !valid_bcd(t2.hour, 0x23)
            || !valid_bcd(t2.day, 0x31)
            || t2.day < 0x01
            || !valid_bcd(t2.month, 0x12)
            || t2.month < 0x01)
    {
        time_clear(t);
        return 0;
    }

    if is_bcd {
        t2.second = from_bcd(t2.second as u16) as u8;
        t2.minute = from_bcd(t2.minute as u16) as u8;
        t2.hour = from_bcd(t2.hour as u16) as u8;
        t2.day = from_bcd(t2.day as u16) as u8;
        t2.month = from_bcd(t2.month as u16) as u8;
        t2.year = from_bcd(t2.year);
    }

    // 12h format to 24h, 12 AM is 0 and 12 PM is 12
    if is_12h {
        t2.hour = t2.hour % 12 + if is_pm { 12 } else { 0 };
    }

    t2.year += if t2.year < 70 { 2000 } else { 1900 };

    // Just in case, make sure the values are sane
    t2.year = t2.year.clamp(1800, 2200);
    t2.month = t2.month.clamp(1, 12);
    t2.day = t2.day.clamp(1, 31);
    t2.hour = t2.hour.min(23);
    t2.minute = t2.minute.min(59);
    t2.second = t2.second.min(59);

    *t = t2;
    1
}

#[no_mangle]
pub unsafe extern "C" fn krn_rtc_set_time(t: *const Time) {
    // Only when status register A is valid
    if get_reg(0x0a) == 0xFF {
        return;
    }

    // BCD (clear DM) and 24h (set bit 1), keep the other bits
    let reg_b = (get_reg(0x0b) | 0x02) & !0x04;
    let t = &*t;

    // Stop updates while writing
    set_reg(0x0b, reg_b | 0x80);

    set_reg(0x00, to_bcd(t.second));
    set_reg(0x02, to_bcd(t.minute));
    set_reg(0x04, to_bcd(t.hour));
    set_reg(0x07, to_bcd(t.day));
    set_reg(0x08, to_bcd(t.month));
    set_reg(0x09, to_bcd((t.year % 100) as u8));

    set_reg(0x0b, reg_b);
}

#[no_mangle]
pub extern "C" fn krn_rtc_init() {
    let mut t = Time { second: 0, minute: 0, hour: 0, day: 0, month: 0, year: 0 };

    krn_print!("Initializing RTC... ");

    unsafe {
        let avail = krn_rtc_get_time(&mut t) != 0;

        if avail && t.year > 2000 {
            time_set(&mut t, 0);
            krn_print!("available and set\n");
            return;
        }

        time_init(&mut t, 2026, 8, 1, 12, 0, 0);
        time_set(&mut t, 1);

        if avail {
            krn_print!("available but unset");
        } else {
            krn_print!("unavailable");
        }

        krn_print!(", using default time\n");
    }
}
