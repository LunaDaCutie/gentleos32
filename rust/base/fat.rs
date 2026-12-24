// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/fat.rs - FAT12, FAT16 and FAT32 file systems
//
// Finds the FAT volumes on the ATA disks: the partitions of a disk with an
// MBR, or a disk formatted as one volume, like a CompactFlash card or a
// "superfloppy". The floppy is A:, the hard disk C:, the others from D:.
// Directories are read with their long names (LFN), and files whole into
// memory.
//
// Files can be written whole too, in place of an old one or as a new one,
// once writing is turned on in Settings: it's off at boot, to keep the
// disks of a real machine safe from bugs.

use crate::base::time::{time_get, Time};
use crate::kernel::{ata, floppy, usb};
use crate::krn_print;
use crate::os::AppState;

const SECTOR: usize = 512;
pub const VOLUMES_MAX: usize = 16;
pub const NAME_MAX: usize = 63;

pub const ATTR_DIR: u8 = 0x10;
const ATTR_VOLUME: u8 = 0x08;
const ATTR_LFN: u8 = 0x0f;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Fat12,
    Fat16,
    Fat32,
}

#[derive(Clone, Copy)]
pub struct Volume {
    pub disk: usize,
    pub kind: Kind,
    pub letter: u8,
    pub label: [u8; 11],
    /// Size in KB
    pub size_kb: u32,

    cluster_sectors: u32,
    fat_start: u32,
    fat_sectors: u32,
    fats: u32,
    fsinfo: u32,
    root_start: u32,
    root_sectors: u32,
    data_start: u32,
    root_cluster: u32,
    clusters: u32,
}

/// One file or directory, as read from a directory
#[derive(Clone, Copy)]
pub struct DirEntry {
    pub name: [u8; NAME_MAX + 1],
    pub len: usize,
    pub short: [u8; 11],
    pub attr: u8,
    pub cluster: u32,
    pub size: u32,
}

impl DirEntry {
    pub const EMPTY: DirEntry = DirEntry { name: [0; NAME_MAX + 1], len: 0, short: [0; 11], attr: 0, cluster: 0, size: 0 };

    pub fn is_dir(&self) -> bool {
        self.attr & ATTR_DIR != 0
    }

    pub fn name(&self) -> &[u8] {
        &self.name[..self.len]
    }
}

struct Volumes {
    list: [Volume; VOLUMES_MAX],
    count: usize,
    // The sector of the FAT read last, to not read it for every cluster
    fat_buf: [u8; 2 * SECTOR],
    fat_lba: u32,
    fat_disk: usize,
    // Where to look for free clusters next, and if FSInfo was updated
    free_hint: [u32; VOLUMES_MAX],
    fsinfo_done: [bool; VOLUMES_MAX],
    // Where the long name entries of the last entry scanned are
    lfn_slots: ([(u32, usize); LFN_MAX], usize),
}

/// The most long name entries a name has: other systems allow 255 chars
const LFN_MAX: usize = 20;

/// Whether files may be written, see Settings
pub static WRITE_ENABLED: AppState<bool> = AppState::new(false);

static VOLUMES: AppState<Volumes> = AppState::new(unsafe { core::mem::zeroed() });

fn le16(b: &[u8], at: usize) -> u32 {
    b[at] as u32 | (b[at + 1] as u32) << 8
}

fn le32(b: &[u8], at: usize) -> u32 {
    le16(b, at) | le16(b, at + 2) << 16
}

/// The number of volume slots, some of them for drives taken out
pub fn count() -> usize {
    VOLUMES.get().count
}

/// The disk number of a volume whose drive was taken out. Its slot is
/// kept, so the volume numbers apps keep don't point to another drive.
const GONE: usize = usize::MAX;

pub fn present(index: usize) -> bool {
    index < count() && VOLUMES.get().list[index].disk != GONE
}

/// The number of drives there now
pub fn drives() -> usize {
    (0..count()).filter(|&i| present(i)).count()
}

/// The volume number of the nth drive there now
pub fn nth(n: usize) -> usize {
    (0..count()).filter(|&i| present(i)).nth(n).unwrap_or(0)
}

pub fn volume(index: usize) -> Volume {
    VOLUMES.get().list[index]
}

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Fat12 => "FAT12",
        Kind::Fat16 => "FAT16",
        Kind::Fat32 => "FAT32",
    }
}

/// The volume label, without the trailing spaces
pub fn label(v: &Volume) -> &[u8] {
    let len = v.label.iter().rposition(|&c| c != b' ' && c != 0).map_or(0, |i| i + 1);
    &v.label[..len]
}

