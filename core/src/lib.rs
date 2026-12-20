//! An HP 48G+ emulator, without `std`.
//!
//! This is a port of the HP 48GX emulation in Emu48 (Copyright (C) 1995
//! Sebastien Carlier, and from 1998 on Christoph Gießelink), version 1.68+,
//! to Rust. The CPU, the memory controller and the I/O registers follow Emu48's
//! code closely; the comments name the Emu48 function each part comes from.
//!
//! What differs from Emu48:
//! - Only the HP 48G/G+/GX hardware.
//! - Time is virtual: the timers count the CPU's cycles (at the 48's own speed,
//!   [`TIME_PER_SECOND`]), the way Emu48's debugger counts them, instead of the
//!   computer's clock. A run is the same every time, and the program that uses
//!   this crate keeps the virtual time in step with the real time.
//! - No serial port and no infrared: the 48 sees a port with nothing connected.
//! - No sound: [`Hp48::beeps`] says when the 48 beeps.
//!
//! The 48 needs its ROM, see [`Hp48::new`].

#![no_std]

extern crate alloc;

mod cpu;
mod display;
mod io;
mod keyboard;
mod memory;
mod ops;
mod timers;

use alloc::boxed::Box;
use alloc::vec;

pub use display::{LCD_HEIGHT, LCD_WIDTH, Lcd};
pub use keyboard::Key;

/// Virtual time units per second: the 48GX CPU's cycles at its real speed, as
/// Emu48 counts them (123 cycles in 1/16384 s).
pub const TIME_PER_SECOND: u64 = 123 * 16384;

/// CPU cycles in 1/16384 s, Emu48's `dwT2Cycles` for the 48GX.
pub(crate) const T2_CYCLES: u32 = 123;

/// Virtual time between two timer 2 ticks (8192 Hz).
pub(crate) const TICK: u64 = 2 * T2_CYCLES as u64;

/// How long a key has to stay down at least, in virtual time: Emu48 holds
/// each key event for 50 ms, and the 48 may miss shorter presses.
pub const KEY_MIN_HOLD: u64 = TIME_PER_SECOND / 20;

/// Size of the 48G/GX ROM in nibbles.
pub const ROM_NIBBLES: usize = 0x100000;

/// No memory at this place of a mapping table (Emu48's NULL).
pub(crate) const UNMAPPED: u32 = u32::MAX;

// HST bits
pub(crate) const XM: u8 = 1;
pub(crate) const SB: u8 = 2;
#[allow(dead_code)]
pub(crate) const SR: u8 = 4;
pub(crate) const MP: u8 = 8;

/// A memory module's configuration (Emu48's `P0Base`, `P0Size`, ...).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Module {
    /// Address of the module's first 2 KB page.
    pub base: u8,
    /// Mapped size in 2 KB pages, minus one.
    pub size: u8,
    /// Address of the module's last 2 KB page.
    pub end: u8,
    /// Address configured.
    pub cfig: bool,
    /// Size configured.
    pub cfg2: bool,
}

impl Module {
    /// Emu48's `P0MAPBASE` and the like: the base on a mapping boundary.
    pub(crate) fn map_base(&self) -> u8 {
        self.base & !self.size
    }
}

/// Problems with a ROM image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomError {
    /// Neither 512 KiB (packed, two nibbles a byte) nor 1 MiB (a nibble a
    /// byte).
    WrongSize(usize),
    /// Not an HP 48G/GX ROM.
    NotA48gRom,
}

