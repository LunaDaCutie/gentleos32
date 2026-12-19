/*
 * Copyright (c) 2014-2026 luke8086, 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: printf.c - The functions with "...", for the Rust code
 *
 * Stable Rust cannot define a function with "...", so these stay in C and
 * hand their va_list over to Rust: snprintf to rust/base/printf.rs, and
 * krn_debug_printf to rust/kernel/debug.rs.
 */

#include <kernel.h>

extern int rust_vsnprintf(char *buf, size_t nbyte, const char *fmt, va_list va);
extern void krn_debug_vprintf(const char *fmt, va_list va);

global int
vsnprintf(char *buf, size_t nbyte, const char *fmt, va_list va)
{
    return rust_vsnprintf(buf, nbyte, fmt, va);
}

global int
snprintf(char *buf, size_t nbyte, const char *fmt, ...)
{
    va_list va;
    int ret;

    va_start(va, fmt);
    ret = rust_vsnprintf(buf, nbyte, fmt, va);
    va_end(va);

    return ret;
}

global void
krn_debug_printf(const char *fmt, ...)
{
    va_list va;

    va_start(va, fmt);
    krn_debug_vprintf(fmt, va);
    va_end(va);
}
