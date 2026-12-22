// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/mboot.rs - Routines for parsing multiboot info (was
// kernel/mboot.c)

use crate::krn_print;
use crate::os::{system_info, AppState};

/// mboot_info_st in include/boot.h, filled in by the boot loader
#[repr(C, packed)]
pub struct MbootInfo {
    flags: u32,
    mem_lower: u32,
    mem_upper: u32,
    boot_device: u32,
    cmdline: *const u8,
    mods_count: u32,
    mods_addr: u32,
    unused_1: [u32; 9],
    boot_loader_name: *const u8,
    unused_2: [u32; 5],
    fb_addr: *mut u8,
    unused_3: u32,
    fb_pitch: u32,
    fb_width: u32,
    fb_height: u32,
    fb_bpp: u8,
    fb_type: u8,
    /// Position and size of red, green and blue
    fb_rgb: [u8; 6],
}

const _: () = assert!(core::mem::size_of::<MbootInfo>() == 0x74);

/// mboot_mod_st in include/boot.h
#[repr(C, packed)]
struct MbootMod {
    mod_start: u32,
    mod_end: u32,
    cmdline: u32,
    reserved: u32,
}

const FLAG_MEM: u32 = 1 << 0;
const FLAG_CMDLINE: u32 = 1 << 2;
const FLAG_MODS: u32 = 1 << 3;
const FLAG_BOOTLOADER: u32 = 1 << 9;
const FLAG_FRAMEBUFFER: u32 = 1 << 12;

const UART_MODE_MOUSE: i32 = 1;
const UART_MODE_DEBUG: i32 = 2;

/// Set by kernel/core.s at start. Only use early on boot, later the memory
/// it points to gets overwritten.
#[no_mangle]
pub static krn_core_mboot_info: AppState<*const MbootInfo> = AppState::new(core::ptr::null());

fn info() -> &'static MbootInfo {
    unsafe { &**krn_core_mboot_info.get() }
}

/// Whether the space-separated command line has this word
fn cmdline_has_flag(cmdline: *const u8, flag: &[u8]) -> bool {
    let cmdline = unsafe { core::slice::from_raw_parts(cmdline, crate::base::c_strlen(cmdline)) };

    cmdline.split(|&c| c == b' ').any(|word| word == flag)
}

#[no_mangle]
pub extern "C" fn krn_mboot_dump() {
    let m = info();
    let flags = m.flags;

    if flags & FLAG_BOOTLOADER != 0 {
        krn_print!("Bootloader: %s\n", m.boot_loader_name);
    }

    if flags & FLAG_CMDLINE != 0 {
        krn_print!("Cmdline: %s\n", m.cmdline);
    }

    if flags & FLAG_FRAMEBUFFER != 0 {
        let (addr, w, h, bpp) = (m.fb_addr, m.fb_width, m.fb_height, m.fb_bpp as u32);
        krn_print!("Video: %08x %dx%dx%d\n", addr, w, h, bpp);
    }

    if flags & FLAG_MEM != 0 {
        let (lower, upper) = (m.mem_lower, m.mem_upper);
        krn_print!("Mem low:   %u KB\n", lower);
        krn_print!("Mem high:  %u KB\n", upper);
    }
}

#[no_mangle]
pub extern "C" fn krn_mboot_init() {
    let m = info();
    let si = system_info();
    let flags = m.flags;

    if flags & FLAG_CMDLINE != 0 {
        if cmdline_has_flag(m.cmdline, b"uart=mouse") {
            si.uart_mode = UART_MODE_MOUSE;
        } else if cmdline_has_flag(m.cmdline, b"uart=debug") {
            si.uart_mode = UART_MODE_DEBUG;
        }

        si.debug_keyboard = cmdline_has_flag(m.cmdline, b"debug_keyboard") as i32;
    }

    if flags & FLAG_MEM != 0 {
        si.mem_fields_valid = 1;
        si.mem_lower = m.mem_lower;
        si.mem_upper = m.mem_upper;
    }

    if flags & FLAG_FRAMEBUFFER != 0 {
        si.fb_addr = m.fb_addr;
        si.fb_width = m.fb_width as i32;
        si.fb_height = m.fb_height as i32;
        si.fb_pitch = m.fb_pitch as i32;
        si.fb_bpp = m.fb_bpp as i32;
        si.fb_planar = 0;
        si.fb_rgb = m.fb_rgb;
        si.fb_fields_valid = 1;
    }

    if flags & FLAG_MODS != 0 && m.mods_count >= 1 {
        let module = unsafe { &*(m.mods_addr as *const MbootMod) };
        si.initrd_start = module.mod_start;
        si.initrd_size = module.mod_end - module.mod_start;
    }

    // The boot loader adds the whole system when I was pressed, to install
    if flags & FLAG_MODS != 0 && m.mods_count >= 2 {
        let module = unsafe { &*((m.mods_addr as *const MbootMod).add(1)) };
        si.install_start = module.mod_start;
        si.install_size = module.mod_end - module.mod_start;
    }
}
