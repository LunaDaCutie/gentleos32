// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/usb/uhci.rs - UHCI controllers, USB 1.1 of Intel and VIA
//
// Each frame, the controller walks one queue head (QH) for each keyboard
// or mouse, then one for the control and bulk transfers, which this runs
// one at a time and waits for.

use super::{dma_alloc, phys, rd, sleep, wait_for, wr, Dev, Ep, SPEED_FULL, SPEED_LOW};
use crate::kernel::cpu::{inw, outl, outw};
use crate::kernel::pci::PciDev;
use crate::krn_print;
use crate::os::AppState;

/// Some chipsets have six, of two ports each
const MAX: usize = 8;
const INTS: usize = 4;
const TDS: usize = 72;

// Registers
const USBCMD: u16 = 0x00;
const USBSTS: u16 = 0x02;
const USBINTR: u16 = 0x04;
const FRNUM: u16 = 0x06;
const FRBASEADD: u16 = 0x08;
const PORTSC: u16 = 0x10;

const CMD_RUN: u16 = 1 << 0;
const CMD_HCRESET: u16 = 1 << 1;
const CMD_GRESET: u16 = 1 << 2;
const CMD_CF: u16 = 1 << 6;
const CMD_MAXP: u16 = 1 << 7;

const PORT_CCS: u16 = 1 << 0;
const PORT_CSC: u16 = 1 << 1;
const PORT_PEDC: u16 = 1 << 3;
const PORT_PE: u16 = 1 << 2;
const PORT_LSDA: u16 = 1 << 8;
const PORT_PR: u16 = 1 << 9;

// Link pointers
const TERMINATE: u32 = 1;
const QH: u32 = 2;
const DEPTH: u32 = 4;

// Transfer descriptor (TD) status
const ACTIVE: u32 = 1 << 23;
const ERRORS: u32 = (1 << 22) | (1 << 21) | (1 << 20) | (1 << 18) | (1 << 17);
const LOW_SPEED: u32 = 1 << 26;
const SPD: u32 = 1 << 29;
const CERR: u32 = 3 << 27;

const PID_SETUP: u32 = 0x2d;
const PID_IN: u32 = 0x69;
const PID_OUT: u32 = 0xe1;

struct Ctl {
    io: u16,
    qh_async: *mut u32,
    qh_int: [*mut u32; INTS],
    td_int: [*mut u32; INTS],
    toggle_int: [bool; INTS],
    used_int: [bool; INTS],
    tds: *mut u32,
    ports: usize,
}

struct Ctls {
    list: [Ctl; MAX],
    count: usize,
}

static CTLS: AppState<Ctls> = AppState::new(unsafe { core::mem::zeroed() });

fn td(c: &Ctl, n: usize) -> *mut u32 {
    unsafe { c.tds.add(n * 8) }
}

fn token(pid: u32, dev: &Dev, ep: u8, toggle: bool, len: usize) -> u32 {
    let maxlen = if len == 0 { 0x7ff } else { (len - 1) as u32 };
    pid | (dev.addr as u32) << 8 | (ep as u32) << 15 | (toggle as u32) << 19 | maxlen << 21
}

fn status(dev: &Dev, short: bool) -> u32 {
    ACTIVE | CERR | if dev.speed == SPEED_LOW { LOW_SPEED } else { 0 } | if short { SPD } else { 0 }
}

fn set_td(t: *mut u32, link: u32, status: u32, token: u32, buf: u32) {
    wr(t, link);
    wr(unsafe { t.add(1) }, status);
    wr(unsafe { t.add(2) }, token);
    wr(unsafe { t.add(3) }, buf);
}

fn actual(t: *mut u32) -> usize {
    ((rd(unsafe { t.add(1) }) + 1) & 0x7ff) as usize
}

fn wanted(t: *mut u32) -> usize {
    (((rd(unsafe { t.add(2) }) >> 21) + 1) & 0x7ff) as usize
}

/// Run TDs 0..n, chained, until done, an error or a short packet.
/// Returns how many TDs ran.
fn run(c: &Ctl, n: usize, msecs: u32) -> Result<usize, ()> {
    for k in 0..n {
        let next = if k + 1 < n { phys(td(c, k + 1)) | DEPTH } else { TERMINATE };
        wr(td(c, k), next);
    }

    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    wr(unsafe { c.qh_async.add(1) }, phys(td(c, 0)));

    let mut result = Err(());

    wait_for(msecs, || {
        for k in 0..n {
            let t = td(c, k);
            let st = rd(unsafe { t.add(1) });

            if st & ACTIVE != 0 {
                return false;
            }

            if st & ERRORS != 0 {
                result = Err(());
                return true;
            }

            let input = rd(unsafe { t.add(2) }) & 0xff == PID_IN;

            if input && actual(t) < wanted(t) && k + 1 < n {
                result = Ok(k + 1);
                return true;
            }
        }

        result = Ok(n);
        true
    });

    // The controller writes the QH after the TDs: let it finish before
    // the QH is given the next TDs, or it would write over them
    let element = unsafe { c.qh_async.add(1) };

    if !wait_for(5, || rd(element) & TERMINATE != 0) {
        wait_frames(c, 2);
    }

    // Stop the queue, whatever is left in it
    wr(element, TERMINATE);
    result
}

