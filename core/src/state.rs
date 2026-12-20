//! The whole state as a plain struct, to compare the port with Emu48 (the
//! host crate's tests) and to set up test cases. Only with the `state`
//! feature.

use crate::{Hp48, Module, UNMAPPED};

/// Everything of an [`Hp48`] but the memory. `repr(C)`, as the same struct
/// in the C reference (host/reference.c).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub cycles: u64,
    pub time: u64,
    pub time_frac: u64,
    pub next_tick: u64,
    pub speed: u64,
    pub pc: u32,
    pub d0: u32,
    pub d1: u32,
    pub rstkp: u32,
    pub rstk: [u32; 8],
    pub kdn_cycles: u32,
    pub bank_ff: u32,
    pub io_base: u32,
    pub t2: u32,
    pub boffset: u32,
    pub lcounter: u32,
    pub start1: u32,
    pub start2: u32,
    pub t1_divider: u32,
    pub rx_read: u32,
    pub rx_count: u32,
    pub beeper_toggles: u32,
    pub out: u16,
    pub in_: u16,
    pub crc: u16,
    pub ir15x: u16,
    pub loffset: i16,
    /// A, B, C, D, R0 to R4.
    pub r: [[u8; 16]; 9],
    pub st: [u8; 4],
    pub hst: u8,
    pub p: u8,
    pub soft_int: u8,
    pub shutdn: u8,
    pub mode_dec: u8,
    pub inte: u8,
    pub intk: u8,
    pub intd: u8,
    pub carry: u8,
    pub cards_status: u8,
    pub io_ram: [u8; 64],
    pub io_cfig: u8,
    /// Base, size, end, address configured, size configured of P0, BS, P1
    /// and P2.
    pub modules: [[u8; 5]; 4],
    pub t1: u8,
    pub shutdn_wake: u8,
    pub keyboard_row: [u8; 9],
    pub contrast: u8,
    pub interrupt: u8,
    pub sleeping: u8,
    pub timers_started: u8,
    pub nint2_t1: u8,
    pub nint2_t2: u8,
    pub vbl_ref: u8,
    pub rx_buffer: [u8; 32],
}

/// Where a 2 KB page of the address space points to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MapEntry {
    Unmapped,
    /// Nibble offset in the ROM.
    Rom(u32),
    /// Nibble offset in the RAM (port 0).
    Ram(u32),
    /// Nibble offset in the card in port 1.
    Card(u32),
}

fn module_bytes(m: &Module) -> [u8; 5] {
    [m.base, m.size, m.end, m.cfig.into(), m.cfg2.into()]
}

fn module_from(b: &[u8; 5]) -> Module {
    Module {
        base: b[0],
        size: b[1],
        end: b[2],
        cfig: b[3] != 0,
        cfg2: b[4] != 0,
    }
}

impl Hp48 {
    /// The state without the memory.
    pub fn state(&self) -> State {
        State {
            cycles: self.cycles,
            time: self.time,
            time_frac: self.time_frac,
            next_tick: self.next_tick,
            speed: self.speed,
            pc: self.pc,
            d0: self.d0,
            d1: self.d1,
            rstkp: self.rstkp,
            rstk: self.rstk,
            kdn_cycles: self.kdn_cycles,
            bank_ff: self.bank_ff,
            io_base: self.io_base,
            t2: self.t2,
            boffset: self.boffset,
            lcounter: self.lcounter,
            start1: self.start1,
            start2: self.start2,
            t1_divider: self.t1_divider,
            rx_read: self.rx_read as u32,
            rx_count: self.rx_count as u32,
            beeper_toggles: self.beeper_toggles,
            out: self.out,
            in_: self.in_,
            crc: self.crc,
            ir15x: self.ir15x,
            loffset: self.loffset,
            r: self.r,
            st: self.st,
            hst: self.hst,
            p: self.p,
            soft_int: self.soft_int.into(),
            shutdn: self.shutdn.into(),
            mode_dec: self.mode_dec.into(),
            inte: self.inte.into(),
            intk: self.intk.into(),
            intd: self.intd.into(),
            carry: self.carry.into(),
            cards_status: self.cards_status,
            io_ram: self.io_ram,
            io_cfig: self.io_cfig.into(),
            modules: [
                module_bytes(&self.p0),
                module_bytes(&self.bs),
                module_bytes(&self.p1),
                module_bytes(&self.p2),
            ],
            t1: self.t1,
            shutdn_wake: self.shutdn_wake.into(),
            keyboard_row: self.keyboard_row,
            contrast: self.contrast,
            interrupt: self.interrupt.into(),
            sleeping: self.sleeping.into(),
            timers_started: self.timers_started.into(),
            nint2_t1: self.nint2_t1.into(),
            nint2_t2: self.nint2_t2.into(),
            vbl_ref: self.vbl_ref,
            rx_buffer: self.rx_buffer,
        }
    }