/// Make a volume from its boot sector, if it is a FAT one
fn parse_boot_sector(disk: usize, start: u32, b: &[u8; SECTOR]) -> Option<Volume> {
    let bytes_per_sector = le16(b, 11);
    let cluster_sectors = b[13] as u32;
    let reserved = le16(b, 14);
    let fats = b[16] as u32;
    let root_entries = le16(b, 17);
    let total16 = le16(b, 19);
    let fat_size16 = le16(b, 22);
    let total32 = le32(b, 32);
    let fat_size32 = le32(b, 36);

    let jump_ok = b[0] == 0xeb || b[0] == 0xe9;

    if !jump_ok
        || bytes_per_sector != SECTOR as u32
        || cluster_sectors == 0
        || cluster_sectors & (cluster_sectors - 1) != 0
        || reserved == 0
        || fats == 0
        || fats > 2
    {
        return None;
    }

    let fat_size = if fat_size16 != 0 { fat_size16 } else { fat_size32 };
    let total = if total16 != 0 { total16 } else { total32 };
    let root_sectors = (root_entries * 32).div_ceil(SECTOR as u32);
    let data = fats.checked_mul(fat_size)?.checked_add(reserved + root_sectors)?;

    if fat_size == 0 || total <= data {
        return None;
    }

    let clusters = (total - data) / cluster_sectors;
    let kind = if clusters < 4085 {
        Kind::Fat12
    } else if clusters < 65525 {
        Kind::Fat16
    } else {
        Kind::Fat32
    };

    // The label is at a different place in FAT32
    let label_at = if kind == Kind::Fat32 { 71 } else { 43 };
    let mut label = [b' '; 11];
    label.copy_from_slice(&b[label_at..label_at + 11]);

    Some(Volume {
        disk,
        kind,
        letter: 0,
        label,
        size_kb: total / 2,
        cluster_sectors,
        fat_start: start + reserved,
        fat_sectors: fat_size,
        fats,
        fsinfo: if kind == Kind::Fat32 { start + le16(b, 48) } else { 0 },
        root_start: start + reserved + fats * fat_size,
        root_sectors,
        data_start: start + data,
        root_cluster: if kind == Kind::Fat32 { le32(b, 44) } else { 0 },
        clusters,
    })
}

fn add_volume(v: Volume) {
    let vols = VOLUMES.get();

    // A new slot, or the slot of a drive taken out when there's none left
    let slot = if vols.count < VOLUMES_MAX {
        vols.count
    } else if let Some(i) = (0..VOLUMES_MAX).find(|&i| vols.list[i].disk == GONE) {
        i
    } else {
        return;
    };

    // The floppy is A:, the first volume of the hard disks C: (where
    // GentleOS is installed), the others the first letter free from D:
    let used = |l: u8| vols.list[..vols.count].iter().any(|x| x.disk != GONE && x.letter == l);
    let mut v = v;
    v.letter = if v.disk == FLOPPY {
        b'A'
    } else if v.disk < USB && !used(b'C') {
        b'C'
    } else {
        (b'D'..=b'Z').find(|&l| !used(l)).unwrap_or(b'Z')
    };

    vols.list[slot] = v;
    vols.free_hint[slot] = 0;
    vols.fsinfo_done[slot] = false;
    vols.count = vols.count.max(slot + 1);
}

/// Add the volumes of a disk plugged in
pub fn add_disk(disk: usize) {
    VOLUMES.get().fat_disk = GONE;
    scan_disk(disk);
}

/// Forget the volumes of a disk taken out
pub fn remove_disk(disk: usize) {
    let vols = VOLUMES.get();
    vols.fat_disk = GONE;

    for v in vols.list[..vols.count].iter_mut().filter(|v| v.disk == disk) {
        v.disk = GONE;
    }
}

/// Partition types which hold a FAT volume
fn is_fat_partition(kind: u8) -> bool {
    matches!(kind, 0x01 | 0x04 | 0x06 | 0x0b | 0x0c | 0x0e)
}

/// The disk number of the floppy drive A:, the others are ATA disks
pub const FLOPPY: usize = 0x80;
/// The disk number of the first USB drive
pub const USB: usize = 0x40;

fn disk_read(disk: usize, lba: u32, count: usize, buf: &mut [u8]) -> bool {
    if disk == FLOPPY {
        floppy::read(lba, count, buf)
    } else if disk >= USB {
        usb::storage::read(disk - USB, lba, count, buf)
    } else {
        ata::read(disk, lba, count, buf)
    }
}

fn disk_write(disk: usize, lba: u32, count: usize, buf: &[u8]) -> bool {
    if disk == FLOPPY {
        floppy::write(lba, count, buf)
    } else if disk >= USB {
        usb::storage::write(disk - USB, lba, count, buf)
    } else {
        ata::write(disk, lba, count, buf)
    }
}

fn scan_disk(disk: usize) {
    let mut b = [0u8; SECTOR];

    if !disk_read(disk, 0, 1, &mut b) {
        return;
    }

    // A disk formatted as one volume, without partitions
    if let Some(v) = parse_boot_sector(disk, 0, &b) {
        add_volume(v);
        return;
    }

    if b[510] != 0x55 || b[511] != 0xaa {
        return;
    }

    // The four primary partitions of the MBR
    let parts = b;

    for i in 0..4 {
        let e = &parts[446 + 16 * i..][..16];
        let start = le32(e, 8);

        if !is_fat_partition(e[4]) || start == 0 {
            continue;
        }

        if disk_read(disk, start, 1, &mut b) {
            if let Some(v) = parse_boot_sector(disk, start, &b) {
                add_volume(v);
            }
        }
    }
}

