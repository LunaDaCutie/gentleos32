// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/sb16.rs - Driver for the Sound Blaster 16
//
// Plays 8 or 16-bit sound, mono or stereo, at its own rate. All of it
// goes out as 16-bit samples, through a DMA buffer in two halves: the
// card plays one while the other is filled, when the interrupt says a
// half is done (and on each timer tick, in case the interrupt is lost).
// An owner is any pointer an app chooses, like for the PC speaker.

use super::cpu::{inb, outb, Lock};
use super::intr::IsrStack;
use super::speaker::{PAUSED, PLAYING, STOPPED};
use super::timer::{krn_timer_get_msecs, TICK_FREQUENCY};
use crate::krn_print;
use crate::os::AppState;
use core::ptr::null;

const BUF: usize = 16384;
const HALF: usize = BUF / 2;
const HALF_SAMPLES: usize = HALF / 2;

/// Below 1 MB, and not crossing a 128 KB boundary, as 16-bit DMA needs
#[repr(C, align(16384))]
struct DmaBuffer([u8; BUF]);

static mut DMA_BUFFER: DmaBuffer = DmaBuffer([0; BUF]);

fn buffer() -> &'static mut [u8] {
    unsafe { &mut (*core::ptr::addr_of_mut!(DMA_BUFFER)).0 }
}

// DSP registers, from the base port
const RESET: u16 = 0x6;
const READ: u16 = 0xa;
const WRITE: u16 = 0xc;
const READ_READY: u16 = 0xe;
const ACK_16: u16 = 0xf;
const MIXER_ADDR: u16 = 0x4;
const MIXER_DATA: u16 = 0x5;

struct Sb {
    base: u16,
    irq: u8,
    dma: u8,

    state: u8,
    owner: *const u8,
    data: *const u8,
    len: usize,
    pos: usize,
    rate: u32,
    channels: usize,
    bits: usize,

    /// The half the card plays, and the frames of sound in each half
    half: usize,
    frames: [usize; 2],
    played: usize,
}

static SB: AppState<Sb> = AppState::new(Sb {
    base: 0,
    irq: 0,
    dma: 0,
    state: STOPPED,
    owner: null(),
    data: null(),
    len: 0,
    pos: 0,
    rate: 0,
    channels: 1,
    bits: 8,
    half: 0,
    frames: [0; 2],
    played: 0,
});

fn wait(msecs: u32, mut f: impl FnMut() -> bool) -> bool {
    let start = krn_timer_get_msecs();

    while krn_timer_get_msecs().wrapping_sub(start) <= msecs {
        if f() {
            return true;
        }
    }

    f()
}

fn dsp_write(base: u16, v: u8) {
    for _ in 0..100_000 {
        if inb(base + WRITE) & 0x80 == 0 {
            break;
        }
    }

    outb(v, base + WRITE);
}

fn dsp_read(base: u16) -> Option<u8> {
    for _ in 0..100_000 {
        if inb(base + READ_READY) & 0x80 != 0 {
            return Some(inb(base + READ));
        }
    }

    None
}

fn mixer(base: u16, reg: u8) -> u8 {
    outb(reg, base + MIXER_ADDR);
    inb(base + MIXER_DATA)
}

fn reset(base: u16) -> bool {
    outb(1, base + RESET);

    for _ in 0..10 {
        inb(0x80); // About 1 us each
    }

    outb(0, base + RESET);
    wait(10, || inb(base + READ_READY) & 0x80 != 0 && inb(base + READ) == 0xaa)
}

pub fn present() -> bool {
    SB.get().base != 0
}

// The ports of the 16-bit DMA channels 5, 6 and 7
const DMA_ADDR: [u16; 3] = [0xc4, 0xc8, 0xcc];
const DMA_COUNT: [u16; 3] = [0xc6, 0xca, 0xce];
const DMA_PAGE: [u16; 3] = [0x8b, 0x89, 0x8a];

