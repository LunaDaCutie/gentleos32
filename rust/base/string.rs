// Copyright (c) 2014-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/string.rs - String handling routines (was lib/string.c)
//
// The copies are done with the x86 string instructions, written in inline
// assembly, so the compiler cannot turn a copy loop back into a call to
// memcpy or memset from inside memcpy or memset.

// These are the real C runtime functions, with u8 pointers instead of void
#![allow(suspicious_runtime_symbol_definitions)]

use core::arch::asm;

#[no_mangle]
pub unsafe extern "C" fn memcpy(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    // Bytes until dest is aligned to 4, then whole words, then the rest.
    // LLVM keeps esi for itself, so it is saved around the copy.
    let head = ((4 - (dest as usize & 3)) & 3).min(n);

    asm!(
        "push esi",
        "mov esi, {src}",
        "rep movsb",
        "mov ecx, edx",
        "shr ecx, 2",
        "rep movsd",
        "mov ecx, edx",
        "and ecx, 3",
        "rep movsb",
        "pop esi",
        src = in(reg) src,
        inout("ecx") head => _,
        inout("edx") n - head => _,
        inout("edi") dest => _,
    );

    dest
}

/// Like memcpy, but the two areas may overlap
#[no_mangle]
pub unsafe extern "C" fn memmove(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    if n == 0 {
        return dest;
    }

    if (dest as usize) < (src as usize) {
        asm!(
            "push esi",
            "mov esi, {src}",
            "rep movsb",
            "pop esi",
            src = in(reg) src,
            inout("ecx") n => _,
            inout("edi") dest => _,
        );
    } else {
        // Copy backwards, from the last byte
        asm!(
            "push esi",
            "mov esi, {src}",
            "std",
            "rep movsb",
            "cld",
            "pop esi",
            src = in(reg) src.add(n - 1),
            inout("ecx") n => _,
            inout("edi") dest.add(n - 1) => _,
        );
    }

    dest
}

#[no_mangle]
pub unsafe extern "C" fn memset(dest: *mut u8, c: i32, n: usize) -> *mut u8 {
    let byte = c as u8 as u32;
    let word = byte * 0x0101_0101;
    let head = ((4 - (dest as usize & 3)) & 3).min(n);

    asm!(
        "rep stosb",
        "mov ecx, edx",
        "shr ecx, 2",
        "rep stosd",
        "mov ecx, edx",
        "and ecx, 3",
        "rep stosb",
        inout("ecx") head => _,
        inout("edx") n - head => _,
        inout("edi") dest => _,
        in("eax") word,
        options(nostack)
    );

    dest
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(s1: *const u8, s2: *const u8, n: usize) -> i32 {
    for i in 0..n {
        let (a, b) = (*s1.add(i), *s2.add(i));

        if a != b {
            return a as i32 - b as i32;
        }
    }

    0
}

/// Used by the compiler to compare memory for equality
#[no_mangle]
pub unsafe extern "C" fn bcmp(s1: *const u8, s2: *const u8, n: usize) -> i32 {
    memcmp(s1, s2, n)
}

// The characters are compared as signed, like the C version did

#[no_mangle]
pub unsafe extern "C" fn strcmp(mut s1: *const i8, mut s2: *const i8) -> i32 {
    while *s1 != 0 && *s1 == *s2 {
        s1 = s1.add(1);
        s2 = s2.add(1);
    }

    *s1 as i32 - *s2 as i32
}

#[no_mangle]
pub unsafe extern "C" fn strncmp(mut s1: *const i8, mut s2: *const i8, mut n: usize) -> i32 {
    while n > 0 && *s1 != 0 && *s1 == *s2 {
        s1 = s1.add(1);
        s2 = s2.add(1);
        n -= 1;
    }

    if n == 0 {
        0
    } else {
        *s1 as i32 - *s2 as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn strlen(s: *const u8) -> usize {
    // Not a loop in Rust: LLVM would turn it into a call to strlen itself
    let left: usize;

    asm!(
        "repne scasb",
        inout("edi") s => _,
        inout("ecx") usize::MAX => left,
        in("al") 0u8,
        options(nostack, readonly)
    );

    usize::MAX - left - 1
}

#[no_mangle]
pub unsafe extern "C" fn strncpy(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    let mut i = 0;

    while i < n && *src.add(i) != 0 {
        *dest.add(i) = *src.add(i);
        i += 1;
    }

    memset(dest.add(i), 0, n - i);

    dest
}