/// Where the FAT entry of a cluster is: its sector, and the offset in it
fn fat_pos(v: &Volume, cluster: u32) -> (u32, usize) {
    let offset = match v.kind {
        Kind::Fat12 => cluster + cluster / 2,
        Kind::Fat16 => cluster * 2,
        Kind::Fat32 => cluster * 4,
    };

    (v.fat_start + offset / SECTOR as u32, (offset % SECTOR as u32) as usize)
}

/// Read the sectors of the FAT with this entry into the cache. Two of
/// them, since a FAT12 entry can be split between them.
fn load_fat(v: &Volume, lba: u32) -> bool {
    let vols = VOLUMES.get();

    if vols.fat_lba != lba || vols.fat_disk != v.disk {
        if !disk_read(v.disk, lba, 2, &mut vols.fat_buf) {
            vols.fat_lba = 0;
            return false;
        }

        vols.fat_lba = lba;
        vols.fat_disk = v.disk;
    }

    true
}

/// The value in the FAT for a cluster, 0 if it's free
fn fat_entry(v: &Volume, cluster: u32) -> Option<u32> {
    let (lba, at) = fat_pos(v, cluster);

    if !load_fat(v, lba) {
        return None;
    }

    let b = &VOLUMES.get().fat_buf;

    Some(match v.kind {
        Kind::Fat12 => {
            let e = le16(b, at);
            if cluster & 1 != 0 { e >> 4 } else { e & 0xfff }
        }
        Kind::Fat16 => le16(b, at),
        Kind::Fat32 => le32(b, at) & 0x0fff_ffff,
    })
}

/// The cluster after this one in its chain, or None at the end
fn next_cluster(v: &Volume, cluster: u32) -> Option<u32> {
    let end = match v.kind {
        Kind::Fat12 => 0xff8,
        Kind::Fat16 => 0xfff8,
        Kind::Fat32 => 0x0fff_fff8,
    };

    let next = fat_entry(v, cluster)?;

    if next < 2 || next >= end || next > v.clusters + 1 {
        return None;
    }

    Some(next)
}

fn end_of_chain(v: &Volume) -> u32 {
    match v.kind {
        Kind::Fat12 => 0xfff,
        Kind::Fat16 => 0xffff,
        Kind::Fat32 => 0x0fff_ffff,
    }
}

