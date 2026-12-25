// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/usb/hid.rs - USB keyboards and mice, in the boot protocol
//
// Keyboard reports become the scancodes of a PS/2 keyboard, so the keys
// work like those of one, and mouse reports go where PS/2 packets go.

use super::{control, Dev, Ep, Hc};
use crate::kernel::keyboard::krn_keyboard_handle_scancode;
use crate::kernel::mouse::krn_mouse_handle_rel_packet;
use crate::kernel::timer::krn_timer_get_msecs;
use crate::krn_print;
use crate::os::AppState;
use core::sync::atomic::{AtomicUsize, Ordering};

const HIDS_MAX: usize = 8;
const E0: u8 = 0x80;

/// Repeat a held key after 500 ms, 30 times a second
const REPEAT_DELAY: u32 = 500;
const REPEAT_RATE: u32 = 33;

/// Scancodes for the keys from usage 0x04, E0 for the extended ones
const SCANCODES: [u8; 0x61] = [
    0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, // a - m
    0x31, 0x18, 0x19, 0x10, 0x13, 0x1f, 0x14, 0x16, 0x2f, 0x11, 0x2d, 0x15, 0x2c, // n - z
    0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, // 1 - 0
    0x1c, 0x01, 0x0e, 0x0f, 0x39, 0x0c, 0x0d, 0x1a, 0x1b, 0x2b, 0x2b, 0x27, 0x28, 0x29, 0x33, 0x34, 0x35, 0x3a,
    0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58, // F1 - F12
    0, 0x46, 0, // Print screen, scroll lock, pause
    E0 | 0x52, E0 | 0x47, E0 | 0x49, E0 | 0x53, E0 | 0x4f, E0 | 0x51, // Insert - page down
    E0 | 0x4d, E0 | 0x4b, E0 | 0x50, E0 | 0x48, // Right, left, down, up
    0x45, E0 | 0x35, 0x37, 0x4a, 0x4e, E0 | 0x1c, // Keypad
    0x4f, 0x50, 0x51, 0x4b, 0x4c, 0x4d, 0x47, 0x48, 0x49, 0x52, 0x53, 0x56,
];

/// The modifier bits: left ctrl, shift, alt, gui, then the right ones
const MODIFIERS: [u8; 8] = [0x1d, 0x2a, 0x38, 0, E0 | 0x1d, 0x36, E0 | 0x38, 0];

#[derive(Clone, Copy, PartialEq)]
pub enum HidKind {
    Keyboard,
    Mouse,
    /// The status changes of a hub's ports
    Hub,
}

#[derive(Clone, Copy)]
struct Hid {
    dev: Dev,
    kind: HidKind,
    slot: usize,
    buf: *mut u8,
    last: [u8; 8],
    held: u8,
    held_since: u32,
    repeated: u32,
}

static HIDS: AppState<[Option<Hid>; HIDS_MAX]> = AppState::new([None; HIDS_MAX]);

/// The ports of each hub that changed, for usb::krn_usb_hotplug
static HUB_CHANGES: [AtomicUsize; HIDS_MAX] = [const { AtomicUsize::new(0) }; HIDS_MAX];

fn send(code: u8, down: bool) {
    if code == 0 {
        return;
    }

    if code & E0 != 0 {
        krn_keyboard_handle_scancode(0xe0);
    }

    krn_keyboard_handle_scancode((code & 0x7f) | if down { 0 } else { 0x80 });
}

fn scancode(usage: u8) -> u8 {
    match usage {
        0x04..=0x64 => SCANCODES[(usage - 0x04) as usize],
        _ => 0,
    }
}

fn keyboard_report(h: &mut Hid, r: &[u8; 8]) {
    // Too many keys at once
    if r[2] == 1 {
        return;
    }

    for (bit, &code) in MODIFIERS.iter().enumerate() {
        let (was, is) = (h.last[0] >> bit & 1, r[0] >> bit & 1);

        if was != is {
            send(code, is != 0);
        }
    }

    for &k in &h.last[2..] {
        if k != 0 && !r[2..].contains(&k) {
            send(scancode(k), false);

            if k == h.held {
                h.held = 0;
            }
        }
    }

    for &k in &r[2..] {
        if k != 0 && !h.last[2..].contains(&k) {
            send(scancode(k), true);
            h.held = k;
            h.held_since = krn_timer_get_msecs();
            h.repeated = 0;
        }
    }

    h.last = *r;
}

/// Held keys repeat, like on a PS/2 keyboard
fn repeat(h: &mut Hid) {
    if h.held == 0 {
        return;
    }

    let held = krn_timer_get_msecs().wrapping_sub(h.held_since);

    if held < REPEAT_DELAY {
        return;
    }

    let due = (held - REPEAT_DELAY) / REPEAT_RATE + 1;

    if due > h.repeated {
        h.repeated = due;
        send(scancode(h.held), true);
    }
}

