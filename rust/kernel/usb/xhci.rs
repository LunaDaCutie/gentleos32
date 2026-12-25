// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/usb/xhci.rs - xHCI, the USB 3 controller
//
// Kept basic like the others: polled, without interrupts. A ring of
// commands, a ring of events, and a ring for each endpoint in use. The
// controller gives the devices their addresses itself, and talks to the
// USB 1.1 devices behind USB 2.0 hubs (their transaction translators).

use super::{phys, rd, sleep, wait_for, wr, Dev, SPEED_FULL, SPEED_HIGH, SPEED_LOW, SPEED_SUPER};
use crate::kernel::cpu::Lock;
use crate::kernel::pci::PciDev;
use crate::krn_print;
use crate::os::AppState;

/// Controllers, devices on each, TRBs in a ring (the last links back to
/// the first), events, and rings for each device: endpoint 0 and 3 more
const MAX: usize = 2;
const SLOTS: usize = 16;
const RING: usize = 32;
const EVENTS: usize = 64;
const RINGS: usize = 4;
const PORTS_MAX: usize = 64;

// Operational registers
const USBCMD: usize = 0x00;
const USBSTS: usize = 0x04;
const CRCR: usize = 0x18;
const DCBAAP: usize = 0x30;
const CONFIG: usize = 0x38;
const PORTSC: usize = 0x400;

const CMD_RUN: u32 = 1 << 0;
const CMD_RESET: u32 = 1 << 1;
const STS_HALTED: u32 = 1 << 0;
const STS_NOT_READY: u32 = 1 << 11;

const PORT_CONNECTED: u32 = 1 << 0;
const PORT_ENABLED: u32 = 1 << 1;
const PORT_RESET: u32 = 1 << 4;
const PORT_POWER: u32 = 1 << 9;
const PORT_CONNECT_CHANGE: u32 = 1 << 17;
const PORT_RESET_CHANGE: u32 = 1 << 21;
/// All the bits cleared by writing 1
const PORT_CHANGES: u32 = 0x7f << 17;
/// The bits kept when writing, the others would change something
const PORT_KEEP: u32 = 0x4f00_ffe9 & !PORT_ENABLED;

// TRB types
const TRB_NORMAL: u32 = 1;
const TRB_SETUP: u32 = 2;
const TRB_DATA: u32 = 3;
const TRB_STATUS: u32 = 4;
const TRB_LINK: u32 = 6;
const TRB_ENABLE_SLOT: u32 = 9;
const TRB_DISABLE_SLOT: u32 = 10;
const TRB_ADDRESS: u32 = 11;
const TRB_CONFIGURE: u32 = 12;
const TRB_EVALUATE: u32 = 13;
const TRB_RESET_EP: u32 = 14;
const TRB_STOP_EP: u32 = 15;
const TRB_SET_DEQUEUE: u32 = 16;
const EVENT_TRANSFER: u32 = 32;
const EVENT_COMMAND: u32 = 33;

const TRB_ISP: u32 = 1 << 2;
const TRB_IOC: u32 = 1 << 5;
const TRB_IDT: u32 = 1 << 6;
const TRB_IN: u32 = 1 << 16;

const CC_SUCCESS: u8 = 1;
const CC_SHORT: u8 = 13;

#[derive(Clone, Copy)]
struct Ring {
    trbs: *mut u32,
    idx: usize,
    cycle: bool,
}

impl Ring {
    const NONE: Ring = Ring { trbs: core::ptr::null_mut(), idx: 0, cycle: true };

    fn reset(&mut self) {
        unsafe { core::ptr::write_bytes(self.trbs, 0, RING * 4) };
        self.idx = 0;
        self.cycle = true;
    }

    /// Where the controller goes on, with its cycle bit
    fn ptr(&self) -> u32 {
        phys(unsafe { self.trbs.add(self.idx * 4) }) | self.cycle as u32
    }

