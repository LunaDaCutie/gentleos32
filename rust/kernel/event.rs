// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/event.rs - Main event queue (was kernel/event.c)
//
// Drivers push events from their interrupt handlers, and the GUI pops
// them. A ring buffer, where head == tail means empty.

use super::cpu::Lock;
use crate::os::AppState;

pub const EVENT_POINTER_MOVE: u8 = 1;
pub const EVENT_POINTER_DOWN: u8 = 2;
pub const EVENT_POINTER_UP: u8 = 3;
pub const EVENT_POINTER_ALT: u8 = 4;
pub const EVENT_KEY_DOWN: u8 = 5;
pub const EVENT_KEY_UP: u8 = 6;
pub const EVENT_TIMER_TICK: u8 = 7;
pub const EVENT_POINTER_WHEEL: u8 = 8;

/// event_st in C. After the type comes a union, which here is one u32:
/// pointer x and y (16 bits each), or key code and mods (8 bits each),
/// or the timer in milliseconds.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Event {
    pub kind: u8,
    pub data: u32,
}

impl Event {
    pub const EMPTY: Event = Event { kind: 0, data: 0 };

    pub fn pointer(kind: u8, x: i32, y: i32) -> Event {
        Event { kind, data: (x as u16 as u32) | ((y as u16 as u32) << 16) }
    }

    pub fn key(kind: u8, code: u8, mods: u8) -> Event {
        // The bytes after code and mods are not used, keep them as zeros
        Event { kind, data: code as u32 | ((mods as u32) << 8) }
    }

    /// The mouse wheel turned, by steps, more than 0 toward the user
    pub fn wheel(steps: i32) -> Event {
        Event { kind: EVENT_POINTER_WHEEL, data: steps as u32 }
    }

    pub fn wheel_steps(&self) -> i32 {
        self.data as i32
    }

    pub fn timer_tick(msecs: u32) -> Event {
        Event { kind: EVENT_TIMER_TICK, data: msecs }
    }

    pub fn key_code(&self) -> u8 {
        self.data as u8
    }

    pub fn key_mods(&self) -> u8 {
        (self.data >> 8) as u8
    }

    pub fn pointer_x(&self) -> i32 {
        self.data as u16 as i32
    }

    pub fn pointer_y(&self) -> i32 {
        (self.data >> 16) as u16 as i32
    }

    pub fn timer_msecs(&self) -> u32 {
        self.data
    }

    fn is_minor(&self) -> bool {
        self.kind == EVENT_TIMER_TICK || self.kind == EVENT_POINTER_MOVE
    }
}

const SIZE: usize = 32;

struct Queue {
    head: usize,
    tail: usize,
    events: [Event; SIZE],
}

static QUEUE: AppState<Queue> = AppState::new(Queue { head: 0, tail: 0, events: [Event::EMPTY; SIZE] });

fn next(i: usize) -> usize {
    (i + 1) % SIZE
}

/// Make room in a full queue by dropping the oldest tick or pointer move,
/// so that clicks and key presses don't get lost when the system is busy
fn drop_oldest_minor(q: &mut Queue) -> bool {
    let mut i = q.tail;

    while i != q.head && !q.events[i].is_minor() {
        i = next(i);
    }

    if i == q.head {
        return false;
    }

    while next(i) != q.head {
        q.events[i] = q.events[next(i)];
        i = next(i);
    }

    q.head = i;

    true
}

/// Push an event, from an interrupt handler or under a lock
#[no_mangle]
pub extern "C" fn krn_event_ipush(event: Event) -> i32 {
    let q = QUEUE.get();
    let last = (q.head + SIZE - 1) % SIZE;

    // A tick or a move right after another one only updates it
    if event.is_minor() && q.head != q.tail && q.events[last].kind == event.kind {
        q.events[last].data = event.data;
        return 0;
    }

    if next(q.head) == q.tail && !event.is_minor() {
        drop_oldest_minor(q);
    }

    if next(q.head) == q.tail {
        return -1;
    }

    q.events[q.head] = event;
    q.head = next(q.head);

    0
}

#[no_mangle]
pub extern "C" fn krn_event_push(event: Event) -> i32 {
    let _lock = Lock::new();

    krn_event_ipush(event)
}

#[no_mangle]
pub unsafe extern "C" fn krn_event_pop(event: *mut Event) -> i32 {
    let _lock = Lock::new();
    let q = QUEUE.get();

    if q.head == q.tail {
        return -1;
    }

    *event = q.events[q.tail];
    q.tail = next(q.tail);

    0
}

#[no_mangle]
pub extern "C" fn krn_event_count() -> u16 {
    let _lock = Lock::new();
    let q = QUEUE.get();

    ((q.head + SIZE - q.tail) % SIZE) as u16
}
