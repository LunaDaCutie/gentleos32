// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/install.rs - Install GentleOS on a hard disk
//
// The boot loader loads the whole system when I is pressed while booting,
// from a floppy, a CD or a USB key. This copies it to the start of a hard
// disk, before a FAT partition that fills the rest of it:
//
//   LBA 0          boot sector, with a partition table
//   LBA 1 - n      the rest of the boot loader, the kernel and the initrd
//   LBA 2048 -     a FAT16 (up to 1 GB) or FAT32 partition, drive C:

use crate::base::heap::{heap_alloc, heap_free};
use crate::kernel::ata;

const SECTOR: usize = 512;
pub const PART_START: u32 = 2048;
/// The smallest disk, for an 8 MB partition
pub const MIN_SECTORS: u32 = PART_START + 16384;
/// The biggest partition, up to the 128 GB that 28-bit disk addresses
/// reach. The rest of a bigger disk is left alone.
const END_MAX: u32 = 1 << 28;
/// Sectors written at a time
const CHUNK: usize = 64;

/// The system image to install, loaded by the boot loader, if any
pub fn image() -> Option<&'static [u8]> {
    let si = crate::os::system_info();

    if si.install_size < SECTOR as u32 * 2 {
        return None;
    }

    Some(unsafe { core::slice::from_raw_parts(si.install_start as *const u8, si.install_size as usize) })
}

fn put16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// A zeroed buffer of CHUNK sectors, freed when dropped
struct Buffer(*mut u8);

impl Buffer {
    fn new() -> Option<Buffer> {
        let p = unsafe { heap_alloc(CHUNK * SECTOR, c"install buffer".as_ptr() as *const u8, 0) };
        (!p.is_null()).then(|| Buffer(p))
    }

    fn get(&mut self) -> &mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(self.0, CHUNK * SECTOR) }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { heap_free(self.0) };
    }
}

fn write(disk: usize, lba: u32, count: usize, data: &[u8]) -> Result<(), &'static str> {
    ata::write(disk, lba, count, data).then_some(()).ok_or("Could not write to the disk")
}

fn zero(disk: usize, buf: &mut Buffer, mut lba: u32, mut count: u32) -> Result<(), &'static str> {
    let zeros = buf.get();
    zeros.fill(0);

    while count > 0 {
        let n = count.min(CHUNK as u32);
        write(disk, lba, n as usize, zeros)?;
        lba += n;
        count -= n;
    }

    Ok(())
}

/// The layout of a new FAT file system
pub struct Layout {
    pub fat32: bool,
    cluster_sectors: u32,
    reserved: u32,
    fat_sectors: u32,
    root_sectors: u32,
    total: u32,
}

/// FAT16 up to 1 GB, FAT32 above, with clusters of 512 B to 16 KB
pub fn layout(total: u32) -> Layout {
    let fat32 = total >= 2 * 1024 * 1024;
    let reserved = if fat32 { 32 } else { 1 };
    let root_sectors = if fat32 { 0 } else { 32 };
    let entry = if fat32 { 4 } else { 2 };
    let mut cluster_sectors = 1;

    if fat32 {
        cluster_sectors = if total < 16 << 21 { 8 } else if total < 32 << 21 { 16 } else { 32 };
    } else {
        while total / cluster_sectors >= 65525 - 16 {
            cluster_sectors *= 2;
        }
    }

    // The FAT size depends on the clusters left after it, so repeat
    let mut fat_sectors = 1;

    loop {
        let clusters = (total - reserved - 2 * fat_sectors - root_sectors) / cluster_sectors;
        let need = ((clusters + 2) * entry).div_ceil(SECTOR as u32);

        if need <= fat_sectors {
            break;
        }

        fat_sectors = need;
    }

    Layout { fat32, cluster_sectors, reserved, fat_sectors, root_sectors, total }
}

