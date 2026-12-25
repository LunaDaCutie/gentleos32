// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/mem.rs - Memory setup (was kernel/mem.c)

use super::cpu::{inb, outb};
use crate::base::heap::{heap_add_region, heap_dump};
use crate::os::system_info;
use crate::{kassert, krn_print};

const MEM_UPPER_START: usize = 0x10_0000;

extern "C" {
    static krn_link_start: u8;
    static krn_link_data_end: u8;
    static krn_link_bss_start: u8;
    static krn_link_end: u8;
}

/// Where the kernel is in memory, from the linker script: the code and
/// data, then the BSS, which is above 1 MB when the rest is below
pub fn kernel_regions() -> [(usize, usize); 2] {
    use core::ptr::addr_of;

    [
        (addr_of!(krn_link_start) as usize, addr_of!(krn_link_data_end) as usize),
        (addr_of!(krn_link_bss_start) as usize, addr_of!(krn_link_end) as usize),
    ]
}

/// Whether the A20 line is on: with it off, the address 1 MB higher is the
/// same memory
#[no_mangle]
pub extern "C" fn krn_mem_check_a20() -> i32 {
    let lo = 0x0000_0500 as *mut u8;
    let hi = 0x0010_0500 as *mut u8;

    unsafe {
        use core::ptr::{read_volatile as read, write_volatile as write};

        let (saved_lo, saved_hi) = (read(lo), read(hi));

        write(lo, 0xff);
        write(hi, 0x00);
        let mut enabled = read(lo) != 0x00;

        if enabled {
            write(lo, 0x00);
            write(hi, 0xff);
            enabled = read(lo) != 0xff;
        }

        write(lo, saved_lo);
        write(hi, saved_hi);

        enabled as i32
    }
}

fn enable_a20() {
    krn_print!("Checking A20 line... ");

    if krn_mem_check_a20() != 0 {
        krn_print!("already enabled\n");
        return;
    }

    // Try the fast A20 gate
    let val = inb(0x92);
    if val & 0x02 == 0 {
        outb((val | 0x02) & 0xfe, 0x92);
    }

    if krn_mem_check_a20() != 0 {
        krn_print!("enabled with fast gate\n");
        return;
    }

    // Try the keyboard controller
    super::ps2::krn_ps2_enable_a20();

    if krn_mem_check_a20() != 0 {
        krn_print!("enabled with kbd ctrl\n");
        return;
    }

    krn_print!("failed to enable\n");
}

fn dump_system_regions() {
    let si = system_info();
    let [(krn_start, krn_end), (bss_start, bss_end)] = kernel_regions();
    let initrd_end = si.initrd_start + si.initrd_size;

    krn_print!("System regions:\n");
    krn_print!("- Kernel:  %08x - %08x (%u KB)\n", krn_start, krn_end, (krn_end - krn_start) >> 10);
    krn_print!("- BSS:     %08x - %08x (%u KB)\n", bss_start, bss_end, (bss_end - bss_start) >> 10);
    krn_print!("- Initrd:  %08x - %08x (%u KB)\n", si.initrd_start, initrd_end, si.initrd_size >> 10);
}

fn init_heap() {
    let si = system_info();
    let [(krn_start, krn_end), (_, bss_end)] = kernel_regions();
    let initrd_start = si.initrd_start as usize;
    let initrd_end = initrd_start + si.initrd_size as usize;
    let mut low_start = 0x10000;
    let low_end = ((si.mem_lower as usize) << 10).min(0xA0000);
    let mut high_start = MEM_UPPER_START;
    let high_end = MEM_UPPER_START + ((si.mem_upper as usize) << 10);

    krn_print!("Initializing heap... ");

    kassert!(si.mem_fields_valid != 0);

    if krn_start < MEM_UPPER_START {
        low_start = low_start.max(krn_end);
    }

    if initrd_start < MEM_UPPER_START {
        low_start = low_start.max(initrd_end);
    }

    high_start = high_start.max(bss_end).max(initrd_end).max((si.install_start + si.install_size) as usize);

    unsafe {
        heap_add_region(low_start, low_end);
        heap_add_region(high_start, high_end);
    }

    krn_print!("ok\n");

    heap_dump();
}

#[no_mangle]
pub extern "C" fn krn_mem_init() {
    let si = system_info();

    // TODO: Detect memory when multiboot doesn't tell
    if si.mem_fields_valid == 0 {
        si.mem_lower = 639;
        si.mem_upper = 4096;
        si.mem_fields_valid = 1;
    }

    enable_a20();
    dump_system_regions();
    init_heap();
}
