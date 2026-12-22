// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/usb/mod.rs - USB: devices on the ports of the controllers
//
// Kept basic: the devices plugged right into the ports of UHCI and OHCI
// (USB 1.1) and EHCI (USB 2.0) controllers, without hubs. Keyboards and
// mice in their simple boot protocol, and flash drives, which become FAT
// drives. The controllers are polled, without their interrupts: the
// keyboards and mice on each timer tick, the drives while reading them.

pub mod ehci;
pub mod hid;
pub mod ohci;
pub mod storage;
pub mod uhci;

use super::pci;
use super::timer::krn_timer_get_msecs;
use crate::krn_print;
use crate::os::AppState;
use core::sync::atomic::{AtomicUsize, Ordering};

pub const SPEED_LOW: u8 = 0;
pub const SPEED_FULL: u8 = 1;
pub const SPEED_HIGH: u8 = 2;

/// The biggest transfer at a time, a page
pub const XFER_MAX: usize = 4096;

#[derive(Clone, Copy, PartialEq)]
pub enum Hc {
    Uhci(usize),
    Ohci(usize),
    Ehci(usize),
}

#[derive(Clone, Copy)]
pub struct Dev {
    pub hc: Hc,
    pub addr: u8,
    pub speed: u8,
    pub mps0: u16,
}

/// A bulk endpoint and its data toggle
#[derive(Clone, Copy)]
pub struct Ep {
    pub num: u8,
    pub mps: u16,
    pub toggle: bool,
}

/// Memory for the controllers, which must not move and is never freed
const ARENA_SIZE: usize = 96 * 1024;

#[repr(C, align(4096))]
struct Arena([u8; ARENA_SIZE]);

static mut ARENA: Arena = Arena([0; ARENA_SIZE]);
static ARENA_USED: AtomicUsize = AtomicUsize::new(0);

/// Zeroed memory for DMA, aligned, at a physical address (no paging)
pub fn dma_alloc(size: usize, align: usize) -> *mut u8 {
    let used = ARENA_USED.load(Ordering::SeqCst);
    let start = (used + align - 1) & !(align - 1);

    if start + size > ARENA_SIZE {
        krn_print!("USB: out of DMA memory\n");
        return core::ptr::null_mut();
    }

    ARENA_USED.store(start + size, Ordering::SeqCst);
    unsafe { core::ptr::addr_of_mut!(ARENA.0).cast::<u8>().add(start) }
}

pub fn rd(p: *const u32) -> u32 {
    unsafe { core::ptr::read_volatile(p) }
}

pub fn wr(p: *mut u32, v: u32) {
    unsafe { core::ptr::write_volatile(p, v) }
}

pub fn phys<T>(p: *const T) -> u32 {
    p as u32
}

pub fn sleep(msecs: u32) {
    let start = krn_timer_get_msecs();
    while krn_timer_get_msecs().wrapping_sub(start) < msecs + 10 {}
}

/// Wait until f is true, at most msecs
pub fn wait_for(msecs: u32, mut f: impl FnMut() -> bool) -> bool {
    let start = krn_timer_get_msecs();

    loop {
        if f() {
            return true;
        }

        if krn_timer_get_msecs().wrapping_sub(start) > msecs {
            return f();
        }
    }
}

struct Buffers {
    setup: *mut u8,
    data: *mut u8,
    next_addr: u8,
}

static BUFFERS: AppState<Buffers> = AppState::new(Buffers {
    setup: core::ptr::null_mut(),
    data: core::ptr::null_mut(),
    next_addr: 1,
});

/// A control transfer on endpoint 0, data at most XFER_MAX bytes
pub fn control(dev: &Dev, rtype: u8, req: u8, value: u16, index: u16, data: &mut [u8]) -> Result<usize, ()> {
    let b = BUFFERS.get();
    let len = data.len().min(XFER_MAX);
    let input = rtype & 0x80 != 0;
    let setup = [rtype, req, value as u8, (value >> 8) as u8, index as u8, (index >> 8) as u8, len as u8, (len >> 8) as u8];

    unsafe {
        core::ptr::copy_nonoverlapping(setup.as_ptr(), b.setup, 8);

        if !input {
            core::ptr::copy_nonoverlapping(data.as_ptr(), b.data, len);
        }
    }

    let n = match dev.hc {
        Hc::Uhci(i) => uhci::control(i, dev, b.setup, b.data, len, input),
        Hc::Ohci(i) => ohci::control(i, dev, b.setup, b.data, len, input),
        Hc::Ehci(i) => ehci::control(i, dev, b.setup, b.data, len, input),
    }?;

    if input {
        unsafe { core::ptr::copy_nonoverlapping(b.data, data.as_mut_ptr(), n.min(len)) };
    }

    Ok(n)
}