/// An emulated HP 48G+.
#[derive(Clone)]
pub struct Hp48 {
    // ---- Emu48's Chipset ----
    pub(crate) pc: u32,
    pub(crate) d0: u32,
    pub(crate) d1: u32,
    pub(crate) rstkp: u32,
    pub(crate) rstk: [u32; 8],
    /// A, B, C, D, R0, R1, R2, R3, R4, a nibble a byte.
    pub(crate) r: [[u8; 16]; 9],
    pub(crate) st: [u8; 4],
    pub(crate) hst: u8,
    pub(crate) p: u8,
    pub(crate) out: u16,
    pub(crate) in_: u16,
    pub(crate) soft_int: bool,
    pub(crate) shutdn: bool,
    pub(crate) mode_dec: bool,
    /// Interrupts enabled (false while an interrupt is in service).
    pub(crate) inte: bool,
    /// 1 ms keyboard scan enabled.
    pub(crate) intk: bool,
    /// Keyboard interrupt pending.
    pub(crate) intd: bool,
    pub(crate) carry: bool,
    pub(crate) crc: u16,
    /// CPU cycles executed. Emu48 keeps 32 bits and uses only the low 32.
    pub(crate) cycles: u64,
    pub(crate) kdn_cycles: u32,
    pub(crate) bank_ff: u32,
    pub(crate) cards_status: u8,
    pub(crate) io_ram: [u8; 64],
    pub(crate) io_base: u32,
    pub(crate) io_cfig: bool,
    /// RAM (port 0).
    pub(crate) p0: Module,
    /// Bank switcher (CE1).
    pub(crate) bs: Module,
    /// Port 1 (CE2).
    pub(crate) p1: Module,
    /// Port 2 (NCE3).
    pub(crate) p2: Module,
    pub(crate) t1: u8,
    pub(crate) t2: u32,
    pub(crate) shutdn_wake: bool,
    pub(crate) keyboard_row: [u8; 9],
    pub(crate) ir15x: u16,
    pub(crate) loffset: i16,
    pub(crate) boffset: u32,
    pub(crate) lcounter: u32,
    pub(crate) contrast: u8,
    pub(crate) start1: u32,
    pub(crate) start2: u32,

    // ---- Emu48's engine ----
    /// Emu48's `bInterrupt`: leave the opcode loop after this opcode.
    pub(crate) interrupt: bool,
    /// The CPU waits in SHUTDN for an event (Emu48's WaitForSingleObject).
    pub(crate) sleeping: bool,

    // ---- memory ----
    /// ROM, then RAM (port 0), then a card in port 1, a nibble a byte.
    pub(crate) mem: Box<[u8]>,
    pub(crate) rmap: [u32; 256],
    pub(crate) wmap: [u32; 256],
    /// Where the RAM starts in `mem`.
    pub(crate) port0: u32,
    /// RAM size in KB.
    pub(crate) port0_kb: u32,
    /// Where the card in port 1 starts in `mem`, if there is one.
    pub(crate) port1: u32,
    /// Size of the card in port 1 in KB, 0 for none.
    pub(crate) port1_kb: u32,

    // ---- timers (timer.c) ----
    pub(crate) timers_started: bool,
    pub(crate) nint2_t1: bool,
    pub(crate) nint2_t2: bool,
    /// Timer 2 ticks until timer 1 counts down (512 a period).
    pub(crate) t1_divider: u32,

    // ---- virtual time ----
    /// Time in [`TIME_PER_SECOND`] units.
    pub(crate) time: u64,
    /// Cycles not yet turned into time, at a speed above 1.
    pub(crate) time_frac: u64,
    /// When the next timer tick is due.
    pub(crate) next_tick: u64,
    /// How many times faster than a real 48 the CPU runs.
    pub(crate) speed: u64,

    // ---- display (display.c) ----
    /// Emu48's `byVblRef`.
    pub(crate) vbl_ref: u8,

    // ---- serial (serial.c), with nothing connected ----
    pub(crate) rx_buffer: [u8; 32],
    pub(crate) rx_read: usize,
    pub(crate) rx_count: usize,

    // ---- for the program around ----
    /// Changes of the beeper line since the last [`Hp48::beeps`].
    pub(crate) beeper_toggles: u32,
}

