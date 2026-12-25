// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/usb/ohci.rs - OHCI controllers, USB 1.1 of SiS, ALi, NEC...
//
// One endpoint descriptor (ED) for control and one for bulk transfers,
// given the transfer descriptors (TDs) of one transfer at a time, then one
// for each keyboard or mouse, in every slot of the interrupt table.

use super::{dma_alloc, phys, rd, sleep, wait_for, wr, Dev, Ep, SPEED_FULL, SPEED_LOW};
use crate::kernel::pci::PciDev;
use crate::krn_print;
use crate::os::AppState;

/// Some chipsets have five
const MAX: usize = 6;
const INTS: usize = 4;
const TDS: usize = 4;

// Registers, as offsets in words
const CONTROL: usize = 1;
const COMMAND_STATUS: usize = 2;
const INTERRUPT_STATUS: usize = 3;
const INTERRUPT_DISABLE: usize = 5;
const HCCA: usize = 6;
const CONTROL_HEAD: usize = 8;
const BULK_HEAD: usize = 10;
const FM_INTERVAL: usize = 13;
const PERIODIC_START: usize = 16;
const RH_DESCRIPTOR_A: usize = 18;
const RH_STATUS: usize = 20;
const RH_PORT: usize = 21;

const CTL_IR: u32 = 1 << 8;
const CMD_RESET: u32 = 1 << 0;
const CMD_CLF: u32 = 1 << 1;
const CMD_BLF: u32 = 1 << 2;
const CMD_OCR: u32 = 1 << 3;

const PORT_CCS: u32 = 1 << 0;
const PORT_PES: u32 = 1 << 1;
const PORT_PRS: u32 = 1 << 4;
const PORT_PPS: u32 = 1 << 8;
const PORT_LSDA: u32 = 1 << 9;
const PORT_CSC: u32 = 1 << 16;
const PORT_PRSC: u32 = 1 << 20;

// TD control
const ROUNDING: u32 = 1 << 18;
const DP_SETUP: u32 = 0 << 19;
const DP_OUT: u32 = 1 << 19;
const DP_IN: u32 = 2 << 19;
const NO_INTERRUPT: u32 = 7 << 21;
const TOGGLE_0: u32 = 2 << 24;
const TOGGLE_1: u32 = 3 << 24;
const CC_NOT_ACCESSED: u32 = 0xf << 28;

const HALTED: u32 = 1;
const CARRY: u32 = 2;

struct Ctl {
    regs: *mut u32,
    ed_control: *mut u32,
    ed_bulk: *mut u32,
    tds: *mut u32,
    ed_int: [*mut u32; INTS],
    td_int: [*mut u32; INTS],
    dummy_int: [*mut u32; INTS],
    buf_int: [*mut u8; INTS],
    len_int: [usize; INTS],
    used_int: [bool; INTS],
    ports: usize,
}

struct Ctls {
    list: [Ctl; MAX],
    count: usize,
}

static CTLS: AppState<Ctls> = AppState::new(unsafe { core::mem::zeroed() });

fn reg(c: &Ctl, r: usize) -> *mut u32 {
    unsafe { c.regs.add(r) }
}

fn td(c: &Ctl, n: usize) -> *mut u32 {
    unsafe { c.tds.add(n * 4) }
}

fn at(p: *mut u32, k: usize) -> *mut u32 {
    unsafe { p.add(k) }
}

fn ed_control(dev: &Dev, ep: u8, mps: u16) -> u32 {
    dev.addr as u32 | (ep as u32) << 7 | ((dev.speed == SPEED_LOW) as u32) << 13 | (mps as u32) << 16
}

fn set_td(t: *mut u32, control: u32, buf: u32, len: usize, next: u32) {
    wr(t, control | CC_NOT_ACCESSED | NO_INTERRUPT | ROUNDING);
    wr(at(t, 1), if len == 0 { 0 } else { buf });
    wr(at(t, 2), next);
    wr(at(t, 3), if len == 0 { 0 } else { buf + len as u32 - 1 });
}

/// The bytes a TD moved, from where its buffer pointer stopped
fn moved(t: *mut u32, buf: u32, len: usize) -> usize {
    let cbp = rd(at(t, 1));
    if cbp == 0 { len } else { (cbp - buf) as usize }
}

fn cc(t: *mut u32) -> u32 {
    rd(t) >> 28
}