/// A bulk transfer, data at most XFER_MAX bytes
pub fn bulk(dev: &Dev, ep: &mut Ep, input: bool, data: &mut [u8]) -> Result<usize, ()> {
    let b = BUFFERS.get();
    let len = data.len().min(XFER_MAX);

    if !input {
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), b.data, len) };
    }

    let n = match dev.hc {
        Hc::Uhci(i) => uhci::bulk(i, dev, ep, input, b.data, len),
        Hc::Ohci(i) => ohci::bulk(i, dev, ep, input, b.data, len),
        Hc::Ehci(i) => ehci::bulk(i, dev, ep, input, b.data, len),
    }?;

    if input {
        unsafe { core::ptr::copy_nonoverlapping(b.data, data.as_mut_ptr(), n.min(len)) };
    }

    Ok(n)
}

/// After a stall: clear the halt of an endpoint, its toggle starts again
pub fn clear_halt(dev: &Dev, ep: &mut Ep, input: bool) {
    let addr = ep.num as u16 | if input { 0x80 } else { 0 };
    let _ = control(dev, 0x02, 1, 0, addr, &mut []);
    ep.toggle = false;
}

fn le16(b: &[u8], at: usize) -> u16 {
    b[at] as u16 | (b[at + 1] as u16) << 8
}

/// Set up a device found on a port, after its reset
pub fn attach(hc: Hc, speed: u8) {
    let mut dev = Dev { hc, addr: 0, speed, mps0: if speed == SPEED_HIGH { 64 } else { 8 } };
    let mut d = [0u8; 18];

    // The first 8 bytes of the device descriptor tell the packet size
    if control(&dev, 0x80, 6, 0x0100, 0, &mut d[..8]).is_err() {
        krn_print!("USB: a device does not answer\n");
        return;
    }

    dev.mps0 = (d[7] as u16).max(8);

    let b = BUFFERS.get();
    let addr = b.next_addr;

    if addr > 127 || control(&dev, 0x00, 5, addr as u16, 0, &mut []).is_err() {
        krn_print!("USB: could not give a device an address\n");
        return;
    }

    b.next_addr += 1;
    dev.addr = addr;
    sleep(10);

    let mut cfg = [0u8; 256];

    if control(&dev, 0x80, 6, 0x0100, 0, &mut d).is_err() || control(&dev, 0x80, 6, 0x0200, 0, &mut cfg[..9]).is_err() {
        krn_print!("USB: could not read a device\n");
        return;
    }

    let total = (le16(&cfg, 2) as usize).min(cfg.len());

    if control(&dev, 0x80, 6, 0x0200, 0, &mut cfg[..total]).is_err() {
        return;
    }

    let config_value = cfg[5];

    if d[4] == 9 {
        if control(&dev, 0x00, 9, config_value as u16, 0, &mut []).is_ok() {
            attach_hub(dev);
        }

        return;
    }

    // The first interface we know, and its endpoints
    let mut at = 0;
    let mut iface: Option<(u8, u8, u8, u8)> = None;
    let mut ep_in: Option<Ep> = None;
    let mut ep_out: Option<Ep> = None;
    let mut ep_int: Option<Ep> = None;

    while at + 2 <= total && cfg[at] >= 2 {
        let len = cfg[at] as usize;
        let kind = cfg[at + 1];

        if kind == 4 && at + 9 <= total {
            if iface.is_some() {
                break;
            }

            let (num, class, sub, proto) = (cfg[at + 2], cfg[at + 5], cfg[at + 6], cfg[at + 7]);
            let known = (class == 3 && sub == 1 && (proto == 1 || proto == 2)) || (class == 8 && proto == 0x50);

            if known {
                iface = Some((num, class, sub, proto));
            }
        } else if kind == 5 && at + 7 <= total && iface.is_some() {
            let ep = Ep { num: cfg[at + 2] & 0x0f, mps: le16(&cfg, at + 4) & 0x7ff, toggle: false };
            let input = cfg[at + 2] & 0x80 != 0;

            match (cfg[at + 3] & 3, input) {
                (2, true) => ep_in = ep_in.or(Some(ep)),
                (2, false) => ep_out = ep_out.or(Some(ep)),
                (3, true) => ep_int = ep_int.or(Some(ep)),
                _ => {}
            }
        }

        at += len;
    }

    let Some((num, class, _, proto)) = iface else {
        krn_print!("USB: device %04x:%04x is not supported\n", le16(&d, 8) as u32, le16(&d, 10) as u32);
        return;
    };

    if control(&dev, 0x00, 9, config_value as u16, 0, &mut []).is_err() {
        krn_print!("USB: could not configure a device\n");
        return;
    }

    match (class, ep_int, ep_in, ep_out) {
        (3, Some(ep), _, _) => hid::attach(dev, num, proto, ep),
        (8, _, Some(i), Some(o)) => storage::attach(dev, i, o),
        _ => {
            krn_print!("USB: a device lacks endpoints\n");
        }
    }
}

