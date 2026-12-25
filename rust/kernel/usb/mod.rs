// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/usb/mod.rs - USB: devices on the ports of the controllers
//
// Kept basic: the devices on the ports of UHCI and OHCI (USB 1.1), EHCI
// (USB 2.0) and xHCI (USB 3) controllers, and of hubs. Keyboards and mice
// in their simple boot protocol, and flash drives, which become FAT
// drives. The controllers are polled, without their interrupts: the
// keyboards and mice on each timer tick, the drives while reading them.

pub mod ehci;
pub mod hid;
pub mod ohci;
pub mod storage;
pub mod uhci;
pub mod xhci;

use hid::HidKind;

use super::pci;
use super::timer::krn_timer_get_msecs;
use crate::krn_print;
use crate::os::AppState;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const SPEED_LOW: u8 = 0;
pub const SPEED_FULL: u8 = 1;
pub const SPEED_HIGH: u8 = 2;
pub const SPEED_SUPER: u8 = 3;

/// The biggest transfer at a time, a page
pub const XFER_MAX: usize = 4096;
/// How long a drive may take, they can stop to erase their flash
pub const BULK_MSECS: u32 = 10000;
/// The biggest report of a keyboard, mouse or hub
pub const REPORT_MAX: usize = 64;

#[derive(Clone, Copy, PartialEq)]
pub enum Hc {
    Uhci(usize),
    Ohci(usize),
    Ehci(usize),
    Xhci(usize),
}

#[derive(Clone, Copy)]
pub struct Dev {
    pub hc: Hc,
    pub addr: u8,
    /// Its slot on an xHCI controller, which gives the addresses itself
    pub slot: u8,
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

/// Memory for the controllers, which must not move and is never freed.
/// From the heap, as the kernel must fit below 640 KB.
const ARENA_SIZE: usize = 160 * 1024;

static ARENA: AtomicUsize = AtomicUsize::new(0);
/// Set after boot: the drives found while booting are added by fat_init,
/// after the floppy and the hard disks
static STARTED: AtomicBool = AtomicBool::new(false);
static ARENA_USED: AtomicUsize = AtomicUsize::new(0);

/// Zeroed memory for DMA, aligned, at a physical address (no paging)
pub fn dma_alloc(size: usize, align: usize) -> *mut u8 {
    let used = ARENA_USED.load(Ordering::SeqCst);
    let start = (used + align - 1) & !(align - 1);
    let arena = ARENA.load(Ordering::SeqCst);

    if arena == 0 || start + size > ARENA_SIZE {
        krn_print!("USB: out of DMA memory\n");
        return core::ptr::null_mut();
    }

    ARENA_USED.store(start + size, Ordering::SeqCst);
    (arena + start) as *mut u8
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
    /// The buffers of the interrupt endpoints, made once for each slot
    reports: [*mut u8; 8],
}

static BUFFERS: AppState<Buffers> = AppState::new(Buffers {
    setup: core::ptr::null_mut(),
    data: core::ptr::null_mut(),
    reports: [core::ptr::null_mut(); 8],
});

/// The report buffer of a slot of hid.rs
pub fn dma_alloc_reuse(n: usize) -> *mut u8 {
    let b = BUFFERS.get();

    if b.reports[n].is_null() {
        b.reports[n] = dma_alloc(REPORT_MAX, REPORT_MAX);
    }

    b.reports[n]
}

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
        Hc::Xhci(i) => xhci::control(i, dev, b.setup, b.data, len, input),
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
        Hc::Xhci(i) => xhci::bulk(i, dev, ep, input, b.data, len),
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

const NODES_MAX: usize = 32;
const ROOT: usize = usize::MAX;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Hub { ports: u8, hid: Option<usize> },
    Hid(usize),
    Storage(usize),
    Other,
}

/// A device and where it's plugged in: a port of a controller (parent
/// ROOT) or of a hub (parent the hub's node)
#[derive(Clone, Copy)]
struct Node {
    dev: Dev,
    parent: usize,
    port: usize,
    kind: Kind,
}