fn poll_one(h: &mut Hid, slot: usize) {
    let result = match h.dev.hc {
        Hc::Uhci(i) => super::uhci::int_poll(i, h.slot),
        Hc::Ohci(i) => super::ohci::int_poll(i, h.slot),
        Hc::Ehci(_) => None,
        Hc::Xhci(i) => super::xhci::int_poll(i, h.slot),
    };

    if let Some(Ok(len)) = result {
        let mut r = [0u8; 8];
        let len = len.min(8);
        unsafe { core::ptr::copy_nonoverlapping(h.buf, r.as_mut_ptr(), len) };

        match h.kind {
            HidKind::Keyboard => keyboard_report(h, &r),
            HidKind::Mouse if len >= 3 => {
                krn_mouse_handle_rel_packet(r[1] as i8 as i32, -(r[2] as i8 as i32), (r[0] & 1) as i32, (r[0] & 2 != 0) as i32);

                // Most mice send the wheel after the boot protocol's 3 bytes
                if len >= 4 {
                    super::super::mouse::krn_mouse_handle_wheel(-(r[3] as i8 as i32));
                }
            }
            HidKind::Hub => {
                let bits = r[0] as usize | (r[1] as usize) << 8;
                HUB_CHANGES[slot].fetch_or(bits, Ordering::SeqCst);
            }
            _ => {}
        }
    }

    if h.kind == HidKind::Keyboard {
        repeat(h);
    }
}

pub fn poll() {
    let hids = HIDS.get();

    for (slot, h) in hids.iter_mut().enumerate() {
        if let Some(h) = h {
            poll_one(h, slot);
        }
    }
}

/// The ports of a hub that changed since last asked
pub fn hub_changes(slot: usize) -> usize {
    HUB_CHANGES[slot].swap(0, Ordering::SeqCst)
}

/// A keyboard, mouse or hub taken out
pub fn detach(slot: usize) {
    let Some(h) = HIDS.get()[slot] else {
        return;
    };

    {
        let _lock = crate::kernel::cpu::Lock::new();
        HIDS.get()[slot] = None;
    }

    // Release the keys it held, or they would stay pressed
    if h.kind == HidKind::Keyboard {
        let _lock = crate::kernel::cpu::Lock::new();
        keyboard_report(&mut Hid { last: h.last, held: 0, ..h }, &[0; 8]);
    }

    match h.dev.hc {
        Hc::Uhci(i) => super::uhci::int_remove(i, h.slot),
        Hc::Ohci(i) => super::ohci::int_remove(i, h.slot),
        Hc::Ehci(_) => {}
        Hc::Xhci(i) => super::xhci::int_remove(i, h.slot),
    }
}

/// A keyboard (protocol 1), mouse (2) or hub, its slot
pub fn attach(dev: Dev, iface: u8, kind: HidKind, ep: Ep) -> Option<usize> {
    let n = HIDS.get().iter().position(|h| h.is_none())?;
    let name = match kind {
        HidKind::Keyboard => c"keyboard",
        HidKind::Mouse => c"mouse",
        HidKind::Hub => c"hub",
    };

    // The boot protocol, and reports only when something changes
    if kind != HidKind::Hub {
        let _ = control(&dev, 0x21, 0x0b, 0, iface as u16, &mut []);
        let _ = control(&dev, 0x21, 0x0a, 0, iface as u16, &mut []);
    }

    let buf = super::dma_alloc_reuse(n);
    let mps = ep.mps.clamp(1, super::REPORT_MAX as u16);

    let slot = match dev.hc {
        Hc::Uhci(i) if !buf.is_null() => super::uhci::int_add(i, &dev, ep.num, mps, buf),
        Hc::Ohci(i) if !buf.is_null() => super::ohci::int_add(i, &dev, ep.num, mps, buf),
        Hc::Xhci(i) if !buf.is_null() => super::xhci::int_add(i, &dev, ep.num, mps, buf),
        _ => None,
    };

    let Some(slot) = slot else {
        if kind != HidKind::Hub {
            krn_print!("USB: no room for a %s\n", name.as_ptr());
        }
        return None;
    };

    HUB_CHANGES[n].store(0, Ordering::SeqCst);
    let _lock = crate::kernel::cpu::Lock::new();
    HIDS.get()[n] = Some(Hid { dev, kind, slot, buf, last: [0; 8], held: 0, held_since: 0, repeated: 0 });

    if kind != HidKind::Hub {
        krn_print!("USB: %s ready\n", name.as_ptr());
    }

    Some(n)
}
