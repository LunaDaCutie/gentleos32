// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/ata.rs - Driver for ATA (IDE) disks, CompactFlash included
//
// Looks for disks on the two standard channels, and reads them with
// programmed I/O (PIO). The CPU waits for each sector, without interrupts,
// which is simple and fast enough for files. The SATA disks of
// kernel/ahci.rs are numbered after them.

use super::ahci;
use super::cpu::{inb, inw, outb, outw};
use crate::krn_print;
use crate::os::AppState;

const SECTOR_SIZE: usize = 512;

// Registers, from the base port of a channel
const REG_DATA: u16 = 0;
const REG_COUNT: u16 = 2;
const REG_LBA0: u16 = 3;
const REG_LBA1: u16 = 4;
const REG_LBA2: u16 = 5;
const REG_DRIVE: u16 = 6;
const REG_STATUS: u16 = 7;
const REG_COMMAND: u16 = 7;

const STATUS_ERR: u8 = 0x01;
const STATUS_DRQ: u8 = 0x08;
const STATUS_DF: u8 = 0x20;
const STATUS_BSY: u8 = 0x80;

const CMD_READ: u8 = 0x20;
const CMD_WRITE: u8 = 0x30;
const CMD_FLUSH: u8 = 0xe7;
const CMD_IDENTIFY: u8 = 0xec;

// nIEN in the device control register: no interrupts, we poll
const CONTROL_NO_IRQ: u8 = 0x02;

// About a second of polling at most, on a slow machine
const TIMEOUT: u32 = 1_000_000;

/// The channels: base port and control port
const CHANNELS: [(u16, u16); 2] = [(0x1f0, 0x3f6), (0x170, 0x376)];

pub const DISKS_MAX: usize = 8;

#[derive(Clone, Copy)]
pub struct Disk {
    pub base: u16,
    pub control: u16,
    pub slave: bool,
    /// The number of a SATA disk in kernel/ahci.rs, the rest is for IDE
    pub sata: Option<usize>,
    /// Number of sectors: IDE disks have 28-bit addresses, up to 128 GB
    pub sectors: u32,
    pub model: [u8; 40],
}

struct Disks {
    list: [Disk; DISKS_MAX],
    count: usize,
}

static DISKS: AppState<Disks> = AppState::new(unsafe { core::mem::zeroed() });

/// Wait 400 ns, for the drive to put its status after a change
fn delay(control: u16) {
    for _ in 0..4 {
        inb(control);
    }
}

/// Wait until the drive is not busy, return its status, or None on timeout
fn wait_ready(base: u16) -> Option<u8> {
    for _ in 0..TIMEOUT {
        let status = inb(base + REG_STATUS);

        if status & STATUS_BSY == 0 {
            return Some(status);
        }
    }

    None
}

/// Wait until the drive has data, false on error or timeout
fn wait_data(base: u16) -> bool {
    for _ in 0..TIMEOUT {
        let status = inb(base + REG_STATUS);

        if status & STATUS_BSY != 0 {
            continue;
        }

        if status & (STATUS_ERR | STATUS_DF) != 0 {
            return false;
        }

        if status & STATUS_DRQ != 0 {
            return true;
        }
    }

    false
}

fn select(base: u16, control: u16, slave: bool, lba_top: u8) {
    outb(0xe0 | ((slave as u8) << 4) | (lba_top & 0x0f), base + REG_DRIVE);
    delay(control);
}

/// The model name has the two bytes of each word swapped
fn set_model(disk: &mut Disk, words: &[u16; 256]) {
    for i in 0..20 {
        disk.model[2 * i] = (words[27 + i] >> 8) as u8;
        disk.model[2 * i + 1] = words[27 + i] as u8;
    }
}

/// A SATA disk, from its IDENTIFY data
fn sata_disk(number: usize, words: &[u16; 256]) -> Disk {
    let mut sectors = words[60] as u32 | (words[61] as u32) << 16;

    if ahci::lba48(number) {
        let all = (0..4).fold(0u64, |n, i| n | (words[100 + i] as u64) << (16 * i));
        sectors = sectors.max(all.min(u32::MAX as u64) as u32);
    }

    let mut disk = Disk { base: 0, control: 0, slave: false, sata: Some(number), sectors, model: [b' '; 40] };
    set_model(&mut disk, words);
    disk
}

fn identify(base: u16, control: u16, slave: bool) -> Option<Disk> {
    select(base, control, slave, 0);

    for reg in [REG_COUNT, REG_LBA0, REG_LBA1, REG_LBA2] {
        outb(0, base + reg);
    }

    outb(CMD_IDENTIFY, base + REG_COMMAND);
    delay(control);

    // No drive at all, or nothing on the channel (a floating bus)
    let status = inb(base + REG_STATUS);

    if status == 0 || status == 0xff {
        return None;
    }

    wait_ready(base)?;

    // CD-ROM drives (ATAPI) answer with a signature here, skip them
    if inb(base + REG_LBA1) != 0 || inb(base + REG_LBA2) != 0 {
        return None;
    }

    if !wait_data(base) {
        return None;
    }

    let mut words = [0u16; 256];

    for w in words.iter_mut() {
        *w = inw(base + REG_DATA);
    }

    let mut disk = Disk {
        base,
        control,
        slave,
        sata: None,
        sectors: words[60] as u32 | (words[61] as u32) << 16,
        model: [b' '; 40],
    };

    set_model(&mut disk, &words);

    if disk.sectors == 0 {
        return None;
    }

    Some(disk)
}

