#!/usr/bin/env python3
#
# Copyright (c) 2026 Luna
# Distributed under the terms of GPL-2 License.
#
# File: mkfatimg.py - Make a FAT disk image with files in it
#
# Formats the image with mkfs.fat (from dosfstools), then copies the files
# of a directory into it, with long file names. Used to test the FAT
# driver in QEMU without mounting anything. Check the result with
# "fsck.fat -n".
#
# Usage: mkfatimg.py [--fat 12|16|32] [--size MB] [--mbr] IMAGE DIR
#

import argparse
import os
import struct
import subprocess

SECTOR = 512


class Fat:
    def __init__(self, f, start):
        self.f = f
        self.start = start
        f.seek(start)
        b = f.read(SECTOR)
        self.spc = b[13]
        reserved = struct.unpack_from("<H", b, 14)[0]
        self.nfats = b[16]
        root_entries = struct.unpack_from("<H", b, 17)[0]
        total = struct.unpack_from("<H", b, 19)[0] or struct.unpack_from("<I", b, 32)[0]
        fat_size = struct.unpack_from("<H", b, 22)[0] or struct.unpack_from("<I", b, 36)[0]
        root_sectors = (root_entries * 32 + SECTOR - 1) // SECTOR
        self.fat_start = start + reserved * SECTOR
        self.fat_bytes = fat_size * SECTOR
        self.root_start = self.fat_start + self.nfats * self.fat_bytes
        self.root_bytes = root_sectors * SECTOR
        self.data_start = self.root_start + self.root_bytes
        clusters = (total - reserved - self.nfats * fat_size - root_sectors) // self.spc
        self.bits = 12 if clusters < 4085 else 16 if clusters < 65525 else 32
        self.root_cluster = struct.unpack_from("<I", b, 44)[0] if self.bits == 32 else 0
        self.cluster_bytes = self.spc * SECTOR
        self.clusters = clusters
        f.seek(self.fat_start)
        raw = f.read(self.fat_bytes)
        self.fat = [self.get_raw(raw, i) for i in range(clusters + 2)]
        self.next_free = 2

    def get_raw(self, raw, i):
        if self.bits == 12:
            v = struct.unpack_from("<H", raw, i + i // 2)[0]
            return v >> 4 if i & 1 else v & 0xFFF
        if self.bits == 16:
            return struct.unpack_from("<H", raw, i * 2)[0]
        return struct.unpack_from("<I", raw, i * 4)[0] & 0x0FFFFFFF

    def end_mark(self):
        return {12: 0xFFF, 16: 0xFFFF, 32: 0x0FFFFFFF}[self.bits]

    def alloc(self, count):
        chain = []
        while len(chain) < count:
            if self.next_free >= self.clusters + 2:
                raise SystemExit("The image is full")
            if self.fat[self.next_free] == 0:
                chain.append(self.next_free)
            self.next_free += 1
        for a, b in zip(chain, chain[1:]):
            self.fat[a] = b
        self.fat[chain[-1]] = self.end_mark()
        return chain

    def write_chain(self, chain, data):
        for i, c in enumerate(chain):
            self.f.seek(self.data_start + (c - 2) * self.cluster_bytes)
            self.f.write(data[i * self.cluster_bytes:(i + 1) * self.cluster_bytes].ljust(self.cluster_bytes, b"\0"))

    def write_data(self, data):
        if not data:
            return 0
        chain = self.alloc((len(data) + self.cluster_bytes - 1) // self.cluster_bytes)
        self.write_chain(chain, data)
        return chain[0]

    def save_fat(self):
        raw = bytearray(self.fat_bytes)
        for i, v in enumerate(self.fat):
            if self.bits == 12:
                at = i + i // 2
                old = struct.unpack_from("<H", raw, at)[0]
                new = (old & 0x000F) | (v << 4) if i & 1 else (old & 0xF000) | v
                struct.pack_into("<H", raw, at, new)
            elif self.bits == 16:
                struct.pack_into("<H", raw, i * 2, v)
            else:
                struct.pack_into("<I", raw, i * 4, v)
        for n in range(self.nfats):
            self.f.seek(self.fat_start + n * self.fat_bytes)
            self.f.write(raw)


SHORT_OK = set("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!#$%&'()-@^_`{}~")


def short_name(name, used):
    """The 8.3 name, and whether it needs a long name too"""
    base, _, ext = name.rpartition(".") if "." in name else (name, "", "")
    if base and len(base) <= 8 and len(ext) <= 3 and all(c in SHORT_OK for c in base + ext):
        return (base.ljust(8) + ext.ljust(3)).encode(), False
    clean = lambda s: "".join(c for c in s.upper() if c in SHORT_OK)
    b, e = clean(base or name)[:6] or "FILE", clean(ext)[:3]
    for n in range(1, 100):
        s = (b + "~" + str(n)).ljust(8)[:8] + e.ljust(3)
        if s not in used:
            return s.encode(), True
    raise SystemExit("Too many similar names")


def lfn_entries(name, short):
    s = 0
    for c in short:
        s = (((s & 1) << 7) + (s >> 1) + c) & 0xFF
    chars = [ord(c) for c in name] + [0]
    chars += [0xFFFF] * (-len(chars) % 13)
    parts = [chars[i:i + 13] for i in range(0, len(chars), 13)]
    out = []
    for seq in range(len(parts), 0, -1):
        p = parts[seq - 1]
        e = bytearray(32)
        e[0] = seq | (0x40 if seq == len(parts) else 0)
        e[11], e[13] = 0x0F, s
        for i, at in enumerate([1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]):
            struct.pack_into("<H", e, at, p[i])
        out.append(bytes(e))
    return out


def dir_entry(short, attr, cluster, size):
    e = bytearray(32)
    e[:11] = short
    e[11] = attr
    struct.pack_into("<HHHHH", e, 14, 0x6000, 0x5B93, 0x5B93, cluster >> 16, 0x6000)
    struct.pack_into("<H", e, 24, 0x5B93)
    struct.pack_into("<HI", e, 26, cluster & 0xFFFF, size)
    return bytes(e)


def add_dir(fat, path, cluster, parent, label=None):
    """Write the entries of a directory, return them as bytes"""
    entries = []
    if label:
        entries.append(dir_entry(label.upper().ljust(11)[:11].encode(), 0x08, 0, 0))
    else:
        entries.append(dir_entry(b".          ", 0x10, cluster, 0))
        entries.append(dir_entry(b"..         ", 0x10, parent, 0))
    used = set()
    for name in sorted(os.listdir(path)):
        full = os.path.join(path, name)
        short, long = short_name(name, used)
        used.add(short.decode())
        if os.path.isdir(full):
            sub = fat.alloc(1)[0]
            entry = dir_entry(short, 0x10, sub, 0)
            data = add_dir(fat, full, sub, cluster if cluster != fat.root_cluster else 0)
            need = (len(data) + fat.cluster_bytes - 1) // fat.cluster_bytes
            chain = [sub]
            if need > 1:
                more = fat.alloc(need - 1)
                fat.fat[sub] = more[0]
                chain += more
            fat.write_chain(chain, data)
        else:
            data = open(full, "rb").read()
            entry = dir_entry(short, 0x20, fat.write_data(data), len(data))
        if long:
            entries += lfn_entries(name, short)
        entries.append(entry)
    return b"".join(entries)


def main():
    ap = argparse.ArgumentParser(description="Make a FAT disk image with files in it")
    ap.add_argument("--fat", type=int, default=16, choices=[12, 16, 32])
    ap.add_argument("--size", type=int, default=0, help="size in MB")
    ap.add_argument("--mbr", action="store_true", help="put the volume in a partition")
    ap.add_argument("--label", default="GENTLEOS")
    ap.add_argument("image")
    ap.add_argument("dir")
    a = ap.parse_args()

    size = a.size or {12: 2, 16: 32, 32: 64}[a.fat]
    offset = 2048 * SECTOR if a.mbr else 0

    with open(a.image, "wb") as f:
        f.truncate(size * 1024 * 1024)

    sectors = (size * 1024 * 1024 - offset) // SECTOR
    cmd = ["mkfs.fat", "-F", str(a.fat), "-n", a.label, "-S", "512"]
    if a.fat == 32:
        cmd += ["-s", "1"]
    if a.mbr:
        cmd += ["--offset", str(offset // SECTOR), "-h", str(offset // SECTOR)]
    # mkfs.fat counts the size in blocks of 1 KB
    subprocess.run(cmd + [a.image, str(sectors // 2)], check=True, stdout=subprocess.DEVNULL)

    with open(a.image, "r+b") as f:
        if a.mbr:
            kind = {12: 0x01, 16: 0x06, 32: 0x0C}[a.fat]
            mbr = bytearray(SECTOR)
            mbr[446:462] = struct.pack("<B3sB3sII", 0, b"\0\0\0", kind, b"\0\0\0", offset // SECTOR, sectors)
            mbr[510:512] = b"\x55\xaa"
            f.seek(0)
            f.write(mbr)

        fat = Fat(f, offset)
        root = add_dir(fat, a.dir, fat.root_cluster, 0, a.label)

        if fat.bits == 32:
            need = (len(root) + fat.cluster_bytes - 1) // fat.cluster_bytes
            chain = [fat.root_cluster]
            if need > 1:
                more = fat.alloc(need - 1)
                fat.fat[fat.root_cluster] = more[0]
                chain += more
            fat.write_chain(chain, root)
        else:
            if len(root) > fat.root_bytes:
                raise SystemExit("Too many files in the root directory")
            f.seek(fat.root_start)
            f.write(root)

        fat.save_fat()

        # FAT32 keeps a count of free clusters, mark it unknown
        if fat.bits == 32:
            f.seek(offset + 48)
            info = struct.unpack("<H", f.read(2))[0]
            f.seek(offset + info * SECTOR + 488)
            f.write(struct.pack("<II", 0xFFFFFFFF, 0xFFFFFFFF))


main()
