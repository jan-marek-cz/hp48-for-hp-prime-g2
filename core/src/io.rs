//! The I/O registers (Emu48's io.h, ReadIO and WriteIO in mops.c), the
//! serial port with nothing connected (serial.c), and the display's line
//! counter (display.c), on virtual time.

#![allow(dead_code)]

use crate::ops::{npack, nunpack};
use crate::{Hp48, MP};

// I/O addresses without mapping offset
pub(crate) const BITOFFSET: usize = 0x00; // Display bit offset and DON
pub(crate) const CRC: usize = 0x04; // Crc (16 bit, LSB first)
pub(crate) const LPD: usize = 0x08; // Low Power Detection
pub(crate) const LPE: usize = 0x09; // Low Power detection Enable
pub(crate) const ANNCTRL: usize = 0x0B; // Annunciator Control (2 nibble)
pub(crate) const BAUD: usize = 0x0D; // Baudrate (Bit 2-0)
pub(crate) const CARDCTL: usize = 0x0E; // card control
pub(crate) const CARDSTAT: usize = 0x0F; // card status
pub(crate) const IOC: usize = 0x10; // IO CONTROL
pub(crate) const RCS: usize = 0x11; // RCS
pub(crate) const TCS: usize = 0x12; // TCS
pub(crate) const CRER: usize = 0x13; // CRER
pub(crate) const RBR_LSB: usize = 0x14; // RBR low nibble
pub(crate) const RBR_MSB: usize = 0x15; // RBR high nibble
pub(crate) const TBR_LSB: usize = 0x16; // TBR low nibble
pub(crate) const TBR_MSB: usize = 0x17; // TBR high nibble
pub(crate) const SRQ1: usize = 0x18; // SRQ1
pub(crate) const SRQ2: usize = 0x19; // SRQ2
pub(crate) const IR_CTRL: usize = 0x1A; // IR CONTROL
pub(crate) const LCR: usize = 0x1C; // Led Control Register
pub(crate) const LBR: usize = 0x1D; // Led Buffer Register
pub(crate) const DISP1CTL: usize = 0x20; // Display Start Address
pub(crate) const LINENIBS: usize = 0x25; // Display Line Offset
pub(crate) const LINECOUNT: usize = 0x28; // Display Line Counter
pub(crate) const TIMER1_CTRL: usize = 0x2E; // Timer1 Control
pub(crate) const TIMER2_CTRL: usize = 0x2F; // Timer2 Control
pub(crate) const DISP2CTL: usize = 0x30; // Display Secondary Start Address
pub(crate) const TIMER1: usize = 0x37; // Timer1 (4 bit)
pub(crate) const TIMER2: usize = 0x38; // Timer2 (32 bit, LSB first)

// 0x00 Display bit offset and DON [DON OFF2 OFF1 OFF0]
pub(crate) const DON: u8 = 0x08; // Display On
pub(crate) const OFF2: u8 = 0x04;
pub(crate) const OFF1: u8 = 0x02;
pub(crate) const OFF0: u8 = 0x01;

// 0x08 Low Power Detection [LB2 LB1 LB0 VLBI]
pub(crate) const LB2: u8 = 0x08;
pub(crate) const LB1: u8 = 0x04;
pub(crate) const LB0: u8 = 0x02;
pub(crate) const VLBI: u8 = 0x01;

// 0x09 Low Power detection Enable [ELBI EVLBI GRAM RST]
pub(crate) const ELBI: u8 = 0x08;
pub(crate) const EVLBI: u8 = 0x04;
pub(crate) const GRAM: u8 = 0x02;
pub(crate) const RST: u8 = 0x01;

// 0x0b Annunciator Control [AON XTRA LA6 LA5] [LA4 LA3 LA2 LA1]
pub(crate) const AON: u8 = 0x80;

// 0x0d SERIAL Baud Rate [UCK BD2 BD1 BD0]
pub(crate) const UCK: u8 = 0x08;

