//! The memory controller of the 48GX (Emu48's mops.c, without the other
//! models): mapping 2 KB pages (4096 nibbles) of ROM, RAM and cards, the bus
//! commands CONFIG, UNCNFG, RESET and C=ID, and memory reads and writes.

use crate::io::{DA19, LPE, RBR_LSB, RBR_MSB, RST};
use crate::ports::{PORT1_PRESENT, PORT1_WRITE};
use crate::{Hp48, Module, UNMAPPED};

/// Reading an open data bus gives these nibbles.
const READEVEN: u8 = 0x0D;
const READODD: u8 = 0x0E;

/// Emu48's MMUMAP: which module answers at an address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MapKind {
    Io,
    Rom,
    Ram,
    P1,
    P2,
    Bs,
}

/// Emu48's UpCRC: the 48's hardware CRC over the nibbles read.
pub(crate) fn up_crc(crc: u16, nib: u8) -> u16 {
    (crc >> 4) ^ (((crc ^ u16::from(nib)) & 0xF).wrapping_mul(0x1081))
}

/// Whether page `i` belongs to a module (mapping areas may have holes).
fn in_module(i: usize, m: &Module) -> bool {
    ((i as u8 ^ m.base) & !m.size) == 0
}

impl Hp48 {
    /// MapP0: the RAM.
    fn map_p0(&mut self, a: u8, b: u8) {
        let a = a.max(self.p0.map_base()) as usize; // adjust base to mapping boundary
        let b = b.min(self.p0.end) as usize;
        let m = self.port0_kb * 2048 - 1;
        let mut p = ((a as u32) << 12) & m; // offset to begin of P0 in nibbles
        for i in a..=b {
            if in_module(i, &self.p0) {
                self.rmap[i] = self.port0 + p;
                self.wmap[i] = self.port0 + p;
            }
            p = (p + 0x1000) & m;
        }
    }

    /// MapBS: the bank switcher, no read cycle, open data bus.
    fn map_bs(&mut self, a: u8, b: u8) {
        let a = a.max(self.bs.map_base()) as usize;
        let b = b.min(self.bs.end) as usize;
        for i in a..=b {
            if in_module(i, &self.bs) {
                self.rmap[i] = UNMAPPED;
                self.wmap[i] = UNMAPPED;
            }
        }
    }

    /// MapP1: the card in port 1.
    fn map_p1(&mut self, a: u8, b: u8) {
        // clear mapping area if port1 is configured but not plugged
        let a = a.max(self.p1.map_base()) as usize; // lowest address for use is P1Base
        let b = b.min(self.p1.end) as usize; // highest address for use is P1End

        if self.port1_kb == 0 || (self.cards_status & PORT1_PRESENT) == 0 {
            // port1 not plugged
            for i in a..=b {
                if in_module(i, &self.p1) {
                    self.rmap[i] = UNMAPPED;
                    self.wmap[i] = UNMAPPED;
                }
            }
            return;
        }

        let m = self.port1_kb * 2048 - 1; // real size of module, address mask for mirroring
        let mut p = ((a as u32) << 12) & m; // offset to begin of P1 in nibbles
        let writeable = (self.cards_status & PORT1_WRITE) != 0;
        for i in a..=b {
            if in_module(i, &self.p1) {
                self.rmap[i] = self.port1 + p;
                self.wmap[i] = if writeable { self.port1 + p } else { UNMAPPED };
            }
            p = (p + 0x1000) & m; // next page, mirror page if real size smaller allocated size
        }
    }

    /// MapP2: port 2 of a 48GX; no card is ever plugged in here.
    fn map_p2(&mut self, a: u8, b: u8) {
        let a = a.max(self.p2.map_base()) as usize;
        let b = b.min(self.p2.end) as usize;
        // fill mapping area with not configured
        for i in a..=b {
            if in_module(i, &self.p2) {
                self.rmap[i] = UNMAPPED;
                self.wmap[i] = UNMAPPED;
            }
        }
    }