/// Set the FAT entry of a cluster, in every copy of the FAT
fn set_fat(v: &Volume, cluster: u32, value: u32) -> bool {
    let (lba, at) = fat_pos(v, cluster);

    if !load_fat(v, lba) {
        return false;
    }

    let b = &mut VOLUMES.get().fat_buf;

    match v.kind {
        Kind::Fat12 => {
            let old = le16(b, at);
            let new = if cluster & 1 != 0 { (old & 0x000f) | (value << 4) } else { (old & 0xf000) | (value & 0xfff) };
            b[at] = new as u8;
            b[at + 1] = (new >> 8) as u8;
        }
        Kind::Fat16 => {
            b[at] = value as u8;
            b[at + 1] = (value >> 8) as u8;
        }
        Kind::Fat32 => {
            // The top 4 bits are reserved, and must be kept
            let value = (le32(b, at) & 0xf000_0000) | (value & 0x0fff_ffff);
            b[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
    }

    // The second sector only if the entry is split and it's still the FAT
    let rel = lba - v.fat_start;
    let count = if at == SECTOR - 1 && rel + 1 < v.fat_sectors { 2 } else { 1 };
    let buf = &VOLUMES.get().fat_buf;

    (0..v.fats).all(|n| disk_write(v.disk, lba + n * v.fat_sectors, count, buf))
}

fn cluster_lba(v: &Volume, cluster: u32) -> u32 {
    v.data_start + (cluster - 2) * v.cluster_sectors
}

/// Call f with each sector of a directory, until it returns false. Cluster
/// 0 is the root directory.
fn for_dir_sectors(v: &Volume, cluster: u32, mut f: impl FnMut(u32, &[u8; SECTOR]) -> bool) {
    let mut b = [0u8; SECTOR];

    // The root of FAT12 and FAT16 is a fixed area, not a cluster chain
    if cluster == 0 && v.kind != Kind::Fat32 {
        for s in 0..v.root_sectors {
            if !disk_read(v.disk, v.root_start + s, 1, &mut b) || !f(v.root_start + s, &b) {
                return;
            }
        }

        return;
    }

    let mut c = if cluster == 0 { v.root_cluster } else { cluster };

    // A broken chain could loop, so stop after as many clusters as there are
    for _ in 0..v.clusters {
        for s in 0..v.cluster_sectors {
            if !disk_read(v.disk, cluster_lba(v, c) + s, 1, &mut b) || !f(cluster_lba(v, c) + s, &b) {
                return;
            }
        }

        match next_cluster(v, c) {
            Some(n) => c = n,
            None => return,
        }
    }
}

/// The checksum of a short name, which its long name entries carry
fn short_name_sum(name: &[u8]) -> u8 {
    name.iter().fold(0u8, |sum, &c| ((sum & 1) << 7).wrapping_add(sum >> 1).wrapping_add(c))
}

/// Read a directory into out, return how many entries there were. "." and
/// ".." are left out. Cluster 0 is the root directory.
pub fn read_dir(vol: usize, cluster: u32, out: &mut [DirEntry]) -> usize {
    let mut n = 0;

    scan_dir(&volume(vol), cluster, |_, _, d| {
        if n == out.len() {
            return false;
        }

        out[n] = *d;
        n += 1;
        true
    });

    n
}

/// Call f with each entry of a directory, with the sector and offset of
/// its short name entry, until it returns false
fn scan_dir(v: &Volume, cluster: u32, mut f: impl FnMut(u32, usize, &DirEntry) -> bool) {
    let mut d = DirEntry::EMPTY;

    let mut lfn = [0u8; NAME_MAX + 1];
    let mut lfn_len = 0;
    let mut lfn_sum = 0u8;
    let mut lfn_ok = false;

    for_dir_sectors(v, cluster, |lba, b| {
        for (slot, e) in b.chunks_exact(32).enumerate() {
            // The end of the directory
            if e[0] == 0 {
                return false;
            }

            if e[0] == 0xe5 {
                lfn_ok = false;
                continue;
            }

            // A part of a long name: 13 chars, in UTF-16, last part first
            if e[11] == ATTR_LFN {
                let seq = (e[0] & 0x1f) as usize;

                if e[0] & 0x40 != 0 {
                    lfn = [0; NAME_MAX + 1];
                    lfn_len = 0;
                    lfn_sum = e[13];
                    lfn_ok = seq > 0;
                    VOLUMES.get().lfn_slots.1 = 0;
                }

                let slots = &mut VOLUMES.get().lfn_slots;

                if slots.1 < LFN_MAX {
                    slots.0[slots.1] = (lba, slot * 32);
                    slots.1 += 1;
                }

                if seq == 0 || e[13] != lfn_sum {
                    lfn_ok = false;
                    continue;
                }

                let offsets = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

                for (i, &at) in offsets.iter().enumerate() {
                    let pos = (seq - 1) * 13 + i;
                    let ch = le16(e, at);

                    if ch == 0 || ch == 0xffff || pos >= NAME_MAX {
                        continue;
                    }

                    lfn[pos] = if ch < 0x80 { ch as u8 } else { b'?' };
                    lfn_len = lfn_len.max(pos + 1);
                }

                continue;
            }

            let use_lfn = lfn_ok && lfn_len > 0 && lfn_sum == short_name_sum(&e[..11]);
            lfn_ok = false;

            if !use_lfn {
                VOLUMES.get().lfn_slots.1 = 0;
            }

            if e[11] & ATTR_VOLUME != 0 || e[0] == b'.' {
                continue;
            }

            d = DirEntry::EMPTY;
            d.attr = e[11];
            d.size = le32(e, 28);
            d.cluster = le16(e, 26) | if v.kind == Kind::Fat32 { le16(e, 20) << 16 } else { 0 };

            if use_lfn {
                d.name[..lfn_len].copy_from_slice(&lfn[..lfn_len]);
                d.len = lfn_len;
            } else {
                // An 8.3 name, which may be marked as lowercase
                let lower_base = e[12] & 0x08 != 0;
                let lower_ext = e[12] & 0x10 != 0;

                for (i, &c) in e[..11].iter().enumerate() {
                    if c == b' ' {
                        continue;
                    }

                    if i == 8 {
                        d.name[d.len] = b'.';
                        d.len += 1;
                    }

                    let lower = if i < 8 { lower_base } else { lower_ext };
                    d.name[d.len] = if lower { c.to_ascii_lowercase() } else { c };
                    d.len += 1;
                }

                // 0x05 stands for a name starting with 0xe5
                if d.name[0] == 0x05 {
                    d.name[0] = 0xe5;
                }
            }

            d.short.copy_from_slice(&e[..11]);

            if !f(lba, slot * 32, &d) {
                return false;
            }
        }

        true
    });
}

/// Read a whole file into buf, which must hold its size
pub fn read_file(vol: usize, entry: &DirEntry, buf: &mut [u8]) -> bool {
    let v = volume(vol);
    let size = entry.size as usize;
    let mut sector = [0u8; SECTOR];
    let mut done = 0;
    let mut c = entry.cluster;

    if buf.len() < size {
        return false;
    }

    while done < size {
        if c < 2 {
            return false;
        }

        for s in 0..v.cluster_sectors {
            if done >= size {
                break;
            }

            let n = (size - done).min(SECTOR);

            if !disk_read(v.disk, cluster_lba(&v, c) + s, 1, &mut sector) {
                return false;
            }

            buf[done..done + n].copy_from_slice(&sector[..n]);
            done += n;
        }

        if done < size {
            match next_cluster(&v, c) {
                Some(next) => c = next,
                None => return false,
            }
        }
    }

    true
}

fn cluster_bytes(v: &Volume) -> usize {
    v.cluster_sectors as usize * SECTOR
}

/// Take a free cluster and mark it as the end of a chain
fn alloc_cluster(vol: usize, v: &Volume) -> Option<u32> {
    let vols = VOLUMES.get();
    let start = vols.free_hint[vol].max(2);

    for i in 0..v.clusters {
        let c = 2 + (start - 2 + i) % v.clusters;

        if fat_entry(v, c)? == 0 {
            if !set_fat(v, c, end_of_chain(v)) {
                return None;
            }

            VOLUMES.get().free_hint[vol] = c + 1;
            return Some(c);
        }
    }

    None
}

fn free_chain(v: &Volume, first: u32) {
    let mut c = first;

    for _ in 0..v.clusters {
        if c < 2 || c > v.clusters + 1 {
            return;
        }

        let next = next_cluster(v, c);

        if !set_fat(v, c, 0) {
            return;
        }

        match next {
            Some(n) => c = n,
            None => return,
        }
    }
}

/// FAT32 keeps a count of free clusters in its FSInfo sector. Mark it as
/// unknown, which is allowed, before the first change.
fn forget_free_count(vol: usize, v: &Volume) {
    let vols = VOLUMES.get();

    if v.kind != Kind::Fat32 || vols.fsinfo_done[vol] {
        return;
    }

    vols.fsinfo_done[vol] = true;

    let mut b = [0u8; SECTOR];

    if disk_read(v.disk, v.fsinfo, 1, &mut b) && le32(&b, 0) == 0x4161_5252 {
        b[488..496].fill(0xff);
        disk_write(v.disk, v.fsinfo, 1, &b);
    }
}

/// Write data to a new chain of clusters, return its first one (0 for no
/// data), or None if the disk is full
fn write_data(vol: usize, v: &Volume, data: &[u8]) -> Option<u32> {
    let mut first = 0;
    let mut prev = 0;
    let mut sector = [0u8; SECTOR];

    for chunk in data.chunks(cluster_bytes(v)) {
        let Some(c) = alloc_cluster(vol, v) else {
            free_chain(v, first);
            return None;
        };

        if prev == 0 {
            first = c;
        } else if !set_fat(v, prev, c) {
            free_chain(v, first);
            return None;
        }

        prev = c;

        for (s, part) in chunk.chunks(SECTOR).enumerate() {
            sector.fill(0);
            sector[..part.len()].copy_from_slice(part);

            if !disk_write(v.disk, cluster_lba(v, c) + s as u32, 1, &sector) {
                free_chain(v, first);
                return None;
            }
        }
    }

    Some(first)
}

/// The date and time as FAT keeps them
fn fat_now() -> (u16, u16) {
    let mut t = Time { second: 0, minute: 0, hour: 0, day: 1, month: 1, year: 1980 };
    unsafe { time_get(&mut t) };

    let date = ((t.year.max(1980) - 1980) << 9) | (t.month as u16) << 5 | t.day as u16;
    let time = (t.hour as u16) << 11 | (t.minute as u16) << 5 | (t.second as u16 / 2);

    (date, time)
}

/// Change one 32-byte entry of a directory sector
fn write_slot(v: &Volume, lba: u32, offset: usize, entry: &[u8; 32]) -> bool {
    let mut b = [0u8; SECTOR];

    if !disk_read(v.disk, lba, 1, &mut b) {
        return false;
    }

    b[offset..offset + 32].copy_from_slice(entry);
    disk_write(v.disk, lba, 1, &b)
}

fn eq_ignore_case(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// Chars allowed in a short name besides letters and digits
const SHORT_EXTRA: &[u8] = b"!#$%&'()-@^_`{}~";

fn short_char(c: u8) -> Option<u8> {
    if c.is_ascii_alphanumeric() || SHORT_EXTRA.contains(&c) {
        Some(c.to_ascii_uppercase())
    } else {
        None
    }
}

/// The 8.3 name for a file, and whether it needs a long name too. A name
/// like "MY~1.TXT" is made unique in the directory.
fn short_name(v: &Volume, dir: u32, name: &[u8]) -> Option<([u8; 11], bool)> {
    let dot = name.iter().rposition(|&c| c == b'.');
    let (base, ext) = match dot {
        Some(i) if i > 0 => (&name[..i], &name[i + 1..]),
        _ => (name, &name[..0]),
    };

    let mut short = [b' '; 11];
    let fits = base.len() <= 8 && ext.len() <= 3 && base.iter().chain(ext).all(|&c| short_char(c) == Some(c));

    let is_used = |short: &[u8; 11]| {
        let mut used = false;

        scan_dir(v, dir, |_, _, d| {
            used = d.short == *short;
            !used
        });

        used
    };

    // The short name of a file with a long name can be the same
    if fits {
        short[..base.len()].copy_from_slice(base);
        short[8..8 + ext.len()].copy_from_slice(ext);

        if !is_used(&short) {
            return Some((short, false));
        }

        short = [b' '; 11];
    }

    let mut b = [0u8; 6];
    let mut bl = 0;

    for &c in base {
        if let Some(c) = short_char(c) {
            if bl < 6 {
                b[bl] = c;
                bl += 1;
            }
        }
    }

    if bl == 0 {
        b[..4].copy_from_slice(b"FILE");
        bl = 4;
    }

    let mut el = 0;

    for &c in ext {
        if let Some(c) = short_char(c) {
            if el < 3 {
                short[8 + el] = c;
                el += 1;
            }
        }
    }

    for n in 1..1000u32 {
        let digits = if n < 10 { 1 } else if n < 100 { 2 } else { 3 };
        let keep = bl.min(7 - digits);

        short[..8].fill(b' ');
        short[..keep].copy_from_slice(&b[..keep]);
        short[keep] = b'~';

        let mut x = n;
        for i in (0..digits).rev() {
            short[keep + 1 + i] = b'0' + (x % 10) as u8;
            x /= 10;
        }

        if !is_used(&short) {
            return Some((short, true));
        }
    }

    None
}

/// Find room for count entries in a row in a directory, return where each
/// of them is. The directory grows by a cluster if needed.
fn find_slots(vol: usize, v: &Volume, dir: u32, count: usize, out: &mut [(u32, usize); LFN_MAX + 1]) -> bool {
    let mut run = 0;

    for_dir_sectors(v, dir, |lba, b| {
        for (slot, e) in b.chunks_exact(32).enumerate() {
            if e[0] == 0 || e[0] == 0xe5 {
                out[run] = (lba, slot * 32);
                run += 1;

                if run == count {
                    return false;
                }
            } else {
                run = 0;
            }
        }

        true
    });

    if run == count {
        return true;
    }

    // The root of FAT12 and FAT16 can't grow
    if dir == 0 && v.kind != Kind::Fat32 {
        return false;
    }

    let mut last = if dir == 0 { v.root_cluster } else { dir };

    while let Some(n) = next_cluster(v, last) {
        last = n;
    }

    let Some(c) = alloc_cluster(vol, v) else {
        return false;
    };

    let zero = [0u8; SECTOR];

    for s in 0..v.cluster_sectors {
        if !disk_write(v.disk, cluster_lba(v, c) + s, 1, &zero) {
            return false;
        }
    }

    if !set_fat(v, last, c) {
        return false;
    }

    // The free slots at the end of the old cluster are used first
    let first = cluster_lba(v, c);

    for i in run..count {
        let at = (i - run) * 32;
        out[i] = (first + (at / SECTOR) as u32, at % SECTOR);
    }

    true
}

/// The long name entries of a name, last part first, as they go on disk
fn lfn_entry(name: &[u8], short: &[u8; 11], seq: usize, last: bool) -> [u8; 32] {
    let mut e = [0u8; 32];
    let offsets = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

    e[0] = seq as u8 | if last { 0x40 } else { 0 };
    e[11] = ATTR_LFN;
    e[13] = short_name_sum(short);

    for (i, &at) in offsets.iter().enumerate() {
        let pos = (seq - 1) * 13 + i;
        let ch: u16 = match pos.cmp(&name.len()) {
            core::cmp::Ordering::Less => name[pos] as u16,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 0xffff,
        };

        e[at..at + 2].copy_from_slice(&ch.to_le_bytes());
    }

    e
}

fn valid_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MAX
        && name[0] != b'.'
        && name[0] != b' '
        && name.iter().all(|&c| (b' '..=b'~').contains(&c) && !b"\\/:*?\"<>|".contains(&c))
}

/// Write a whole file into a directory (cluster 0 is the root). An old file
/// of the same name is replaced.
pub fn write_file(vol: usize, dir: u32, name: &[u8], data: &[u8]) -> Result<(), &'static str> {
    let v = check_write(vol, name)?;
    check_dir(&v, dir)?;

    // The old file, if there's one
    let mut old: Option<(u32, usize, DirEntry)> = None;

    scan_dir(&v, dir, |lba, at, d| {
        if eq_ignore_case(d.name(), name) {
            old = Some((lba, at, *d));
            return false;
        }

        true
    });

    if let Some((_, _, d)) = old {
        if d.is_dir() {
            return Err("There's a folder with that name");
        }
    }

    forget_free_count(vol, &v);

    let first = write_data(vol, &v, data).ok_or("The disk is full")?;
    let (date, time) = fat_now();

    let fill_entry = |e: &mut [u8; 32]| {
        e[20..22].copy_from_slice(&((first >> 16) as u16).to_le_bytes());
        e[22..24].copy_from_slice(&time.to_le_bytes());
        e[24..26].copy_from_slice(&date.to_le_bytes());
        e[26..28].copy_from_slice(&(first as u16).to_le_bytes());
        e[28..32].copy_from_slice(&(data.len() as u32).to_le_bytes());
    };

    // Point the old entry to the new data, then free the old data
    if let Some((lba, at, d)) = old {
        let mut b = [0u8; SECTOR];

        if !disk_read(v.disk, lba, 1, &mut b) {
            free_chain(&v, first);
            return Err("Could not read the folder");
        }

        let mut e = [0u8; 32];
        e.copy_from_slice(&b[at..at + 32]);
        fill_entry(&mut e);
        e[18..20].copy_from_slice(&date.to_le_bytes());

        if !write_slot(&v, lba, at, &e) {
            return Err("Could not write the folder");
        }

        free_chain(&v, d.cluster);
        return Ok(());
    }

    let mut e = [0u8; 32];
    e[11] = 0x20; // Archive
    fill_entry(&mut e);
    e[14..16].copy_from_slice(&time.to_le_bytes());
    e[16..18].copy_from_slice(&date.to_le_bytes());
    e[18..20].copy_from_slice(&date.to_le_bytes());

    add_entry(vol, &v, dir, name, e).inspect_err(|_| free_chain(&v, first))
}

/// Add an entry to a directory, with its long name if it needs one. The
/// short name is put in e.
fn add_entry(vol: usize, v: &Volume, dir: u32, name: &[u8], mut e: [u8; 32]) -> Result<(), &'static str> {
    let (short, long) = short_name(v, dir, name).ok_or("Too many similar names")?;
    let lfn_count = if long { name.len().div_ceil(13) } else { 0 };
    let mut slots = [(0u32, 0usize); LFN_MAX + 1];

    if !find_slots(vol, v, dir, lfn_count + 1, &mut slots) {
        return Err("The folder is full");
    }

    for i in 0..lfn_count {
        let seq = lfn_count - i;
        let l = lfn_entry(name, &short, seq, i == 0);

        if !write_slot(v, slots[i].0, slots[i].1, &l) {
            return Err("Could not write the folder");
        }
    }

    e[..11].copy_from_slice(&short);
    let (lba, at) = slots[lfn_count];

    if !write_slot(v, lba, at, &e) {
        return Err("Could not write the folder");
    }

    Ok(())
}

