// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/ahci.rs - Driver for SATA disks, on AHCI controllers
//
// Newer PCs have their disks here, unless the BIOS is set to IDE mode.
// Kept basic: one command at a time, polled without interrupts, through
// one buffer for all disks. kernel/ata.rs numbers them after the IDE disks.

use super::pci::{self, PciDev};
use super::usb::{phys, rd, wait_for, wr};
use crate::base::heap::heap_alloc;
use crate::krn_print;
use crate::os::AppState;
use core::sync::atomic::{compiler_fence, Ordering};

const SECTOR: usize = 512;
const PORTS_MAX: usize = 8;
/// Sectors in a command, the size of the buffer
const CHUNK: usize = 128;
const PAGE: usize = 4096;

// Controller registers
const CAP2: usize = 0x24;
const GHC: usize = 0x04;
const PI: usize = 0x0c;
const BOHC: usize = 0x28;

const GHC_IE: u32 = 1 << 1;
const GHC_AE: u32 = 1 << 31;

// Port registers, from 0x100 + 0x80 for each port
const P_CLB: usize = 0x00;
const P_CLBU: usize = 0x04;
const P_FB: usize = 0x08;
const P_FBU: usize = 0x0c;
const P_IS: usize = 0x10;
const P_IE: usize = 0x14;
const P_CMD: usize = 0x18;
const P_TFD: usize = 0x20;
const P_SIG: usize = 0x24;
const P_SSTS: usize = 0x28;
const P_SCTL: usize = 0x2c;
const P_SERR: usize = 0x30;
const P_CI: usize = 0x38;

const CMD_ST: u32 = 1 << 0;
const CMD_SUD: u32 = 1 << 1;
const CMD_POD: u32 = 1 << 2;
const CMD_FRE: u32 = 1 << 4;
const CMD_FR: u32 = 1 << 14;
const CMD_CR: u32 = 1 << 15;
const CMD_ICC: u32 = 0xf << 28;
const CMD_ICC_ACTIVE: u32 = 1 << 28;

/// Fatal errors of a command: task file, host bus and interface errors
const IS_ERRORS: u32 = 1 << 30 | 1 << 29 | 1 << 28 | 1 << 27;
const TFD_ERR: u32 = 0x01;
const TFD_BUSY: u32 = 0x88;

const SIG_ATA: u32 = 0x0000_0101;

// In the page of a port: the command list, received FIS and command table
const FIS_AT: usize = 0x400;
const TABLE_AT: usize = 0x500;
const PRDT_AT: usize = TABLE_AT + 0x80;

const ATA_IDENTIFY: u8 = 0xec;
const ATA_READ: u8 = 0xc8;
const ATA_READ_EXT: u8 = 0x25;
const ATA_WRITE: u8 = 0xca;
const ATA_WRITE_EXT: u8 = 0x35;
const ATA_FLUSH: u8 = 0xe7;
const ATA_FLUSH_EXT: u8 = 0xea;

/// Disks can take this long to spin up
const TIMEOUT: u32 = 15000;

#[derive(Clone, Copy)]
pub struct Port {
    regs: usize,
    mem: usize,
    lba48: bool,
}

struct State {
    ports: [Option<Port>; PORTS_MAX],
    count: usize,
    /// For the data, as it can come from any address, odd ones too
    buf: *mut u8,
}

static STATE: AppState<State> = AppState::new(State { ports: [None; PORTS_MAX], count: 0, buf: core::ptr::null_mut() });

impl Port {
    fn rd(&self, reg: usize) -> u32 {
        rd((self.regs + reg) as *const u32)
    }

    fn wr(&self, reg: usize, v: u32) {
        wr((self.regs + reg) as *mut u32, v)
    }

    fn connected(&self) -> bool {
        self.rd(P_SSTS) & 0xf == 3
    }

    fn stop(&self) -> bool {
        self.wr(P_CMD, self.rd(P_CMD) & !CMD_ST);

        if !wait_for(500, || self.rd(P_CMD) & CMD_CR == 0) {
            return false;
        }

        self.wr(P_CMD, self.rd(P_CMD) & !CMD_FRE);
        wait_for(500, || self.rd(P_CMD) & CMD_FR == 0)
    }

    /// Reset the link to the disk, with the port stopped
    fn reset_link(&self) {
        let ctl = self.rd(P_SCTL) & !0xf;
        self.wr(P_SCTL, ctl | 1);
        super::usb::sleep(5);
        self.wr(P_SCTL, ctl);
        wait_for(1000, || self.connected());
    }