impl Hp48 {
    /// A 48G+ that was never switched on: the RAM is empty, the 48 starts as
    /// after a memory reset. `rom` is the 48G/GX ROM, packed (512 KiB, as the
    /// usual ROM files) or unpacked (1 MiB, a nibble a byte).
    ///
    /// `card_kb` is the size of a RAM card in port 1 (0 for none, as in a
    /// 48G+; the 48GX takes 32 or 128). The 48G+'s own RAM is 128 KB.
    pub fn new(rom: &[u8], card_kb: u32) -> Result<Self, RomError> {
        const PORT0_KB: u32 = 128;
        // 32 nibbles after each part: an opcode fetch reads 21 nibbles, and
        // a part's last page never continues into the next part (as in
        // Emu48, where each part is a block of its own, see `fetch`).
        const GAP: u32 = 32;
        let port0 = ROM_NIBBLES as u32 + GAP;
        let port1 = port0 + PORT0_KB * 2048 + GAP;
        let size = (port1 + card_kb * 2048 + GAP) as usize;
        let mut mem = vec![0u8; size].into_boxed_slice();
        match rom.len() {
            0x80000 => {
                for (i, byte) in rom.iter().enumerate() {
                    mem[2 * i] = byte & 0xF;
                    mem[2 * i + 1] = byte >> 4;
                }
            }
            ROM_NIBBLES => {
                for (i, nibble) in rom.iter().enumerate() {
                    if *nibble > 0xF {
                        return Err(RomError::NotA48gRom);
                    }
                    mem[i] = *nibble;
                }
            }
            len => return Err(RomError::WrongSize(len)),
        }
        // A 48G/GX ROM says "HP48-" and its revision letter (at #7FFBF in
        // revision R).
        let text = b"HP48-";
        let found = (0..2).any(|align| {
            let bytes = mem[align..ROM_NIBBLES - 1]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|n| n[0] | n[1] << 4);
            let mut matched = 0;
            for byte in bytes {
                matched = if byte == text[matched] {
                    matched + 1
                } else {
                    usize::from(byte == text[0])
                };
                if matched == text.len() {
                    return true;
                }
            }
            false
        });
        if !found {
            return Err(RomError::NotA48gRom);
        }

