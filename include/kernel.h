/*
 * Copyright (c) 2014-2026 luke8086
 * Distributed under the terms of GPL-2 License
 *
 * File: kernel.h - Kernel API
 */

#ifndef _KERNEL_H_
#define _KERNEL_H_

#include <lib.h>
#include <boot.h>

typedef struct {
    uint32_t edi;
    uint32_t esi;
    uint32_t ebp;
    uint32_t esp;
    uint32_t ebx;
    uint32_t edx;
    uint32_t ecx;
    uint32_t eax;

    uint32_t int_no;
    uint32_t error;
} __attribute__((packed)) isr_stack_st;

typedef void (*isr_handler_fn)(isr_stack_st *isr_stack);

typedef uint32_t krn_lock_t;

enum {
    DEBUG_BUFFER_ROWS = 34,
    DEBUG_BUFFER_COLS = 60,
};

enum {
    UART_COM1 = 0x3F8,
    UART_BASE = UART_COM1,

    UART_RBR  = 0, /* Receiver Buffer Register (read, DLAB=0) */
    UART_THR  = 0, /* Transmitter Holding Register (write, DLAB=0) */
    UART_DLL  = 0, /* Divisor Latch LSB (DLAB=1) */
    UART_IER  = 1, /* Interrupt Enable (DLAB=0) */
    UART_DLM  = 1, /* Divisor Latch MSB (DLAB=1) */
    UART_FCR  = 2, /* FIFO Control (write) */
    UART_LCR  = 3, /* Line Control */
    UART_MCR  = 4, /* Modem Control */
    UART_LSR  = 5, /* Line Status */
    UART_SR   = 7, /* Scratch Register */
};

enum {
    EVENT_UNKNOWN = 0,
    EVENT_POINTER_MOVE = 1,
    EVENT_POINTER_DOWN = 2,
    EVENT_POINTER_UP = 3,
    EVENT_POINTER_ALT = 4,
    EVENT_KEY_DOWN = 5,
    EVENT_KEY_UP = 6,
    EVENT_TIMER_TICK = 7,
};

typedef struct {
    uint8_t type;
    union {
        struct {
            uint16_t pointer_x;
            uint16_t pointer_y;
        };
        struct {
            uint8_t key_code;
            uint8_t key_mods;
        };
        struct {
            uint32_t timer_msecs;
        };
    };
} event_st;

enum {
    SPEAKER_STATE_STOPPED = 0,
    SPEAKER_STATE_PLAYING = 1,
    SPEAKER_STATE_PAUSED = 2,
};

typedef struct {
    uint8_t state;

    const note_st *song;
    void *song_owner;
    uint32_t song_elapsed_ticks;

    const note_st *note;
    unsigned note_ticks_left;
} speaker_state_st;

extern void *krn_link_start;
extern void *krn_link_end;

static inline void
krn_vga_set_write_planes(uint8_t plane_mask)
{
    outw((plane_mask << 8) | 0x02, 0x3C4);
}

static inline void
krn_vga_set_bit_mask(uint8_t mask)
{
    outw((mask << 8) | 0x08, 0x3CE);
}

static inline void
krn_vga_set_write_mode(uint8_t mode)
{
    outw((mode << 8) | 0x05, 0x3CE);
}

static inline void
krn_vga_set_logic_op(uint8_t op)
{
    outw((op << 8) | 0x03, 0x3CE);
}

static inline void
krn_vga_latch_write(volatile uint8_t *addr, uint8_t val)
{
    (void)*addr;
    *addr = val;
}

/* The kernel is written in Rust, in rust/kernel/ */

/* rust/kernel/debug.rs */
extern void (*krn_debug_status_cb)(const char *, ...);
extern char krn_debug_buffer[DEBUG_BUFFER_ROWS][DEBUG_BUFFER_COLS];
extern uint32_t krn_debug_buffer_gen;
extern void krn_debug_putc(char c);
extern void krn_debug_assert(int expr, const char *file, unsigned line);
extern void krn_debug_beep(unsigned hz, unsigned msecs, unsigned count);
/* rust/kernel/event.rs */
extern int krn_event_ipush(event_st event);
extern int krn_event_push(event_st event);
extern int krn_event_pop(event_st *event);
extern uint16_t krn_event_count(void);
/* rust/kernel/initrd.rs */
extern void krn_initrd_init(void);
/* rust/kernel/intr.rs */
extern void krn_intr_handle(isr_stack_st *isr_stack);
extern void krn_intr_set_handler(uint8_t int_no, isr_handler_fn handler);
extern void krn_intr_init(void);
/* rust/kernel/keyboard.rs */
extern void krn_keyboard_init(void);
/* rust/kernel/lock.rs */
extern krn_lock_t krn_lock(void);
extern void krn_unlock(krn_lock_t lock);
/* rust/kernel/main.rs */
extern system_info_st krn_system_info;
extern void krn_main(void);
/* rust/kernel/mboot.rs */
extern void krn_mboot_dump(void);
extern void krn_mboot_init(void);
/* rust/kernel/mem.rs */
extern int krn_mem_check_a20(void);
extern void krn_mem_init(void);
/* rust/kernel/mouse.rs */
extern void krn_mouse_handle_abs_packet(int x, int y, int btn_left, int btn_right);
extern void krn_mouse_handle_rel_packet(int dx, int dy, int btn_left, int btn_right);
extern void krn_mouse_handle_uart_data(uint8_t data);
extern void krn_mouse_handle_ps2_data(uint8_t data);
extern void krn_mouse_init(void);
/* rust/kernel/pic.rs */
extern void krn_pic_init(void);
/* rust/kernel/ps2.rs */
extern uint16_t krn_ps2_read_data_with_timeout(size_t timeout);
extern uint16_t krn_ps2_read_data(void);
extern void krn_ps2_reboot(void);
extern void krn_ps2_enable_a20(void);
extern void krn_ps2_init(void);
/* rust/kernel/rtc.rs */
extern int krn_rtc_get_time(time_st *t);
extern void krn_rtc_set_time(time_st *t);
extern void krn_rtc_init(void);
/* rust/kernel/speaker.rs */
extern void krn_speaker_get_state(speaker_state_st *out);
extern void krn_speaker_play_song(const note_st *notes, void *owner);
extern void krn_speaker_play_freq(unsigned hz, void *owner);
extern void krn_speaker_pause(void *owner);
extern void krn_speaker_resume(void *owner);
extern void krn_speaker_stop(void *owner);
extern void krn_speaker_seek(void *owner, uint32_t ticks);
extern void krn_speaker_on_tick(void);
/* rust/kernel/system.rs */
extern uint32_t krn_system_get_total_mem(void);
extern uint32_t krn_system_get_used_mem(void);
extern uint32_t krn_system_get_avail_mem(void);
/* rust/kernel/timer.rs */
extern volatile uint8_t krn_timer_is_cpu_idle;
extern uint32_t krn_timer_get_msecs(void);
extern uint16_t krn_timer_get_counter_0(void);
extern uint8_t krn_timer_get_cpu_usage(void);
extern void krn_timer_init(void);
/* rust/kernel/uart.rs */
extern void krn_uart_write_data(uint8_t data);
extern int krn_uart_set_mode(int mode);
extern void krn_uart_init(void);
/* rust/kernel/vga.rs */
extern void krn_vga_set_color(int index, uint32_t rgb);
extern void krn_vga_init(void);
/* rust/kernel/vmware.rs */
extern int krn_vmware_handle_mouse_intr(void);
extern void krn_vmware_init(void);

#endif /* _KERNEL_H_ */
