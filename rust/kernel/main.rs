// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/main.rs - Kernel main function (was kernel/main.c)

use crate::krn_print;
use crate::os::{AppState, SystemInfo};

/// What the kernel found out at boot, system_info_st in C
#[no_mangle]
pub static krn_system_info: AppState<SystemInfo> = AppState::new(SystemInfo::EMPTY);

/// Called by kernel/core.s, once the stack and the GDT are set up
#[no_mangle]
pub extern "C" fn krn_main() -> ! {
    super::intr::krn_intr_init();
    super::pic::krn_pic_init();
    super::mboot::krn_mboot_init();
    super::uart::krn_uart_init();
    krn_print!("Starting GentleOS/32 Rust Edition\n");
    super::mboot::krn_mboot_dump();
    super::mem::krn_mem_init();
    super::initrd::krn_initrd_init();
    super::vga::krn_vga_init();
    super::timer::krn_timer_init();
    super::rtc::krn_rtc_init();
    super::mouse::krn_mouse_init();
    super::keyboard::krn_keyboard_init();
    super::ps2::krn_ps2_init();
    super::vmware::krn_vmware_init();

    super::floppy::krn_floppy_init();
    super::ata::krn_ata_init();
    super::usb::krn_usb_init();
    super::sb16::krn_sb16_init();
    crate::base::fat::fat_init();

    unsafe { crate::base::file::file_init_all() };

    crate::gui::gui_main()
}