    /// Add a TRB, its cycle bit last. Returns where it is.
    fn push(&mut self, d0: u32, d1: u32, d2: u32, d3: u32) -> u32 {
        let t = unsafe { self.trbs.add(self.idx * 4) };
        wr(t, d0);
        wr(unsafe { t.add(1) }, d1);
        wr(unsafe { t.add(2) }, d2);
        wr(unsafe { t.add(3) }, d3 | self.cycle as u32);
        self.idx += 1;

        if self.idx == RING - 1 {
            let link = unsafe { self.trbs.add(self.idx * 4) };
            wr(link, phys(self.trbs));
            wr(unsafe { link.add(1) }, 0);
            wr(unsafe { link.add(2) }, 0);
            wr(unsafe { link.add(3) }, TRB_LINK << 10 | 2 | self.cycle as u32);
            self.idx = 0;
            self.cycle = !self.cycle;
        }

        phys(t)
    }
}

/// What came back for the transfers on an endpoint
#[derive(Clone, Copy)]
struct EpState {
    done: Option<u8>,
    residual: u32,
    last: u32,
    len: u32,
    buf: u32,
    /// A report failed, see revive
    failed: bool,
}

const EP_NONE: EpState = EpState { done: None, residual: 0, last: 0, len: 0, buf: 0, failed: false };

#[derive(Clone, Copy)]
struct Slot {
    /// The device's context, written by the controller, and the one given
    /// to it with the commands
    out: *mut u8,
    inp: *mut u8,
    rings: [Ring; RINGS],
    /// The endpoint (its DCI) of each ring, 0 when free
    dcis: [u8; RINGS],
    route: u32,
    root_port: u8,
    depth: u8,
    speed: u8,
    tt: (u8, u8),
    eps: [EpState; 32],
}

const SLOT_NONE: Slot = Slot {
    out: core::ptr::null_mut(),
    inp: core::ptr::null_mut(),
    rings: [Ring::NONE; RINGS],
    dcis: [0; RINGS],
    route: 0,
    root_port: 0,
    depth: 0,
    speed: 0,
    tt: (0, 0),
    eps: [EP_NONE; 32],
};

/// The slots, kept on the heap: the kernel must fit below 640 KB
#[derive(Clone, Copy)]
struct Slots(*mut Slot);

impl core::ops::Index<usize> for Slots {
    type Output = Slot;

    fn index(&self, n: usize) -> &Slot {
        unsafe { &*self.0.add(n) }
    }
}

impl core::ops::IndexMut<usize> for Slots {
    fn index_mut(&mut self, n: usize) -> &mut Slot {
        unsafe { &mut *self.0.add(n) }
    }
}

struct Ctl {
    op: *mut u8,
    /// Interrupter 0, which has the event ring
    ir: *mut u8,
    db: *mut u32,
    csz: usize,
    ports: usize,
    /// The USB 3 ports, which need no reset
    usb3: u64,
    slots_max: usize,
    dcbaa: *mut u32,
    cmd: Ring,
    events: *mut u32,
    event_idx: usize,
    event_cycle: bool,
    cmd_done: Option<(u8, u8)>,
    slots: Slots,
}

const CTL_NONE: Ctl = Ctl {
    op: core::ptr::null_mut(),
    ir: core::ptr::null_mut(),
    db: core::ptr::null_mut(),
    csz: 32,
    ports: 0,
    usb3: 0,
    slots_max: 0,
    dcbaa: core::ptr::null_mut(),
    cmd: Ring::NONE,
    events: core::ptr::null_mut(),
    event_idx: 0,
    event_cycle: true,
    cmd_done: None,
    slots: Slots(core::ptr::null_mut()),
};

struct Ctls {
    list: [Ctl; MAX],
    count: usize,
}

static CTLS: AppState<Ctls> = AppState::new(Ctls { list: [CTL_NONE; MAX], count: 0 });

fn ctl(i: usize) -> &'static mut Ctl {
    &mut CTLS.get().list[i]
}

fn reg(base: *mut u8, offset: usize) -> *mut u32 {
    unsafe { base.add(offset) as *mut u32 }
}

/// Zeroed memory from the heap, aligned, never freed (no paging, so its
/// address is the physical one)
fn alloc(size: usize, align: usize) -> *mut u32 {
    let p = unsafe { crate::base::heap::heap_alloc(size + align, c"xHCI".as_ptr() as *const u8, 0) };

    if p.is_null() {
        krn_print!("USB: out of memory for xHCI\n");
        return core::ptr::null_mut();
    }

    ((p as usize + align - 1) & !(align - 1)) as *mut u32
}