struct Tree {
    nodes: [Option<Node>; NODES_MAX],
    addrs: [bool; 128],
    /// What happened last, for the status bar
    news: Option<&'static core::ffi::CStr>,
    drives_changed: bool,
}

static TREE: AppState<Tree> = AppState::new(Tree { nodes: [None; NODES_MAX], addrs: [false; 128], news: None, drives_changed: false });

fn find(hc: Hc, parent: usize, port: usize) -> Option<usize> {
    TREE.get().nodes.iter().position(|n| matches!(n, Some(n) if n.dev.hc == hc && n.parent == parent && n.port == port))
}

fn news(text: &'static core::ffi::CStr) {
    TREE.get().news = Some(text);
}

/// Forget a device taken out, and what was plugged into it
fn detach(index: usize) {
    let Some(node) = TREE.get().nodes[index] else {
        return;
    };

    for child in 0..NODES_MAX {
        if matches!(TREE.get().nodes[child], Some(n) if n.parent == index) {
            detach(child);
        }
    }

    match node.kind {
        Kind::Hid(slot) => {
            hid::detach(slot);
            news(c"USB keyboard or mouse taken out");
        }
        Kind::Hub { hid: Some(slot), .. } => hid::detach(slot),
        Kind::Storage(n) => {
            storage::detach(n);
            crate::base::fat::remove_disk(crate::base::fat::USB + n);
            TREE.get().drives_changed = true;
            news(c"USB drive taken out");
        }
        _ => {}
    }

    if let Hc::Xhci(i) = node.dev.hc {
        xhci::disable(i, node.dev.slot);
    }

    let t = TREE.get();
    t.addrs[node.dev.addr as usize] = false;
    t.nodes[index] = None;
    krn_print!("USB: device %u taken out\n", node.dev.addr as u32);
}

fn add_node(node: Node) -> Option<usize> {
    let t = TREE.get();
    let i = t.nodes.iter().position(|n| n.is_none())?;
    t.nodes[i] = Some(node);
    Some(i)
}

/// Set up a device found on a port, after its reset
fn attach(hc: Hc, parent: usize, port: usize, speed: u8) {
    let mps0 = match speed {
        SPEED_HIGH => 64,
        SPEED_SUPER => 512,
        _ => 8,
    };

    let mut dev = Dev { hc, addr: 0, slot: 0, speed, mps0 };
    let mut d = [0u8; 18];

    // xHCI gives the address itself, to a slot for the device
    if let Hc::Xhci(i) = hc {
        let hub = if parent == ROOT { None } else { TREE.get().nodes[parent].map(|n| n.dev.slot) };

        let Some(slot) = xhci::address(i, hub, port, speed, mps0) else {
            krn_print!("USB: could not give a device an address\n");
            return;
        };

        dev.slot = slot;
    }

    let forget = |dev: &Dev| {
        if let Hc::Xhci(i) = dev.hc {
            xhci::disable(i, dev.slot);
        }
    };

    // The first 8 bytes of the device descriptor tell the packet size
    if control(&dev, 0x80, 6, 0x0100, 0, &mut d[..8]).is_err() {
        krn_print!("USB: a device does not answer\n");
        forget(&dev);
        return;
    }

    dev.mps0 = if speed == SPEED_SUPER { 1 << d[7].min(9) } else { (d[7] as u16).max(8) };

    if let Hc::Xhci(i) = hc {
        if dev.mps0 != mps0 {
            xhci::set_mps0(i, dev.slot, dev.mps0);
        }
    }

    let t = TREE.get();
    let Some(addr) = (1..128).find(|&a| !t.addrs[a]) else {
        forget(&dev);
        return;
    };

    if !matches!(hc, Hc::Xhci(_)) {
        if control(&dev, 0x00, 5, addr as u16, 0, &mut []).is_err() {
            krn_print!("USB: could not give a device an address\n");
            return;
        }

        sleep(10);
    }

    t.addrs[addr] = true;
    dev.addr = addr as u8;

    // From here on, the device is kept until taken out, known or not
    let Some(index) = add_node(Node { dev, parent, port, kind: Kind::Other }) else {
        t.addrs[addr] = false;
        forget(&dev);
        return;
    };

    if let Some(kind) = configure(&dev, &mut d, index) {
        TREE.get().nodes[index].as_mut().unwrap().kind = kind;
    } else {
        news(c"USB device not supported");
    }
}

