// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/vmware.rs - Driver for the absolute mouse of VMware and
// QEMU (was kernel/vmware.c)
//
// It talks to the emulator through its "backdoor" I/O port, and the mouse
// still raises the PS/2 mouse interrupt when it has data.

use super::cpu::{vmware_call, Lock, VmwareRegs};
use crate::krn_print;
use crate::os::{system_info, AppState};

const PORT: u32 = 0x5658;
const MAGIC: u32 = 0x564D_5868; // "VMXh"
const VERSION_ID: u32 = 0x3442_554A; // "JUB4"

const CMD_GETVERSION: u32 = 10;
const CMD_ABSPOINTER_DATA: u32 = 39;
const CMD_ABSPOINTER_STATUS: u32 = 40;
const CMD_ABSPOINTER_COMMAND: u32 = 41;

const ABS_ENABLE: u32 = 0x4541_4552; // QEAE
const ABS_REQUEST_ABS: u32 = 0x5342_4152; // RABS
const ABS_RELATIVE: u32 = 0xF5;

const BTN_LEFT: u32 = 0x20;
const BTN_RIGHT: u32 = 0x10;

static ACTIVE: AppState<bool> = AppState::new(false);

fn call(command: u32, param: u32) -> VmwareRegs {
    let mut regs = VmwareRegs { eax: MAGIC, ebx: param, ecx: command, edx: PORT };

    vmware_call(&mut regs);

    regs
}

fn detect() -> bool {
    let regs = call(CMD_GETVERSION, !MAGIC);

    regs.ebx == MAGIC && regs.eax != 0xFFFF_FFFF
}

fn status_is_error(regs: &VmwareRegs) -> bool {
    regs.eax & 0xFFFF_0000 == 0xFFFF_0000
}

fn enable_abspointer() -> bool {
    call(CMD_ABSPOINTER_COMMAND, ABS_ENABLE);

    if status_is_error(&call(CMD_ABSPOINTER_STATUS, 0)) {
        return false;
    }

    if call(CMD_ABSPOINTER_DATA, 1).eax != VERSION_ID {
        return false;
    }

    call(CMD_ABSPOINTER_COMMAND, ABS_REQUEST_ABS);

    true
}

/// Called on every PS/2 mouse interrupt, returns 1 if it was handled here
#[no_mangle]
pub extern "C" fn krn_vmware_handle_mouse_intr() -> i32 {
    let si = system_info();

    if !*ACTIVE.get() {
        return 0;
    }

    let status = call(CMD_ABSPOINTER_STATUS, 0);

    if status_is_error(&status) {
        call(CMD_ABSPOINTER_COMMAND, ABS_RELATIVE);
        *ACTIVE.get() = enable_abspointer();
        return 1;
    }

    // Packets of 4 values, the position is from 0 to 0xffff
    let mut count = status.eax & 0xFFFF;

    while count >= 4 {
        let regs = call(CMD_ABSPOINTER_DATA, 4);

        super::mouse::krn_mouse_handle_abs_packet(
            (regs.ebx * (si.fb_width - 1) as u32 / 0xffff) as i32,
            (regs.ecx * (si.fb_height - 1) as u32 / 0xffff) as i32,
            (regs.eax & BTN_LEFT != 0) as i32,
            (regs.eax & BTN_RIGHT != 0) as i32,
        );

        count -= 4;
    }

    1
}

#[no_mangle]
pub extern "C" fn krn_vmware_init() {
    krn_print!("Initializing VMware mouse... ");

    {
        let _lock = Lock::new();

        if detect() {
            *ACTIVE.get() = enable_abspointer();
        }
    }

    let found = if *ACTIVE.get() { b"detected\0".as_ptr() } else { b"not detected\0".as_ptr() };
    krn_print!("ok (%s)\n", found);
}