/// A context of the device (0 the slot, then the endpoints by DCI), or of
/// the input (0 the flags, 1 the slot, then the endpoints)
fn ctx(base: *mut u8, csz: usize, n: usize) -> *mut u32 {
    unsafe { base.add(n * csz) as *mut u32 }
}

fn at(p: *mut u32, n: usize) -> *mut u32 {
    unsafe { p.add(n) }
}

/// Read the events: commands and transfers done. Called by the waits, and
/// by the timer for the keyboards and mice.
fn events(c: &mut Ctl) {
    let _lock = Lock::new();
    let mut moved = false;

    loop {
        let t = at(c.events, c.event_idx * 4);
        let d3 = rd(at(t, 3));

        if (d3 & 1 != 0) != c.event_cycle {
            break;
        }

        let (d0, d2) = (rd(t), rd(at(t, 2)));
        let code = (d2 >> 24) as u8;
        let slot = (d3 >> 24) as usize;

        match (d3 >> 10) & 0x3f {
            EVENT_COMMAND => c.cmd_done = Some((code, slot as u8)),
            EVENT_TRANSFER if slot <= SLOTS => {
                let ep = &mut c.slots[slot].eps[((d3 >> 16) & 0x1f) as usize];

                // A short data stage, the status stage comes next
                if code == CC_SHORT && d0 != ep.last {
                    ep.residual = d2 & 0xff_ffff;
                } else {
                    if code == CC_SHORT {
                        ep.residual = d2 & 0xff_ffff;
                    }

                    ep.done = Some(code);
                }
            }
            _ => {}
        }

        c.event_idx += 1;

        if c.event_idx == EVENTS {
            c.event_idx = 0;
            c.event_cycle = !c.event_cycle;
        }

        moved = true;
    }

    if moved {
        wr(reg(c.ir, 0x18), phys(at(c.events, c.event_idx * 4)) | 8);
        wr(reg(c.ir, 0x1c), 0);
    }
}

/// Run a command, returns the slot of its answer
fn command(i: usize, d0: u32, d3: u32) -> Option<u8> {
    let c = ctl(i);
    c.cmd_done = None;
    c.cmd.push(d0, 0, 0, d3);
    wr(c.db, 0);

    wait_for(1000, || {
        events(ctl(i));
        ctl(i).cmd_done.is_some()
    });

    match ctl(i).cmd_done {
        Some((CC_SUCCESS, slot)) => Some(slot),
        Some((code, _)) => {
            krn_print!("USB: xHCI command %u failed, code %u\n", (d3 >> 10) & 0x3f, code as u32);
            None
        }
        None => {
            krn_print!("USB: xHCI command %u does not finish\n", (d3 >> 10) & 0x3f);
            None
        }
    }
}

fn ring_of(i: usize, slot: usize, dci: usize) -> Option<usize> {
    ctl(i).slots[slot].dcis.iter().position(|&d| d as usize == dci)
}

/// After an error or a transfer that does not finish: the endpoint goes on
/// after what was left
fn recover(i: usize, slot: usize, dci: usize, halted: bool) {
    let target = (dci as u32) << 16 | (slot as u32) << 24;
    let _ = command(i, 0, if halted { TRB_RESET_EP } else { TRB_STOP_EP } << 10 | target);

    if let Some(r) = ring_of(i, slot, dci) {
        let ptr = ctl(i).slots[slot].rings[r].ptr();
        let _ = command(i, ptr, TRB_SET_DEQUEUE << 10 | target);
    }
}