/// Run TDs 0..n on an ED, TD n is the empty tail
fn run(c: &Ctl, ed: *mut u32, control: u32, carry: bool, n: usize, start: u32, msecs: u32) -> Result<(), ()> {
    let tail = td(c, n);
    wr(tail, 0);
    wr(at(tail, 2), 0);

    wr(ed, control);
    wr(at(ed, 1), phys(tail));
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    wr(at(ed, 2), phys(td(c, 0)) | if carry { CARRY } else { 0 });
    wr(reg(c, COMMAND_STATUS), start);

    let done = wait_for(msecs, || {
        let head = rd(at(ed, 2));
        head & HALTED != 0 || head & !0xf == phys(tail)
    });

    let failed = rd(at(ed, 2)) & HALTED != 0 || (0..n).any(|k| cc(td(c, k)) != 0);

    // Empty the ED again, which also clears a halt
    wr(at(ed, 2), phys(tail) | (rd(at(ed, 2)) & CARRY));

    (done && !failed).then_some(()).ok_or(())
}

pub fn control(i: usize, dev: &Dev, setup: *mut u8, data: *mut u8, len: usize, input: bool) -> Result<usize, ()> {
    let c = &CTLS.get().list[i];
    let dp = if input { DP_IN } else { DP_OUT };
    let status_dp = if input && len > 0 { DP_OUT } else { DP_IN };
    let mut n = 0;

    set_td(td(c, 0), DP_SETUP | TOGGLE_0, phys(setup), 8, phys(td(c, 1)));
    n += 1;

    if len > 0 {
        set_td(td(c, 1), dp | TOGGLE_1, phys(data), len, phys(td(c, 2)));
        n += 1;
    }

    set_td(td(c, n), status_dp | TOGGLE_1, 0, 0, phys(td(c, n + 1)));
    n += 1;

    run(c, c.ed_control, ed_control(dev, 0, dev.mps0), false, n, CMD_CLF, 2000)?;

    Ok(if len > 0 { moved(td(c, 1), phys(data), len) } else { 0 })
}

pub fn bulk(i: usize, dev: &Dev, ep: &mut Ep, input: bool, data: *mut u8, len: usize) -> Result<usize, ()> {
    let c = &CTLS.get().list[i];
    let dp = if input { DP_IN } else { DP_OUT };

    // The toggle comes from the ED, which keeps it from one TD to the next
    set_td(td(c, 0), dp, phys(data), len, phys(td(c, 1)));
    let result = run(c, c.ed_bulk, ed_control(dev, ep.num, ep.mps.max(8)), ep.toggle, 1, CMD_BLF, super::BULK_MSECS);
    ep.toggle = rd(at(c.ed_bulk, 2)) & CARRY != 0;

    result.map(|_| moved(td(c, 0), phys(data), len))
}

fn arm_int(c: &Ctl, slot: usize) {
    let (ed, t, dummy) = (c.ed_int[slot], c.td_int[slot], c.dummy_int[slot]);

    set_td(t, DP_IN, phys(c.buf_int[slot]), c.len_int[slot], phys(dummy));
    wr(at(ed, 1), phys(dummy));
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    wr(at(ed, 2), phys(t) | (rd(at(ed, 2)) & CARRY));
}

pub fn int_add(i: usize, dev: &Dev, ep: u8, mps: u16, buf: *mut u8) -> Option<usize> {
    let c = &mut CTLS.get().list[i];
    let slot = c.used_int.iter().position(|&u| !u)?;
    c.buf_int[slot] = buf;
    c.len_int[slot] = mps as usize;
    wr(c.ed_int[slot], ed_control(dev, ep, mps));
    arm_int(c, slot);
    c.used_int[slot] = true;
    Some(slot)
}

pub fn int_remove(i: usize, slot: usize) {
    let c = &mut CTLS.get().list[i];
    let ed = c.ed_int[slot];

    // Skipped, then empty
    wr(ed, rd(ed) | 1 << 14);
    sleep(2);
    wr(at(ed, 2), phys(c.dummy_int[slot]));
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
    let c = &CTLS.get().list[i];
    let r = reg(c, RH_PORT + port);
    let st = rd(r);

    if st & PORT_CSC == 0 && !all {
        return None;
    }

    wr(r, PORT_CSC);

    if st & PORT_CCS == 0 {
        return Some(None);
    }

    Some(reset_port(c, port))
}

/// A report, if one came in, and the TD again for the next
pub fn int_poll(i: usize, slot: usize) -> Option<Result<usize, ()>> {
    let c = &CTLS.get().list[i];
    let ed = c.ed_int[slot];
    let head = rd(at(ed, 2));

    if head & HALTED == 0 && head & !0xf != phys(c.dummy_int[slot]) {
        return None;
    }

    let t = c.td_int[slot];
    let result = if head & HALTED != 0 || cc(t) != 0 { Err(()) } else { Ok(moved(t, phys(c.buf_int[slot]), c.len_int[slot])) };

    wr(at(ed, 2), head & !HALTED);
    arm_int(c, slot);
    Some(result)
}