fn wait_frames(c: &Ctl, n: u16) {
    let start = inw(c.io + FRNUM);
    wait_for(10, || inw(c.io + FRNUM).wrapping_sub(start) & 0x7ff >= n);
}

/// TDs for data, one per packet, from TD first. Returns the TDs used.
fn data_tds(c: &Ctl, first: usize, dev: &Dev, ep: u8, mps: usize, input: bool, mut toggle: bool, data: *mut u8, len: usize) -> Option<usize> {
    let pid = if input { PID_IN } else { PID_OUT };
    let mut n = 0;
    let mut at = 0;

    while at < len {
        let k = (len - at).min(mps);

        if first + n >= TDS - 1 {
            return None;
        }

        set_td(td(c, first + n), 0, status(dev, input), token(pid, dev, ep, toggle, k), phys(data) + at as u32);
        toggle = !toggle;
        at += k;
        n += 1;
    }

    Some(n)
}

fn sum(c: &Ctl, from: usize, to: usize) -> usize {
    (from..to).map(|k| actual(td(c, k))).sum()
}

pub fn control(i: usize, dev: &Dev, setup: *mut u8, data: *mut u8, len: usize, input: bool) -> Result<usize, ()> {
    let c = &CTLS.get().list[i];

    set_td(td(c, 0), 0, status(dev, false), token(PID_SETUP, dev, 0, false, 8), phys(setup));
    let n = data_tds(c, 1, dev, 0, dev.mps0 as usize, input, true, data, len).ok_or(())?;
    let ran = run(c, 1 + n, 2000)?;
    let got = sum(c, 1, ran.min(1 + n));

    // The status stage, in the other direction
    let pid = if input && len > 0 { PID_OUT } else { PID_IN };
    set_td(td(c, 0), 0, status(dev, false), token(pid, dev, 0, true, 0), 0);
    run(c, 1, 2000)?;

    Ok(got)
}

pub fn bulk(i: usize, dev: &Dev, ep: &mut Ep, input: bool, data: *mut u8, len: usize) -> Result<usize, ()> {
    // As many packets at a time as there are TDs: small ones need more
    let most = ep.mps.max(8) as usize * 64;
    let mut done = 0;

    while done < len {
        let want = (len - done).min(most);
        let got = bulk_part(i, dev, ep, input, unsafe { data.add(done) }, want)?;
        done += got;

        if got < want {
            break;
        }
    }

    Ok(done)
}

fn bulk_part(i: usize, dev: &Dev, ep: &mut Ep, input: bool, data: *mut u8, len: usize) -> Result<usize, ()> {
    let c = &CTLS.get().list[i];
    let n = data_tds(c, 0, dev, ep.num, ep.mps.max(8) as usize, input, ep.toggle, data, len).ok_or(())?;
    let ran = run(c, n, super::BULK_MSECS);

    // The toggle flips for each packet that went through
    let went = (0..n).filter(|&k| rd(unsafe { td(c, k).add(1) }) & (ACTIVE | ERRORS) == 0).count();
    ep.toggle ^= went % 2 == 1;

    let ran = ran?;
    Ok(sum(c, 0, ran))
}

fn arm_int(c: &Ctl, slot: usize) {
    let t = c.td_int[slot];
    let tok = rd(unsafe { t.add(2) }) & !(1 << 19);
    wr(unsafe { t.add(2) }, tok | (c.toggle_int[slot] as u32) << 19);
    wr(unsafe { t.add(1) }, ACTIVE | CERR | (rd(unsafe { t.add(1) }) & LOW_SPEED));
    wr(unsafe { c.qh_int[slot].add(1) }, phys(t));
}

pub fn int_add(i: usize, dev: &Dev, ep: u8, mps: u16, buf: *mut u8) -> Option<usize> {
    let c = &mut CTLS.get().list[i];
    let slot = c.used_int.iter().position(|&u| !u)?;
    let t = c.td_int[slot];
    set_td(t, TERMINATE, status(dev, false), token(PID_IN, dev, ep, false, mps as usize), phys(buf));
    c.toggle_int[slot] = false;
    c.used_int[slot] = true;
    arm_int(c, slot);
    Some(slot)
}

pub fn int_remove(i: usize, slot: usize) {
    let c = &mut CTLS.get().list[i];
    wr(unsafe { c.qh_int[slot].add(1) }, TERMINATE);
    wr(unsafe { c.td_int[slot].add(1) }, 0);
    c.used_int[slot] = false;
}

pub fn count() -> usize {
    CTLS.get().count
}