/// Queue TRBs on an endpoint and wait for the last. Returns the bytes not
/// transferred.
fn transfer(i: usize, slot: usize, dci: usize, trbs: &[[u32; 4]], msecs: u32) -> Result<u32, ()> {
    let Some(r) = ring_of(i, slot, dci) else {
        return Err(());
    };

    let s = &mut ctl(i).slots[slot];
    s.eps[dci].done = None;
    s.eps[dci].residual = 0;

    let mut last = 0;

    for t in trbs {
        last = s.rings[r].push(t[0], t[1], t[2], t[3]);
    }

    s.eps[dci].last = last;
    wr(at(ctl(i).db, slot), dci as u32);

    wait_for(msecs, || {
        events(ctl(i));
        ctl(i).slots[slot].eps[dci].done.is_some()
    });

    let ep = ctl(i).slots[slot].eps[dci];

    match ep.done {
        Some(CC_SUCCESS) | Some(CC_SHORT) => Ok(ep.residual),
        Some(_) => {
            recover(i, slot, dci, true);
            Err(())
        }
        None => {
            recover(i, slot, dci, false);
            Err(())
        }
    }
}

pub fn control(i: usize, dev: &Dev, setup: *mut u8, data: *mut u8, len: usize, input: bool) -> Result<usize, ()> {
    let s = unsafe { core::slice::from_raw_parts(setup, 8) };
    let d0 = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
    let d1 = u32::from_le_bytes([s[4], s[5], s[6], s[7]]);
    let dir = if input { TRB_IN } else { 0 };

    let mut trbs = [[0u32; 4]; 3];
    let mut n = 0;

    let kind = if len == 0 { 0 } else if input { 3 } else { 2 };
    trbs[n] = [d0, d1, 8, TRB_SETUP << 10 | TRB_IDT | kind << 16];
    n += 1;

    if len > 0 {
        trbs[n] = [phys(data), 0, len as u32, TRB_DATA << 10 | TRB_ISP | dir];
        n += 1;
    }

    // The status stage goes the other way, in when there's no data
    let status_in = if len > 0 && input { 0 } else { TRB_IN };
    trbs[n] = [0, 0, 0, TRB_STATUS << 10 | TRB_IOC | status_in];
    n += 1;

    let residual = transfer(i, dev.slot as usize, 1, &trbs[..n], 1000)?;
    Ok(len.saturating_sub(residual as usize))
}

pub fn bulk(i: usize, dev: &Dev, ep: &mut super::Ep, input: bool, data: *mut u8, len: usize) -> Result<usize, ()> {
    let dci = ep.num as usize * 2 + input as usize;
    let trb = [phys(data), 0, len as u32, TRB_NORMAL << 10 | TRB_IOC | TRB_ISP];
    let residual = transfer(i, dev.slot as usize, dci, &[trb], super::BULK_MSECS)?;
    Ok(len.saturating_sub(residual as usize))
}

/// The interrupt endpoint of a keyboard, mouse or hub: one transfer is
/// always waiting on it. Returns a handle for int_poll.
pub fn int_add(i: usize, dev: &Dev, num: u8, mps: u16, buf: *mut u8) -> Option<usize> {
    let slot = dev.slot as usize;
    let dci = num as usize * 2 + 1;
    let r = ring_of(i, slot, dci)?;

    let s = &mut ctl(i).slots[slot];
    s.eps[dci] = EpState { done: None, residual: 0, last: 0, len: mps as u32, buf: phys(buf), failed: false };
    s.eps[dci].last = s.rings[r].push(phys(buf), 0, mps as u32, TRB_NORMAL << 10 | TRB_IOC | TRB_ISP);
    wr(at(ctl(i).db, slot), dci as u32);

    Some(slot << 5 | dci)
}

/// A report that came, and the next transfer queued
pub fn int_poll(i: usize, handle: usize) -> Option<Result<usize, ()>> {
    let (slot, dci) = (handle >> 5, handle & 31);
    events(ctl(i));

    let s = &mut ctl(i).slots[slot];
    let r = s.dcis.iter().position(|&d| d as usize == dci)?;
    let ep = s.eps[dci];

    match s.eps[dci].done.take()? {
        CC_SUCCESS | CC_SHORT => {
            s.eps[dci].residual = 0;
            s.eps[dci].last = s.rings[r].push(ep.buf, 0, ep.len, TRB_NORMAL << 10 | TRB_IOC | TRB_ISP);
            wr(at(ctl(i).db, slot), dci as u32);

            Some(Ok(ep.len.saturating_sub(ep.residual) as usize))
        }
        _ => {
            s.eps[dci].failed = true;
            Some(Err(()))
        }
    }
}