/// An entry of a directory found by name: where its short entry and long
/// name entries are, and what it holds
struct Found {
    lba: u32,
    at: usize,
    lfn: ([(u32, usize); LFN_MAX], usize),
    entry: DirEntry,
}

fn find(v: &Volume, dir: u32, name: &[u8]) -> Option<Found> {
    find_by(v, dir, |d| eq_ignore_case(d.name(), name))
}

/// By the short name, which no two files in a directory share. Long names
/// can look the same, as they're cut and have ? for other chars.
fn find_short(v: &Volume, dir: u32, short: &[u8; 11]) -> Option<Found> {
    find_by(v, dir, |d| d.short == *short)
}

fn find_by(v: &Volume, dir: u32, is: impl Fn(&DirEntry) -> bool) -> Option<Found> {
    let mut found = None;

    scan_dir(v, dir, |lba, at, d| {
        if is(d) {
            found = Some(Found { lba, at, lfn: VOLUMES.get().lfn_slots, entry: *d });
            return false;
        }

        true
    });

    found
}

/// Mark an entry and its long name as deleted, keeping its data
fn remove_entry(v: &Volume, f: &Found) -> bool {
    let mut gone = [0u8; 32];

    for &(lba, at) in f.lfn.0[..f.lfn.1].iter().chain(core::iter::once(&(f.lba, f.at))) {
        let mut b = [0u8; SECTOR];

        if !disk_read(v.disk, lba, 1, &mut b) {
            return false;
        }

        gone.copy_from_slice(&b[at..at + 32]);
        gone[0] = 0xe5;

        if !write_slot(v, lba, at, &gone) {
            return false;
        }
    }

    true
}