// 0x0e Card Control [ECDT RCDT SMP SWINT]
pub(crate) const ECDT: u8 = 0x08;
pub(crate) const RCDT: u8 = 0x04;
pub(crate) const SMP: u8 = 0x02;
pub(crate) const SWINT: u8 = 0x01;

// 0x0f Card Status [P2W P1W P2C P1C]
pub(crate) const P2W: u8 = 0x08;
pub(crate) const P1W: u8 = 0x04;
pub(crate) const P2C: u8 = 0x02;
pub(crate) const P1C: u8 = 0x01;

// 0x10 Serial I/O Control [SON ETBE ERBF ERBZ]
pub(crate) const SON: u8 = 0x08;
pub(crate) const ETBE: u8 = 0x04;
pub(crate) const ERBF: u8 = 0x02;
pub(crate) const ERBZ: u8 = 0x01;

// 0x11 Serial Receive Control/Status [RX RER RBZ RBF]
pub(crate) const RX: u8 = 0x08;
pub(crate) const RER: u8 = 0x04;
pub(crate) const RBZ: u8 = 0x02;
pub(crate) const RBF: u8 = 0x01;

// 0x12 Serial Transmit Control/Status [BRK LPB TBZ TBF]
pub(crate) const BRK: u8 = 0x08;
pub(crate) const LPB: u8 = 0x04;
pub(crate) const TBZ: u8 = 0x02;
pub(crate) const TBF: u8 = 0x01;

// 0x18 Service Request Register 1 [ISRQ TSRQ USRQ VSRQ]
pub(crate) const ISRQ: u8 = 0x08;
pub(crate) const TSRQ: u8 = 0x04;
pub(crate) const USRQ: u8 = 0x02;
pub(crate) const VSRQ: u8 = 0x01;

// 0x19 Service Request Register 2 [KDN NINT2 NINT LSRQ]
pub(crate) const KDN: u8 = 0x08;
pub(crate) const NINT2: u8 = 0x04;
pub(crate) const NINT: u8 = 0x02;
pub(crate) const LSRQ: u8 = 0x01;

// 0x1a IR Control Register [IRI EIRU EIRI IRE]
pub(crate) const EIRU: u8 = 0x04;

// 0x1c Led Control Register [LED ELBE LBZ LBF]
pub(crate) const LED: u8 = 0x08;
pub(crate) const ELBE: u8 = 0x04;
pub(crate) const LBZ: u8 = 0x02;
pub(crate) const LBF: u8 = 0x01;

// 0x1d Led Buffer Register [0 0 0 LBO] (bits 1-3 read zero)
pub(crate) const LBO: u8 = 0x01;

// 0x29 Display Line Counter MSB [DA19 M32 LC5 LC4]
pub(crate) const DA19: u8 = 0x08;
pub(crate) const M32: u8 = 0x04;

// 0x2e Timer1 Control [SRQ WKE INT XTRA], 0x2f Timer2 Control [SRQ WKE INT RUN]
pub(crate) const SRQ: u8 = 0x08;
pub(crate) const WKE: u8 = 0x04;
pub(crate) const INTR: u8 = 0x02;
pub(crate) const RUN: u8 = 0x01;

/// Baud rates times 16 (UckBit).
const BAUDRATES: [u64; 8] = [19200, 30720, 38400, 61440, 76800, 122880, 153600, 245760];

impl Hp48 {
    /// UckBit: the UART clock, from the virtual time.
    fn uck_bit(&self, baud_index: u8) -> u8 {
        if (self.io_ram[IOC] & SON) == 0 {
            // UART off: UCK bit always set
            return UCK;
        }
        let ticks = self.time * BAUDRATES[baud_index as usize] / crate::TIME_PER_SECOND;
        ((ticks & 1) as u8) << 3
    }