/// An error halts the endpoint of a keyboard, mouse or hub. Commands get
/// it going again, which can't wait in the timer interrupt.
pub fn revive(i: usize) {
    for slot in 1..=SLOTS {
        for r in 1..RINGS {
            let dci = ctl(i).slots[slot].dcis[r] as usize;

            if dci == 0 || !ctl(i).slots[slot].eps[dci].failed {
                continue;
            }

            ctl(i).slots[slot].eps[dci].failed = false;
            recover(i, slot, dci, true);

            let _lock = Lock::new();
            let s = &mut ctl(i).slots[slot];
            let ep = s.eps[dci];
            s.eps[dci].done = None;
            s.eps[dci].residual = 0;
            s.eps[dci].last = s.rings[r].push(ep.buf, 0, ep.len, TRB_NORMAL << 10 | TRB_IOC | TRB_ISP);
            wr(at(ctl(i).db, slot), dci as u32);
        }
    }
}

pub fn int_remove(_: usize, _: usize) {}

fn xhci_speed(speed: u8) -> u32 {
    match speed {
        SPEED_FULL => 1,
        SPEED_LOW => 2,
        SPEED_HIGH => 3,
        _ => 4,
    }
}

/// A new device: a slot for it, and its address. parent is the slot of
/// the hub it's on, port the hub's port, or the controller's from 0.
pub fn address(i: usize, parent: Option<u8>, port: usize, speed: u8, mps0: u16) -> Option<u8> {
    let slot = command(i, 0, TRB_ENABLE_SLOT << 10)? as usize;
    let c = ctl(i);

    if slot == 0 || slot > c.slots_max {
        disable(i, slot as u8);
        return None;
    }

    let csz = c.csz;
    let s = &mut c.slots[slot];

    // Memory for each slot, made once: the contexts, then the rings,
    // aligned so that none crosses 64 KB
    if s.out.is_null() {
        let p = alloc(9 * 512 + RINGS * 512, 512) as *mut u8;

        if p.is_null() {
            disable(i, slot as u8);
            return None;
        }

        s.out = p;
        s.inp = unsafe { p.add(2048) };

        for r in 0..RINGS {
            s.rings[r].trbs = unsafe { p.add(9 * 512 + r * 512) } as *mut u32;
        }
    }

    unsafe {
        core::ptr::write_bytes(s.out, 0, 32 * csz);
        core::ptr::write_bytes(s.inp, 0, 33 * csz);
    }

    for r in 0..RINGS {
        s.rings[r].reset();
    }

    s.dcis = [1, 0, 0, 0];
    s.eps = [EP_NONE; 32];

    // Where it is: the route through the hubs, and the hub talking to
    // a USB 1.1 device behind a USB 2.0 hub
    let (route, root_port, depth, tt) = match parent {
        None => (0, port as u8 + 1, 0, (0, 0)),
        Some(p) => {
            let h = ctl(i).slots[p as usize];
            let route = h.route | (port.min(15) as u32) << (4 * h.depth.min(4) as u32);
            let tt = match speed {
                SPEED_LOW | SPEED_FULL if h.speed == SPEED_HIGH => (p, port as u8),
                SPEED_LOW | SPEED_FULL => h.tt,
                _ => (0, 0),
            };
            (route, h.root_port, h.depth + 1, tt)
        }
    };

    let s = &mut ctl(i).slots[slot];
    s.route = route;
    s.root_port = root_port;
    s.depth = depth;
    s.speed = speed;
    s.tt = tt;

    let inp = s.inp;
    wr(at(ctx(inp, csz, 0), 1), 3);

    let sc = ctx(inp, csz, 1);
    wr(sc, route | xhci_speed(speed) << 20 | 1 << 27);
    wr(at(sc, 1), (root_port as u32) << 16);
    wr(at(sc, 2), tt.0 as u32 | (tt.1 as u32) << 8);

    let ep0 = ctx(inp, csz, 2);
    wr(at(ep0, 1), 3 << 1 | 4 << 3 | (mps0 as u32) << 16);
    wr(at(ep0, 2), s.rings[0].ptr());
    wr(at(ep0, 4), 8);

    let dcbaa = ctl(i).dcbaa;
    wr(at(dcbaa, slot * 2), phys(s.out));
    wr(at(dcbaa, slot * 2 + 1), 0);

    if command(i, phys(inp), TRB_ADDRESS << 10 | (slot as u32) << 24).is_none() {
        disable(i, slot as u8);
        return None;
    }

    Some(slot as u8)
}

