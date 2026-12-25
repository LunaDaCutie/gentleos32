// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/usb/ehci.rs - EHCI controllers, USB 2.0
//
// Only the high speed devices stay on EHCI, mostly flash drives: the
// keyboards and mice are handed to the USB 1.1 controller next to it. So
// this needs only the asynchronous list, for control and bulk transfers:
// one queue head (QH), pointing to itself, given the transfer descriptors
// (qTDs) of one transfer at a time.

use super::{dma_alloc, phys, rd, sleep, wait_for, wr, Dev, Ep, SPEED_HIGH};
use crate::kernel::pci::PciDev;
use crate::krn_print;
use crate::os::AppState;

const MAX: usize = 4;
const QTDS: usize = 4;

// Operational registers, as offsets in words
const USBCMD: usize = 0;
const USBSTS: usize = 1;
const USBINTR: usize = 2;
const CTRLDSSEGMENT: usize = 4;
const ASYNCLISTADDR: usize = 6;
const CONFIGFLAG: usize = 16;
const PORTSC: usize = 17;

const CMD_RUN: u32 = 1 << 0;
const CMD_RESET: u32 = 1 << 1;
const CMD_ASYNC: u32 = 1 << 5;
const STS_HALTED: u32 = 1 << 12;
const STS_ASYNC: u32 = 1 << 15;

const PORT_CCS: u32 = 1 << 0;
const PORT_CSC: u32 = 1 << 1;
const PORT_PE: u32 = 1 << 2;
const PORT_RESET: u32 = 1 << 8;
const PORT_POWER: u32 = 1 << 12;
const PORT_OWNER: u32 = 1 << 13;
const PORT_CHANGES: u32 = (1 << 1) | (1 << 3) | (1 << 5);

// qTD token
const ACTIVE: u32 = 1 << 7;
const HALTED: u32 = 1 << 6;
const ERRORS: u32 = HALTED | (1 << 5) | (1 << 4) | (1 << 3);
const PID_OUT: u32 = 0;
const PID_IN: u32 = 1;
const PID_SETUP: u32 = 2;

const TERMINATE: u32 = 1;

struct Ctl {
    op: *mut u32,
    qh: *mut u32,
    qtds: *mut u32,
    ports: usize,
}

struct Ctls {
    list: [Ctl; MAX],
    count: usize,
}

static CTLS: AppState<Ctls> = AppState::new(unsafe { core::mem::zeroed() });

fn reg(c: &Ctl, r: usize) -> *mut u32 {
    unsafe { c.op.add(r) }
}

fn qtd(c: &Ctl, n: usize) -> *mut u32 {
    unsafe { c.qtds.add(n * 8) }
}

fn set_qtd(t: *mut u32, next: u32, alt: u32, pid: u32, toggle: bool, len: usize, buf: u32) {
    wr(t, next);
    wr(unsafe { t.add(1) }, alt);
    wr(unsafe { t.add(2) }, (toggle as u32) << 31 | (len as u32) << 16 | 3 << 10 | pid << 8 | ACTIVE);
    wr(unsafe { t.add(3) }, buf);

    // The buffer is within a page, the other page pointers are not used
    for k in 4..8 {
        wr(unsafe { t.add(k) }, (buf & !0xfff).wrapping_add((k as u32 - 3) * 0x1000));
    }
}

fn left(t: *mut u32) -> usize {
    ((rd(unsafe { t.add(2) }) >> 16) & 0x7fff) as usize
}