    /// MapROM.
    fn map_rom(&mut self, a: u8, b: u8) {
        let mut m = crate::ROM_NIBBLES as u32 - 1; // ROM address mask for mirroring
        // when 512KB ROM and DA19=0 (ROM disabled)
        if (m & 0x80000) != 0 && (self.io_ram[0x29] & DA19) == 0 {
            m >>= 1; // mirror ROM at #80000 (AR18=0)
        }
        let mut p = (u32::from(a) * 0x1000) & m; // data offset in nibbles
        for i in a as usize..=b as usize {
            self.rmap[i] = p; // the ROM starts at 0 in `mem`
            self.wmap[i] = UNMAPPED; // no writing
            p = (p + 0x1000) & m;
        }
    }

    /// Map: maps 2 KB pages with priority.
    pub(crate) fn map(&mut self, a: u8, b: u8) {
        // priority order is HDW, RAM, CE2, CE1, NCE3, ROM
        self.map_rom(a, b); // ROM, lowest priority, always mapped
        if self.p2.cfig {
            self.map_p2(a, b); // NCE3, port2
        }
        if self.bs.cfig {
            self.map_bs(a, b); // CE1, bank select (lower priority than CE2)
        }
        if self.p1.cfig {
            self.map_p1(a, b); // CE2, port1 (higher priority than CE1)
        }
        if self.p0.cfig {
            self.map_p0(a, b); // RAM, highest priority (except HDW)
        }
    }

    /// Config: configure modules in fixed order.
    pub(crate) fn config(&mut self) {
        let d = self.npack_r(crate::ops::C, 5); // decode size or address
        let b = (d >> 12) as u8; // number of 2KB pages or page address
        let s = b ^ 0xFF; // size in pages-1, offset to last page

        // config order is HDW, RAM, CE1, CE2, NCE3
        if !self.io_cfig {
            // address of HDW, first module, ROM always configured
            self.io_cfig = true;
            self.io_base = d & 0xFFFC0; // save HDW base on a 64 nib boundary
            self.map(b, b);
            return;
        }
        for k in 0..4 {
            let module = match k {
                0 => &mut self.p0,
                1 => &mut self.bs,
                2 => &mut self.p1,
                _ => &mut self.p2,
            };
            if !module.cfg2 {
                // size
                module.cfg2 = true;
                module.size = s; // offset to last used page
                return;
            }
            if !module.cfig {
                // address
                module.cfig = true;
                module.base = b; // save first page address
                let b = b & !module.size; // adjust base to mapping boundary
                module.end = b.wrapping_add(module.size); // save last page address
                let end = module.end;
                self.map(b, end); // refresh mapping
                return;
            }
        }
    }

    /// Uncnfg.
    pub(crate) fn uncnfg(&mut self) {
        let d = self.npack_r(crate::ops::C, 5); // decode address
        let b = (d >> 12) as u8; // page address

        // unconfig order is HDW, RAM, CE2, CE1, NCE3
        if self.io_cfig && (d & 0xFFFC0) == self.io_base {
            self.io_cfig = false;
            self.map(b, b);
            return;
        }
        for k in 0..4 {
            let module = match k {
                0 => &mut self.p0,
                1 => &mut self.p1,
                2 => &mut self.bs,
                _ => &mut self.p2,
            };
            if module.cfig && (b & !module.size) == module.map_base() {
                module.cfig = false;
                module.cfg2 = false;
                let (from, to) = (module.map_base(), module.end);
                self.map(from, to);
                return;
            }
        }
    }

    /// Reset: the MMU forgets the configuration.
    pub(crate) fn reset_mmu(&mut self) {
        self.io_cfig = false;
        self.io_base = 0x100000;
        self.p0 = Module::default();
        self.bs = Module::default();
        self.p1 = Module::default();
        self.p2 = Module::default();
        self.map(0x00, 0xFF); // refresh mapping
    }