fn check_volume(vol: usize) -> Result<Volume, &'static str> {
    if !*WRITE_ENABLED.get() {
        return Err("Disk writing is off, turn it on in Settings");
    }

    if !present(vol) {
        return Err("The drive was taken out");
    }

    Ok(volume(vol))
}

fn check_write(vol: usize, name: &[u8]) -> Result<Volume, &'static str> {
    let v = check_volume(vol)?;

    if !valid_name(name) {
        return Err("That name can't be used");
    }

    Ok(v)
}

/// Whether a folder is still there: apps keep the one their file is in,
/// and it can be deleted meanwhile. Its first entry is "." for itself.
fn check_dir(v: &Volume, dir: u32) -> Result<(), &'static str> {
    if dir == 0 {
        return Ok(());
    }

    let mut b = [0u8; SECTOR];

    let ok = dir >= 2
        && dir <= v.clusters + 1
        && fat_entry(v, dir).is_some_and(|e| e != 0)
        && disk_read(v.disk, cluster_lba(v, dir), 1, &mut b)
        && b[..11] == *b".          "
        && b[11] & ATTR_DIR != 0
        && le16(&b, 26) == dir & 0xffff;

    if ok { Ok(()) } else { Err("The folder is gone, save it elsewhere") }
}

/// A file or folder in a directory, by name, ignoring case
pub fn find_file(vol: usize, dir: u32, name: &[u8]) -> Option<DirEntry> {
    if !present(vol) {
        return None;
    }

    find(&volume(vol), dir, name).map(|f| f.entry)
}