/// Run qTDs 0..n of a device's endpoint, until the last is done
fn run(c: &Ctl, dev: &Dev, ep: u8, mps: u16, n: usize, msecs: u32) -> Result<(), ()> {
    let qh = c.qh;

    // Endpoint: address, number, high speed, toggles from the qTDs, the
    // head of the list, packet size
    wr(unsafe { qh.add(1) }, dev.addr as u32 | (ep as u32) << 8 | 2 << 12 | 1 << 14 | 1 << 15 | (mps as u32) << 16);
    wr(unsafe { qh.add(2) }, 1 << 30);
    wr(unsafe { qh.add(3) }, 0);
    wr(unsafe { qh.add(5) }, TERMINATE);

    for k in 7..12 {
        wr(unsafe { qh.add(k) }, 0);
    }

    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    wr(unsafe { qh.add(4) }, phys(qtd(c, 0)));
    wr(unsafe { qh.add(6) }, 0);

    let last = qtd(c, n - 1);
    let mut failed = false;

    // Done when the last qTD is: a short packet goes to the status qTD in
    // a control transfer, and bulk transfers have only one qTD
    let done = wait_for(msecs, || {
        failed = (0..n).any(|k| {
            let tok = rd(unsafe { qtd(c, k).add(2) });
            tok & ACTIVE == 0 && tok & ERRORS != 0
        });

        failed || rd(unsafe { last.add(2) }) & ACTIVE == 0
    });

    // The controller writes the QH after the qTD: let it finish, or it
    // could write over the next transfer
    if done && !failed {
        let settled = wait_for(5, || rd(unsafe { qh.add(3) }) == phys(last) && rd(unsafe { qh.add(6) }) & ACTIVE == 0);

        if !settled {
            sleep(2);
        }
    }

    // Make the QH idle again
    wr(unsafe { qh.add(4) }, TERMINATE);
    wr(unsafe { qh.add(6) }, 0);

    if failed || !done {
        return Err(());
    }

    Ok(())
}

pub fn control(i: usize, dev: &Dev, setup: *mut u8, data: *mut u8, len: usize, input: bool) -> Result<usize, ()> {
    let c = &CTLS.get().list[i];
    let pid = if input { PID_IN } else { PID_OUT };
    let status = if input && len > 0 { PID_OUT } else { PID_IN };
    let mut n = 0;

    // Setup, data and status; a short packet skips to the status
    let status_at = if len > 0 { 2 } else { 1 };
    set_qtd(qtd(c, 0), phys(qtd(c, 1)), TERMINATE, PID_SETUP, false, 8, phys(setup));
    n += 1;

    if len > 0 {
        set_qtd(qtd(c, 1), phys(qtd(c, 2)), phys(qtd(c, 2)), pid, true, len, phys(data));
        n += 1;
    }

    set_qtd(qtd(c, status_at), TERMINATE, TERMINATE, status, true, 0, 0);
    n += 1;

    run(c, dev, 0, dev.mps0, n, 2000)?;

    if rd(unsafe { qtd(c, status_at).add(2) }) & ACTIVE != 0 {
        return Err(());
    }

    Ok(if len > 0 { len - left(qtd(c, 1)) } else { 0 })
}

pub fn bulk(i: usize, dev: &Dev, ep: &mut Ep, input: bool, data: *mut u8, len: usize) -> Result<usize, ()> {
    let c = &CTLS.get().list[i];
    let pid = if input { PID_IN } else { PID_OUT };
    let mps = ep.mps.max(64) as usize;

    set_qtd(qtd(c, 0), TERMINATE, TERMINATE, pid, ep.toggle, len, phys(data));
    let result = run(c, dev, ep.num, mps as u16, 1, super::BULK_MSECS);
    let done = len - left(qtd(c, 0));

    // The toggle flips for each packet, a zero length one too
    let packets = if result.is_ok() { done.div_ceil(mps).max(1) } else { done / mps };
    ep.toggle ^= packets % 2 == 1;

    result.map(|_| done)
}

pub fn int_add(_: usize, _: &Dev, _: u8, _: u16, _: *mut u8) -> Option<usize> {
    None
}

pub fn int_poll(_: usize, _: usize) -> Option<Result<usize, ()>> {
    None
}

/// The BIOS lets go of the controller, which it may use for a keyboard
fn take_from_bios(d: &PciDev, mut cap: u8) {
    while cap >= 0x40 {
        let v = d.read32(cap);

        if v & 0xff == 1 {
            d.write8(cap + 3, 1);

            if !wait_for(1000, || d.read8(cap + 2) & 1 == 0) {
                krn_print!("USB: the BIOS keeps EHCI\n");
            }

            // No more SMIs for USB
            d.write32(cap + 4, 0);
            return;
        }

        cap = (v >> 8) as u8;
    }
}