/// The model name of a disk, without the trailing spaces
pub fn model(disk: &Disk) -> &[u8] {
    let len = disk.model.iter().rposition(|&c| c != b' ').map_or(0, |i| i + 1);
    &disk.model[..len]
}

pub fn count() -> usize {
    DISKS.get().count
}

pub fn disk(index: usize) -> Disk {
    DISKS.get().list[index]
}

/// Read sectors into buf, which must hold count * 512 bytes
pub fn read(index: usize, lba: u32, count: usize, buf: &mut [u8]) -> bool {
    if index >= DISKS.get().count {
        return false;
    }

    let d = DISKS.get().list[index];

    if buf.len() < count * SECTOR_SIZE || lba as u64 + count as u64 > d.sectors as u64 {
        return false;
    }

    if let Some(n) = d.sata {
        return ahci::read(n, lba, &mut buf[..count * SECTOR_SIZE]);
    }

    let mut done = 0;

    // At most 255 sectors per command, 0 would mean 256
    while done < count {
        let n = (count - done).min(255);
        let at = lba + done as u32;

        if wait_ready(d.base).is_none() {
            return false;
        }

        select(d.base, d.control, d.slave, (at >> 24) as u8);
        outb(n as u8, d.base + REG_COUNT);
        outb(at as u8, d.base + REG_LBA0);
        outb((at >> 8) as u8, d.base + REG_LBA1);
        outb((at >> 16) as u8, d.base + REG_LBA2);
        outb(CMD_READ, d.base + REG_COMMAND);

        for s in 0..n {
            delay(d.control);

            if !wait_data(d.base) {
                krn_print!("ATA: read error at sector %u\n", at + s as u32);
                return false;
            }

            let sector = &mut buf[(done + s) * SECTOR_SIZE..][..SECTOR_SIZE];

            for pair in sector.chunks_exact_mut(2) {
                let w = inw(d.base + REG_DATA);
                pair[0] = w as u8;
                pair[1] = (w >> 8) as u8;
            }
        }

        done += n;
    }

    true
}

/// Write sectors from buf, which must hold count * 512 bytes
pub fn write(index: usize, lba: u32, count: usize, buf: &[u8]) -> bool {
    if index >= DISKS.get().count {
        return false;
    }

    let d = DISKS.get().list[index];

    if buf.len() < count * SECTOR_SIZE || lba as u64 + count as u64 > d.sectors as u64 {
        return false;
    }

    if let Some(n) = d.sata {
        return ahci::write(n, lba, &buf[..count * SECTOR_SIZE]);
    }

    let mut done = 0;

    while done < count {
        let n = (count - done).min(255);
        let at = lba + done as u32;

        if wait_ready(d.base).is_none() {
            return false;
        }

        select(d.base, d.control, d.slave, (at >> 24) as u8);
        outb(n as u8, d.base + REG_COUNT);
        outb(at as u8, d.base + REG_LBA0);
        outb((at >> 8) as u8, d.base + REG_LBA1);
        outb((at >> 16) as u8, d.base + REG_LBA2);
        outb(CMD_WRITE, d.base + REG_COMMAND);

        for s in 0..n {
            delay(d.control);

            if !wait_data(d.base) {
                krn_print!("ATA: write error at sector %u\n", at + s as u32);
                return false;
            }

            let sector = &buf[(done + s) * SECTOR_SIZE..][..SECTOR_SIZE];

            for pair in sector.chunks_exact(2) {
                outw(pair[0] as u16 | (pair[1] as u16) << 8, d.base + REG_DATA);
            }
        }

        done += n;
    }

    // Make the drive write out its cache, so nothing is lost on power off
    delay(d.control);
    wait_ready(d.base);
    outb(CMD_FLUSH, d.base + REG_COMMAND);
    delay(d.control);

    matches!(wait_ready(d.base), Some(status) if status & (STATUS_ERR | STATUS_DF) == 0)
}

pub fn krn_ata_init() {
    let disks = DISKS.get();

    krn_print!("Initializing hard disks... ");

    for (base, control) in CHANNELS {
        outb(CONTROL_NO_IRQ, control);

        for slave in [false, true] {
            if disks.count == DISKS_MAX {
                break;
            }

            if let Some(d) = identify(base, control, slave) {
                disks.list[disks.count] = d;
                disks.count += 1;
            }
        }
    }

    ahci::init(|number, words| {
        if disks.count < DISKS_MAX {
            disks.list[disks.count] = sata_disk(number, words);
            disks.count += 1;
        }
    });

    krn_print!("found %u\n", disks.count as u32);

    for i in 0..disks.count {
        let d = disks.list[i];
        let mut name = [0u8; 41];
        name[..model(&d).len()].copy_from_slice(model(&d));
        krn_print!("- Disk %u: %s, %u MB\n", i as u32, name.as_ptr(), d.sectors >> 11);
    }
}