pub fn ports(i: usize) -> usize {
    CTLS.get().list[i].ports
}

/// What changed on a port, or what's on it when all: see usb::port_event
pub fn check_port(i: usize, port: usize, all: bool) -> Option<Option<u8>> {
    let io = CTLS.get().list[i].io;
    let reg = io + PORTSC + 2 * port as u16;
    let st = inw(reg);

    if st & PORT_CSC == 0 && !all {
        return None;
    }

    // Writing the change bits back clears them
    outw(st & (PORT_CSC | PORT_PEDC | PORT_PE), reg);

    if st & PORT_CCS == 0 {
        return Some(None);
    }

    Some(reset_port(io, port))
}

/// A report, if one came in, and the TD again for the next
pub fn int_poll(i: usize, slot: usize) -> Option<Result<usize, ()>> {
    let c = &mut CTLS.get().list[i];
    let t = c.td_int[slot];
    let st = rd(unsafe { t.add(1) });

    // Done, and the controller done with the QH too
    if st & ACTIVE != 0 || rd(unsafe { c.qh_int[slot].add(1) }) & TERMINATE == 0 {
        return None;
    }

    let result = if st & ERRORS != 0 {
        Err(())
    } else {
        c.toggle_int[slot] = !c.toggle_int[slot];
        Ok(actual(t))
    };

    arm_int(c, slot);
    Some(result)
}

fn reset_port(io: u16, port: usize) -> Option<u8> {
    let reg = io + PORTSC + 2 * port as u16;

    if inw(reg) & PORT_CCS == 0 {
        return None;
    }

    outw(PORT_PR, reg);
    sleep(50);
    outw(0, reg);
    sleep(10);

    // Enable it, which also clears the change bits
    let enabled = wait_for(200, || {
        let st = inw(reg);
        st & PORT_CCS == 0 || {
            if st & PORT_PE == 0 {
                outw(st | PORT_PE, reg);
            }
            st & PORT_PE != 0
        }
    });

    let st = inw(reg);
    (enabled && st & PORT_CCS != 0).then(|| if st & PORT_LSDA != 0 { SPEED_LOW } else { SPEED_FULL })
}

pub fn init(d: PciDev) {
    let ctls = CTLS.get();

    if ctls.count == MAX {
        return;
    }

    let io = (d.bar(4) & 0xfffc) as u16;

    if io == 0 {
        return;
    }

    d.enable();

    // Take the controller from the BIOS, which may use it for a PS/2
    // keyboard it fakes
    d.write16(0xc0, 0x8f00);

    outw(0, io + USBCMD);
    outw(CMD_GRESET, io + USBCMD);
    sleep(20);
    outw(0, io + USBCMD);
    outw(CMD_HCRESET, io + USBCMD);

    if !wait_for(100, || inw(io + USBCMD) & CMD_HCRESET == 0) {
        krn_print!("USB: UHCI does not reset\n");
        return;
    }

    let frames = dma_alloc(4096, 4096) as *mut u32;
    let qhs = dma_alloc(16 * (INTS + 1), 16) as *mut u32;
    let tds = dma_alloc(32 * (TDS + INTS), 16) as *mut u32;

    if frames.is_null() || qhs.is_null() || tds.is_null() {
        return;
    }

    let i = ctls.count;
    let c = &mut ctls.list[i];
    c.io = io;
    c.tds = tds;
    c.qh_async = unsafe { qhs.add(4 * INTS) };
    c.used_int = [false; INTS];

    // Each frame: the QHs of the keyboards and mice, then the async one
    for k in 0..INTS {
        c.qh_int[k] = unsafe { qhs.add(4 * k) };
        c.td_int[k] = unsafe { tds.add(8 * (TDS + k)) };
        let next = if k + 1 < INTS { phys(unsafe { qhs.add(4 * (k + 1)) }) } else { phys(c.qh_async) };
        wr(c.qh_int[k], next | QH);
        wr(unsafe { c.qh_int[k].add(1) }, TERMINATE);
    }

    wr(c.qh_async, TERMINATE);
    wr(unsafe { c.qh_async.add(1) }, TERMINATE);

    for f in 0..1024 {
        wr(unsafe { frames.add(f) }, phys(c.qh_int[0]) | QH);
    }

    outw(0, io + USBINTR);
    outw(0, io + FRNUM);
    outl(phys(frames), io + FRBASEADD);
    outw(0xffff, io + USBSTS);
    outw(CMD_RUN | CMD_CF | CMD_MAXP, io + USBCMD);
    ctls.count += 1;

    krn_print!("USB: UHCI at %04x\n", io as u32);

    // Two ports, or more where the bit that always reads 1 says so
    c.ports = 2;

    while c.ports < 8 {
        let st = inw(io + PORTSC + 2 * c.ports as u16);

        if st == 0xffff || st & 0x80 == 0 {
            break;
        }

        c.ports += 1;
    }
}