fn configure(dev: &Dev, d: &mut [u8; 18], index: usize) -> Option<Kind> {
    let mut cfg = [0u8; 256];

    if control(dev, 0x80, 6, 0x0100, 0, d).is_err() || control(dev, 0x80, 6, 0x0200, 0, &mut cfg[..9]).is_err() {
        krn_print!("USB: could not read a device\n");
        return None;
    }

    let total = (le16(&cfg, 2) as usize).min(cfg.len());
    control(dev, 0x80, 6, 0x0200, 0, &mut cfg[..total]).ok()?;
    let config_value = cfg[5];

    // The first interface we know, and its endpoints
    let mut at = 0;
    let mut iface: Option<(u8, u8, u8)> = None;
    let mut ep_in: Option<Ep> = None;
    let mut ep_out: Option<Ep> = None;
    let mut ep_int: Option<Ep> = None;
    let mut interval = 0;

    while at + 2 <= total && cfg[at] >= 2 {
        let len = cfg[at] as usize;
        let kind = cfg[at + 1];

        if kind == 4 && at + 9 <= total {
            if iface.is_some() {
                break;
            }

            let (num, class, sub, proto) = (cfg[at + 2], cfg[at + 5], cfg[at + 6], cfg[at + 7]);
            let known = (class == 3 && sub == 1 && (proto == 1 || proto == 2)) || (class == 8 && proto == 0x50) || class == 9;

            if known {
                iface = Some((num, class, proto));
            }
        } else if kind == 5 && at + 7 <= total && iface.is_some() {
            let ep = Ep { num: cfg[at + 2] & 0x0f, mps: le16(&cfg, at + 4) & 0x7ff, toggle: false };
            let input = cfg[at + 2] & 0x80 != 0;

            match (cfg[at + 3] & 3, input) {
                (2, true) => ep_in = ep_in.or(Some(ep)),
                (2, false) => ep_out = ep_out.or(Some(ep)),
                (3, true) if ep_int.is_none() => {
                    ep_int = Some(ep);
                    interval = cfg[at + 6];
                }
                _ => {}
            }
        }

        at += len;
    }

    let Some((num, class, proto)) = iface else {
        krn_print!("USB: device %04x:%04x is not supported\n", le16(d, 8) as u32, le16(d, 10) as u32);
        return None;
    };

    // xHCI needs to know the endpoints first
    if let Hc::Xhci(i) = dev.hc {
        let mut eps = [(0, false, 0, 0, 0); 3];
        let mut n = 0;

        for (ep, input, kind) in [(ep_in, true, 2), (ep_out, false, 2), (ep_int, true, 3)] {
            if let Some(ep) = ep {
                eps[n] = (ep.num, input, kind, ep.mps, interval);
                n += 1;
            }
        }

        if !xhci::add_endpoints(i, dev.slot, &eps[..n]) {
            krn_print!("USB: could not set up the endpoints of a device\n");
            return None;
        }
    }

    if control(dev, 0x00, 9, config_value as u16, 0, &mut []).is_err() {
        krn_print!("USB: could not configure a device\n");
        return None;
    }

    match (class, ep_int, ep_in, ep_out) {
        (9, ep, _, _) => attach_hub(*dev, index, ep),
        (3, Some(ep), _, _) => {
            let kind = if proto == 1 { HidKind::Keyboard } else { HidKind::Mouse };
            let slot = hid::attach(*dev, num, kind, ep)?;
            news(if proto == 1 { c"USB keyboard plugged in" } else { c"USB mouse plugged in" });
            Some(Kind::Hid(slot))
        }
        (8, _, Some(i), Some(o)) => {
            let n = storage::attach(*dev, i, o)?;

            if STARTED.load(Ordering::SeqCst) {
                crate::base::fat::add_disk(crate::base::fat::USB + n);
            }

            TREE.get().drives_changed = true;
            news(c"USB drive plugged in");
            Some(Kind::Storage(n))
        }
        _ => {
            krn_print!("USB: a device lacks endpoints\n");
            None
        }
    }
}

