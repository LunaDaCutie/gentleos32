#!/usr/bin/env python3
#
# Copyright (c) 2026 Luna
# Distributed under the terms of GPL-2 License
#
# File: mkfloppyfat.py - Make the boot floppy image a FAT12 disk
#
# The boot loader, the kernel and the initrd stay at the start of the
# disk, in the reserved sectors of a FAT12 file system that fills the rest
# of a 1.44 MB floppy. So the floppy is drive A: in GentleOS, and Windows
# and Linux can read and write its files too.

import struct
import sys

SECTOR = 512
TOTAL = 2880            # A 1.44 MB floppy
RESERVED = 1280         # 640 KB for the system
ROOT_ENTRIES = 224
SPT, HEADS = 18, 2

README = (b"This is the A: drive of GentleOS/32 Rust Edition.\r\n"
          b"Files saved here can be read on Windows and Linux too.\r\n")


def main():
    if len(sys.argv) != 2:
        sys.exit("Usage: mkfloppyfat.py <disk-image>")

    path = sys.argv[1]
    image = bytearray(open(path, "rb").read())
    used = (len(image) + SECTOR - 1) // SECTOR

    if used > RESERVED:
        sys.exit("error: the system takes %u sectors, more than the %u reserved for it" % (used, RESERVED))

    image += b"\0" * (TOTAL * SECTOR - len(image))

    # The FAT size: 1.5 bytes for each cluster of one sector
    root_sectors = ROOT_ENTRIES * 32 // SECTOR
    fat_sectors = 1

    while True:
        clusters = TOTAL - RESERVED - 2 * fat_sectors - root_sectors
        need = ((clusters + 2) * 3 // 2 + SECTOR - 1) // SECTOR

        if need <= fat_sectors:
            break

        fat_sectors = need

    bpb = struct.pack("<8sHBHBHHBHHHII", b"GENTLEOS", SECTOR, 1, RESERVED, 2, ROOT_ENTRIES,
                      TOTAL, 0xF0, fat_sectors, SPT, HEADS, 0, 0)
    ebpb = struct.pack("<BBBI11s8s", 0, 0, 0x29, 0x47E7_1E05, b"GENTLEOS   ", b"FAT12   ")
    image[3:62] = bpb + ebpb

    fat = RESERVED * SECTOR
    root = (RESERVED + 2 * fat_sectors) * SECTOR
    data = root + root_sectors * SECTOR

    # README.TXT in cluster 2, as one chain
    readme_clusters = (len(README) + SECTOR - 1) // SECTOR
    entries = [0xFF0, 0xFFF] + [c + 1 for c in range(3, 2 + readme_clusters)] + [0xFFF]
    fat_bytes = bytearray(fat_sectors * SECTOR)

    for i, e in enumerate(entries):
        at = i * 3 // 2

        if i & 1:
            fat_bytes[at] |= (e << 4) & 0xFF
            fat_bytes[at + 1] = e >> 4
        else:
            fat_bytes[at] = e & 0xFF
            fat_bytes[at + 1] |= e >> 8

    for n in range(2):
        start = fat + n * fat_sectors * SECTOR
        image[start:start + len(fat_bytes)] = fat_bytes

    # 1 January 2027, 0:00
    date = ((2027 - 1980) << 9) | (1 << 5) | 1
    label = struct.pack("<11sB10sHHHI", b"GENTLEOS   ", 0x08, b"", 0, date, 0, 0)
    readme = struct.pack("<11sBBBHHHHHHHI", b"README  TXT", 0x20, 0, 0, 0, date, date, 0, 0, date, 2, len(README))
    image[root:root + 64] = label + readme
    image[data:data + len(README)] = README

    open(path, "wb").write(image)
    print("%s: FAT12, the system takes %u of %u reserved sectors (%u%%), %u KB free for files"
          % (path, used, RESERVED, used * 100 // RESERVED, (clusters - readme_clusters) // 2))


if __name__ == "__main__":
    main()