    /// F4096Hz: a 6 bit 4096 Hz down counter, from the virtual time.
    fn f4096hz(&self) -> u8 {
        let up = ((u128::from(self.time) << 12) / u128::from(crate::TIME_PER_SECOND)) as u8;
        up.wrapping_neg() & 0x3F
    }

    /// GetLineCounterBW.
    fn get_line_counter(&self) -> u8 {
        (0x40u8
            .wrapping_add(self.f4096hz())
            .wrapping_sub(self.vbl_ref))
            & 0x3F
    }

    /// StartDisplayBW.
    pub(crate) fn start_display(&mut self, initial: u8) {
        // get positive VBL difference between now and stop time
        self.vbl_ref = (0x40u8.wrapping_add(self.f4096hz()).wrapping_sub(initial)) & 0x3F;
    }

    /// StopDisplayBW: update VBL at display off time.
    fn stop_display(&mut self) {
        let mut a = [0u8; 2];
        self.read_io(&mut a, LINECOUNT, 2, true);
    }

    /// ReadIO.
    pub(crate) fn read_io(&mut self, a: &mut [u8], mut d: usize, mut s: usize, update: bool) {
        let mut c: u8 = 0xFF; // LINECOUNT not initialized
        let mut rbr_acc = false; // flag to receive data
        let mut pos = 0;
        loop {
            let x = match d {
                0x00 => (self.io_ram[d] & DON) | self.boffset as u8,
                0x01 => self.contrast & 0xF,
                0x02 => self.contrast >> 4,
                // 0x03 falls through to 0x04 in Emu48
                0x03 | 0x04 => (self.crc & 0xF) as u8,
                0x05 => ((self.crc >> 4) & 0xF) as u8,
                0x06 => ((self.crc >> 8) & 0xF) as u8,
                0x07 => ((self.crc >> 12) & 0xF) as u8,
                0x08 => {
                    // LPD: the battery is fine
                    let lbi = false;
                    let vlbi = false;
                    self.io_bit(LPD, LB0, lbi);
                    self.io_bit(LPD, VLBI, vlbi);
                    self.io_bit(SRQ1, VSRQ, vlbi);
                    self.io_ram[d]
                }
                0x09 => {
                    // LPE
                    let x = self.io_ram[d];
                    if update {
                        self.io_ram[d] &= !RST; // clear RST bit after reading
                    }
                    x
                }
                0x0A => 0,
                0x0D => {
                    // BAUD
                    let x = self.io_ram[d] & 0x7;
                    x | self.uck_bit(x) // add UCK bit to BAUD rate register
                }
                0x0E => {
                    // SMP is !NINT and SWINT is always 0
                    self.io_ram[d] &= ECDT | RCDT; // clear SMP and SWINT bit
                    if (self.io_ram[SRQ2] & NINT) == 0 {
                        self.io_ram[d] |= SMP; // SMP is !NINT
                    }
                    self.io_ram[d]
                }
                0x0F => {
                    if (self.io_ram[CARDCTL] & ECDT) == 0 {
                        0 // card detection disabled: no cards
                    } else {
                        self.cards_status
                    }
                }
                0x11 => self.io_ram[d] | RX, // RCS
                0x13 => 0,                   // CRER
                0x14 | 0x15 => {
                    // RBR LSB, MSB
                    let x = self.io_ram[d];
                    if update {
                        if d == 0x15 {
                            // reading RBR MSB
                            self.io_ram[RCS] &= !RBF; // clear Receive Buffer Full flag
                        }
                        self.update_usrq();
                        rbr_acc = true; // search for new RBR value
                    } else {
                        self.update_usrq();
                    }
                    x
                }
                0x18 | 0x19 => {
                    if d == 0x19 {
                        // SREQ? MSB
                        self.update_kdn_bit();
                        let mut nint2 = self.io_ram[SRQ1] == 0 && (self.io_ram[SRQ2] & LSRQ) == 0;
                        let mut nint = (self.io_ram[SRQ2] & NINT) != 0;
                        // card detection off and timer running
                        if (self.io_ram[CARDCTL] & ECDT) == 0
                            && (self.io_ram[TIMER2_CTRL] & RUN) != 0
                        {
                            // state of CDT2
                            nint2 = nint2 && (self.cards_status & (P2W | P2C)) != P2C;
                            // state of CDT1
                            nint = nint && (self.cards_status & (P1W | P1C)) != P1C;
                        }
                        self.io_bit(SRQ2, NINT2, nint2);
                        self.io_bit(SRQ2, NINT, nint);
                    }
                    self.io_ram[d]
                }
                0x1B => 0,
                0x1C => self.io_ram[d] & (LED | ELBE), // free REDEYE buffer
                0x1D => self.io_ram[d] & LBO,
                0x20..=0x27 => 3,
                0x28 | 0x29 => {
                    // LINECOUNT LSB, MSB + DA19 M32
                    if (self.io_ram[0x00] & DON) != 0 && c == 0xFF {
                        // display on, no actual line information
                        c = self.get_line_counter(); // get LCD update line
                        // save line information in IO registers
                        self.io_ram[0x28] = c & 0xF;
                        self.io_ram[0x29] = (self.io_ram[0x29] & (DA19 | M32)) | (c >> 4);
                    }
                    let x = self.io_ram[d];
                    if d == 0x29 {
                        // address 0x29 is mirrored to 0x2A-0x2D
                        self.io_ram[0x2A..=0x2D].fill(x);
                    }
                    x
                }
                0x2E => {
                    self.read_t1(); // dummy read for update timer1 control register
                    self.io_ram[d]
                }
                0x2F => {
                    self.read_t2(); // dummy read for update timer2 control register
                    self.io_ram[d]
                }
                0x30..=0x34 => 3,
                0x35 | 0x36 => 0,
                0x37 => self.read_t1(),
                0x38..=0x3F => {
                    let t2 = self.read_t2() >> (4 * (d - 0x38));
                    nunpack(&mut a[pos..], t2, s);
                    return;
                }
                _ => self.io_ram[d],
            };
            a[pos] = x;
            d += 1;
            pos += 1;
            s -= 1;
            if s == 0 {
                break;
            }
        }
        if rbr_acc {
            self.comm_receive(); // look for new character
        }
    }

