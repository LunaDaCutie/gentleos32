// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/cpu.rs - CPU instructions and interrupt locks
//
// The C code keeps using lib/cpu.s, these are the same instructions as
// inline assembly for the Rust code. Port I/O is not marked as leaving
// memory alone, so the compiler never moves memory accesses across it.

use core::arch::asm;

pub fn inb(port: u16) -> u8 {
    let value: u8;
    unsafe { asm!("in al, dx", out("al") value, in("dx") port, options(nostack, preserves_flags)) };
    value
}

/// Same argument order as outb in C: value, then port
pub fn outb(value: u8, port: u16) {
    unsafe { asm!("out dx, al", in("dx") port, in("al") value, options(nostack, preserves_flags)) };
}

pub fn inw(port: u16) -> u16 {
    let value: u16;
    unsafe { asm!("in ax, dx", out("ax") value, in("dx") port, options(nostack, preserves_flags)) };
    value
}

pub fn outw(value: u16, port: u16) {
    unsafe { asm!("out dx, ax", in("dx") port, in("ax") value, options(nostack, preserves_flags)) };
}

pub fn inl(port: u16) -> u32 {
    let value: u32;
    unsafe { asm!("in eax, dx", out("eax") value, in("dx") port, options(nostack, preserves_flags)) };
    value
}

pub fn outl(value: u32, port: u16) {
    unsafe { asm!("out dx, eax", in("dx") port, in("eax") value, options(nostack, preserves_flags)) };
}

pub fn get_eflags() -> u32 {
    let flags: u32;
    unsafe { asm!("pushfd", "pop {}", out(reg) flags, options(preserves_flags)) };
    flags
}

pub fn set_eflags(flags: u32) {
    unsafe { asm!("push {}", "popfd", in(reg) flags) };
}

pub fn cli() {
    unsafe { asm!("cli", options(nostack)) };
}

pub fn sti() {
    unsafe { asm!("sti", options(nostack)) };
}

pub fn hlt() {
    unsafe { asm!("hlt", options(nostack)) };
}

pub unsafe fn lidt(ptr: *const u8) {
    asm!("lidt [{}]", in(reg) ptr, options(nostack));
}

/// Registers for the VMware backdoor, vmware_regs_st in C
#[derive(Default)]
pub struct VmwareRegs {
    pub eax: u32,
    pub ebx: u32,
    pub ecx: u32,
    pub edx: u32,
}

pub fn vmware_call(r: &mut VmwareRegs) {
    // LLVM may keep ebx for itself, so it is swapped in and out by hand
    unsafe {
        asm!(
            "xchg ebx, {b}",
            "in eax, dx",
            "xchg ebx, {b}",
            b = inout(reg) r.ebx,
            inout("eax") r.eax,
            inout("ecx") r.ecx,
            inout("edx") r.edx,
            options(nostack)
        );
    }
}

/// Interrupts are off while a Lock lives, and back as they were after.
/// Locks may be nested, and are released in reverse order.
pub struct Lock(u32);

impl Lock {
    pub fn new() -> Lock {
        let flags = get_eflags();
        cli();
        Lock(flags)
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        set_eflags(self.0);
    }
}

#[no_mangle]
pub extern "C" fn krn_lock() -> u32 {
    let flags = get_eflags();
    cli();
    flags
}

#[no_mangle]
pub extern "C" fn krn_unlock(lock: u32) {
    set_eflags(lock);
}
