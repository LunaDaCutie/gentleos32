// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/intr.rs - Interrupt handling (was kernel/intr.c)
//
// The entry points of the interrupts are in kernel/core.s, and they all
// call krn_intr_handle with the saved registers.

use crate::os::AppState;

/// 32 exceptions, 16 hardware interrupts, 16 system interrupts
const COUNT: usize = 64;

/// isr_stack_st in C, the registers saved by kernel/core.s
#[repr(C)]
pub struct IsrStack {
    pub edi: u32,
    pub esi: u32,
    pub ebp: u32,
    pub esp: u32,
    pub ebx: u32,
    pub edx: u32,
    pub ecx: u32,
    pub eax: u32,

    pub int_no: u32,
    pub error: u32,
}

pub type Handler = Option<extern "C" fn(*mut IsrStack)>;

#[repr(C, packed)]
struct IdtGate {
    offset_low: u16,
    code_sel: u16,
    zero: u8,
    flags: u8,
    offset_high: u16,
}

extern "C" {
    static mut krn_core_idt: [IdtGate; COUNT];
    static krn_core_idt_pointer: u8;
    static krn_core_isr_pointers: [u32; COUNT];
}

static HANDLERS: AppState<[Handler; COUNT]> = AppState::new([None; COUNT]);

#[no_mangle]
pub unsafe extern "C" fn krn_intr_handle(isr_stack: *mut IsrStack) {
    if let Some(Some(handler)) = HANDLERS.get().get((*isr_stack).int_no as usize) {
        handler(isr_stack);
    }
}

#[no_mangle]
pub extern "C" fn krn_intr_set_handler(int_no: u8, handler: Handler) {
    if let Some(slot) = HANDLERS.get().get_mut(int_no as usize) {
        *slot = handler;
    }
}

#[no_mangle]
pub extern "C" fn krn_intr_init() {
    unsafe {
        let idt = &mut *core::ptr::addr_of_mut!(krn_core_idt);

        for (gate, &isr) in idt.iter_mut().zip(krn_core_isr_pointers.iter()) {
            *gate = IdtGate {
                offset_low: isr as u16,
                code_sel: 0x08,
                zero: 0,
                flags: 0x8E,
                offset_high: (isr >> 16) as u16,
            };
        }

        super::cpu::lidt(core::ptr::addr_of!(krn_core_idt_pointer));
    }
}
