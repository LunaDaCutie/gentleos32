#!/usr/bin/env python3
#
# Copyright (c) 2026 Luna
# Distributed under the terms of GPL-2 License
#
# File: mkiso.py - Make a bootable CD image from the boot floppy image
#
# An ISO 9660 CD with El Torito floppy emulation: the BIOS boots the floppy
# image on the CD as if it was drive A:, so the boot loader needs nothing
# new. The image is also on the CD as GENTLEOS.IMG, to copy it elsewhere.

import struct
import sys
import time

BLOCK = 2048
FLOPPY = 1474560

# Where everything goes, in 2 KB blocks
PVD, BOOT_RECORD, TERMINATOR = 16, 17, 18
PATH_L, PATH_M, ROOT, CATALOG, IMAGE = 19, 20, 21, 22, 23


def both16(n):
    return struct.pack("<H", n) + struct.pack(">H", n)


def both32(n):
    return struct.pack("<I", n) + struct.pack(">I", n)


def text(s, n):
    return s.encode().ljust(n, b" ")


def dir_date(t):
    return bytes([t.tm_year - 1900, t.tm_mon, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec, 0])


def dir_record(name, lba, size, flags, t):
    rec = struct.pack("<BB", 0, 0) + both32(lba) + both32(size) + dir_date(t) \
        + bytes([flags, 0, 0]) + both16(1) + bytes([len(name)]) + name

    if len(rec) % 2:
        rec += b"\0"

    return bytes([len(rec)]) + rec[1:]


def main():
    if len(sys.argv) != 3:
        sys.exit("Usage: mkiso.py <floppy-image> <iso>")

    floppy = open(sys.argv[1], "rb").read()

    if len(floppy) != FLOPPY:
        sys.exit("error: %s is not a 1.44 MB floppy image" % sys.argv[1])

    t = time.gmtime()
    total = IMAGE + FLOPPY // BLOCK
    iso = bytearray(total * BLOCK)

    def put(block, data):
        iso[block * BLOCK:block * BLOCK + len(data)] = data

    # The root directory: itself, its parent, and the floppy image
    root = dir_record(b"\0", ROOT, BLOCK, 2, t) + dir_record(b"\1", ROOT, BLOCK, 2, t) \
        + dir_record(b"GENTLEOS.IMG;1", IMAGE, FLOPPY, 0, t)
    put(ROOT, root)

    path_l = struct.pack("<BBIH", 1, 0, ROOT, 1) + b"\0\0"
    path_m = struct.pack(">BBIH", 1, 0, ROOT, 1) + b"\0\0"
    put(PATH_L, path_l)
    put(PATH_M, path_m)

    unset = b"0" * 16 + b"\0"
    now = time.strftime("%Y%m%d%H%M%S00", t).encode() + b"\0"

    pvd = bytearray(BLOCK)
    pvd[0:7] = b"\x01CD001\x01"
    pvd[8:40] = text("", 32)
    pvd[40:72] = text("GENTLEOS", 32)
    pvd[80:88] = both32(total)
    pvd[120:124] = both16(1)
    pvd[124:128] = both16(1)
    pvd[128:132] = both16(BLOCK)
    pvd[132:140] = both32(len(path_l))
    pvd[140:144] = struct.pack("<I", PATH_L)
    pvd[148:152] = struct.pack(">I", PATH_M)
    pvd[156:190] = dir_record(b"\0", ROOT, BLOCK, 2, t)
    pvd[190:318] = text("", 128)
    pvd[318:446] = text("LUNA", 128)
    pvd[446:574] = text("", 128)
    pvd[574:702] = text("GENTLEOS/32 RUST EDITION", 128)
    pvd[702:813] = text("", 111)
    pvd[813:830] = now
    pvd[830:847] = now
    pvd[847:864] = unset
    pvd[864:881] = unset
    pvd[881] = 1
    put(PVD, pvd)

    boot = bytearray(BLOCK)
    boot[0:7] = b"\x00CD001\x01"
    boot[7:39] = b"EL TORITO SPECIFICATION".ljust(32, b"\0")
    boot[71:75] = struct.pack("<I", CATALOG)
    put(BOOT_RECORD, boot)

    put(TERMINATOR, b"\xffCD001\x01")

    # The validation entry, whose words add up to 0, then the boot entry:
    # bootable, 1.44 MB floppy emulation, loaded at 0x7c00
    valid = bytearray(32)
    valid[0] = 1
    valid[4:28] = b"GENTLEOS".ljust(24, b"\0")
    valid[30:32] = b"\x55\xaa"
    valid[28:30] = struct.pack("<H", -sum(struct.unpack("<16H", bytes(valid))) & 0xffff)
    entry = struct.pack("<BBHBBHI", 0x88, 2, 0, 0, 0, 1, IMAGE)
    put(CATALOG, bytes(valid) + entry.ljust(32, b"\0"))

    put(IMAGE, floppy)

    open(sys.argv[2], "wb").write(iso)
    print("%s: bootable CD, %u KB" % (sys.argv[2], len(iso) // 1024))


if __name__ == "__main__":
    main()