    /// Set the state, then map the memory again for the modules' state.
    pub fn set_state(&mut self, s: &State) {
        self.cycles = s.cycles;
        self.time = s.time;
        self.time_frac = s.time_frac;
        self.next_tick = s.next_tick;
        self.speed = s.speed;
        self.pc = s.pc;
        self.d0 = s.d0;
        self.d1 = s.d1;
        self.rstkp = s.rstkp;
        self.rstk = s.rstk;
        self.kdn_cycles = s.kdn_cycles;
        self.bank_ff = s.bank_ff;
        self.io_base = s.io_base;
        self.t2 = s.t2;
        self.boffset = s.boffset;
        self.lcounter = s.lcounter;
        self.start1 = s.start1;
        self.start2 = s.start2;
        self.t1_divider = s.t1_divider;
        self.rx_read = s.rx_read as usize;
        self.rx_count = s.rx_count as usize;
        self.beeper_toggles = s.beeper_toggles;
        self.out = s.out;
        self.in_ = s.in_;
        self.crc = s.crc;
        self.ir15x = s.ir15x;
        self.loffset = s.loffset;
        self.r = s.r;
        self.st = s.st;
        self.hst = s.hst;
        self.p = s.p;
        self.soft_int = s.soft_int != 0;
        self.shutdn = s.shutdn != 0;
        self.mode_dec = s.mode_dec != 0;
        self.inte = s.inte != 0;
        self.intk = s.intk != 0;
        self.intd = s.intd != 0;
        self.carry = s.carry != 0;
        self.cards_status = s.cards_status;
        self.io_ram = s.io_ram;
        self.io_cfig = s.io_cfig != 0;
        self.p0 = module_from(&s.modules[0]);
        self.bs = module_from(&s.modules[1]);
        self.p1 = module_from(&s.modules[2]);
        self.p2 = module_from(&s.modules[3]);
        self.t1 = s.t1;
        self.shutdn_wake = s.shutdn_wake != 0;
        self.keyboard_row = s.keyboard_row;
        self.contrast = s.contrast;
        self.interrupt = s.interrupt != 0;
        self.sleeping = s.sleeping != 0;
        self.timers_started = s.timers_started != 0;
        self.nint2_t1 = s.nint2_t1 != 0;
        self.nint2_t2 = s.nint2_t2 != 0;
        self.vbl_ref = s.vbl_ref;
        self.rx_buffer = s.rx_buffer;
        self.map(0x00, 0xFF);
    }

    /// The RAM (port 0), a nibble a byte.
    pub fn ram(&self) -> &[u8] {
        let start = self.port0 as usize;
        &self.mem[start..start + self.port0_kb as usize * 2048]
    }

    /// The RAM (port 0), to change it.
    pub fn ram_mut(&mut self) -> &mut [u8] {
        let start = self.port0 as usize;
        &mut self.mem[start..start + self.port0_kb as usize * 2048]
    }

    /// The card in port 1, a nibble a byte (empty without a card).
    pub fn card(&self) -> &[u8] {
        let start = self.port1 as usize;
        &self.mem[start..start + self.port1_kb as usize * 2048]
    }

    /// The card in port 1, to change it.
    pub fn card_mut(&mut self) -> &mut [u8] {
        let start = self.port1 as usize;
        &mut self.mem[start..start + self.port1_kb as usize * 2048]
    }

    /// Where the 256 pages of the address space point to, for reading
    /// (`write` false) or for writing.
    pub fn map_entries(&self, write: bool) -> [MapEntry; 256] {
        let map = if write { &self.wmap } else { &self.rmap };
        map.map(|offset| {
            if offset == UNMAPPED {
                MapEntry::Unmapped
            } else if offset < self.port0 {
                MapEntry::Rom(offset)
            } else if offset < self.port1 {
                MapEntry::Ram(offset - self.port0)
            } else {
                MapEntry::Card(offset - self.port1)
            }
        })
    }
}
