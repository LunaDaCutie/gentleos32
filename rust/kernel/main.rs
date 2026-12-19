// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/main.rs - Kernel main function (was kernel/main.c)

use crate::krn_print;
use crate::os::{AppState, SystemInfo};

/// What the kernel found out at boot, system_info_st in C
#[no_mangle]
pub static krn_system_info: AppState<SystemInfo> = AppState::new(SystemInfo::EMPTY);

extern "C" {
    fn gui_main();
}

/// Called by kernel/core.s, once the stack and the GDT are set up
#[no_mangle]
pub extern "C" fn krn_main() -> ! {
    super::intr::krn_intr_init();
    super::pic::krn_pic_init();
    super::mboot::krn_mboot_init();
    super::uart::krn_uart_init();
    krn_print!("Starting GentleOS/32\n");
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

    unsafe {
        crate::base::file::file_init_all();
        gui_main();
    }

    crate::base::sleep::halt()
}
