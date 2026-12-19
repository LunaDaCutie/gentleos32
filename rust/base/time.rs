// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/time.rs - Date / time library (was lib/time.c)

use super::CStr;
use crate::cstr;
use crate::os::{self, AppState};

/// time_st in C
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Time {
    pub second: u8,
    pub minute: u8,
    pub hour: u8,
    pub day: u8,
    pub month: u8,
    pub year: u16,
}

/// The base is moved forward this often, before the timer overflows
const BASE_MAX_SECS: u32 = 3600;

struct Clock {
    base: Time,
    base_msecs: u32,
}

static CLOCK: AppState<Clock> = AppState::new(Clock {
    base: Time { second: 0, minute: 0, hour: 0, day: 0, month: 0, year: 0 },
    base_msecs: 0,
});

#[no_mangle]
pub static TIME_MONTH_NAMES_SHORT: [CStr; 12] = [
    cstr!("Jan"), cstr!("Feb"), cstr!("Mar"), cstr!("Apr"), cstr!("May"), cstr!("Jun"),
    cstr!("Jul"), cstr!("Aug"), cstr!("Sep"), cstr!("Oct"), cstr!("Nov"), cstr!("Dec"),
];

#[no_mangle]
pub static TIME_DAY_NAMES_SHORT: [CStr; 7] = [
    cstr!("Sun"), cstr!("Mon"), cstr!("Tue"), cstr!("Wed"), cstr!("Thu"), cstr!("Fri"), cstr!("Sat"),
];

#[no_mangle]
pub static TIME_DAY_NAMES_LONG: [CStr; 7] = [
    cstr!("Sunday"), cstr!("Monday"), cstr!("Tuesday"), cstr!("Wednesday"),
    cstr!("Thursday"), cstr!("Friday"), cstr!("Saturday"),
];

#[no_mangle]
pub extern "C" fn time_get_day_of_week(day: i32, month: i32, year: i32) -> i32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if month < 3 { year - 1 } else { year };

    (year + year / 4 - year / 100 + year / 400 + T[(month - 1) as usize] + day) % 7
}

#[no_mangle]
pub extern "C" fn time_get_days_in_month(month: i32, year: i32) -> i32 {
    const DAYS: [i32; 13] = [0, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let leap = year % 400 == 0 || (year % 4 == 0 && year % 100 != 0);

    if leap && month == 2 {
        29
    } else {
        DAYS[month as usize]
    }
}

#[no_mangle]
pub unsafe extern "C" fn time_equals(t1: *const Time, t2: *const Time) -> i32 {
    (*t1 == *t2) as i32
}

#[no_mangle]
pub unsafe extern "C" fn time_init(t: *mut Time, year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) {
    *t = Time { second, minute, hour, day, month, year };
}

#[no_mangle]
pub unsafe extern "C" fn time_clear(t: *mut Time) {
    time_init(t, 1, 1, 1, 0, 0, 0);
}

#[no_mangle]
pub unsafe extern "C" fn time_copy(dst: *mut Time, src: *const Time) {
    *dst = *src;
}

impl Time {
    pub fn add_seconds(&mut self, secs: u32) {
        let carry = self.second as u32 + secs;
        self.second = (carry % 60) as u8;

        let carry = self.minute as u32 + carry / 60;
        self.minute = (carry % 60) as u8;

        let carry = self.hour as u32 + carry / 60;
        self.hour = (carry % 24) as u8;

        for _ in 0..carry / 24 {
            self.day += 1;

            if self.day as i32 <= time_get_days_in_month(self.month as i32, self.year as i32) {
                continue;
            }

            self.day = 1;
            self.month += 1;

            if self.month <= 12 {
                continue;
            }

            self.month = 1;
            self.year += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn time_add_seconds(t: *mut Time, secs: u32) {
    (*t).add_seconds(secs);
}

#[no_mangle]
pub unsafe extern "C" fn time_get(t: *mut Time) {
    let c = CLOCK.get();
    let mut elapsed_secs = os::timer_msecs().wrapping_sub(c.base_msecs) / 1000;

    // Move the base forward, before the timer overflows after 49 days
    if elapsed_secs >= BASE_MAX_SECS {
        c.base.add_seconds(elapsed_secs);
        c.base_msecs = c.base_msecs.wrapping_add(elapsed_secs * 1000);
        elapsed_secs = 0;
    }

    *t = c.base;
    (*t).add_seconds(elapsed_secs);
}

#[no_mangle]
pub unsafe extern "C" fn time_set(t: *mut Time, set_rtc: i32) {
    let c = CLOCK.get();

    c.base = *t;
    c.base_msecs = os::timer_msecs();

    if set_rtc != 0 {
        os::rtc_set_time(t);
    }
}
