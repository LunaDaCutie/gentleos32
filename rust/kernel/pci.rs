// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/pci.rs - PCI configuration space, to find devices

use super::cpu::{inl, inw, outl, outw};

const ADDRESS: u16 = 0xcf8;
const DATA: u16 = 0xcfc;

#[derive(Clone, Copy)]
pub struct PciDev {
    pub bus: u8,
    pub dev: u8,
    pub func: u8,
}

impl PciDev {
    fn select(&self, offset: u8) {
        let addr = 0x8000_0000
            | (self.bus as u32) << 16
            | (self.dev as u32) << 11
            | (self.func as u32) << 8
            | (offset & 0xfc) as u32;
        outl(addr, ADDRESS);
    }

    pub fn read32(&self, offset: u8) -> u32 {
        self.select(offset);
        inl(DATA)
    }

    pub fn write32(&self, offset: u8, value: u32) {
        self.select(offset);
        outl(value, DATA);
    }

    pub fn read16(&self, offset: u8) -> u16 {
        self.select(offset);
        inw(DATA + (offset & 2) as u16)
    }

    pub fn write16(&self, offset: u8, value: u16) {
        self.select(offset);
        outw(value, DATA + (offset & 2) as u16);
    }

    pub fn read8(&self, offset: u8) -> u8 {
        (self.read32(offset) >> ((offset & 3) * 8)) as u8
    }

    pub fn write8(&self, offset: u8, value: u8) {
        let shift = (offset & 3) * 8;
        let old = self.read32(offset) & !(0xff << shift);
        self.write32(offset, old | (value as u32) << shift);
    }

    /// Class, subclass and programming interface
    pub fn class(&self) -> (u8, u8, u8) {
        let c = self.read32(0x08);
        ((c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8)
    }

    pub fn bar(&self, n: u8) -> u32 {
        self.read32(0x10 + 4 * n)
    }

    /// Let the device answer I/O and memory accesses and use DMA
    pub fn enable(&self) {
        let cmd = self.read16(0x04);
        self.write16(0x04, cmd | 0x07);
    }
}

/// Call f for each device on the PCI buses
pub fn for_each(mut f: impl FnMut(PciDev)) {
    for bus in 0..=255u16 {
        for dev in 0..32 {
            let d0 = PciDev { bus: bus as u8, dev, func: 0 };

            if d0.read32(0) & 0xffff == 0xffff {
                continue;
            }

            let funcs = if d0.read8(0x0e) & 0x80 != 0 { 8 } else { 1 };

            for func in 0..funcs {
                let d = PciDev { bus: bus as u8, dev, func };

                if d.read32(0) & 0xffff != 0xffff {
                    f(d);
                }
            }
        }
    }
}