    /// WriteIO.
    pub(crate) fn write_io(&mut self, a: &[u8], mut d: usize, mut s: usize) {
        let mut tbr_acc = false; // flag to transmit data
        let mut disp_addr = false; // flag addr 0x120-0x124 changed
        let mut line_offs = false; // flag addr 0x125-0x127 changed
        let mut menu_addr = false; // flag addr 0x130-0x134 changed
        let mut pos = 0;

        loop {
            let mut c = a[pos];
            match d {
                0x00 => {
                    if ((c ^ self.io_ram[d]) & DON) != 0 {
                        // DON bit changed
                        if (c & DON) != 0 {
                            // set display on
                            self.io_ram[d] |= DON; // for StartDisplay();
                            self.start_display(self.lcounter as u8); // start display update
                        } else {
                            // display is off
                            self.io_ram[d] &= !DON;
                            self.stop_display(); // stop display update
                        }
                    }
                    // OFF bits changed
                    if ((c ^ self.io_ram[d]) & (OFF2 | OFF1 | OFF0)) != 0 {
                        self.boffset = u32::from(c & (OFF2 | OFF1 | OFF0));
                    }
                    self.io_ram[d] = c;
                }
                0x01 => {
                    if c != self.io_ram[d] {
                        self.io_ram[d] = c;
                        self.contrast = (self.contrast & 0x10) | c;
                    }
                }
                0x02 => {
                    if c != self.io_ram[d] {
                        self.io_ram[d] = c;
                        self.contrast = (self.contrast & 0x0F) | ((c & 1) << 4);
                    }
                }
                0x03 => self.io_ram[d] = c,
                0x04 => self.crc = (self.crc & 0xFFF0) | u16::from(c),
                0x05 => self.crc = (self.crc & 0xFF0F) | (u16::from(c) << 4),
                0x06 => self.crc = (self.crc & 0xF0FF) | (u16::from(c) << 8),
                0x07 => self.crc = (self.crc & 0x0FFF) | (u16::from(c) << 12),
                0x08 => {} // read-only
                0x09 => {
                    self.io_ram[d] = c;
                    if (c & RST) != 0 {
                        self.cpu_reset(); // emulate NRES signal
                        self.interrupt = true; // SHUTDN
                    }
                }
                0x0A => {}                         // read-only
                0x0B | 0x0C => self.io_ram[d] = c, // annunciators
                0x0D => {
                    self.io_ram[d] = (self.io_ram[d] & 8) | (c & 7); // bit 3 is read-only
                }
                0x0E => {
                    if (c & SWINT) != 0 {
                        // SWINT bit set
                        c &= ECDT | RCDT | SMP; // clear SWINT bit
                        self.soft_int = true;
                        self.interrupt = true;
                    }
                    if (c & SMP) == 0 {
                        // SMP bit cleared
                        let mut nint = true; // ack NINT interrupt -> NINT high
                        // card detect disabled and CDT1 low -> retrigger
                        if (c & ECDT) == 0 && (self.io_ram[TIMER2_CTRL] & RUN) != 0 {
                            nint = (self.cards_status & (P1W | P1C)) != P1C;
                        }
                        self.io_bit(SRQ2, NINT, nint);
                    }
                    // falling edge of Enable Card Detect bit and timer running
                    if ((c ^ self.io_ram[d]) & ECDT) != 0
                        && (c & ECDT) == 0
                        && (self.io_ram[TIMER2_CTRL] & RUN) != 0
                    {
                        let mut nint = (self.io_ram[SRQ2] & NINT) != 0;
                        // card in slot1 isn't Read Only
                        if (self.cards_status & (P1W | P1C)) != P1C {
                            // use random state of NINT line
                            nint = nint && (self.read_t2() & 0x1) != 0;
                        }
                        self.io_bit(SRQ2, NINT, nint);

                        self.hst |= MP; // set Module Pulled

                        // Port1 and Port2 plugged and writeable or NINT2/NINT interrupt
                        if self.cards_status != (P2W | P1W | P2C | P1C)
                            || (self.io_ram[SRQ2] & NINT2) == 0
                            || (self.io_ram[SRQ2] & NINT) == 0
                        {
                            self.soft_int = true; // set interrupt
                            self.interrupt = true;
                        }
                    }
                    self.io_ram[d] = c;
                }
                0x0F => {} // read-only
                0x10 => {
                    // IOC
                    self.io_ram[d] = c;
                    self.check_serial(); // handle UART on/off
                    if (c & SON) == 0 {
                        // SON bit cleared
                        self.io_ram[IOC] = 0;
                        self.io_ram[RCS] = 0;
                        self.io_ram[TCS] = 0;
                        self.io_ram[RBR_LSB] = 0;
                        self.io_ram[RBR_MSB] = 0;
                        self.io_ram[TBR_LSB] = 0;
                        self.io_ram[TBR_MSB] = 0;
                    }
                    if self.update_usrq() {
                        self.raise_interrupt(); // update USRQ bit
                    }
                }
                0x11 => {
                    // RCS
                    if (self.io_ram[IOC] & SON) != 0 {
                        self.io_ram[d] = (self.io_ram[d] & 8) | (c & 7);
                    }
                }
                0x12 => {
                    // TCS
                    if (self.io_ram[IOC] & SON) != 0 {
                        self.io_ram[d] = c;
                        self.comm_tx_brk(); // update BRK condition
                    }
                }
                0x13 => self.io_bit(RCS, RER, false), // CRER
                0x14 | 0x15 => {}                     // RBR, read-only
                0x16 | 0x17 => {
                    // TBR
                    if (self.io_ram[IOC] & SON) != 0 {
                        self.io_ram[d] = c;
                        tbr_acc = true; // new TBR value
                    }
                }
                0x18 | 0x19 => {} // read-only
                0x1A => {
                    // IRC
                    if ((c ^ self.io_ram[d]) & EIRU) != 0 {
                        // EIRU bit changed: Emu48 opens the port again
                        // (CommOpen), which empties the receive buffer
                        self.rx_count = 0;
                    }
                    self.io_ram[d] = (self.io_ram[d] & 8) | (c & 7);
                }
                0x1B => {}
                0x1C => {
                    // LCR
                    if ((c ^ self.io_ram[d]) & ELBE) != 0 {
                        // Led Service ReQuest on Led Buffer Empty enabled
                        let lsrq = (c & (ELBE | LBF)) == ELBE;
                        self.io_bit(SRQ2, LSRQ, lsrq); // update LSRQ bit
                        if lsrq {
                            // interrupt on Led Buffer Empty enabled
                            self.soft_int = true;
                            self.interrupt = true;
                        }
                    }
                    self.io_ram[d] = c;
                }
                0x1D => self.io_ram[d] = c & LBO, // LBR: no infrared printer
                0x1E | 0x1F => self.io_ram[d] = c,
                0x20..=0x24 => {
                    self.io_ram[d] = c;
                    disp_addr = true;
                }
                0x25..=0x27 => {
                    self.io_ram[d] = c;
                    line_offs = true;
                }
                0x28 => {
                    // LSB of LINECOUNT changed
                    if u32::from(c) != (self.lcounter & 0xF) {
                        self.lcounter = (self.lcounter & !0xF) | u32::from(c);
                    }
                }
                0x29 => {
                    // MSB of LINECOUNT changed
                    let b = u32::from(c & 0x3) << 4; // upper two bits
                    if b != (self.lcounter & 0x30) {
                        self.lcounter = (self.lcounter & !0x30) | b;
                    }
                    if ((c ^ self.io_ram[d]) & DA19) != 0 {
                        // DA19 changed
                        self.io_ram[d] ^= DA19; // save new DA19
                        self.map(0x00, 0xFF); // new ROM mapping
                    }
                }
                0x2A..=0x2D => {}
                0x2E => {
                    self.io_ram[d] = c; // don't clear XTRA bit
                    self.read_t1(); // dummy read for checking control bits
                }
                0x2F => {
                    self.io_ram[d] = c;
                    self.read_t2(); // dummy read for checking control bits
                    if (c & 1) != 0 {
                        self.start_timers();
                    } else {
                        self.stop_timers();
                    }
                }
                0x30..=0x34 => {
                    self.io_ram[d] = c;
                    menu_addr = true;
                }
                0x35 | 0x36 => {}
                0x37 => self.set_t1(c), // TIMER1
                _ => {
                    // TIMER2
                    self.io_ram[d] = c; // write data
                    let t2 = self.read_t2();
                    nunpack(&mut self.io_ram[TIMER2..], t2, 8);
                    self.io_ram[d..d + s].copy_from_slice(&a[pos..pos + s]);
                    let v = npack(&self.io_ram[TIMER2..], 8);
                    self.set_t2(v);
                    break;
                }
            }
            pos += 1;
            d += 1;
            s -= 1;
            if s == 0 {
                break;
            }
        }

        if disp_addr {
            // 0x120-0x124 changed
            self.start1 = npack(&self.io_ram[DISP1CTL..], 5) & 0xFFFFE;
        }
        if line_offs {
            // addr 0x125-0x127 changed
            let mut lo = npack(&self.io_ram[LINENIBS..], 3) as i16;
            if lo & 0x800 != 0 {
                lo -= 0x1000;
            }
            self.loffset = lo;
        }
        if menu_addr {
            // addr 0x130-0x134 changed
            self.start2 = npack(&self.io_ram[DISP2CTL..], 5) & 0xFFFFE;
        }
        if tbr_acc {
            // addr 0x116-0x117 changed
            self.io_bit(TCS, TBF, true); // set transmit buffer full bit
            self.comm_transmit(); // transmit char
        }
    }

