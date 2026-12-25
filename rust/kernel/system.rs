// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/system.rs - System information (was kernel/system.c)

use crate::base::heap::{heap_get_avail_mem, heap_get_used_mem};
use crate::os::system_info;

#[no_mangle]
pub extern "C" fn krn_system_get_total_mem() -> u32 {
    let si = system_info();

    if si.mem_fields_valid == 0 {
        return 0;
    }

    (si.mem_lower + si.mem_upper) << 10
}

#[no_mangle]
pub extern "C" fn krn_system_get_used_mem() -> u32 {
    let kernel: usize = super::mem::kernel_regions().iter().map(|(start, end)| end - start).sum();

    (kernel + system_info().initrd_size as usize + heap_get_used_mem()) as u32
}

#[no_mangle]
pub extern "C" fn krn_system_get_avail_mem() -> u32 {
    heap_get_avail_mem() as u32
}
