// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/mouse.rs - Driver for PS/2 and MS serial mouse (was
// kernel/mouse.c)

use super::event::*;
use crate::os::{system_info, AppState};

struct Mouse {
    x: i32,
    y: i32,
    btn_left: bool,
    btn_right: bool,
}

static MOUSE: AppState<Mouse> = AppState::new(Mouse { x: 0, y: 0, btn_left: false, btn_right: false });

/// A packet with the pointer position on the screen
#[no_mangle]
pub extern "C" fn krn_mouse_handle_abs_packet(x: i32, y: i32, btn_left: i32, btn_right: i32) {
    let si = system_info();
    let m = MOUSE.get();
    let x = x.min(si.fb_width - 1).max(0);
    let y = y.min(si.fb_height - 1).max(0);
    let (btn_left, btn_right) = (btn_left != 0, btn_right != 0);

    let kind = if btn_left && !m.btn_left {
        crate::base::rand::rand_add_entropy(super::timer::krn_timer_get_counter_0() as u32);
        EVENT_POINTER_DOWN
    } else if !btn_left && m.btn_left {
        EVENT_POINTER_UP
    } else if btn_right && !m.btn_right {
        EVENT_POINTER_ALT
    } else {
        EVENT_POINTER_MOVE
    };

    let moved = x != m.x || y != m.y;

    *m = Mouse { x, y, btn_left, btn_right };

    if kind != EVENT_POINTER_MOVE || moved {
        krn_event_ipush(Event::pointer(kind, x, y));
    }
}

/// A packet with how far the mouse moved, y going up
#[no_mangle]
pub extern "C" fn krn_mouse_handle_rel_packet(dx: i32, dy: i32, btn_left: i32, btn_right: i32) {
    let m = MOUSE.get();

    krn_mouse_handle_abs_packet(m.x + dx, m.y - dy, btn_left, btn_right);
}

/// The wheel turned, by steps, more than 0 toward the user
pub fn krn_mouse_handle_wheel(steps: i32) {
    if steps != 0 {
        krn_event_ipush(Event::wheel(steps));
    }
}

struct Packet {
    cycle: usize,
    size: usize,
    p: [u8; 4],
}

impl Packet {
    /// Collect a byte, return true once the packet has all three
    fn add(&mut self, data: u8) -> bool {
        self.p[self.cycle] = data;
        self.cycle += 1;

        if self.cycle < self.size {
            return false;
        }

        self.cycle = 0;
        true
    }
}

static UART_PACKET: AppState<Packet> = AppState::new(Packet { cycle: 0, size: 3, p: [0; 4] });
static PS2_PACKET: AppState<Packet> = AppState::new(Packet { cycle: 0, size: 3, p: [0; 4] });

/// A PS/2 mouse with a wheel sends packets of 4 bytes
pub fn krn_mouse_set_ps2_wheel() {
    PS2_PACKET.get().size = 4;
}

#[no_mangle]
pub extern "C" fn krn_mouse_handle_uart_data(data: u8) {
    let pk = UART_PACKET.get();

    // The first byte of a packet has bit 6 set
    if data & 0x40 != 0 {
        pk.cycle = 0;
    } else if pk.cycle == 0 {
        return;
    }

    if !pk.add(data) {
        return;
    }

    let p = pk.p;
    let dx = (((p[0] & 0x03) << 6) | (p[1] & 0x3F)) as i8 as i32;
    let dy = -((((p[0] & 0x0C) << 4) | (p[2] & 0x3F)) as i8 as i32);

    krn_mouse_handle_rel_packet(dx, dy, (p[0] & 0x20 != 0) as i32, (p[0] & 0x10 != 0) as i32);
}

#[no_mangle]
pub extern "C" fn krn_mouse_handle_ps2_data(data: u8) {
    let pk = PS2_PACKET.get();

    // The first byte of a packet has bit 3 set
    if pk.cycle == 0 && data & 8 == 0 {
        return;
    }

    if !pk.add(data) {
        return;
    }

    let p = pk.p;

    // Ignore the packet if the overflow bits are set
    if p[0] & 0xc0 != 0 {
        return;
    }

    let dx = p[1] as i32 - if p[0] & 0x10 != 0 { 256 } else { 0 };
    let dy = p[2] as i32 - if p[0] & 0x20 != 0 { 256 } else { 0 };

    krn_mouse_handle_rel_packet(dx, dy, (p[0] & 0x01) as i32, (p[0] & 0x02 != 0) as i32);

    if pk.size == 4 {
        krn_mouse_handle_wheel(((p[3] << 4) as i8 >> 4) as i32);
    }
}

#[no_mangle]
pub extern "C" fn krn_mouse_init() {
    let si = system_info();
    let m = MOUSE.get();

    m.x = si.fb_width / 2;
    m.y = si.fb_height / 2;
}