/// Make an empty FAT file system in the partition
fn format(disk: usize, buf: &mut Buffer, l: &Layout) -> Result<(), &'static str> {
    let start = PART_START;
    let fat_start = start + l.reserved;
    let root = fat_start + 2 * l.fat_sectors;

    // The FATs and the root directory, empty
    let root_len = if l.fat32 { l.cluster_sectors } else { l.root_sectors };
    zero(disk, buf, start, l.reserved)?;
    zero(disk, buf, fat_start, 2 * l.fat_sectors + root_len)?;

    let b = buf.get();
    b[..SECTOR].fill(0);

    if l.fat32 {
        // Media, the end of the chain, and the root directory in cluster 2
        put32(b, 0, 0x0fff_fff8);
        put32(b, 4, 0x0fff_ffff);
        put32(b, 8, 0x0fff_ffff);
    } else {
        put32(b, 0, 0xffff_fff8);
    }

    write(disk, fat_start, 1, b)?;
    write(disk, fat_start + l.fat_sectors, 1, b)?;

    // The volume label
    b[..SECTOR].fill(0);
    b[..11].copy_from_slice(b"GENTLEOS   ");
    b[11] = 0x08;
    write(disk, root, 1, b)?;

    // The boot sector, last, so a disk only half formatted is not used
    b[..SECTOR].fill(0);
    b[..3].copy_from_slice(if l.fat32 { &[0xeb, 0x58, 0x90] } else { &[0xeb, 0x3c, 0x90] });
    b[3..11].copy_from_slice(b"GENTLEOS");
    put16(b, 11, SECTOR as u16);
    b[13] = l.cluster_sectors as u8;
    put16(b, 14, l.reserved as u16);
    b[16] = 2;
    put16(b, 17, if l.fat32 { 0 } else { 512 });
    b[21] = 0xf8;
    put16(b, 24, 63);
    put16(b, 26, 255);
    put32(b, 28, start);

    if l.total < 0x10000 && !l.fat32 {
        put16(b, 19, l.total as u16);
    } else {
        put32(b, 32, l.total);
    }

    let serial = crate::kernel::timer::krn_timer_get_msecs() ^ 0x47e7_1e05;
    let (ebpb, kind): (usize, &[u8]) = if l.fat32 { (64, b"FAT32   ") } else { (36, b"FAT16   ") };

    if l.fat32 {
        put32(b, 36, l.fat_sectors);
        put32(b, 44, 2); // Root directory cluster
        put16(b, 48, 1); // FSInfo sector
        put16(b, 50, 6); // Backup boot sector
    } else {
        put16(b, 22, l.fat_sectors as u16);
    }

    b[ebpb] = 0x80;
    b[ebpb + 2] = 0x29;
    put32(b, ebpb + 3, serial);
    b[ebpb + 7..ebpb + 18].copy_from_slice(b"GENTLEOS   ");
    b[ebpb + 18..ebpb + 26].copy_from_slice(kind);
    b[510] = 0x55;
    b[511] = 0xaa;

    if l.fat32 {
        // FSInfo, with the free count unknown, then the backups
        let info = &mut b[SECTOR..2 * SECTOR];
        info.fill(0);
        put32(info, 0, 0x4161_5252);
        put32(info, 484, 0x6141_7272);
        put32(info, 488, 0xffff_ffff);
        put32(info, 492, 0xffff_ffff);
        put32(info, 508, 0xaa55_0000);
        write(disk, start + 6, 2, b)?;
        write(disk, start + 1, 1, &b[SECTOR..])?;
    }

    write(disk, start, 1, b)
}

/// The steps of an install, for the Installer app to show one at a time
pub const STEPS: [&core::ffi::CStr; 3] = [c"Formatting the disk...", c"Copying the system...", c"Making the disk bootable..."];

/// Do one step of installing on a disk
pub fn step(disk: usize, step: usize) -> Result<(), &'static str> {
    let image = image().ok_or("Restart and press I while booting")?;
    let sectors = ata::disk(disk).sectors;
    let system = image.len().div_ceil(SECTOR);
    let part_sectors = sectors.min(END_MAX).saturating_sub(PART_START);

    if sectors < MIN_SECTORS {
        return Err("The disk is too small, 9 MB at least");
    }

    if system >= PART_START as usize {
        return Err("The system is too big for the disk layout");
    }

    let mut buf = Buffer::new().ok_or("Not enough memory")?;

    match step {
        0 => format(disk, &mut buf, &layout(part_sectors)),
        1 => {
            // All but the boot sector, which is written last
            let mut lba = 1;

            while lba < system {
                let n = (system - lba).min(CHUNK);
                let b = buf.get();
                b.fill(0);
                let end = ((lba + n) * SECTOR).min(image.len());
                b[..end - lba * SECTOR].copy_from_slice(&image[lba * SECTOR..end]);
                write(disk, lba as u32, n, b)?;
                lba += n;
            }

            Ok(())
        }
        _ => {
            let b = buf.get();
            b[..SECTOR].copy_from_slice(&image[..SECTOR]);

            // No BPB of the floppy, the FAT is in the partition
            b[3..62].fill(0);

            // One partition, active, from 1 MB to the end, with LBA only
            let fat32 = layout(part_sectors).fat32;
            b[446..510].fill(0);
            b[446] = 0x80;
            b[447..450].copy_from_slice(&[0xfe, 0xff, 0xff]);
            b[450] = if fat32 { 0x0c } else { 0x0e };
            b[451..454].copy_from_slice(&[0xfe, 0xff, 0xff]);
            put32(b, 454, PART_START);
            put32(b, 458, part_sectors);
            b[510] = 0x55;
            b[511] = 0xaa;
            write(disk, 0, 1, b)?;

            crate::base::fat::fat_rescan();
            Ok(())
        }
    }
}
