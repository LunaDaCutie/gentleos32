/*
 * Copyright (c) 2026 luke8086
 * Distributed under the terms of GPL-2 License
 *
 * File: event.c - Main event queue
 */

#include <kernel.h>

enum {
    EVENT_QUEUE_SIZE = 32,
    EVENT_QUEUE_DEBUG = 0,
};

static struct {
    uint16_t head;
    uint16_t tail;
    event_st events[EVENT_QUEUE_SIZE];
} krn_event_queue = { 0 };

static const char *
krn_event_format_queue(void)
{
    static char buf[64];

    snprintf(buf, sizeof(buf),
        "event_queue<%02d->%02d>",
        krn_event_queue.tail,
        krn_event_queue.head
    );

    return buf;
}

static const char *
krn_event_format(event_st ev)
{
    static char buf[64];
    size_t n = sizeof(buf);

    if (ev.type == EVENT_POINTER_MOVE) {
        snprintf(buf, n, "pointer_move<%d, %d>", ev.pointer_x, ev.pointer_y);
    } else if (ev.type == EVENT_POINTER_DOWN) {
        snprintf(buf, n, "pointer_down<%d, %d>", ev.pointer_x, ev.pointer_y);
    } else if (ev.type == EVENT_POINTER_UP) {
        snprintf(buf, n, "pointer_up<%d, %d>", ev.pointer_x, ev.pointer_y);
    } else if (ev.type == EVENT_POINTER_ALT) {
        snprintf(buf, n, "pointer_alt<%d, %d>", ev.pointer_x, ev.pointer_y);
    } else if (ev.type == EVENT_KEY_DOWN) {
        snprintf(buf, n, "key_down<%02X, %02X>", ev.key_code, ev.key_mods);
    } else if (ev.type == EVENT_KEY_UP) {
        snprintf(buf, n, "key_up<%02X, %02X>", ev.key_code, ev.key_mods);
    } else if (ev.type == EVENT_TIMER_TICK) {
        snprintf(buf, n, "timer_tick<%u>", ev.timer_msecs);
    } else {
        snprintf(buf, n, "unknown<%d>", ev.type);
    }

    return buf;
}

/*
 * Make room in a full queue by dropping the oldest tick or pointer move,
 * so that clicks and key presses don't get lost when the system is busy
 */
static int
krn_event_drop_oldest_minor(void)
{
    uint16_t i, next;
    uint8_t type;

    for (i = krn_event_queue.tail; i != krn_event_queue.head; i = (i + 1) % EVENT_QUEUE_SIZE) {
        type = krn_event_queue.events[i].type;

        if (type == EVENT_TIMER_TICK || type == EVENT_POINTER_MOVE) {
            break;
        }
    }

    if (i == krn_event_queue.head) {
        return 0;
    }

    for (next = (i + 1) % EVENT_QUEUE_SIZE; next != krn_event_queue.head;
        i = next, next = (next + 1) % EVENT_QUEUE_SIZE) {

        krn_event_queue.events[i] = krn_event_queue.events[next];
    }

    krn_event_queue.head = i;

    return 1;
}

global int
krn_event_ipush(event_st event)
{
    uint16_t next_head = (krn_event_queue.head + 1) % EVENT_QUEUE_SIZE;
    uint16_t last_head = (krn_event_queue.head + EVENT_QUEUE_SIZE - 1) % EVENT_QUEUE_SIZE;

    if (event.type == EVENT_TIMER_TICK &&
        krn_event_queue.head != krn_event_queue.tail &&
        krn_event_queue.events[last_head].type == EVENT_TIMER_TICK) {

        krn_event_queue.events[last_head].timer_msecs = event.timer_msecs;

        if (EVENT_QUEUE_DEBUG) {
            krn_debug_printf("%s: squashed %s\n", krn_event_format_queue(),
                krn_event_format(event));
        }

        return 0;
    }

    if (event.type == EVENT_POINTER_MOVE &&
        krn_event_queue.head != krn_event_queue.tail &&
        krn_event_queue.events[last_head].type == EVENT_POINTER_MOVE) {

        krn_event_queue.events[last_head].pointer_x = event.pointer_x;
        krn_event_queue.events[last_head].pointer_y = event.pointer_y;

        if (EVENT_QUEUE_DEBUG) {
            krn_debug_printf("%s: squashed %s\n", krn_event_format_queue(),
                krn_event_format(event));
        }

        return 0;
    }

    if (next_head == krn_event_queue.tail &&
        event.type != EVENT_TIMER_TICK && event.type != EVENT_POINTER_MOVE &&
        krn_event_drop_oldest_minor()) {

        next_head = (krn_event_queue.head + 1) % EVENT_QUEUE_SIZE;
    }

    if (next_head == krn_event_queue.tail) {
        if (EVENT_QUEUE_DEBUG) {
            krn_debug_printf("%s: failed to push %s\n", krn_event_format_queue(),
                krn_event_format(event));
        }

        return -1;
    }

    krn_event_queue.events[krn_event_queue.head] = event;
    krn_event_queue.head = next_head;

    if (EVENT_QUEUE_DEBUG && event.type != EVENT_TIMER_TICK) {
        krn_debug_printf("%s: pushed %s\n", krn_event_format_queue(),
            krn_event_format(event));
    }

    return 0;
}

global int
krn_event_push(event_st event)
{
    krn_lock_t lock;
    int ret;

    lock = krn_lock();

    ret = krn_event_ipush(event);

    krn_unlock(lock);

    return ret;
}


global int
krn_event_pop(event_st *event)
{
    krn_lock_t lock;

    lock = krn_lock();

    if (krn_event_queue.head == krn_event_queue.tail) {
        if (EVENT_QUEUE_DEBUG) {
            krn_debug_printf("%s: pop failed\n", krn_event_format_queue());
        }

        krn_unlock(lock);

        return -1;
    }

    *event = krn_event_queue.events[krn_event_queue.tail];

    krn_event_queue.tail = (krn_event_queue.tail + 1) % EVENT_QUEUE_SIZE;

    if (EVENT_QUEUE_DEBUG && event->type != EVENT_TIMER_TICK) {
        krn_debug_printf("%s: popped %s\n", krn_event_format_queue(),
            krn_event_format(*event));
    }

    krn_unlock(lock);

    return 0;
}

global uint16_t
krn_event_count(void)
{
    krn_lock_t lock;

    lock = krn_lock();

    uint16_t ret = (krn_event_queue.head + EVENT_QUEUE_SIZE - krn_event_queue.tail) % EVENT_QUEUE_SIZE;

    krn_unlock(lock);

    return ret;
}

