// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/heap.rs - Heap allocator (was lib/heap.c)
//
// The heap is a list of blocks sorted by address. Each block starts with a
// 32-byte header, and its size is counted in units of 32 bytes, header
// included. Neighbouring free blocks are merged when memory is freed.

use crate::kassert;
use crate::os::AppState;

#[repr(C)]
struct Block {
    magic: u32,
    used: u32,
    units: usize,
    next: *mut Block,
    desc: [u8; 16],
}

const UNIT: usize = core::mem::size_of::<Block>();
const MAGIC: u32 = 0x4845_4150; // "HEAP"

const _: () = assert!(UNIT == 32);

struct Heap {
    // Not a real block, only the start of the list
    first: *mut Block,
    total_bytes: usize,
}

static HEAP: AppState<Heap> = AppState::new(Heap { first: core::ptr::null_mut(), total_bytes: 0 });

/// Iterate over the blocks
fn blocks() -> impl Iterator<Item = &'static mut Block> {
    let mut b = HEAP.get().first;

    core::iter::from_fn(move || unsafe {
        let cur = b.as_mut()?;
        b = cur.next;
        Some(cur)
    })
}

/// A size in units as text, like "   150 KB", for the debug log
fn format_units(units: usize, buf: &mut [u8; 10]) -> *const u8 {
    let bytes = units * UNIT;
    let show_kb = (bytes >> 10) > 4;

    unsafe {
        crate::snprintf!(
            buf.as_mut_ptr(),
            buf.len(),
            b"%6u %s\0".as_ptr(),
            if show_kb { bytes >> 10 } else { bytes },
            if show_kb { b"KB\0".as_ptr() } else { b" B\0".as_ptr() },
        );
    }

    buf.as_ptr()
}

fn validate() {
    for b in blocks() {
        kassert!(b.magic == MAGIC);

        if let Some(next) = unsafe { b.next.as_ref() } {
            let end = b as *const Block as usize + b.units * UNIT;
            kassert!(b.next as usize >= end && next.magic == MAGIC);
        }
    }
}

#[no_mangle]
pub extern "C" fn heap_dump() {
    let mut buf = [0; 10];

    unsafe { crate::debug_printf!(b"Heap blocks:\n\0".as_ptr()) };

    for b in blocks() {
        let units = format_units(b.units, &mut buf);
        let state = if b.used != 0 { b"USED\0".as_ptr() } else { b"FREE\0".as_ptr() };
        let desc = if b.used != 0 { b.desc.as_ptr() } else { b"\0".as_ptr() };

        unsafe {
            crate::debug_printf!(b"- %08x  %s  %s  %s\n\0".as_ptr(), b as *const Block as u32, units, state, desc);
        }
    }

    validate();
}

#[no_mangle]
pub extern "C" fn heap_get_avail_mem() -> usize {
    blocks().filter(|b| b.used == 0).map(|b| b.units * UNIT).sum()
}

#[no_mangle]
pub extern "C" fn heap_get_used_mem() -> usize {
    HEAP.get().total_bytes - heap_get_avail_mem()
}

unsafe fn init_block(b: *mut Block, used: bool, units: usize, next: *mut Block) {
    *b = Block { magic: MAGIC, used: used as u32, units, next, desc: [0; 16] };
}

/// Put a block into the list, keeping it sorted by address
unsafe fn insert_block(newb: *mut Block) {
    let heap = HEAP.get();
    let mut link: *mut *mut Block = &mut heap.first;

    while !(*link).is_null() && *link < newb {
        link = &mut (**link).next;
    }

    (*newb).next = *link;
    *link = newb;

    validate();
}

fn merge_free_blocks() {
    let mut b = HEAP.get().first;

    unsafe {
        while let Some(cur) = b.as_mut() {
            while let Some(next) = cur.next.as_mut() {
                let end = cur as *mut Block as usize + cur.units * UNIT;

                if cur.used != 0 || next.used != 0 || end != next as *mut Block as usize {
                    break;
                }

                cur.units += next.units;
                cur.next = next.next;
            }

            b = cur.next;
        }
    }

    validate();
}

#[no_mangle]
pub unsafe extern "C" fn heap_add_region(start: usize, end: usize) {
    kassert!(start <= 0xffff_ffe0);

    let start = (start + UNIT - 1) & !(UNIT - 1);
    let end = end & !(UNIT - 1);

    if end <= start {
        return;
    }

    let b = start as *mut Block;
    init_block(b, false, (end - start) / UNIT, core::ptr::null_mut());
    insert_block(b);

    HEAP.get().total_bytes += end - start;
}

#[no_mangle]
pub unsafe extern "C" fn heap_alloc(size: usize, desc: *const u8, assert: i32) -> *mut u8 {
    let mut buf = [0; 10];
    let mut ret: *mut u8 = core::ptr::null_mut();

    kassert!(size > 0);

    let units = (size + UNIT - 1) / UNIT + 1;

    crate::debug_printf!(b"Alloc %s for %s... \0".as_ptr(), format_units(units, &mut buf), desc);

    // The first free block that is big enough, split if it is too big
    for b in blocks() {
        if b.used != 0 || b.units < units {
            continue;
        }

        if b.units > units {
            let newb = (b as *mut Block).add(units);
            init_block(newb, false, b.units - units, b.next);
            b.next = newb;
            b.units = units;
        }

        b.used = 1;
        super::string::strncpy(b.desc.as_mut_ptr(), desc, b.desc.len());
        b.desc[15] = 0;

        ret = (b as *mut Block).add(1) as *mut u8;
        super::string::memset(ret, 0, size);
        break;
    }

    crate::debug_printf!(b"%08x\n\0".as_ptr(), ret as u32);

    validate();

    kassert!(!ret.is_null() || assert == 0);

    ret
}

#[no_mangle]
pub unsafe extern "C" fn heap_free(ptr: *mut u8) {
    let mut buf = [0; 10];

    if ptr.is_null() {
        return;
    }

    let b = &mut *(ptr as *mut Block).sub(1);
    kassert!(b.magic == MAGIC && b.used != 0);

    crate::debug_printf!(b"Free  %s for %s... \0".as_ptr(), format_units(b.units, &mut buf), b.desc.as_ptr());

    b.used = 0;
    b.desc[0] = 0;
    merge_free_blocks();

    crate::debug_printf!(b"ok\n\0".as_ptr());
}