    /// C_Eq_Id.
    pub(crate) fn c_eq_id(&mut self) {
        // config order is HDW, RAM, CE1, CE2, NCE3
        let v = if !self.io_cfig {
            Some(self.io_base ^ 0x00019)
        } else if !self.p0.cfg2 {
            Some((u32::from(self.p0.size) * 0x1000) ^ 0xFF003)
        } else if !self.p0.cfig {
            Some((u32::from(self.p0.base) * 0x1000) ^ 0x000F4)
        } else if !self.bs.cfg2 {
            Some((u32::from(self.bs.size) * 0x1000) ^ 0xFF005)
        } else if !self.bs.cfig {
            Some((u32::from(self.bs.base) * 0x1000) ^ 0x000F6)
        } else if !self.p1.cfg2 {
            Some((u32::from(self.p1.size) * 0x1000) ^ 0xFF007)
        } else if !self.p1.cfig {
            Some((u32::from(self.p1.base) * 0x1000) ^ 0x000F8)
        } else if !self.p2.cfg2 {
            Some((u32::from(self.p2.size) * 0x1000) ^ 0xFF001)
        } else if !self.p2.cfig {
            Some((u32::from(self.p2.base) * 0x1000) ^ 0x000F2)
        } else {
            None
        };
        match v {
            Some(v) => self.nunpack_r(crate::ops::C, v, 5),
            None => self.r[crate::ops::C][..5].fill(0),
        }
    }

    /// MapData: check MMU area.
    pub(crate) fn map_data(&self, d: u32) -> MapKind {
        let u = (d >> 12) as u8;
        let hit = |m: &Module| m.cfig && ((u ^ m.base) & !m.size) == 0;
        if self.io_cfig && (d & 0xFFFC0) == self.io_base {
            MapKind::Io
        } else if hit(&self.p0) {
            MapKind::Ram
        } else if hit(&self.p1) {
            MapKind::P1
        } else if hit(&self.bs) {
            MapKind::Bs
        } else if hit(&self.p2) {
            MapKind::P2
        } else {
            MapKind::Rom
        }
    }

    /// CpuReset: register setting after Cpu Reset.
    pub(crate) fn cpu_reset(&mut self) {
        self.stop_timers(); // stop timer, do here because function change Chipset.t2

        self.pc = 0;
        self.rstkp = 0;
        self.rstk = [0; 8];
        self.hst = 0;
        self.soft_int = false;
        self.shutdn = true;
        self.inte = true; // enable interrupts
        self.intk = true; // INTON
        self.intd = false; // no keyboard interrupts pending
        self.crc = 0;
        self.bank_ff = 0; // state of bank switcher FF
        self.io_ram = [0; 64];
        self.io_ram[LPE] = RST; // set ReSeT bit at hardware reset
        self.reset_mmu(); // reset MMU
        self.t1 = 0; // reset timer values
        self.t2 = 0;
        self.loffset = 0; // right margin
        self.boffset = 0; // left margin
        self.lcounter = 0; // number of main display lines
        self.contrast = 0; // contrast dark
        // CommSetBaud and CheckSerial do nothing here: no port, UART off
        self.map(0x00, 0xFF); // force new memory mapping (RomSwitch)
    }

    /// Npeek: read memory without side effects on the memory (I/O registers
    /// may still change, as in Emu48).
    pub(crate) fn npeek(&mut self, a: &mut [u8], mut d: u32, mut s: usize) {
        let mut pos = 0;
        while s > 0 {
            let c;
            if self.map_data(d) == MapKind::Io {
                let v = (d & 0x3F) as usize;
                if v == LPE {
                    // don't read LPE content with the function ReadIO()
                    c = 1;
                    a[pos] = self.io_ram[v];
                } else if (RBR_LSB..=RBR_MSB).contains(&v) {
                    // don't read RBR content with the function ReadIO()
                    c = s.min(RBR_MSB - v + 1);
                    a[pos..pos + c].copy_from_slice(&self.io_ram[v..v + c]);
                } else {
                    // all others registers
                    c = if v < LPE {
                        s.min(LPE - v)
                    } else if v < RBR_LSB && (v + s) > RBR_LSB {
                        s.min(RBR_LSB - v)
                    } else {
                        s.min(0x40 - v)
                    };
                    self.read_io(&mut a[pos..pos + c], v, c, false);
                }
            } else {
                let u = (d >> 12) as usize;
                let v = (d & 0xFFF) as usize;
                c = s.min(0x1000 - v);
                self.read_page(&mut a[pos..pos + c], u, v);
            }
            pos += c;
            d = (d + c as u32) & 0xFFFFF;
            s -= c;
        }
    }