    /// Let the port take commands, once the disk is ready
    fn start(&self) -> bool {
        self.wr(P_SERR, u32::MAX);
        self.wr(P_IS, u32::MAX);
        self.wr(P_CMD, self.rd(P_CMD) | CMD_FRE);

        if !wait_for(TIMEOUT, || !self.connected() || self.rd(P_TFD) & TFD_BUSY == 0) || !self.connected() {
            return false;
        }

        self.wr(P_CMD, self.rd(P_CMD) | CMD_ST);
        true
    }

    /// After a failed command
    fn recover(&self) {
        self.stop();

        if self.rd(P_TFD) & TFD_BUSY != 0 {
            self.reset_link();
        }

        self.start();
    }

    /// Run a command on len bytes of the buffer
    fn command(&self, cmd: u8, lba: u32, count: usize, len: usize, write: bool) -> bool {
        if !self.connected() || !wait_for(TIMEOUT, || self.rd(P_TFD) & TFD_BUSY == 0) {
            return false;
        }

        let ext = matches!(cmd, ATA_READ_EXT | ATA_WRITE_EXT | ATA_FLUSH_EXT);
        let l = lba.to_le_bytes();

        let mut fis = [0u8; 20];
        fis[0] = 0x27; // Register FIS, to the disk
        fis[1] = 0x80; // A command
        fis[2] = cmd;
        fis[4..7].copy_from_slice(&l[..3]);
        fis[7] = if cmd == ATA_IDENTIFY { 0 } else if ext { 0x40 } else { 0x40 | l[3] & 0x0f };
        fis[8] = if ext { l[3] } else { 0 };
        fis[12] = count as u8;
        fis[13] = if ext { (count >> 8) as u8 } else { 0 };

        for (i, w) in fis.chunks_exact(4).enumerate() {
            wr((self.mem + TABLE_AT + 4 * i) as *mut u32, u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
        }

        // One piece of memory for the data
        let prdt = (self.mem + PRDT_AT) as *mut u32;
        let head = self.mem as *mut u32;

        unsafe {
            wr(prdt, phys(STATE.get().buf));
            wr(prdt.add(1), 0);
            wr(prdt.add(2), 0);
            wr(prdt.add(3), len.max(2) as u32 - 1);

            let pieces = if len > 0 { 1 } else { 0 };
            wr(head, 5 | (write as u32) << 6 | pieces << 16);
            wr(head.add(1), 0);
            wr(head.add(2), (self.mem + TABLE_AT) as u32);
            wr(head.add(3), 0);
        }

        self.wr(P_IS, u32::MAX);
        compiler_fence(Ordering::SeqCst);
        self.wr(P_CI, 1);

        wait_for(TIMEOUT, || self.rd(P_CI) & 1 == 0 || self.rd(P_IS) & IS_ERRORS != 0 || !self.connected());
        compiler_fence(Ordering::SeqCst);

        let ok = self.rd(P_CI) & 1 == 0 && self.rd(P_IS) & IS_ERRORS == 0 && self.rd(P_TFD) & (TFD_BUSY | TFD_ERR) == 0;

        if !ok {
            self.recover();
        }

        ok
    }

    /// Run it again if it fails, the link can have a hiccup
    fn try_command(&self, cmd: u8, lba: u32, count: usize, len: usize, write: bool) -> bool {
        self.command(cmd, lba, count, len, write) || self.command(cmd, lba, count, len, write)
    }
}

/// Aligned memory that is never freed
fn dma_page(size: usize) -> *mut u8 {
    let p = unsafe { heap_alloc(size + PAGE, c"SATA".as_ptr() as *const u8, 0) };

    if p.is_null() {
        return p;
    }

    ((p as usize + PAGE - 1) & !(PAGE - 1)) as *mut u8
}

fn init_port(regs: usize) -> Option<Port> {
    let mut port = Port { regs, mem: 0, lba48: false };

    port.wr(P_IE, 0);

    if !port.stop() {
        return None;
    }

    let cmd = port.rd(P_CMD) & !CMD_ICC;
    port.wr(P_CMD, cmd | CMD_SUD | CMD_POD | CMD_ICC_ACTIVE);

    // Nothing plugged in
    if !wait_for(50, || port.connected()) {
        return None;
    }

    let mem = dma_page(PAGE);

    if mem.is_null() {
        return None;
    }

    port.mem = mem as usize;
    port.wr(P_CLB, phys(mem));
    port.wr(P_CLBU, 0);
    port.wr(P_FB, phys(mem) + FIS_AT as u32);
    port.wr(P_FBU, 0);

    if !port.start() {
        krn_print!("SATA: a disk is not ready\n");
        return None;
    }

    // Not a CD drive or a port multiplier
    (port.rd(P_SIG) == SIG_ATA).then_some(port)
}

fn init_controller(d: PciDev, found: &mut impl FnMut(usize, &[u16; 256])) {
    let base = (d.bar(5) & !0xf) as usize;

    if base == 0 {
        return;
    }

    d.enable();
    d.write16(0x04, d.read16(0x04) | 1 << 10); // No interrupts

    let reg = |r: usize| (base + r) as *mut u32;

    // Take the controller over from the BIOS
    if rd(reg(CAP2)) & 1 != 0 {
        wr(reg(BOHC), rd(reg(BOHC)) | 1 << 1);
        wait_for(2000, || rd(reg(BOHC)) & 1 == 0);
    }

    wr(reg(GHC), rd(reg(GHC)) | GHC_AE);
    wr(reg(GHC), rd(reg(GHC)) & !GHC_IE);

    let ports = rd(reg(PI));
    let st = STATE.get();

    for i in 0..32 {
        if ports & (1 << i) == 0 || st.count == PORTS_MAX {
            continue;
        }

        if st.buf.is_null() {
            st.buf = dma_page(CHUNK * SECTOR);

            if st.buf.is_null() {
                krn_print!("SATA: out of memory\n");
                return;
            }
        }

        let Some(mut port) = init_port(base + 0x100 + 0x80 * i) else {
            continue;
        };

        if !port.try_command(ATA_IDENTIFY, 0, 0, SECTOR, false) {
            krn_print!("SATA: a disk does not answer\n");
            continue;
        }

        let words = unsafe { core::ptr::read(st.buf as *const [u16; 256]) };
        port.lba48 = words[83] & 1 << 10 != 0;

        // Big sectors, when word 106 is valid and says so
        if words[106] & 0xd000 == 0x5000 {
            krn_print!("SATA: a disk doesn't have sectors of 512 bytes\n");
            continue;
        }

        st.ports[st.count] = Some(port);
        st.count += 1;
        found(st.count - 1, &words);
    }
}

/// Find the disks, found is called with the number and the IDENTIFY data
/// of each
pub fn init(mut found: impl FnMut(usize, &[u16; 256])) {
    pci::for_each(|d| {
        let (class, sub, prog_if) = d.class();

        // Intel ones in RAID mode work the same
        let raid = class == 0x01 && sub == 0x04 && d.read16(0) == 0x8086;

        if (class == 0x01 && sub == 0x06 && prog_if == 0x01) || raid {
            init_controller(d, &mut found);
        }
    });
}

/// Whether a disk has 48-bit addresses, for more than 128 GB
pub fn lba48(index: usize) -> bool {
    matches!(STATE.get().ports[index], Some(p) if p.lba48)
}

/// The caller checks that the sectors are on the disk and fit the buffer
pub fn read(index: usize, mut lba: u32, buf: &mut [u8]) -> bool {
    let st = STATE.get();

    let Some(port) = st.ports[index] else {
        return false;
    };

    for part in buf.chunks_mut(CHUNK * SECTOR) {
        let n = part.len() / SECTOR;
        let cmd = if port.lba48 { ATA_READ_EXT } else { ATA_READ };

        if !port.try_command(cmd, lba, n, part.len(), false) {
            krn_print!("SATA: read error at sector %u\n", lba);
            return false;
        }

        unsafe { core::ptr::copy_nonoverlapping(st.buf, part.as_mut_ptr(), part.len()) };
        lba += n as u32;
    }

    true
}

pub fn write(index: usize, mut lba: u32, buf: &[u8]) -> bool {
    let st = STATE.get();

    let Some(port) = st.ports[index] else {
        return false;
    };

    for part in buf.chunks(CHUNK * SECTOR) {
        let n = part.len() / SECTOR;
        let cmd = if port.lba48 { ATA_WRITE_EXT } else { ATA_WRITE };

        unsafe { core::ptr::copy_nonoverlapping(part.as_ptr(), st.buf, part.len()) };

        if !port.try_command(cmd, lba, n, part.len(), true) {
            krn_print!("SATA: write error at sector %u\n", lba);
            return false;
        }

        lba += n as u32;
    }

    // Nothing is lost on power off after this
    let flush = if port.lba48 { ATA_FLUSH_EXT } else { ATA_FLUSH };
    port.try_command(flush, 0, 0, 0, false)
}