/// The packet size of endpoint 0, once known
pub fn set_mps0(i: usize, slot: u8, mps0: u16) {
    let c = ctl(i);
    let inp = c.slots[slot as usize].inp;
    let ep0 = ctx(inp, c.csz, 2);

    wr(ctx(inp, c.csz, 0), 0);
    wr(at(ctx(inp, c.csz, 0), 1), 2);
    wr(at(ep0, 1), (rd(at(ep0, 1)) & 0xffff) | (mps0 as u32) << 16);

    let _ = command(i, phys(inp), TRB_EVALUATE << 10 | (slot as u32) << 24);
}

/// Endpoint number, in or out, 2 bulk or 3 interrupt, packet size, and
/// the interval of the interrupt ones
pub type EpInfo = (u8, bool, u8, u16, u8);

/// The endpoints the device will use, before it's configured
pub fn add_endpoints(i: usize, slot: u8, eps: &[EpInfo]) -> bool {
    let c = ctl(i);
    let csz = c.csz;
    let s = &mut c.slots[slot as usize];
    let inp = s.inp;
    let mut adds = 1u32;

    for &(num, input, kind, mps, interval) in eps {
        let dci = num as usize * 2 + input as usize;

        let Some(r) = (1..RINGS).find(|&r| s.dcis[r] as usize == dci).or_else(|| (1..RINGS).find(|&r| s.dcis[r] == 0)) else {
            return false;
        };

        s.rings[r].reset();
        s.dcis[r] = dci as u8;
        s.eps[dci] = EP_NONE;

        let ty = kind as u32 + if input { 4 } else { 0 };

        // The interval is 2^n * 125 us
        let iv = match (kind, s.speed) {
            (3, SPEED_HIGH | SPEED_SUPER) => interval.clamp(1, 16) as u32 - 1,
            (3, _) => (31 - (interval.max(1) as u32 * 8).leading_zeros()).clamp(3, 10),
            _ => 0,
        };

        let ep = ctx(inp, csz, 1 + dci);
        unsafe { core::ptr::write_bytes(ep as *mut u8, 0, csz) };
        wr(ep, iv << 16);
        wr(at(ep, 1), 3 << 1 | ty << 3 | (mps as u32) << 16);
        wr(at(ep, 2), s.rings[r].ptr());
        wr(at(ep, 4), mps as u32 | if kind == 3 { (mps as u32) << 16 } else { 0 });
        adds |= 1 << dci;
    }

    let entries = s.dcis.iter().map(|&d| d as u32).max().unwrap_or(1);
    let sc = ctx(inp, csz, 1);
    wr(sc, (rd(sc) & 0x07ff_ffff) | entries << 27);
    wr(ctx(inp, csz, 0), 0);
    wr(at(ctx(inp, csz, 0), 1), adds);

    command(i, phys(inp), TRB_CONFIGURE << 10 | (slot as u32) << 24).is_some()
}

/// The device is a hub, with ports, and the think time of its TT
pub fn set_hub(i: usize, slot: u8, ports: u8, ttt: u8) {
    let c = ctl(i);
    let inp = c.slots[slot as usize].inp;
    let sc = ctx(inp, c.csz, 1);

    wr(sc, rd(sc) | 1 << 26);
    wr(at(sc, 1), (rd(at(sc, 1)) & 0x00ff_ffff) | (ports as u32) << 24);
    wr(at(sc, 2), (rd(at(sc, 2)) & !(3 << 16)) | (ttt as u32 & 3) << 16);
    wr(ctx(inp, c.csz, 0), 0);
    wr(at(ctx(inp, c.csz, 0), 1), 1);

    let _ = command(i, phys(inp), TRB_CONFIGURE << 10 | (slot as u32) << 24);
}