fn attach_hub(hub: Dev, index: usize, ep: Option<Ep>) -> Option<Kind> {
    let mut desc = [0u8; 9];

    if control(&hub, 0xa0, 6, 0x2900, 0, &mut desc).is_err() {
        krn_print!("USB: a hub does not answer\n");
        return None;
    }

    let ports = desc[2].min(15);
    krn_print!("USB: hub with %u ports\n", ports as u32);

    if let Hc::Xhci(i) = hub.hc {
        xhci::set_hub(i, hub.slot, ports, (desc[3] >> 5) & 3);
    }

    for port in 1..=ports as u16 {
        let _ = control(&hub, 0x23, 3, 8, port, &mut []); // Power
    }

    sleep((desc[5] as u32 * 2).max(100));

    // Its status change endpoint tells which ports changed, else they're
    // all asked each time
    let hid = ep.and_then(|ep| hid::attach(hub, 0, HidKind::Hub, ep));
    let kind = Kind::Hub { ports, hid };
    TREE.get().nodes[index].as_mut().unwrap().kind = kind;

    check_hub(index, usize::MAX);
    Some(kind)
}

/// The ports of a hub with a bit in changed: what was plugged in or out
fn check_hub(index: usize, changed: usize) {
    let Some(Node { dev: hub, kind: Kind::Hub { ports, .. }, .. }) = TREE.get().nodes[index] else {
        return;
    };

    for port in 1..=ports as usize {
        if changed & (1 << port) == 0 {
            continue;
        }

        let p = port as u16;
        let mut st = [0u8; 4];

        if control(&hub, 0xa3, 0, 0, p, &mut st).is_err() {
            continue;
        }

        // Nothing new, unless everything is asked at first
        if st[2] & 1 == 0 && changed != usize::MAX {
            continue;
        }

        let _ = control(&hub, 0x23, 1, 16, p, &mut []); // Clear the connection change

        if let Some(old) = find(hub.hc, index, port) {
            detach(old);
        }

        if st[0] & 1 == 0 {
            continue;
        }

        let _ = control(&hub, 0x23, 3, 4, p, &mut []); // Reset

        let done = wait_for(500, || control(&hub, 0xa3, 0, 0, p, &mut st).is_ok() && st[0] & 0x10 == 0 && st[2] & 0x10 != 0);

        let _ = control(&hub, 0x23, 1, 20, p, &mut []); // Clear the reset change

        if !done || st[0] & 2 == 0 {
            continue;
        }

        sleep(10);

        let speed = if st[1] & 2 != 0 { SPEED_LOW } else if st[1] & 4 != 0 { SPEED_HIGH } else { SPEED_FULL };
        krn_print!("USB: hub port %u, %s speed device\n", port as u32, speed_name(speed));

        // xHCI talks to them through the hub, the others not yet
        if hub.speed == SPEED_HIGH && speed != SPEED_HIGH && !matches!(hub.hc, Hc::Xhci(_)) {
            krn_print!("USB: USB 1.1 devices on USB 2.0 hubs are not supported yet\n");
            news(c"USB 1.1 devices on USB 2.0 hubs not supported");
            continue;
        }

        attach(hub.hc, index, port, speed);
    }
}

fn speed_name(speed: u8) -> *const u8 {
    match speed {
        SPEED_LOW => c"low".as_ptr() as *const u8,
        SPEED_FULL => c"full".as_ptr() as *const u8,
        SPEED_HIGH => c"high".as_ptr() as *const u8,
        _ => c"super".as_ptr() as *const u8,
    }
}

