// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/initrd.rs - Support for a simple initial RAM disk (was
// kernel/initrd.c)
//
// The initrd starts with a header, then a file_st for every file, with
// addresses counted from the start of the initrd. See tools/mkinitrd.py.

use crate::base::file::FileSt;
use crate::krn_print;
use crate::os::system_info;

const VERSION: u32 = 2;

#[repr(C, packed)]
struct Header {
    magic: [u8; 4],
    version: u32,
    count: u32,
}

#[no_mangle]
pub extern "C" fn krn_initrd_init() {
    let si = system_info();

    krn_print!("Initializing initrd... ");

    if si.initrd_start == 0 || (si.initrd_size as usize) < core::mem::size_of::<Header>() {
        krn_print!("not found\n");
        return;
    }

    let header = unsafe { &*(si.initrd_start as *const Header) };
    let files = (si.initrd_start as usize + core::mem::size_of::<Header>()) as *mut FileSt;

    if &header.magic != b"IRD1" {
        krn_print!("invalid format\n");
        return;
    }

    if header.version != VERSION {
        krn_print!("incompatible version\n");
        return;
    }

    let count = header.count;
    krn_print!("found %u files\n", count);

    for i in 0..count as usize {
        let file = unsafe { &mut *files.add(i) };

        file.addr = (file.addr as usize + si.initrd_start as usize) as *mut u8;
        file.name[30] = 0; // Just in case
    }

    si.initrd_files_count = count as usize;
    si.initrd_files = files;
}