fn dma_setup(s: &Sb) {
    let c = (s.dma - 5) as usize;
    let addr = buffer().as_ptr() as u32;
    let words = (BUF / 2 - 1) as u16;

    outb(4 | (s.dma & 3), 0xd4); // Mask
    outb(0, 0xd8); // Reset the flip-flop
    outb(0x58 | (s.dma & 3), 0xd6); // Single, auto-init, memory to card
    outb((addr >> 1) as u8, DMA_ADDR[c]);
    outb((addr >> 9) as u8, DMA_ADDR[c]);
    outb((addr >> 16) as u8 & 0xfe, DMA_PAGE[c]);
    outb(words as u8, DMA_COUNT[c]);
    outb((words >> 8) as u8, DMA_COUNT[c]);
    outb(s.dma & 3, 0xd4); // Unmask
}

/// The half of the buffer the card is playing now
fn dma_half(s: &Sb) -> usize {
    let c = (s.dma - 5) as usize;
    outb(0, 0xd8);
    let lo = inb(DMA_COUNT[c]) as usize;
    let hi = inb(DMA_COUNT[c]) as usize;
    let left = (lo | hi << 8) + 1;
    let done = (BUF / 2).saturating_sub(left);

    if done < HALF_SAMPLES { 0 } else { 1 }
}

/// Fill a half with the next frames, as 16-bit samples, silence after
fn fill(s: &mut Sb, half: usize) {
    let out = &mut buffer()[half * HALF..(half + 1) * HALF];
    let frame_bytes = s.channels * s.bits / 8;
    let frames = (HALF_SAMPLES / s.channels).min((s.len - s.pos) / frame_bytes);
    let samples = frames * s.channels;
    let data = unsafe { core::slice::from_raw_parts(s.data.add(s.pos), frames * frame_bytes) };

    for i in 0..samples {
        let v: i16 = if s.bits == 8 { ((data[i] as i16) - 128) << 8 } else { i16::from_le_bytes([data[2 * i], data[2 * i + 1]]) };
        out[2 * i..2 * i + 2].copy_from_slice(&v.to_le_bytes());
    }

    out[samples * 2..].fill(0);
    s.frames[half] = frames;
    s.pos += frames * frame_bytes;
}

fn stop_card(s: &Sb) {
    dsp_write(s.base, 0xd5); // Pause 16-bit
    dsp_write(s.base, 0xd9); // Leave auto-init
    outb(4 | (s.dma & 3), 0xd4);
    inb(s.base + ACK_16);
}

fn start_card(s: &mut Sb) {
    fill(s, 0);
    fill(s, 1);
    s.half = 0;

    dma_setup(s);

    let base = s.base;
    let count = (HALF_SAMPLES - 1) as u16;

    dsp_write(base, 0xd1); // Speaker on
    dsp_write(base, 0x41); // Output rate
    dsp_write(base, (s.rate >> 8) as u8);
    dsp_write(base, s.rate as u8);
    dsp_write(base, 0xb6); // 16-bit, auto-init, FIFO
    dsp_write(base, if s.channels == 2 { 0x30 } else { 0x10 }); // Signed, mono or stereo
    dsp_write(base, count as u8);
    dsp_write(base, (count >> 8) as u8);
}

/// A half is done: fill it, or stop after the last of the sound
fn refill() {
    let s = SB.get();

    if s.base == 0 {
        return;
    }

    if s.state == PLAYING {
        let now = dma_half(s);

        if now != s.half {
            let done = s.half;
            s.played += s.frames[done];
            s.half = now;

            if s.frames[done] < HALF_SAMPLES / s.channels {
                stop_card(s);
                s.state = STOPPED;
                return;
            }

            fill(s, done);
        }
    }

    inb(s.base + ACK_16);
}

extern "C" fn handle_intr(_: *mut IsrStack) {
    let irq = SB.get().irq;
    refill();

    if irq >= 8 {
        outb(0x20, 0xa0);
    }

    outb(0x20, 0x20);
}

/// Called by the timer interrupt, every tick
pub fn krn_sb16_on_tick() {
    refill();
}

