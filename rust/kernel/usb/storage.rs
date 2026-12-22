// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/usb/storage.rs - USB flash drives
//
// Mass storage with bulk-only transport and SCSI commands, of 512-byte
// sectors. They become FAT drives after the hard disks.

use super::{bulk, clear_halt, Dev, Ep, XFER_MAX};
use crate::krn_print;
use crate::os::AppState;

const DISKS_MAX: usize = 4;
const SECTOR: usize = 512;

#[derive(Clone, Copy)]
pub struct Disk {
    dev: Dev,
    ep_in: Ep,
    ep_out: Ep,
    tag: u32,
    pub sectors: u32,
}

struct Disks {
    list: [Option<Disk>; DISKS_MAX],
}

static DISKS: AppState<Disks> = AppState::new(Disks { list: [None; DISKS_MAX] });

/// A SCSI command, with the data read into or written from data
fn command(d: &mut Disk, cb: &[u8], input: bool, data: &mut [u8]) -> Result<(), ()> {
    d.tag = d.tag.wrapping_add(1);

    let mut cbw = [0u8; 31];
    cbw[0..4].copy_from_slice(&0x4342_5355u32.to_le_bytes());
    cbw[4..8].copy_from_slice(&d.tag.to_le_bytes());
    cbw[8..12].copy_from_slice(&(data.len() as u32).to_le_bytes());
    cbw[12] = if input { 0x80 } else { 0 };
    cbw[14] = cb.len() as u8;
    cbw[15..15 + cb.len()].copy_from_slice(cb);

    let dev = d.dev;

    if bulk(&dev, &mut d.ep_out, false, &mut cbw).is_err() {
        clear_halt(&dev, &mut d.ep_out, false);
        return Err(());
    }

    if !data.is_empty() {
        let ep = if input { &mut d.ep_in } else { &mut d.ep_out };

        if bulk(&dev, ep, input, data).is_err() {
            clear_halt(&dev, ep, input);
        }
    }

    let mut csw = [0u8; 13];

    if bulk(&dev, &mut d.ep_in, true, &mut csw).is_err() {
        // Once more after a stall, as the specification says
        clear_halt(&dev, &mut d.ep_in, true);
        bulk(&dev, &mut d.ep_in, true, &mut csw)?;
    }

    let ok = csw[0..4] == 0x5342_5355u32.to_le_bytes() && csw[4..8] == d.tag.to_le_bytes() && csw[12] == 0;
    ok.then_some(()).ok_or(())
}

fn request_sense(d: &mut Disk) {
    let mut sense = [0u8; 18];
    let _ = command(d, &[0x03, 0, 0, 0, 18, 0], true, &mut sense);
}

fn rw(n: usize, mut lba: u32, count: usize, buf: *mut u8, write: bool) -> bool {
    let disks = DISKS.get();

    let Some(d) = disks.list.get_mut(n).and_then(|d| d.as_mut()) else {
        return false;
    };

    if lba as u64 + count as u64 > d.sectors as u64 {
        return false;
    }

    let mut done = 0;

    while done < count {
        let k = (count - done).min(XFER_MAX / SECTOR);
        let data = unsafe { core::slice::from_raw_parts_mut(buf.add(done * SECTOR), k * SECTOR) };
        let l = lba.to_be_bytes();
        let cb = [if write { 0x2a } else { 0x28 }, 0, l[0], l[1], l[2], l[3], 0, (k >> 8) as u8, k as u8, 0];

        if command(d, &cb, !write, data).is_err() && {
            request_sense(d);
            command(d, &cb, !write, data).is_err()
        } {
            krn_print!("USB: drive %u failed at sector %u\n", n as u32 + 1, lba);
            return false;
        }

        done += k;
        lba += k as u32;
    }

    true
}

pub fn read(n: usize, lba: u32, count: usize, buf: &mut [u8]) -> bool {
    buf.len() >= count * SECTOR && rw(n, lba, count, buf.as_mut_ptr(), false)
}

pub fn write(n: usize, lba: u32, count: usize, buf: &[u8]) -> bool {
    // The data is only read from buf when writing
    buf.len() >= count * SECTOR && rw(n, lba, count, buf.as_ptr() as *mut u8, true)
}

/// The number of drive slots, see present
pub fn count() -> usize {
    DISKS_MAX
}

pub fn present(n: usize) -> bool {
    n < DISKS_MAX && DISKS.get().list[n].is_some()
}

/// A drive taken out
pub fn detach(n: usize) {
    DISKS.get().list[n] = None;
}

/// A drive plugged in, its slot
pub fn attach(dev: Dev, ep_in: Ep, ep_out: Ep) -> Option<usize> {
    let disks = DISKS.get();
    let slot = disks.list.iter().position(|d| d.is_none())?;

    let mut d = Disk { dev, ep_in, ep_out, tag: 0, sectors: 0 };

    // Drives take a moment to be ready after they're plugged in
    let ready = (0..10).any(|_| {
        let ok = command(&mut d, &[0; 6], false, &mut []).is_ok();

        if !ok {
            request_sense(&mut d);
            super::sleep(100);
        }

        ok
    });

    let mut cap = [0u8; 8];

    if !ready || command(&mut d, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], true, &mut cap).is_err() {
        krn_print!("USB: a drive is not ready\n");
        return None;
    }

    let last = u32::from_be_bytes([cap[0], cap[1], cap[2], cap[3]]);
    let block = u32::from_be_bytes([cap[4], cap[5], cap[6], cap[7]]);

    if block != SECTOR as u32 {
        krn_print!("USB: a drive has sectors of %u bytes, not 512\n", block);
        return None;
    }

    d.sectors = last.saturating_add(1);
    disks.list[slot] = Some(d);
    krn_print!("USB: drive %u, %u MB\n", slot as u32 + 1, d.sectors >> 11);
    Some(slot)
}