    /// Read `a.len()` nibbles at offset `v` of page `u`, or the open bus.
    fn read_page(&self, a: &mut [u8], u: usize, v: usize) {
        let page = self.rmap[u];
        if page != UNMAPPED {
            // module mapped
            let start = page as usize + v;
            a.copy_from_slice(&self.mem[start..start + a.len()]);
        } else {
            // open data bus
            for (k, x) in a.iter_mut().enumerate() {
                *x = if (v + k) & 1 != 0 { READODD } else { READEVEN };
            }
        }
    }

    /// Nread: a read cycle of the CPU, updates the CRC.
    pub(crate) fn nread(&mut self, a: &mut [u8], mut d: u32, mut s: usize) {
        let mut pos = 0;
        while s > 0 {
            let c;
            let kind = self.map_data(d);
            if kind == MapKind::Io {
                let v = (d & 0x3F) as usize;
                c = s.min(0x40 - v);
                self.read_io(&mut a[pos..pos + c], v, c, true);

                // reading MSB of timer2 update the CRC register
                if v + c == 0x40 {
                    // timer2 MSB touched
                    self.crc = up_crc(self.crc, a[pos + c - 1]);
                }
            } else {
                let u = (d >> 12) as usize;
                let v = (d & 0xFFF) as usize;
                c = s.min(0x1000 - v);
                // bank switcher access
                if kind == MapKind::Bs {
                    self.bank_ff = (v + c) as u32; // save FF value
                    let (base, end) = (self.p2.base, self.p2.end);
                    self.map(base, end);
                }
                self.read_page(&mut a[pos..pos + c], u, v);
                for k in 0..c {
                    // update CRC
                    self.crc = up_crc(self.crc, a[pos + k]);
                }
            }
            pos += c;
            d = (d + c as u32) & 0xFFFFF;
            s -= c;
        }
    }

    /// Nwrite: a write cycle of the CPU.
    pub(crate) fn nwrite(&mut self, a: &[u8], mut d: u32, mut s: usize) {
        let mut pos = 0;
        while s > 0 {
            let c;
            let kind = self.map_data(d);
            if kind == MapKind::Io {
                let v = (d & 0x3F) as usize;
                c = s.min(0x40 - v);
                self.write_io(&a[pos..pos + c], v, c);
            } else {
                let u = (d >> 12) as usize;
                let v = (d & 0xFFF) as usize;
                c = s.min(0x1000 - v);
                // bank switcher access
                if kind == MapKind::Bs {
                    let mut written = false;
                    // write enabled (no card in port 2: never)
                    if (self.cards_status & crate::ports::PORT2_WRITE) != 0 {
                        self.bank_ff = (v + c - 1) as u32; // save FF value
                        written = true; // bank switched
                    } else {
                        // write disabled, so latch last read cycle
                        if (v & 1) != 0 {
                            // low address odd
                            self.bank_ff = v as u32; // save FF value
                            written = true; // bank switched
                        }
                        if ((v + c) & 1) != 0 {
                            // high address odd
                            self.bank_ff = (v + c - 1) as u32; // save FF value
                            written = true; // bank switched
                        }
                    }
                    if written {
                        let (base, end) = (self.p2.base, self.p2.end);
                        self.map(base, end);
                    }
                }
                let page = self.wmap[u];
                if page != UNMAPPED {
                    let start = page as usize + v;
                    self.mem[start..start + c].copy_from_slice(&a[pos..pos + c]);
                }
            }
            pos += c;
            d = (d + c as u32) & 0xFFFFF;
            s -= c;
        }
    }

    /// Read memory for the display and the program around: no side effects
    /// at all, the I/O registers read as zeros.
    pub(crate) fn peek_quiet(&self, a: &mut [u8], d: u32) {
        for (k, x) in a.iter_mut().enumerate() {
            let d = (d + k as u32) & 0xFFFFF;
            if self.io_cfig && (d & 0xFFFC0) == self.io_base {
                *x = 0;
                continue;
            }
            let page = self.rmap[(d >> 12) as usize];
            *x = if page != UNMAPPED {
                self.mem[(page + (d & 0xFFF)) as usize]
            } else if d & 1 != 0 {
                READODD
            } else {
                READEVEN
            };
        }
    }

    /// IOBit: set or clear bit `b` of I/O register `d`.
    pub(crate) fn io_bit(&mut self, d: usize, b: u8, s: bool) {
        if s {
            self.io_ram[d] |= b;
        } else {
            self.io_ram[d] &= !b;
        }
    }
}