/// Play sound: frames of 1 or 2 channels of 8 (unsigned) or 16-bit
/// (signed) samples. The data must stay until stopped.
pub fn play(owner: *const u8, data: *const u8, len: usize, rate: u32, channels: usize, bits: usize) {
    let s = SB.get();

    if s.base == 0 {
        return;
    }

    let _lock = Lock::new();

    if s.state != STOPPED {
        stop_card(s);
    }

    s.owner = owner;
    s.data = data;
    s.len = len;
    s.pos = 0;
    s.rate = rate;
    s.channels = channels;
    s.bits = bits;
    s.played = 0;
    s.state = PLAYING;
    start_card(s);
}

pub fn pause(owner: *const u8) {
    let s = SB.get();
    let _lock = Lock::new();

    if s.owner == owner && s.state == PLAYING {
        dsp_write(s.base, 0xd5);
        s.state = PAUSED;
    }
}

pub fn resume(owner: *const u8) {
    let s = SB.get();
    let _lock = Lock::new();

    if s.owner == owner && s.state == PAUSED {
        dsp_write(s.base, 0xd6);
        s.state = PLAYING;
    }
}

/// Stopped by the app: it isn't the owner anymore
pub fn stop(owner: *const u8) {
    let s = SB.get();
    let _lock = Lock::new();

    if s.owner != owner {
        return;
    }

    if s.state != STOPPED {
        stop_card(s);
    }

    s.state = STOPPED;
    s.owner = null();
}

/// Go on from a frame
pub fn seek(owner: *const u8, frame: usize) {
    let s = SB.get();
    let _lock = Lock::new();

    if s.owner != owner || s.state == STOPPED {
        return;
    }

    let paused = s.state == PAUSED;
    stop_card(s);

    let frame_bytes = s.channels * s.bits / 8;
    s.pos = (frame * frame_bytes).min(s.len / frame_bytes * frame_bytes);
    s.played = s.pos / frame_bytes;
    start_card(s);

    if paused {
        dsp_write(s.base, 0xd5);
    }
}

/// Stopped, playing or paused, the owner, and the ticks played
pub fn state() -> (u8, *const u8, u32) {
    let s = SB.get();

    if s.rate == 0 {
        return (s.state, s.owner, 0);
    }

    (s.state, s.owner, (s.played as u64 * TICK_FREQUENCY as u64 / s.rate as u64) as u32)
}

pub fn krn_sb16_init() {
    for base in [0x220u16, 0x240, 0x260, 0x280] {
        if !reset(base) {
            continue;
        }

        dsp_write(base, 0xe1);
        let major = dsp_read(base).unwrap_or(0);
        let minor = dsp_read(base).unwrap_or(0);

        if major < 4 {
            krn_print!("Sound Blaster with DSP %u.%02u at %x, only the 16 is supported\n", major as u32, minor as u32, base as u32);
            return;
        }

        let irqs = mixer(base, 0x80);
        let dmas = mixer(base, 0x81);
        let irq = [(1, 5), (2, 7), (3, 10), (0, 9)].iter().find(|&&(bit, _)| irqs & (1 << bit) != 0).map(|&(_, irq)| irq);
        let dma = (5..=7).find(|&d| dmas & (1 << d) != 0);

        let Some(dma) = dma else {
            krn_print!("Sound Blaster 16 at %x has no 16-bit DMA\n", base as u32);
            return;
        };

        let s = SB.get();
        s.base = base;
        s.dma = dma;
        s.irq = irq.unwrap_or(0);

        if let Some(irq) = irq {
            super::intr::krn_intr_set_handler(0x20 + irq, Some(handle_intr));
        }

        krn_print!(
            "Sound Blaster 16 at %x, IRQ %u, DMA %u, DSP %u.%02u\n",
            base as u32,
            s.irq as u32,
            dma as u32,
            major as u32,
            minor as u32
        );
        return;
    }

    krn_print!("No Sound Blaster 16 found\n");
}