/// Make a new, empty folder in a directory
pub fn make_dir(vol: usize, dir: u32, name: &[u8]) -> Result<(), &'static str> {
    let v = check_write(vol, name)?;
    check_dir(&v, dir)?;

    if find(&v, dir, name).is_some() {
        return Err("That name is already used");
    }

    forget_free_count(vol, &v);

    let c = alloc_cluster(vol, &v).ok_or("The disk is full")?;
    let (date, time) = fat_now();

    let dot = |name: &[u8; 11], cluster: u32| {
        let mut e = [0u8; 32];
        e[..11].copy_from_slice(name);
        e[11] = ATTR_DIR;
        e[14..16].copy_from_slice(&time.to_le_bytes());
        e[16..18].copy_from_slice(&date.to_le_bytes());
        e[18..20].copy_from_slice(&date.to_le_bytes());
        e[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
        e[22..24].copy_from_slice(&time.to_le_bytes());
        e[24..26].copy_from_slice(&date.to_le_bytes());
        e[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
        e
    };

    // The first sector has "." and "..", the others are empty. ".." is 0
    // for the root, on FAT32 too.
    let mut b = [0u8; SECTOR];
    b[..32].copy_from_slice(&dot(b".          ", c));
    b[32..64].copy_from_slice(&dot(b"..         ", dir));

    let ok = disk_write(v.disk, cluster_lba(&v, c), 1, &b)
        && (1..v.cluster_sectors).all(|s| disk_write(v.disk, cluster_lba(&v, c) + s, 1, &[0u8; SECTOR]));

    if !ok {
        free_chain(&v, c);
        return Err("Could not write the disk");
    }

    add_entry(vol, &v, dir, name, dot(b"           ", c)).inspect_err(|_| free_chain(&v, c))
}

/// Delete a file, or an empty folder, by its short name
pub fn delete(vol: usize, dir: u32, short: &[u8; 11]) -> Result<(), &'static str> {
    let v = check_volume(vol)?;
    let f = find_short(&v, dir, short).ok_or("Not found")?;

    if f.entry.is_dir() {
        let mut one = [DirEntry::EMPTY; 1];

        if read_dir(vol, f.entry.cluster, &mut one) > 0 {
            return Err("The folder is not empty");
        }
    }

    forget_free_count(vol, &v);

    if !remove_entry(&v, &f) {
        return Err("Could not write the folder");
    }

    free_chain(&v, f.entry.cluster);
    Ok(())
}