/// A device taken out: its slot is free again
pub fn disable(i: usize, slot: u8) {
    if slot == 0 {
        return;
    }

    let _ = command(i, 0, TRB_DISABLE_SLOT << 10 | (slot as u32) << 24);

    let c = ctl(i);

    if (slot as usize) <= SLOTS {
        let s = &mut c.slots[slot as usize];
        s.dcis = [0; RINGS];
        s.eps = [EP_NONE; 32];
        wr(at(c.dcbaa, slot as usize * 2), 0);
    }
}

pub fn count() -> usize {
    CTLS.get().count
}

pub fn ports(i: usize) -> usize {
    ctl(i).ports
}

pub fn check_port(i: usize, port: usize, all: bool) -> Option<Option<u8>> {
    let r = reg(ctl(i).op, PORTSC + 0x10 * port);
    let v = rd(r);

    if v & PORT_CONNECT_CHANGE == 0 && !(all && v & PORT_CONNECTED != 0) {
        return None;
    }

    wr(r, (v & PORT_KEEP) | (v & PORT_CHANGES));

    if v & PORT_CONNECTED == 0 {
        return Some(None);
    }

    sleep(50);

    // USB 3 ports are ready by themselves, USB 2 ones after a reset
    if ctl(i).usb3 >> port & 1 != 0 {
        if !wait_for(500, || rd(r) & PORT_ENABLED != 0) {
            return Some(None);
        }
    } else {
        wr(r, (rd(r) & PORT_KEEP) | PORT_RESET);

        if !wait_for(500, || rd(r) & PORT_RESET_CHANGE != 0) {
            return Some(None);
        }

        let v = rd(r);
        wr(r, (v & PORT_KEEP) | (v & PORT_CHANGES));

        if v & PORT_ENABLED == 0 {
            return Some(None);
        }
    }

    sleep(10);

    let speed = match (rd(r) >> 10) & 0xf {
        1 => SPEED_FULL,
        2 => SPEED_LOW,
        3 => SPEED_HIGH,
        _ => SPEED_SUPER,
    };

    Some(Some(speed))
}

/// The BIOS lets go of the controller, and the USB 3 ports
fn read_caps(i: usize, cap: *mut u8, hcc: u32) {
    let mut p = (hcc >> 16) as usize * 4;

    while p != 0 {
        let v = rd(reg(cap, p));

        match v & 0xff {
            1 => {
                let os = unsafe { cap.add(p + 3) };
                let bios = unsafe { cap.add(p + 2) };
                unsafe { core::ptr::write_volatile(os, 1) };

                if !wait_for(1000, || unsafe { core::ptr::read_volatile(bios) } & 1 == 0) {
                    krn_print!("USB: the BIOS keeps xHCI\n");
                }

                // No more SMIs for USB
                let r = reg(cap, p + 4);
                wr(r, (rd(r) & 0xffff_1fee) | 0xe000_0000);
            }
            2 if v >> 24 == 3 => {
                let d2 = rd(reg(cap, p + 8));
                let first = (d2 & 0xff) as usize;

                for port in first..first + ((d2 >> 8) & 0xff) as usize {
                    if port >= 1 && port <= PORTS_MAX {
                        ctl(i).usb3 |= 1 << (port - 1);
                    }
                }
            }
            _ => {}
        }

        let next = ((v >> 8) & 0xff) as usize;
        p = if next == 0 { 0 } else { p + next * 4 };
    }
}

/// Intel chipsets that share their ports with EHCI: all to xHCI
const INTEL_SWITCHABLE: [u16; 6] = [0x1e31, 0x8c31, 0x9c31, 0x9cb1, 0x8cb1, 0x8d31];

