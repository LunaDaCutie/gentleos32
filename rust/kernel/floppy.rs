// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/floppy.rs - 1.44 MB floppy drive A:
//
// Talks to the floppy controller (an 82077AA, or what copies it) with ISA
// DMA on channel 2, a track at most at a time, and IRQ 6 to know when a
// command is done. The motor is turned off 2 seconds after the last use.

use super::cpu::{inb, outb};
use super::intr::IsrStack;
use super::timer::krn_timer_get_msecs;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const DOR: u16 = 0x3f2;
const MSR: u16 = 0x3f4;
const FIFO: u16 = 0x3f5;
const CCR: u16 = 0x3f7;

// Digital output register: controller on, DMA and IRQ on, and motor A
const DOR_RESET: u8 = 0x00;
const DOR_ON: u8 = 0x0c;
const DOR_MOTOR: u8 = 0x1c;

const CMD_SPECIFY: u8 = 0x03;
const CMD_WRITE: u8 = 0x45; // MFM
const CMD_READ: u8 = 0x46; // MFM
const CMD_RECALIBRATE: u8 = 0x07;
const CMD_SENSE: u8 = 0x08;
const CMD_SEEK: u8 = 0x0f;

const SECTOR: usize = 512;
const SPT: u32 = 18;
const HEADS: u32 = 2;
pub const SECTORS: u32 = 2880;

const MOTOR_OFF_TICKS: u32 = 200; // 2 s
const MOTOR_BUSY: u32 = u32::MAX;

static PRESENT: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
static IRQ: AtomicBool = AtomicBool::new(false);
static MOTOR_TICKS: AtomicU32 = AtomicU32::new(0);

/// A track for DMA, which can't cross a 64 KB boundary, so it's aligned
#[repr(C, align(16384))]
struct DmaBuffer([u8; SPT as usize * SECTOR]);

static mut DMA_BUFFER: DmaBuffer = DmaBuffer([0; SPT as usize * SECTOR]);

fn buffer() -> &'static mut [u8] {
    unsafe { &mut (*core::ptr::addr_of_mut!(DMA_BUFFER)).0 }
}

extern "C" fn handle_intr(_: *mut IsrStack) {
    IRQ.store(true, Ordering::SeqCst);
    outb(0x20, 0x20);
}

fn sleep(msecs: u32) {
    let start = krn_timer_get_msecs();
    while krn_timer_get_msecs().wrapping_sub(start) < msecs {}
}

fn wait_irq() -> bool {
    let start = krn_timer_get_msecs();

    while !IRQ.load(Ordering::SeqCst) {
        if krn_timer_get_msecs().wrapping_sub(start) > 3000 {
            return false;
        }
    }

    true
}

/// Wait until the controller wants a byte (to_cpu false) or has one
fn wait_msr(to_cpu: bool) -> bool {
    let want = if to_cpu { 0xc0 } else { 0x80 };
    let start = krn_timer_get_msecs();

    while inb(MSR) & 0xc0 != want {
        if krn_timer_get_msecs().wrapping_sub(start) > 500 {
            return false;
        }
    }

    true
}

fn send(bytes: &[u8]) -> bool {
    bytes.iter().all(|&b| {
        let ok = wait_msr(false);
        if ok {
            outb(b, FIFO);
        }
        ok
    })
}

fn recv() -> Option<u8> {
    wait_msr(true).then(|| inb(FIFO))
}

/// After a seek, a recalibrate or a reset: the status and the cylinder
fn sense() -> Option<(u8, u8)> {
    send(&[CMD_SENSE]).then_some(())?;
    Some((recv()?, recv()?))
}

fn reset() -> bool {
    IRQ.store(false, Ordering::SeqCst);
    outb(DOR_RESET, DOR);
    sleep(10);
    outb(if MOTOR_TICKS.load(Ordering::SeqCst) > 0 { DOR_MOTOR } else { DOR_ON }, DOR);

    if !wait_irq() {
        return false;
    }

    // One sense for each of the 4 drives
    for _ in 0..4 {
        sense();
    }

    // 500 kbit/s for 1.44 MB disks, then step and head times, with DMA
    outb(0x00, CCR);
    send(&[CMD_SPECIFY, 0xdf, 0x02])
}

fn motor_on() {
    if MOTOR_TICKS.swap(MOTOR_BUSY, Ordering::SeqCst) == 0 {
        outb(DOR_MOTOR, DOR);
        sleep(300);
    }
}

fn motor_idle() {
    MOTOR_TICKS.store(MOTOR_OFF_TICKS, Ordering::SeqCst);
}

/// Called by the timer, to turn the motor off when it's not used
pub fn krn_floppy_on_tick() {
    let t = MOTOR_TICKS.load(Ordering::SeqCst);

    if t != 0 && t != MOTOR_BUSY {
        MOTOR_TICKS.store(t - 1, Ordering::SeqCst);

        if t == 1 {
            outb(DOR_ON, DOR);
        }
    }
}