        let mut hp48 = Hp48 {
            pc: 0,
            d0: 0,
            d1: 0,
            rstkp: 0,
            rstk: [0; 8],
            r: [[0; 16]; 9],
            st: [0; 4],
            hst: 0,
            p: 0,
            out: 0,
            in_: 0,
            soft_int: false,
            shutdn: false,
            mode_dec: false,
            inte: false,
            intk: false,
            intd: false,
            carry: false,
            crc: 0,
            cycles: 0,
            kdn_cycles: 0,
            bank_ff: 0,
            // Emu48's NewDocument: a 48GX has P2W|P2C (port 1 writeable and
            // plugged) with its card.
            cards_status: if card_kb > 0 { 0xA } else { 0 },
            io_ram: [0; 64],
            io_base: 0,
            io_cfig: false,
            p0: Module::default(),
            bs: Module::default(),
            p1: Module::default(),
            p2: Module::default(),
            t1: 0,
            t2: 0,
            shutdn_wake: false,
            keyboard_row: [0; 9],
            ir15x: 0,
            loffset: 0,
            boffset: 0,
            lcounter: 0,
            contrast: 0,
            start1: 0,
            start2: 0,
            interrupt: false,
            sleeping: false,
            mem,
            rmap: [UNMAPPED; 256],
            wmap: [UNMAPPED; 256],
            port0,
            port0_kb: PORT0_KB,
            port1,
            port1_kb: card_kb,
            timers_started: false,
            nint2_t1: false,
            nint2_t2: false,
            t1_divider: 512,
            time: 0,
            time_frac: 0,
            next_tick: TICK,
            speed: 1,
            vbl_ref: 0,
            rx_buffer: [0; 32],
            rx_read: 0,
            rx_count: 0,
            beeper_toggles: 0,
        };
        hp48.io_ram[io::LPE] = io::RST; // set ReSeT bit at power on reset
        hp48.map(0x00, 0xFF);
        hp48.start_running();
        Ok(hp48)
    }

    /// What Emu48's WorkerThread does when it changes to the run state.
    fn start_running(&mut self) {
        // no card in port 2
        self.cards_status &= !(ports::PORT2_PRESENT | ports::PORT2_WRITE);
        // card detection off and timer running
        if (self.io_ram[io::CARDCTL] & io::ECDT) == 0
            && (self.io_ram[io::TIMER2_CTRL] & io::RUN) != 0
        {
            let mut nint2 = self.io_ram[io::SRQ1] == 0 && (self.io_ram[io::SRQ2] & io::LSRQ) == 0;
            let mut nint = (self.io_ram[io::CARDCTL] & io::SMP) == 0;
            nint2 = nint2 && (self.cards_status & (io::P2W | io::P2C)) != io::P2C;
            nint = nint && (self.cards_status & (io::P1W | io::P1C)) != io::P1C;
            self.io_bit(io::SRQ2, io::NINT2, nint2);
            self.io_bit(io::SRQ2, io::NINT, nint);
        }
        self.map(0x00, 0xFF);
        let line = ((self.io_ram[io::LINECOUNT + 1] << 4) | self.io_ram[io::LINECOUNT]) & 0x3F;
        self.start_display(line);
        self.start_timers();
    }

    /// Let the CPU run `factor` times faster than a real 48 (1 to 64). The
    /// timers, and so the 48's clock, keep the real speed.
    pub fn set_speed(&mut self, factor: u32) {
        self.speed = u64::from(factor.clamp(1, 64));
    }

    /// The virtual time, in [`TIME_PER_SECOND`] units since the start.
    pub fn time(&self) -> u64 {
        self.time
    }

    /// Run until the virtual time reaches `time`. Returns early, at the time
    /// it reached, after `max_steps` opcodes, so that a slow host can keep
    /// up.
    pub fn run_until(&mut self, time: u64, max_steps: u32) {
        let mut steps = 0;
        while self.time < time && steps < max_steps {
            self.step();
            steps += 1;
        }
    }

    /// Whether the CPU sleeps (SHUTDN) and waits for a key or a timer.
    pub fn is_sleeping(&self) -> bool {
        self.sleeping
    }

    /// The program counter (for tests and debugging).
    pub fn pc(&self) -> u32 {
        self.pc
    }

    /// The CPU cycles executed so far.
    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    /// How often the beeper line changed since the last call. The 48 beeps
    /// by switching it at the tone's frequency.
    pub fn beeps(&mut self) -> u32 {
        core::mem::take(&mut self.beeper_toggles)
    }

    /// One step of Emu48's WorkerThread loop: one opcode, or the interrupt
    /// and SHUTDN handling after the opcode loop, or one timer tick of
    /// sleep.
    pub fn step(&mut self) {
        if self.sleeping {
            // WaitForSingleObject(hEventShutdn): time passes, the timers and
            // keys may wake the CPU up.
            if !self.shutdn_wake {
                self.time = self.next_tick;
                self.time_frac = 0;
                self.tick();
            }
            if self.shutdn_wake {
                self.sleeping = false;
                self.after_wait();
            }
            return;
        }
        if !self.interrupt {
            let before = self.cycles;
            self.eval_opcode();
            self.pass_cycles(self.cycles - before);
            if !self.interrupt {
                return;
            }
        }
        // out of the opcode loop
        self.interrupt = false;
        if self.shutdn {
            if !self.soft_int {
                self.sleeping = true; // wait for an event
                return;
            }
            self.shutdn_wake = true; // waked by interrupt
        }
        self.after_wait();
    }

    /// The part of Emu48's WorkerThread loop after the SHUTDN wait.
    fn after_wait(&mut self) {
        if self.shutdn && self.shutdn_wake {
            self.shutdn_wake = false;
            self.shutdn = false;
        }
        if self.soft_int {
            self.soft_int = false;
            if self.inte {
                self.inte = false;
                self.rstk_push(self.pc);
                self.pc = 0xF;
            }
        }
    }

    /// Turn CPU cycles into virtual time and run the timers.
    fn pass_cycles(&mut self, cycles: u64) {
        if self.speed == 1 {
            self.time += cycles;
        } else {
            self.time_frac += cycles;
            let whole = self.time_frac / self.speed;
            self.time_frac -= whole * self.speed;
            self.time += whole;
        }
        while self.time >= self.next_tick {
            self.tick();
        }
    }

    /// One 8192 Hz timer tick.
    fn tick(&mut self) {
        self.next_tick += TICK;
        self.timer_tick();
    }

    pub(crate) fn rstk_push(&mut self, d: u32) {
        self.rstk[self.rstkp as usize] = d;
        self.rstkp = (self.rstkp + 1) & 7;
    }

    pub(crate) fn rstk_pop(&mut self) -> u32 {
        self.rstkp = (self.rstkp.wrapping_sub(1)) & 7;
        let r = self.rstk[self.rstkp as usize];
        self.rstk[self.rstkp as usize] = 0;
        r
    }
}

/// Port numbering of the 48GX (Emu48.h): its port 1 is the chip's "port 2".
pub(crate) mod ports {
    use crate::io::{P1C, P1W, P2C, P2W};
    pub(crate) const PORT1_PRESENT: u8 = P2C;
    pub(crate) const PORT1_WRITE: u8 = P2W;
    pub(crate) const PORT2_PRESENT: u8 = P1C;
    pub(crate) const PORT2_WRITE: u8 = P1W;
}

#[cfg(feature = "state")]
mod state;
#[cfg(feature = "state")]
pub use state::{MapEntry, State};