pub fn init(d: PciDev) {
    let ctls = CTLS.get();

    if ctls.count == MAX {
        return;
    }

    let bar = d.bar(0);

    if bar & 1 != 0 || bar & !0xf == 0 {
        return;
    }

    d.enable();

    let base = (bar & !0xf) as *mut u8;
    let caplen = unsafe { core::ptr::read_volatile(base) } as usize;
    let hcs = rd(unsafe { base.add(4) } as *const u32);
    let hcc = rd(unsafe { base.add(8) } as *const u32);

    take_from_bios(&d, (hcc >> 8) as u8);

    let qh = dma_alloc(96, 32) as *mut u32;
    let qtds = dma_alloc(32 * QTDS, 32) as *mut u32;

    if qh.is_null() || qtds.is_null() {
        return;
    }

    let i = ctls.count;
    let c = &mut ctls.list[i];
    c.op = unsafe { base.add(caplen) } as *mut u32;
    c.qh = qh;
    c.qtds = qtds;

    wr(reg(c, USBCMD), rd(reg(c, USBCMD)) & !CMD_RUN);
    wait_for(20, || rd(reg(c, USBSTS)) & STS_HALTED != 0);
    wr(reg(c, USBCMD), CMD_RESET);

    if !wait_for(250, || rd(reg(c, USBCMD)) & CMD_RESET == 0) {
        krn_print!("USB: EHCI does not reset\n");
        return;
    }

    // The QH, alone in the list and pointing to itself, idle
    wr(qh, phys(qh) | 2);
    wr(unsafe { qh.add(1) }, 1 << 15 | 64 << 16 | 2 << 12);
    wr(unsafe { qh.add(4) }, TERMINATE);
    wr(unsafe { qh.add(5) }, TERMINATE);

    if hcc & 1 != 0 {
        wr(reg(c, CTRLDSSEGMENT), 0);
    }

    wr(reg(c, USBINTR), 0);
    wr(reg(c, USBSTS), 0x3f);
    wr(reg(c, ASYNCLISTADDR), phys(qh));
    wr(reg(c, USBCMD), 8 << 16 | CMD_ASYNC | CMD_RUN);
    wait_for(20, || rd(reg(c, USBSTS)) & STS_ASYNC != 0);

    // All ports to EHCI, until given to the USB 1.1 controllers
    wr(reg(c, CONFIGFLAG), 1);
    sleep(10);
    ctls.count += 1;

    let ports = (hcs & 0xf) as usize;
    krn_print!("USB: EHCI with %u ports\n", ports as u32);

    if hcs & (1 << 4) != 0 {
        for p in 0..ports {
            let r = reg(c, PORTSC + p);
            wr(r, (rd(r) & !PORT_CHANGES) | PORT_POWER);
        }

        sleep(20);
    }

    c.ports = ports;
}

pub fn count() -> usize {
    CTLS.get().count
}

pub fn ports(i: usize) -> usize {
    CTLS.get().list[i].ports
}

/// What changed on a port, or what's on it when all: see usb::port_event.
/// Devices that are not high speed go to the USB 1.1 controller.
pub fn check_port(i: usize, port: usize, all: bool) -> Option<Option<u8>> {
    let c = &CTLS.get().list[i];
    let r = reg(c, PORTSC + port);
    let st = rd(r);

    if (st & PORT_CSC == 0 && !all) || st & PORT_OWNER != 0 {
        return None;
    }

    wr(r, (st & !PORT_CHANGES) | PORT_CSC);

    if st & PORT_CCS == 0 {
        return Some(None);
    }

    // Low speed: the K state on the lines before a reset
    if (st >> 10) & 3 == 1 {
        wr(r, (st & !PORT_CHANGES) | PORT_OWNER);
        return Some(None);
    }

    wr(r, (st & !PORT_CHANGES & !PORT_PE) | PORT_RESET);
    sleep(50);
    wr(r, rd(r) & !PORT_CHANGES & !PORT_RESET);
    wait_for(20, || rd(r) & PORT_RESET == 0);
    sleep(10);

    let st = rd(r);

    // Not enabled after a reset: full speed, for the USB 1.1 controller
    if st & PORT_PE == 0 {
        wr(r, (st & !PORT_CHANGES) | PORT_OWNER);
        return Some(None);
    }

    Some(Some(SPEED_HIGH))
}