pub fn log_port(name: &core::ffi::CStr, port: usize, speed: u8) {
    krn_print!("USB: %s port %u, %s speed device\n", name.as_ptr(), port as u32 + 1, speed_name(speed));
}

/// What changed on the ports of the controllers: devices plugged in get
/// set up, those taken out forgotten. EHCI before UHCI and OHCI, as it
/// hands them the USB 1.1 devices.
fn check_ports(all: bool) {
    for i in 0..xhci::count() {
        for p in 0..xhci::ports(i) {
            port_event(Hc::Xhci(i), p, xhci::check_port(i, p, all));
        }
    }

    for i in 0..ehci::count() {
        for p in 0..ehci::ports(i) {
            port_event(Hc::Ehci(i), p, ehci::check_port(i, p, all));
        }
    }

    for i in 0..uhci::count() {
        for p in 0..uhci::ports(i) {
            port_event(Hc::Uhci(i), p, uhci::check_port(i, p, all));
        }
    }

    for i in 0..ohci::count() {
        for p in 0..ohci::ports(i) {
            port_event(Hc::Ohci(i), p, ohci::check_port(i, p, all));
        }
    }

    for i in 0..xhci::count() {
        xhci::revive(i);
    }

    // The hubs
    for index in 0..NODES_MAX {
        let Some(Node { kind: Kind::Hub { hid, .. }, .. }) = TREE.get().nodes[index] else {
            continue;
        };

        let changed = match hid {
            Some(slot) => hid::hub_changes(slot),
            None => usize::MAX - 1,
        };

        if changed & !1 != 0 {
            check_hub(index, changed & !1);
        }
    }
}

/// None: no change. Some(None): taken out. Some(Some(speed)): a device
/// plugged in, the port reset and ready.
fn port_event(hc: Hc, port: usize, event: Option<Option<u8>>) {
    let Some(speed) = event else {
        return;
    };

    if let Some(old) = find(hc, ROOT, port) {
        detach(old);
    }

    if let Some(speed) = speed {
        let name = match hc {
            Hc::Uhci(_) => c"UHCI",
            Hc::Ohci(_) => c"OHCI",
            Hc::Ehci(_) => c"EHCI",
            Hc::Xhci(_) => c"xHCI",
        };

        log_port(name, port, speed);
        attach(hc, ROOT, port, speed);
    }
}

/// Find the controllers, then the devices on their ports
pub fn krn_usb_init() {
    let p = unsafe { crate::base::heap::heap_alloc(ARENA_SIZE + 4096, c"USB".as_ptr() as *const u8, 0) };

    if p.is_null() {
        krn_print!("USB: out of memory\n");
        return;
    }

    ARENA.store((p as usize + 4095) & !4095, Ordering::SeqCst);

    let b = BUFFERS.get();
    b.setup = dma_alloc(16, 16);
    b.data = dma_alloc(XFER_MAX, 4096);

    if b.data.is_null() {
        return;
    }

    // xHCI first, which takes the ports some chipsets share with EHCI
    for kind in [0x30u8, 0x20, 0x00, 0x10] {
        pci::for_each(|d| {
            let (class, sub, prog_if) = d.class();

            if class != 0x0c || sub != 0x03 || prog_if != kind {
                return;
            }

            match kind {
                0x30 => xhci::init(d),
                0x20 => ehci::init(d),
                0x00 => uhci::init(d),
                _ => ohci::init(d),
            }
        });
    }

    check_ports(true);
    STARTED.store(true, Ordering::SeqCst);
    TREE.get().news = None;
    TREE.get().drives_changed = false;
}

/// Called often by the GUI, outside of interrupts: devices plugged in or
/// taken out. Returns what happened, and if the drives changed.
pub fn krn_usb_hotplug() -> (Option<&'static core::ffi::CStr>, bool) {
    check_ports(false);

    let t = TREE.get();
    let result = (t.news.take(), t.drives_changed);
    t.drives_changed = false;
    result
}

/// On each timer tick: the keyboards and mice
pub fn krn_usb_on_tick() {
    hid::poll();
}