fn reset_port(c: &Ctl, port: usize) -> Option<u8> {
    let r = reg(c, RH_PORT + port);

    if rd(r) & PORT_CCS == 0 {
        return None;
    }

    wr(r, PORT_PRS);

    if !wait_for(100, || rd(r) & PORT_PRSC != 0) {
        return None;
    }

    wr(r, PORT_PRSC | PORT_CSC);
    sleep(10);

    let st = rd(r);
    (st & PORT_CCS != 0 && st & PORT_PES != 0).then(|| if st & PORT_LSDA != 0 { SPEED_LOW } else { SPEED_FULL })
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

    let regs = (bar & !0xf) as *mut u32;
    let hcca = dma_alloc(256, 256) as *mut u32;
    let eds = dma_alloc(16 * (2 + INTS), 16) as *mut u32;
    let tds = dma_alloc(16 * (TDS + 2 * INTS), 16) as *mut u32;

    if hcca.is_null() || eds.is_null() || tds.is_null() {
        return;
    }

    let i = ctls.count;
    let c = &mut ctls.list[i];
    c.regs = regs;

    // Take the controller from the BIOS, which may fake a PS/2 keyboard
    if rd(reg(c, CONTROL)) & CTL_IR != 0 {
        wr(reg(c, COMMAND_STATUS), CMD_OCR);

        if !wait_for(1000, || rd(reg(c, CONTROL)) & CTL_IR == 0) {
            krn_print!("USB: the BIOS keeps OHCI\n");
        }
    }

    let interval = rd(reg(c, FM_INTERVAL)) & 0x3fff;
    let interval = if interval == 0 { 0x2edf } else { interval };

    wr(reg(c, COMMAND_STATUS), CMD_RESET);

    if !wait_for(50, || rd(reg(c, COMMAND_STATUS)) & CMD_RESET == 0) {
        krn_print!("USB: OHCI does not reset\n");
        return;
    }

    c.ed_control = eds;
    c.ed_bulk = at(eds, 4);
    c.tds = tds;
    c.used_int = [false; INTS];

    // The EDs of the keyboards and mice, chained, skipped until used
    for k in 0..INTS {
        c.ed_int[k] = at(eds, 4 * (2 + k));
        c.td_int[k] = at(tds, 4 * (TDS + 2 * k));
        c.dummy_int[k] = at(tds, 4 * (TDS + 2 * k + 1));
        wr(c.ed_int[k], 1 << 14);
        wr(at(c.ed_int[k], 1), phys(c.dummy_int[k]));
        wr(at(c.ed_int[k], 2), phys(c.dummy_int[k]));
        wr(at(c.ed_int[k], 3), if k + 1 < INTS { phys(at(eds, 4 * (3 + k))) } else { 0 });
    }

    for k in 0..32 {
        wr(at(hcca, k), phys(c.ed_int[0]));
    }

    for ed in [c.ed_control, c.ed_bulk] {
        wr(ed, 1 << 14);
        wr(at(ed, 1), phys(td(c, 0)));
        wr(at(ed, 2), phys(td(c, 0)));
        wr(at(ed, 3), 0);
    }

    wr(reg(c, HCCA), phys(hcca));
    wr(reg(c, CONTROL_HEAD), phys(c.ed_control));
    wr(reg(c, BULK_HEAD), phys(c.ed_bulk));
    wr(reg(c, INTERRUPT_DISABLE), 0xc000_007f);
    wr(reg(c, INTERRUPT_STATUS), 0xffff_ffff);
    wr(reg(c, FM_INTERVAL), (1 << 31) | ((interval - 210) * 6 / 7) << 16 | interval);
    wr(reg(c, PERIODIC_START), interval * 9 / 10);

    // Operational, with the periodic, control and bulk lists
    wr(reg(c, CONTROL), 3 | 1 << 2 | 1 << 4 | 1 << 5 | 2 << 6);

    let desc = rd(reg(c, RH_DESCRIPTOR_A));
    let ports = (desc & 0xff).min(15) as usize;

    wr(reg(c, RH_STATUS), 1 << 16);

    for p in 0..ports {
        wr(reg(c, RH_PORT + p), PORT_PPS);
    }

    sleep(((desc >> 24) * 2).max(20));
    c.ports = ports;
    ctls.count += 1;

    krn_print!("USB: OHCI with %u ports\n", ports as u32);
}