/// Give a file or folder, found by its short name, a new name in the same
/// directory
pub fn rename(vol: usize, dir: u32, old: &[u8; 11], new: &[u8]) -> Result<(), &'static str> {
    let v = check_write(vol, new)?;
    let f = find_short(&v, dir, old).ok_or("Not found")?;

    if f.entry.name() == new {
        return Ok(());
    }

    if let Some(other) = find(&v, dir, new) {
        if (other.lba, other.at) != (f.lba, f.at) {
            return Err("That name is already used");
        }
    }

    let mut b = [0u8; SECTOR];

    if !disk_read(v.disk, f.lba, 1, &mut b) {
        return Err("Could not read the folder");
    }

    let mut e = [0u8; 32];
    e.copy_from_slice(&b[f.at..f.at + 32]);
    e[12] = 0; // No lowercase flags, the long name has the case

    // The new entry first, so nothing is lost if the folder is full
    add_entry(vol, &v, dir, new, e)?;

    if !remove_entry(&v, &f) {
        return Err("Could not write the folder");
    }

    Ok(())
}

/// Look for the volumes again, after a disk was installed on
pub fn fat_rescan() {
    unsafe { core::ptr::write_bytes(VOLUMES.get() as *mut Volumes, 0, 1) };
    fat_init();
}

pub fn fat_init() {
    krn_print!("Looking for FAT volumes... ");

    if floppy::present() {
        scan_disk(FLOPPY);
    }

    for disk in 0..ata::count() {
        scan_disk(disk);
    }

    for disk in 0..usb::storage::count() {
        if usb::storage::present(disk) {
            scan_disk(USB + disk);
        }
    }

    let vols = VOLUMES.get();
    krn_print!("found %u\n", vols.count as u32);

    for i in 0..vols.count {
        let v = vols.list[i];
        let mut name = [0u8; 12];
        name[..label(&v).len()].copy_from_slice(label(&v));
        let kind = crate::text!(8, "{}", kind_name(v.kind));
        krn_print!("- %c: %s, %s, %u KB\n", v.letter as u32, kind.ptr(), name.as_ptr(), v.size_kb);
    }
}