pub fn init(d: PciDev) {
    let ctls = CTLS.get();

    if ctls.count == MAX {
        return;
    }

    let bar = d.bar(0);

    if bar & 1 != 0 || bar & !0xf == 0 {
        return;
    }

    if bar & 6 == 4 && d.bar(1) != 0 {
        krn_print!("USB: xHCI is above 4 GB\n");
        return;
    }

    d.enable();

    if d.read16(0) == 0x8086 && INTEL_SWITCHABLE.contains(&d.read16(2)) {
        d.write32(0xd8, d.read32(0xdc));
        d.write32(0xd0, d.read32(0xd4));
    }

    let cap = (bar & !0xf) as *mut u8;
    let caplen = unsafe { core::ptr::read_volatile(cap) } as usize;
    let hcs1 = rd(reg(cap, 0x04));
    let hcs2 = rd(reg(cap, 0x08));
    let hcc = rd(reg(cap, 0x10));
    let i = ctls.count;

    read_caps(i, cap, hcc);

    let c = ctl(i);
    c.op = unsafe { cap.add(caplen) };
    c.ir = unsafe { cap.add((rd(reg(cap, 0x18)) & !0x1f) as usize + 0x20) };
    c.db = reg(cap, (rd(reg(cap, 0x14)) & !3) as usize);
    c.csz = if hcc & 4 != 0 { 64 } else { 32 };

    let op = c.op;
    wr(reg(op, USBCMD), rd(reg(op, USBCMD)) & !CMD_RUN);
    wait_for(50, || rd(reg(op, USBSTS)) & STS_HALTED != 0);
    wr(reg(op, USBCMD), CMD_RESET);

    if !wait_for(1000, || rd(reg(op, USBCMD)) & CMD_RESET == 0 && rd(reg(op, USBSTS)) & STS_NOT_READY == 0) {
        krn_print!("USB: xHCI does not reset\n");
        return;
    }

    c.slots_max = ((hcs1 & 0xff) as usize).min(SLOTS);
    c.ports = ((hcs1 >> 24) as usize).min(PORTS_MAX);
    wr(reg(op, CONFIG), c.slots_max as u32);

    c.slots = Slots(alloc((SLOTS + 1) * core::mem::size_of::<Slot>(), 8) as *mut Slot);
    c.dcbaa = alloc((SLOTS + 1) * 8, 64);
    c.cmd.trbs = alloc(RING * 16, 64);
    c.events = alloc(EVENTS * 16, 64);
    let erst = alloc(16, 64);

    if c.slots.0.is_null() || c.dcbaa.is_null() || c.cmd.trbs.is_null() || c.events.is_null() || erst.is_null() {
        return;
    }

    for n in 0..=SLOTS {
        unsafe { c.slots.0.add(n).write(SLOT_NONE) };
    }

    // Pages the controller keeps for itself
    let scratch = (((hcs2 >> 21) & 0x1f) << 5 | hcs2 >> 27) as usize;

    if scratch > 0 {
        let list = alloc(scratch * 8, 64);

        if list.is_null() {
            return;
        }

        for n in 0..scratch {
            let page = alloc(4096, 4096);

            if page.is_null() {
                return;
            }

            wr(at(list, n * 2), phys(page));
        }

        wr(c.dcbaa, phys(list));
    }

    wr(reg(op, DCBAAP), phys(c.dcbaa));
    wr(reg(op, DCBAAP + 4), 0);

    c.cmd.reset();
    wr(reg(op, CRCR), phys(c.cmd.trbs) | 1);
    wr(reg(op, CRCR + 4), 0);

    wr(erst, phys(c.events));
    wr(at(erst, 2), EVENTS as u32);
    c.event_idx = 0;
    c.event_cycle = true;

    let ir = c.ir;
    wr(reg(ir, 0x00), 0);
    wr(reg(ir, 0x08), 1);
    wr(reg(ir, 0x18), phys(c.events));
    wr(reg(ir, 0x1c), 0);
    wr(reg(ir, 0x10), phys(erst));
    wr(reg(ir, 0x14), 0);

    wr(reg(op, USBCMD), CMD_RUN);

    if !wait_for(100, || rd(reg(op, USBSTS)) & STS_HALTED == 0) {
        krn_print!("USB: xHCI does not start\n");
        return;
    }

    if hcc & (1 << 3) != 0 {
        for p in 0..c.ports {
            let r = reg(op, PORTSC + 0x10 * p);
            wr(r, (rd(r) & PORT_KEEP) | PORT_POWER);
        }

        sleep(20);
    }

    ctls.count += 1;
    krn_print!("USB: xHCI with %u ports, %u of them USB 3\n", c.ports as u32, c.usb3.count_ones());
}