fn recalibrate() -> bool {
    for _ in 0..2 {
        IRQ.store(false, Ordering::SeqCst);

        if send(&[CMD_RECALIBRATE, 0]) && wait_irq() {
            if let Some((st0, cyl)) = sense() {
                if st0 & 0x20 != 0 && cyl == 0 {
                    return true;
                }
            }
        }
    }

    false
}

fn seek(cyl: u8, head: u8) -> bool {
    IRQ.store(false, Ordering::SeqCst);

    if !send(&[CMD_SEEK, head << 2, cyl]) || !wait_irq() {
        return false;
    }

    matches!(sense(), Some((st0, c)) if st0 & 0x20 != 0 && c == cyl)
}

/// Point DMA channel 2 to the buffer, for len bytes
fn dma_setup(len: usize, write: bool) {
    let addr = buffer().as_ptr() as u32;
    let count = (len - 1) as u16;

    outb(0x06, 0x0a); // Mask channel 2
    outb(0xff, 0x0c); // Reset the flip-flop
    outb(addr as u8, 0x04);
    outb((addr >> 8) as u8, 0x04);
    outb((addr >> 16) as u8, 0x81);
    outb(0xff, 0x0c);
    outb(count as u8, 0x05);
    outb((count >> 8) as u8, 0x05);
    outb(if write { 0x4a } else { 0x46 }, 0x0b); // Single, memory to disk or back
    outb(0x02, 0x0a); // Unmask
}

/// Read or write sectors of one track, through the DMA buffer
fn transfer(lba: u32, count: usize, write: bool) -> Result<(), &'static str> {
    let cyl = (lba / (SPT * HEADS)) as u8;
    let head = ((lba / SPT) % HEADS) as u8;
    let sector = (lba % SPT + 1) as u8;

    if !seek(cyl, head) {
        return Err("seek");
    }

    dma_setup(count * SECTOR, write);
    IRQ.store(false, Ordering::SeqCst);

    let cmd = if write { CMD_WRITE } else { CMD_READ };
    let last = sector + count as u8 - 1;

    if !send(&[cmd, head << 2, cyl, head, sector, 2, last, 0x1b, 0xff]) || !wait_irq() {
        return Err("timeout");
    }

    let mut result = [0u8; 7];

    for r in result.iter_mut() {
        *r = recv().ok_or("result")?;
    }

    if result[1] & 0x02 != 0 {
        return Err("write protected");
    }

    if result[0] & 0xc0 != 0 {
        return Err("error");
    }

    Ok(())
}

fn ready() -> bool {
    if !PRESENT.load(Ordering::SeqCst) {
        return false;
    }

    if !READY.load(Ordering::SeqCst) {
        motor_on();
        let ok = reset() && recalibrate();
        motor_idle();
        READY.store(ok, Ordering::SeqCst);
    }

    READY.load(Ordering::SeqCst)
}

/// Read or write count sectors from lba, a track at a time, with retries
fn rw(lba: u32, count: usize, buf: *mut u8, write: bool) -> bool {
    if !ready() || lba as u64 + count as u64 > SECTORS as u64 {
        return false;
    }

    motor_on();

    let mut done = 0;
    let mut ok = true;

    while done < count {
        let at = lba + done as u32;
        let n = (count - done).min((SPT - at % SPT) as usize);
        let part = unsafe { core::slice::from_raw_parts_mut(buf.add(done * SECTOR), n * SECTOR) };

        if write {
            buffer()[..n * SECTOR].copy_from_slice(part);
        }

        let mut result = Err("");

        for _ in 0..3 {
            result = transfer(at, n, write);

            if result.is_ok() || result == Err("write protected") {
                break;
            }

            reset();
            recalibrate();
        }

        if let Err(why) = result {
            let why = crate::text!(20, "{}", why);
            crate::krn_print!("Floppy: %s at sector %u\n", why.ptr(), at);
            ok = false;
            break;
        }

        if !write {
            part.copy_from_slice(&buffer()[..n * SECTOR]);
        }

        done += n;
    }

    motor_idle();
    ok
}

pub fn read(lba: u32, count: usize, buf: &mut [u8]) -> bool {
    buf.len() >= count * SECTOR && rw(lba, count, buf.as_mut_ptr(), false)
}

pub fn write(lba: u32, count: usize, buf: &[u8]) -> bool {
    // rw copies from buf into the DMA buffer only, so it's not changed
    buf.len() >= count * SECTOR && rw(lba, count, buf.as_ptr() as *mut u8, true)
}

pub fn present() -> bool {
    PRESENT.load(Ordering::SeqCst)
}

/// Find a 1.44 MB drive A: in the CMOS settings of the BIOS
pub fn krn_floppy_init() {
    crate::krn_print!("Initializing floppy drive... ");

    outb(0x10, 0x70);
    let kind = inb(0x71) >> 4;
    let addr = buffer().as_ptr() as u32;

    // DMA only reaches the first 16 MB
    if kind != 4 || addr + (SPT * SECTOR as u32) > 0x100_0000 {
        crate::krn_print!("none\n");
        return;
    }

    super::intr::krn_intr_set_handler(0x26, Some(handle_intr));
    PRESENT.store(true, Ordering::SeqCst);
    crate::krn_print!("1.44 MB A:\n");
}