    // ---- serial.c with no port open ----

    /// UpdateUSRQ: USRQ handling.
    pub(crate) fn update_usrq(&mut self) -> bool {
        let ioc = self.io_ram[IOC];
        let erbz = (ioc & (SON | ERBZ)) == (SON | ERBZ) && (self.io_ram[RCS] & RBZ) != 0;
        let erbf = (ioc & (SON | ERBF)) == (SON | ERBF) && (self.io_ram[RCS] & RBF) != 0;
        let etbe = (ioc & (SON | ETBE)) == (SON | ETBE) && (self.io_ram[TCS] & TBF) == 0;
        let usrq = erbz || erbf || etbe;
        self.io_bit(SRQ1, USRQ, usrq); // update USRQ bit
        usrq
    }

    /// CheckSerial: with the UART on, Emu48 tries to open the port
    /// (CommOpen). There is none, but CommOpen empties the receive buffer.
    fn check_serial(&mut self) {
        if (self.io_ram[IOC] & SON) != 0 {
            self.rx_count = 0; // no bytes received
        }
    }

    /// CommTxBRK.
    fn comm_tx_brk(&mut self) {
        if (self.io_ram[TCS] & BRK) != 0 && (self.io_ram[TCS] & LPB) != 0 {
            // BRK condition, loopback bit set
            self.rx_count = 0;
            self.rx_read = 0; // clear receive buffer
            self.rx_buffer[0] = 0; // save character in receive buffer
            self.rx_count = 1;
            self.comm_receive(); // receive available byte
            self.io_bit(RCS, RER, true); // receiver error (no stop bit)
        }
    }