/// The devices on the ports of a hub, not plugged in later. USB 1.1
/// devices on USB 2.0 hubs would need split transactions, not done yet.
fn attach_hub(hub: Dev) {
    let mut desc = [0u8; 9];

    if control(&hub, 0xa0, 6, 0x2900, 0, &mut desc).is_err() {
        krn_print!("USB: a hub does not answer\n");
        return;
    }

    let ports = desc[2] as u16;
    krn_print!("USB: hub with %u ports\n", ports as u32);

    for port in 1..=ports {
        let _ = control(&hub, 0x23, 3, 8, port, &mut []); // Power
    }

    sleep((desc[5] as u32 * 2).max(100));

    for port in 1..=ports {
        let mut st = [0u8; 4];

        if control(&hub, 0xa3, 0, 0, port, &mut st).is_err() || st[0] & 1 == 0 {
            continue;
        }

        let _ = control(&hub, 0x23, 3, 4, port, &mut []); // Reset

        let done = wait_for(500, || {
            control(&hub, 0xa3, 0, 0, port, &mut st).is_ok() && st[0] & 0x10 == 0 && st[2] & 0x10 != 0
        });

        let _ = control(&hub, 0x23, 1, 20, port, &mut []); // Clear the reset change
        let _ = control(&hub, 0x23, 1, 16, port, &mut []); // And the connection change

        if !done || st[0] & 2 == 0 {
            continue;
        }

        sleep(10);

        let speed = if st[1] & 2 != 0 { SPEED_LOW } else if st[1] & 4 != 0 { SPEED_HIGH } else { SPEED_FULL };

        krn_print!("USB: hub port %u, %s speed device\n", port as u32, speed_name(speed));

        if hub.speed == SPEED_HIGH && speed != SPEED_HIGH {
            krn_print!("USB: USB 1.1 devices on USB 2.0 hubs are not supported yet\n");
            continue;
        }

        attach(hub.hc, speed);
    }
}

fn speed_name(speed: u8) -> *const u8 {
    match speed {
        SPEED_LOW => c"low".as_ptr() as *const u8,
        SPEED_FULL => c"full".as_ptr() as *const u8,
        _ => c"high".as_ptr() as *const u8,
    }
}

pub fn log_port(name: &core::ffi::CStr, port: usize, speed: u8) {
    krn_print!("USB: %s port %u, %s speed device\n", name.as_ptr(), port as u32 + 1, speed_name(speed));
}

/// Find the controllers, EHCI first, which hands the USB 1.1 devices
/// to the UHCI or OHCI controllers next to it
pub fn krn_usb_init() {
    let b = BUFFERS.get();
    b.setup = dma_alloc(16, 16);
    b.data = dma_alloc(XFER_MAX, 4096);

    if b.data.is_null() {
        return;
    }

    for kind in [0x20u8, 0x00, 0x10] {
        pci::for_each(|d| {
            let (class, sub, prog_if) = d.class();

            if class != 0x0c || sub != 0x03 || prog_if != kind {
                return;
            }

            match kind {
                0x20 => ehci::init(d),
                0x00 => uhci::init(d),
                _ => ohci::init(d),
            }
        });
    }
}

/// On each timer tick: the keyboards and mice
pub fn krn_usb_on_tick() {
    hid::poll();
}