    /// CommTransmit: the byte goes nowhere, or back with loopback.
    fn comm_transmit(&mut self) {
        if (self.io_ram[TCS] & TBZ) == 0 && (self.io_ram[TCS] & TBF) != 0 {
            // transmitter not busy, transmit buffer full
            let tbr = (self.io_ram[TBR_MSB] << 4) | self.io_ram[TBR_LSB];
            self.io_bit(TCS, TBF, false); // clear transmit buffer full bit
            self.io_bit(TCS, TBZ, true); // set transmitter busy bit

            if (self.io_ram[TCS] & LPB) != 0 {
                // is loopback bit set
                if self.rx_count == 0 {
                    self.rx_read = 0; // no character received, reset read pointer
                }
                let at = self.rx_read + self.rx_count;
                if at < self.rx_buffer.len() {
                    self.rx_buffer[at] = tbr; // save character in receive buffer
                    self.rx_count += 1;
                }
                self.comm_receive(); // receive available byte
            }
            self.io_bit(TCS, TBZ, false); // no port: clear transmitter busy bit
        }
        if self.update_usrq() {
            self.raise_interrupt(); // update USRQ bit
        }
    }

    /// CommReceive.
    fn comm_receive(&mut self) {
        if (self.io_ram[IOC] & SON) == 0 {
            // UART off
            self.rx_count = 0; // no bytes received
            return;
        }
        if (self.io_ram[RCS] & RBF) != 0 || self.rx_count == 0 {
            // receive buffer full or empty
            return;
        }
        let byte = self.rx_buffer[self.rx_read];
        self.io_ram[RBR_MSB] = byte >> 4;
        self.io_ram[RBR_LSB] = byte & 0x0F;
        self.rx_read += 1;
        self.rx_count -= 1;
        self.io_ram[RCS] |= RBF; // receive buffer full
        if self.update_usrq() {
            self.raise_interrupt();
        }
    }
}
