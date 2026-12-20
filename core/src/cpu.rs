//! The Saturn CPU: Emu48's fetch.c (the opcode tables) and opcodes.c (the
//! opcodes), as nested matches. Each arm names the Emu48 function.

use crate::io::{
    CARDCTL, DA19, DON, ECDT, INTR, LINECOUNT, LSRQ, NINT, P1C, P1W, P2C, P2W, RCDT, SRQ1, SRQ2,
    TIMER1_CTRL, TIMER2_CTRL, WKE,
};
use crate::memory::MapKind;
use crate::ops::{A, B, C, D, R0};
use crate::{Hp48, T2_CYCLES, UNMAPPED, XM};

/// The longest opcode: LAHEX with 16 digits.
const OPCODE_NIBBLES: usize = 21;

/// Register pairs of the opcodes 0-3 (A,B B,C C,A D,C) ...
const PAIRS: [(usize, usize); 4] = [(A, B), (B, C), (C, A), (D, C)];
/// ... and 8-B (B,A C,B A,C C,D) of a group of 16.
const PAIRS_SWAPPED: [(usize, usize); 4] = [(B, A), (C, B), (A, C), (C, D)];

impl Hp48 {
    /// The opcode stream at `d` (Emu48's FASTPTR).
    fn fetch(&mut self, d: u32) -> [u8; OPCODE_NIBBLES] {
        let mut out = [0u8; OPCODE_NIBBLES];
        let d = d & 0xFFFFF; // handle address overflows
        let u = (d >> 12) as usize; // page
        let v = d & 0xFFF; // offset
        let page = self.rmap[u];
        if !(self.io_cfig && (d & 0xFFFC0) == self.io_base)
            && page != UNMAPPED
            && (v < 0x1000 - OPCODE_NIBBLES as u32
                || page.wrapping_add(0x1000) == self.rmap[(u + 1) & 0xFF])
        {
            let start = (page + v) as usize;
            out.copy_from_slice(&self.mem[start..start + OPCODE_NIBBLES]);
        } else {
            self.npeek(&mut out, d, OPCODE_NIBBLES);
        }
        out
    }

    /// Execute one opcode (Emu48's EvalOpcode(FASTPTR(Chipset.pc))).
    pub(crate) fn eval_opcode(&mut self) {
        let i = self.fetch(self.pc);
        match i[0] {
            0x0 => self.op_0(&i),
            0x1 => self.op_1(&i),
            0x2 => {
                // o2n: P= n
                self.cycles += 2;
                self.pc += 2;
                self.p = i[1];
            }
            0x3 => {
                // o3X: LCHEX
                let n = i[1] as usize + 1;
                self.cycles += 3 + u64::from(i[1]);
                self.pc += 2;
                self.load_constant(C, &i[2..2 + n]);
                self.pc += n as u32;
            }
            0x4 => {
                // o4d2: GOC
                if !self.carry {
                    self.cycles += 3;
                    self.pc += 3;
                } else {
                    self.short_jump(i[1], i[2]);
                }
            }
            0x5 => {
                // o5d2: GONC
                if self.carry {
                    self.cycles += 3;
                    self.pc += 3;
                } else {
                    self.short_jump(i[1], i[2]);
                }
            }
            0x6 => {
                // o6d3: GOTO
                let d = Self::pack(&i[1..], 3);
                if d & 0x800 != 0 {
                    self.pc = self.pc.wrapping_sub(0xFFF - d);
                } else {
                    self.pc = self.pc.wrapping_add(d + 1);
                }
                self.cycles += 11;
                self.pc &= 0xFFFFF;
            }
            0x7 => {
                // o7d3: GOSUB
                let d = Self::pack(&i[1..], 3);
                self.rstk_push(self.pc.wrapping_add(4));
                if d & 0x800 != 0 {
                    self.pc = self.pc.wrapping_sub(0xFFCu32.wrapping_sub(d));
                } else {
                    self.pc = self.pc.wrapping_add(d + 4);
                }
                self.cycles += 12;
                self.pc &= 0xFFFFF;
            }
            0x8 => self.op_8(&i),
            0x9 => self.op_9(&i),
            0xA => self.op_a(&i),
            0xB => self.op_b(&i),
            0xC => {
                // oC0-oCF: r=r+s, r=r+r, s=s+r, r=r-1 (A field)
                self.cycles += 7;
                self.pc += 2;
                let n = i[1] as usize;
                match n {
                    0..=3 => self.n_add(PAIRS[n].0, PAIRS[n].1, 0, 5),
                    4..=7 => self.n_add(n - 4, n - 4, 0, 5),
                    8..=11 => self.n_add(PAIRS_SWAPPED[n - 8].0, PAIRS_SWAPPED[n - 8].1, 0, 5),
                    _ => self.n_dec(n - 12, 5, 0),
                }
            }
            0xD => {
                // oD0-oDF: r=0, r=s, s=r, rsEX (A field)
                self.cycles += 7;
                self.pc += 2;
                let n = i[1] as usize;
                match n {
                    0..=3 => self.n_zero(n, 0, 5),
                    4..=7 => self.n_copy(PAIRS[n - 4].0, PAIRS[n - 4].1, 0, 5),
                    8..=11 => self.n_copy(PAIRS_SWAPPED[n - 8].0, PAIRS_SWAPPED[n - 8].1, 0, 5),
                    _ => self.n_xchg(PAIRS[n - 12].0, PAIRS[n - 12].1, 0, 5),
                }
            }
            0xE => {
                // oE0-oEF: r=r-s, r=r+1, s=s-r, r=s-r (A field)
                self.cycles += 7;
                self.pc += 2;
                let n = i[1] as usize;
                match n {
                    0..=3 => self.n_sub(PAIRS[n].0, PAIRS[n].1, 0, 5),
                    4..=7 => self.n_inc(n - 4, 5, 0),
                    8..=11 => self.n_sub(PAIRS_SWAPPED[n - 8].0, PAIRS_SWAPPED[n - 8].1, 0, 5),
                    _ => self.n_rsub(PAIRS[n - 12].0, PAIRS[n - 12].1, 0, 5),
                }
            }
            _ => {
                // oF0-oFF: rSL, rSR, r=-r, r=-r-1 (A field)
                let n = i[1] as usize;
                match n {
                    0..=3 => {
                        self.cycles += 8;
                        self.pc += 2;
                        self.n_sl(n, 0, 5);
                    }
                    4..=7 => {
                        self.cycles += 8;
                        self.pc += 2;
                        self.n_sr(n - 4, 0, 5);
                    }
                    8..=11 => {
                        self.cycles += 7;
                        self.pc += 2;
                        self.n_neg(n - 8, 0, 5);
                    }
                    _ => {
                        self.cycles += 7;
                        self.pc += 2;
                        self.n_not(n - 12, 0, 5);
                    }
                }
            }
        }
    }

    fn pack(a: &[u8], s: usize) -> u32 {
        crate::ops::npack(a, s)
    }

    /// The jump of GOC and GONC, taken (o4d2, o5d2).
    fn short_jump(&mut self, lo: u8, hi: u8) {
        let jmp = lo.wrapping_add(hi << 4) as i8;
        if jmp != 0 {
            self.pc = self.pc.wrapping_add((i32::from(jmp) + 1) as u32);
        } else {
            self.pc = self.rstk_pop();
        }
        self.cycles += 10;
        self.pc &= 0xFFFFF;
    }

    /// GOYES after a test of a 3 nibble opcode (Emu48's GOYES3 macro). PC
    /// already points behind the test.
    fn goyes3(&mut self, i: &[u8]) {
        if self.carry {
            self.goyes(i[3], i[4]);
        } else {
            self.pc += 2;
        }
    }

    /// GOYES after a test of a 5 nibble opcode (GOYES5).
    fn goyes5(&mut self, i: &[u8]) {
        if self.carry {
            self.goyes(i[5], i[6]);
        } else {
            self.pc += 2;
        }
    }

    /// o_goyes3, o_goyes5.
    fn goyes(&mut self, lo: u8, hi: u8) {
        let jmp = lo.wrapping_add(hi << 4) as i8;
        self.cycles += 7;
        if jmp != 0 {
            self.pc = self.pc.wrapping_add(i32::from(jmp) as u32) & 0xFFFFF;
        } else {
            self.pc = self.rstk_pop();
        }
    }

    /// The digits of LCHEX and LAHEX go into the register from nibble P on,
    /// around its end.
    fn load_constant(&mut self, reg: usize, digits: &[u8]) {
        let p = self.p as usize;
        for (k, &x) in digits.iter().enumerate() {
            self.r[reg][(p + k) & 0xF] = x;
        }
    }

    /// Emu48's INTERRUPT macro.
    pub(crate) fn raise_interrupt(&mut self) {
        self.soft_int = true;
        self.interrupt = true;
    }

    /// Invalid opcodes: the length is guessed, just skip.
    fn invalid(&mut self, nibbles: u32) {
        self.pc += nibbles;
    }

    fn op_0(&mut self, i: &[u8]) {
        match i[1] {
            0x0 => {
                // o00: RTNSXM
                self.cycles += 9;
                self.pc = self.rstk_pop();
                self.hst |= XM;
            }
            0x1 => {
                // o01: RTN
                self.cycles += 9;
                self.pc = self.rstk_pop();
            }
            0x2 => {
                // o02: RTNSC
                self.cycles += 9;
                self.pc = self.rstk_pop();
                self.carry = true;
            }
            0x3 => {
                // o03: RTNCC
                self.cycles += 9;
                self.pc = self.rstk_pop();
                self.carry = false;
            }
            0x4 => {
                // o04: SETHEX
                self.cycles += 3;
                self.pc += 2;
                self.mode_dec = false;
            }
            0x5 => {
                // o05: SETDEC
                self.cycles += 3;
                self.pc += 2;
                self.mode_dec = true;
            }
            0x6 => {
                // o06: RSTK=C
                self.cycles += 8;
                self.pc += 2;
                let v = self.npack_r(C, 5);
                self.rstk_push(v);
            }
            0x7 => {
                // o07: C=RSTK
                self.cycles += 8;
                self.pc += 2;
                let v = self.rstk_pop();
                self.nunpack_r(C, v, 5);
            }
            0x8 => {
                // o08: CLRST
                self.cycles += 5;
                self.pc += 2;
                self.st[..3].fill(0);
            }
            0x9 => {
                // o09: C=ST
                self.cycles += 5;
                self.pc += 2;
                self.r[C][..3].copy_from_slice(&self.st[..3]);
            }
            0xA => {
                // o0A: ST=C
                self.cycles += 5;
                self.pc += 2;
                self.st[..3].copy_from_slice(&self.r[C][..3]);
            }
            0xB => {
                // o0B: CSTEX
                self.cycles += 5;
                self.pc += 2;
                for k in 0..3 {
                    core::mem::swap(&mut self.r[C][k], &mut self.st[k]);
                }
            }
            0xC => {
                // o0C: P=P+1
                self.cycles += 3;
                self.pc += 2;
                if self.p < 15 {
                    self.p += 1;
                    self.carry = false;
                } else {
                    self.p = 0;
                    self.carry = true;
                }
            }
            0xD => {
                // o0D: P=P-1
                self.cycles += 3;
                self.pc += 2;
                if self.p != 0 {
                    self.p -= 1;
                    self.carry = false;
                } else {
                    self.p = 0xF;
                    self.carry = true;
                }
            }
            0xE => {
                // o0Ef0-o0EfF: r=r&s f, r=r!s f
                let f = i[2];
                let (st, len) = (self.fs(f), self.fl(f));
                self.cycles += 4 + len as u64;
                self.pc += 4;
                let n = i[3] as usize;
                let (a, b) = if n & 4 == 0 {
                    PAIRS[n & 3]
                } else {
                    PAIRS_SWAPPED[n & 3]
                };
                if n < 8 {
                    self.n_and(a, b, st, len);
                } else {
                    self.n_or(a, b, st, len);
                }
            }
            _ => self.rti(),
        }
    }

    /// o0F: RTI
    fn rti(&mut self) {
        self.cycles += 9;
        self.pc = self.rstk_pop();
        self.inte = true; // enable interrupt

        if (self.intd && self.intk) || self.ir15x != 0 {
            // keyboard interrupt pending
            self.intd = false; // no keyboard interrupt pending any more
            self.raise_interrupt(); // restart interrupt handler
        }

        // low interrupt lines
        let mut nint2 = self.io_ram[SRQ1] == 0 && (self.io_ram[SRQ2] & LSRQ) == 0;
        let mut nint = (self.io_ram[SRQ2] & NINT) != 0;
        // card detection off and timer running
        if (self.io_ram[CARDCTL] & ECDT) == 0 && (self.io_ram[TIMER2_CTRL] & crate::io::RUN) != 0 {
            // state of CDT2
            nint2 = nint2 && (self.cards_status & (P2W | P2C)) != P2C;
            // state of CDT1
            nint = nint && (self.cards_status & (P1W | P1C)) != P1C;
        }
        if !nint2 || !nint {
            // NINT2 or NINT interrupt line low
            self.raise_interrupt(); // restart interrupt handler
        }

        // restart interrupt handler when timer interrupt
        if self.io_ram[TIMER1_CTRL] & INTR != 0 {
            self.read_t1(); // check for int
        }
        if self.io_ram[TIMER2_CTRL] & INTR != 0 {
            self.read_t2(); // check for int
        }
    }

    fn op_1(&mut self, i: &[u8]) {
        match i[1] {
            0x0..=0x2 => {
                // o100-o12C: Rn=A W, Rn=C W, A=Rn W, C=Rn W, ARnEX W, CRnEX W
                self.cycles += 19;
                self.pc += 3;
                let n = (i[2] & 7) as usize;
                let rn = R0 + if n > 4 { n - 4 } else { n };
                let reg = if i[2] < 8 { A } else { C };
                match i[1] {
                    0 => self.n_copy(rn, reg, 0, 16),
                    1 => self.n_copy(reg, rn, 0, 16),
                    _ => self.n_xchg(reg, rn, 0, 16),
                }
            }
            0x3 => self.op_13(i[2]),
            0x4 => {
                // o140-o14F: DAT0=A A ... C=DAT1 B
                let reg = if i[2] & 4 == 0 { A } else { C };
                let addr = if i[2] & 1 == 0 { self.d0 } else { self.d1 };
                let len = if i[2] & 8 == 0 { 5 } else { 2 };
                let read = i[2] & 2 != 0;
                self.cycles += match (len, read) {
                    (5, false) => 17,
                    (5, true) => 18,
                    (_, false) => 14,
                    (_, true) => 15,
                };
                self.pc += 3;
                if read {
                    self.read_to_reg(reg, 0, addr, len);
                } else {
                    self.write_from_reg(reg, 0, addr, len);
                }
            }
            0x5 => {
                // o150a-o157a: DATn=r a / r=DATn a; o158x-o15Fx: x nibbles
                let reg = if i[2] & 4 == 0 { A } else { C };
                let addr = if i[2] & 1 == 0 { self.d0 } else { self.d1 };
                let read = i[2] & 2 != 0;
                let (st, len) = if i[2] < 8 {
                    (self.fs(i[3]), self.fl(i[3]))
                } else {
                    (0, i[3] as usize + 1)
                };
                self.cycles += if read { 17 } else { 16 } + len as u64;
                self.pc += 4;
                // A field length 0 (field codes 8-14) is undefined in Emu48.
                if len > 0 {
                    if read {
                        self.read_to_reg(reg, st, addr, len);
                    } else {
                        self.write_from_reg(reg, st, addr, len);
                    }
                }
            }
            0x6 | 0x7 => {
                // o16x: D0=D0+ (n+1), o17x: D1=D1+ (n+1)
                self.cycles += 7;
                self.pc += 3;
                let d = if i[1] == 6 {
                    &mut self.d0
                } else {
                    &mut self.d1
                };
                *d = d.wrapping_add(u32::from(i[2]) + 1);
                let carry = *d > 0xFFFFF;
                *d &= 0xFFFFF;
                self.carry = carry;
            }
            0x8 | 0xC => {
                // o18x: D0=D0- (n+1), o1Cx: D1=D1- (n+1)
                self.cycles += 7;
                self.pc += 3;
                let d = if i[1] == 8 {
                    &mut self.d0
                } else {
                    &mut self.d1
                };
                *d = d.wrapping_sub(u32::from(i[2]) + 1);
                let carry = *d > 0xFFFFF;
                *d &= 0xFFFFF;
                self.carry = carry;
            }
            0x9 | 0xD => {
                // o19d2: D0=(2) #dd, o1Dd2: D1=(2) #dd
                self.cycles += 4;
                self.pc += 4;
                let v = Self::pack(&i[2..], 2);
                let d = if i[1] == 9 {
                    &mut self.d0
                } else {
                    &mut self.d1
                };
                *d = (*d & !0xFF) | v;
            }
            0xA | 0xE => {
                // o1Ad4: D0=(4) #dddd, o1Ed4: D1=(4) #dddd
                self.cycles += 6;
                self.pc += 6;
                let v = Self::pack(&i[2..], 4);
                let d = if i[1] == 0xA {
                    &mut self.d0
                } else {
                    &mut self.d1
                };
                *d = (*d & !0xFFFF) | v;
            }
            _ => {
                // o1Bd5: D0=(5) #ddddd, o1Fd5: D1=(5) #ddddd
                self.cycles += 7;
                self.pc += 7;
                let v = Self::pack(&i[2..], 5);
                if i[1] == 0xB {
                    self.d0 = v;
                } else {
                    self.d1 = v;
                }
            }
        }
    }

    /// o130-o13F: D0=A ... CD1XS
    fn op_13(&mut self, n: u8) {
        let reg = if n & 4 == 0 { A } else { C };
        let d1 = n & 1 != 0;
        let exchange = n & 2 != 0;
        let short = n & 8 != 0; // 4 nibbles
        let old = if d1 { self.d1 } else { self.d0 };
        let new = if short {
            (old & !0xFFFF) | self.npack_r(reg, 4)
        } else {
            self.npack_r(reg, 5)
        };
        if d1 {
            self.d1 = new;
        } else {
            self.d0 = new;
        }
        if exchange {
            self.nunpack_r(reg, old, if short { 4 } else { 5 });
        }
        self.cycles += if short { 7 } else { 8 };
        self.pc += 3;
    }

    /// Nread into nibbles `st..st+len` of a register.
    fn read_to_reg(&mut self, reg: usize, st: usize, addr: u32, len: usize) {
        let mut buf = [0u8; 16];
        self.nread(&mut buf[..len], addr, len);
        self.r[reg][st..st + len].copy_from_slice(&buf[..len]);
    }

    /// Nwrite from nibbles `st..st+len` of a register.
    fn write_from_reg(&mut self, reg: usize, st: usize, addr: u32, len: usize) {
        let mut buf = [0u8; 16];
        buf[..len].copy_from_slice(&self.r[reg][st..st + len]);
        self.nwrite(&buf[..len], addr, len);
    }

    fn op_8(&mut self, i: &[u8]) {
        match i[1] {
            0x0 => self.op_80(i),
            0x1 => self.op_81(i),
            0x2 => {
                // o82n: HST=0 m
                self.cycles += 3;
                self.pc += 3;
                self.hst &= !i[2];
            }
            0x3 => {
                // o83n: ?HST=0 m
                self.cycles += 6;
                self.pc += 3;
                self.carry = (self.hst & i[2]) == 0;
                self.goyes3(i);
            }
            0x4 | 0x5 => {
                // o84n: ST=0 n, o85n: ST=1 n
                self.cycles += 4;
                self.pc += 3;
                let mask = 1u8 << (i[2] & 3);
                let x = &mut self.st[(i[2] >> 2) as usize];
                if i[1] == 5 {
                    *x |= mask;
                } else {
                    *x &= !mask;
                }
            }
            0x6 | 0x7 => {
                // o86n: ?ST=0 n, o87n: ?ST=1 n
                self.cycles += 7;
                self.pc += 3;
                let set = self.st[(i[2] >> 2) as usize] & (1u8 << (i[2] & 3)) != 0;
                self.carry = if i[1] == 7 { set } else { !set };
                self.goyes3(i);
            }
            0x8 | 0x9 => {
                // o88n: ?P# n, o89n: ?P= n
                self.cycles += 6;
                self.pc += 3;
                self.carry = if i[1] == 9 {
                    self.p == i[2]
                } else {
                    self.p != i[2]
                };
                self.goyes3(i);
            }
            0xA => {
                // o8A0-o8AF: ?r=s A, ?r#s A, ?r=0 A, ?r#0 A
                self.cycles += 11;
                self.pc += 3;
                let n = i[2] as usize;
                match n {
                    0..=3 => self.t_e(PAIRS[n].0, PAIRS[n].1, 0, 5),
                    4..=7 => self.t_ne(PAIRS[n - 4].0, PAIRS[n - 4].1, 0, 5),
                    8..=11 => self.t_z(n - 8, 0, 5),
                    _ => self.t_nz(n - 12, 0, 5),
                }
                self.goyes3(i);
            }
            0xB => {
                // o8B0-o8BF: ?r>s A, ?r<s A, ?r>=s A, ?r<=s A
                self.cycles += 11;
                self.pc += 3;
                let n = i[2] as usize;
                let (a, b) = PAIRS[n & 3];
                match n >> 2 {
                    0 => self.t_a(a, b, 0, 5),
                    1 => self.t_b(a, b, 0, 5),
                    2 => self.t_ae(a, b, 0, 5),
                    _ => self.t_be(a, b, 0, 5),
                }
                self.goyes3(i);
            }
            0xC => {
                // o8Cd4: GOLONG #dddd
                let d = Self::pack(&i[2..], 4);
                if d & 0x8000 != 0 {
                    self.pc = self.pc.wrapping_sub(0xFFFEu32.wrapping_sub(d));
                } else {
                    self.pc = self.pc.wrapping_add(d + 2);
                }
                self.cycles += 14;
                self.pc &= 0xFFFFF;
            }
            0xD => {
                // o8Dd5: GOVLNG #ddddd
                self.cycles += 14;
                self.pc = Self::pack(&i[2..], 5);
            }
            0xE => {
                // o8Ed4: GOSUBL #dddd
                let d = Self::pack(&i[2..], 4);
                self.rstk_push(self.pc.wrapping_add(6));
                if d & 0x8000 != 0 {
                    self.pc = self.pc.wrapping_sub(0xFFFAu32.wrapping_sub(d));
                } else {
                    self.pc = self.pc.wrapping_add(d + 6);
                }
                self.cycles += 14;
                self.pc &= 0xFFFFF;
            }
            _ => {
                // o8Fd5: GOSBVL #ddddd
                self.cycles += 15;
                self.rstk_push(self.pc.wrapping_add(7));
                self.pc = Self::pack(&i[2..], 5);
            }
        }
    }

    fn op_80(&mut self, i: &[u8]) {
        match i[2] {
            0x0 => {
                // o800: OUT=CS
                self.cycles += 4;
                self.pc += 3;
                self.out = (self.out & 0xFF0) | u16::from(self.r[C][0]);
                self.scan_keyboard(false, false); // 1ms keyboard poll
            }
            0x1 => {
                // o801: OUT=C
                self.cycles += 6;
                self.pc += 3;
                let out = self.npack_r(C, 3) as u16;
                if ((out ^ self.out) & 0x800) != 0 {
                    // beeper bit OR[11] changed
                    self.beeper_toggles = self.beeper_toggles.saturating_add(1);
                }
                self.out = out;
                self.scan_keyboard(false, false); // 1ms keyboard poll
            }
            0x2 | 0x3 => {
                // o802: A=IN, o803: C=IN
                self.cycles += 7;
                // emulate Clarke/Yorke bug
                if (self.pc & 1) == 0 || self.map_data(self.pc) == MapKind::Io {
                    self.pc += 3;
                }
                self.scan_keyboard(true, false); // update Chipset.in register (direct)
                self.io_bit(0x19, 8, self.in_ != 0); // update KDN bit in the SRQ register
                let reg = if i[2] == 2 { A } else { C };
                let v = u32::from(self.in_);
                self.nunpack_r(reg, v, 4);
            }
            0x4 => {
                // o804: UNCNFG
                self.cycles += 12;
                self.pc += 3;
                self.uncnfg();
            }
            0x5 => {
                // o805: CONFIG
                self.cycles += 11;
                self.pc += 3;
                self.config();
            }
            0x6 => {
                // o806: C=ID
                self.cycles += 11;
                self.pc += 3;
                self.c_eq_id();
            }
            0x7 => self.shutdn_opcode(),
            0x8 => self.op_808(i),
            0x9 => {
                // o809: C+P+1 - HEX MODE
                self.cycles += 8;
                self.pc += 3;
                self.r[C][0] = self.r[C][0].wrapping_add(self.p);
                self.n_incx(C, 5);
            }
            0xA => {
                // o80A: RESET
                self.cycles += 6;
                self.pc += 3;
                self.reset_mmu();
            }
            0xB => {
                // o80B: BUSCC, emulated as NOP
                self.cycles += 6;
                self.pc += 3;
            }
            0xC => {
                // o80Cn: C=P n
                self.cycles += 6;
                self.pc += 4;
                self.r[C][i[3] as usize] = self.p;
            }
            0xD => {
                // o80Dn: P=C n
                self.cycles += 6;
                self.pc += 4;
                self.p = self.r[C][i[3] as usize];
            }
            0xE => {
                // o80E: SREQ?
                self.cycles += 7;
                self.pc += 3;
                self.r[C][0] = 0; // no device
            }
            _ => {
                // o80Fn: CPEX n
                core::mem::swap(&mut self.p, &mut self.r[C][i[3] as usize]);
                self.cycles += 6;
                self.pc += 4;
            }
        }
    }

    /// o807: SHUTDN
    fn shutdn_opcode(&mut self) {
        let mut shutdn = true; // shut down

        // only shut down when no timer wake up
        if self.io_ram[TIMER1_CTRL] & WKE != 0 {
            // WKE bit of timer1 is set
            if self.read_t1() & 0x08 != 0 {
                // and MSB of timer1 is set
                self.io_ram[TIMER1_CTRL] &= !WKE; // clear WKE
                shutdn = false; // don't shut down
            }
        }
        if self.io_ram[TIMER2_CTRL] & WKE != 0 {
            // WKE bit of timer2 is set
            if self.read_t2() & 0x8000_0000 != 0 {
                // and MSB of timer2 is set
                self.io_ram[TIMER2_CTRL] &= !WKE; // clear WKE
                shutdn = false; // don't shut down
            }
        }
        self.scan_keyboard(true, false); // update Chipset.in register (direct)
        // out register going low during shutdown, so normal keys produce a
        // rising edge trigger when out register going high again. Because the
        // ON key is not connected to the out register, the rising edge
        // trigger must be done manually.
        if (self.in_ & 0x7FFF) == 0 && shutdn {
            // shut down only when enabled
            self.shutdn = true; // set mode before exit emulation loop
            self.interrupt = true;

            // emulation of BS reset circuit in deep sleep
            // HP48GX, display off, card control off or in slow mode
            if (self.io_ram[crate::io::BITOFFSET] & DON) == 0
                && (self.io_ram[CARDCTL] & (ECDT | RCDT)) != (ECDT | RCDT)
            {
                // on HP48GX ROM must be selected (DA19=1) and the NOT MA18
                // address line must be low (test for high) else we get power
                // on VCO from the ROM chip (MA18 input pin security diode to
                // VCC pin)
                if (self.io_ram[LINECOUNT + 1] & DA19) != 0 && (self.pc & 0x80000) != 0 {
                    self.bank_ff = 0; // reset bank switcher FF
                    self.map(0x00, 0xFF); // force new mapping (RomSwitch)
                }
            }
        }
        self.cycles += 6;
        self.pc += 3;
    }

    fn op_808(&mut self, i: &[u8]) {
        match i[3] {
            0x0 => {
                // o8080: INTON
                self.cycles += 5;
                self.pc += 4;
                self.intk = true;
                self.scan_keyboard(false, false); // 1ms keyboard poll
                if self.intd || self.ir15x != 0 {
                    // keyboard interrupt pending
                    self.intd = false; // no keyboard interrupt pending any more
                    self.raise_interrupt(); // restart interrupt handler
                }
            }
            0x1 => {
                if i[4] == 0 {
                    // o80810: RSI
                    self.cycles += 6;
                    self.pc += 5;
                    self.scan_keyboard(true, true); // one input bit high (direct)?

                    // enable KDN update
                    self.kdn_cycles = (self.cycles as u32).wrapping_sub(T2_CYCLES * 16);

                    if self.in_ != 0 && !self.inte {
                        // key interrupt pending
                        self.intd = true; // keyboard interrupt pending
                    }
                } else {
                    self.invalid(5);
                }
            }
            0x2 => {
                // o8082X: LAHEX
                let n = i[4] as usize + 1;
                self.cycles += 6 + u64::from(i[4]);
                self.pc += 5 + n as u32;
                self.load_constant(A, &i[5..5 + n]);
            }
            0x3 | 0xD => {
                // o8083: BUSCB, o808D: BUSCD, emulated as NOP
                self.cycles += 7;
                self.pc += 4;
            }
            0x4..=0xB => {
                // o8084n-o808Bn: ABIT=0 n, ABIT=1 n, ?ABIT=0 n, ?ABIT=1 n,
                // the same with C
                let reg = if i[3] < 8 { A } else { C };
                self.pc += 5;
                match i[3] & 3 {
                    0 | 1 => {
                        self.cycles += 6;
                        self.r_bit(reg, i[4], i[3] & 1 != 0);
                    }
                    k => {
                        self.cycles += 9;
                        let set = self.r_test_bit(reg, i[4]);
                        self.carry = if k == 3 { set } else { !set };
                        self.goyes5(i);
                    }
                }
            }
            0xC | 0xE => {
                // o808C: PC=(A), o808E: PC=(C)
                let reg = if i[3] == 0xC { A } else { C };
                let mut p = [0u8; 5];
                self.cycles += 23;
                let addr = self.npack_r(reg, 5);
                self.nread(&mut p, addr, 5); // read (A) and update CRC
                self.pc = Self::pack(&p, 5);
            }
            _ => {
                // o808F: INTOFF
                self.cycles += 5;
                self.pc += 4;
                self.update_kdn_bit(); // update KDN bit
                self.intk = false;
            }
        }
    }

    fn op_81(&mut self, i: &[u8]) {
        match i[2] {
            0x0..=0x3 => {
                // o810-o813: ASLC, BSLC, CSLC, DSLC
                self.cycles += 21;
                self.pc += 3;
                self.n_slc(i[2] as usize, 16);
            }
            0x4..=0x7 => {
                // o814-o817: ASRC, BSRC, CSRC, DSRC
                self.cycles += 21;
                self.pc += 3;
                self.n_src(i[2] as usize - 4, 16);
            }
            0x8 => {
                // o818f0x-o818fBx: r=r+x+1 f, r=r-x-1 f
                let f = i[3];
                let reg = (i[4] & 3) as usize;
                if i[4] & 4 != 0 {
                    self.invalid(6);
                    return;
                }
                let (st, len) = (self.fs(f), self.fl(f));
                // register length with saturn bug emulation
                let n_len = if len == 1 { 0x11 } else { len };
                self.cycles += 5 + len as u64;
                self.pc += 6;
                if i[4] < 8 {
                    self.r[reg][st] = self.r[reg][st].wrapping_add(i[5]); // add constant value-1
                    self.n_inc16(reg, n_len, st); // add one and adjust in HEX mode
                } else {
                    self.r[reg][st] = self.r[reg][st].wrapping_sub(i[5]); // sub constant value+1
                    self.n_dec16(reg, n_len, st); // dec one and adjust in HEX mode
                }
            }
            0x9 => {
                // o819f0-o819f3: ASRB.F ... DSRB.F
                if i[4] > 3 {
                    self.invalid(5);
                    return;
                }
                let f = i[3];
                let (st, len) = (self.fs(f), self.fl(f));
                self.cycles += 6 + len as u64;
                self.pc += 5;
                if len > 0 {
                    self.n_srb(i[4] as usize, st, len);
                } else if self.r[i[4] as usize][st] & 1 != 0 {
                    // Emu48 is undefined here; only SB as with a length
                    self.hst |= crate::SB;
                }
            }
            0xA => {
                // o81Af0x-o81Af2x: Rn=r.F, r=Rn.F, rRnEX.F
                if i[4] > 2 {
                    self.invalid(6);
                    return;
                }
                let f = i[3];
                let (st, len) = (self.fs(f), self.fl(f));
                self.cycles += 6 + len as u64;
                self.pc += 6;
                let n = (i[5] & 7) as usize;
                let rn = R0 + if n > 4 { n - 4 } else { n };
                let reg = if i[5] < 8 { A } else { C };
                match i[4] {
                    0 => self.n_copy(rn, reg, st, len),
                    1 => self.n_copy(reg, rn, st, len),
                    _ => self.n_xchg(reg, rn, st, len),
                }
            }
            0xB => match i[3] {
                0x2 | 0x3 => {
                    // o81B2: PC=A, o81B3: PC=C
                    self.cycles += 16;
                    self.pc = self.npack_r(if i[3] == 2 { A } else { C }, 5);
                }
                0x4 | 0x5 => {
                    // o81B4: A=PC, o81B5: C=PC
                    self.cycles += 9;
                    self.pc += 4;
                    let pc = self.pc;
                    self.nunpack_r(if i[3] == 4 { A } else { C }, pc, 5);
                }
                0x6 | 0x7 => {
                    // o81B6: APCEX, o81B7: CPCEX
                    let reg = if i[3] == 6 { A } else { C };
                    let d = self.pc.wrapping_add(4);
                    self.cycles += 16;
                    self.pc = self.npack_r(reg, 5);
                    self.nunpack_r(reg, d, 5);
                }
                // 0, 1 (the old beep patch), 8-F: not on a 48GX
                _ => self.invalid(4),
            },
            _ => {
                // o81C-o81F: ASRB, BSRB, CSRB, DSRB
                self.cycles += 20;
                self.pc += 3;
                self.n_srb(i[2] as usize - 0xC, 0, 16);
            }
        }
    }

    fn op_9(&mut self, i: &[u8]) {
        let n = i[2] as usize;
        if i[1] < 8 {
            // o9a0-o9aF: ?r=s f, ?r#s f, ?r=0 f, ?r#0 f
            let f = i[1];
            let (st, len) = (self.fs(f), self.fl(f));
            self.cycles += 6 + len as u64;
            self.pc += 3;
            match n {
                0..=3 => self.t_e(PAIRS[n].0, PAIRS[n].1, st, len),
                4..=7 => self.t_ne(PAIRS[n - 4].0, PAIRS[n - 4].1, st, len),
                8..=11 => self.t_z(n - 8, st, len),
                _ => self.t_nz(n - 12, st, len),
            }
        } else {
            // o9b0-o9bF: ?r>s f, ?r<s f, ?r>=s f, ?r<=s f
            let f = i[1] & 7;
            let (st, len) = (self.fs(f), self.fl(f));
            self.cycles += 6 + len as u64;
            self.pc += 3;
            let (a, b) = PAIRS[n & 3];
            match n >> 2 {
                0 => self.t_a(a, b, st, len),
                1 => self.t_b(a, b, st, len),
                2 => self.t_ae(a, b, st, len),
                _ => self.t_be(a, b, st, len),
            }
        }
        self.goyes3(i);
    }

    fn op_a(&mut self, i: &[u8]) {
        let n = i[2] as usize;
        if i[1] < 8 {
            // oAa0-oAaF: r=r+s f, r=r+r f, s=s+r f, r=r-1 f
            let f = i[1];
            let (st, len) = (self.fs(f), self.fl(f));
            self.cycles += 3 + len as u64;
            self.pc += 3;
            match n {
                0..=3 => self.n_add(PAIRS[n].0, PAIRS[n].1, st, len),
                4..=7 => self.n_add(n - 4, n - 4, st, len),
                8..=11 => self.n_add(PAIRS_SWAPPED[n - 8].0, PAIRS_SWAPPED[n - 8].1, st, len),
                _ => self.n_dec(n - 12, len, st),
            }
        } else {
            // oAb0-oAbF: r=0 f, r=s f, s=r f, rsEX f
            let f = i[1] & 7;
            let (st, len) = (self.fs(f), self.fl(f));
            self.cycles += 3 + len as u64;
            self.pc += 3;
            match n {
                0..=3 => self.n_zero(n, st, len),
                4..=7 => self.n_copy(PAIRS[n - 4].0, PAIRS[n - 4].1, st, len),
                8..=11 => self.n_copy(PAIRS_SWAPPED[n - 8].0, PAIRS_SWAPPED[n - 8].1, st, len),
                _ => self.n_xchg(PAIRS[n - 12].0, PAIRS[n - 12].1, st, len),
            }
        }
    }

    fn op_b(&mut self, i: &[u8]) {
        let n = i[2] as usize;
        if i[1] < 8 {
            // oBa0-oBaF: r=r-s f, r=r+1 f, s=s-r f, r=s-r f
            let f = i[1];
            let (st, len) = (self.fs(f), self.fl(f));
            self.cycles += 3 + len as u64;
            self.pc += 3;
            match n {
                0..=3 => self.n_sub(PAIRS[n].0, PAIRS[n].1, st, len),
                4..=7 => self.n_inc(n - 4, len, st),
                8..=11 => self.n_sub(PAIRS_SWAPPED[n - 8].0, PAIRS_SWAPPED[n - 8].1, st, len),
                _ => self.n_rsub(PAIRS[n - 12].0, PAIRS[n - 12].1, st, len),
            }
        } else {
            // oBb0-oBbF: rSL f, rSR f, r=-r f, r=-r-1 f
            let f = i[1] & 7;
            let (st, len) = (self.fs(f), self.fl(f));
            self.pc += 3;
            match n {
                0..=3 => {
                    self.cycles += 4 + len as u64;
                    self.n_sl(n, st, len);
                }
                4..=7 => {
                    self.cycles += 4 + len as u64;
                    self.n_sr(n - 4, st, len);
                }
                8..=11 => {
                    self.cycles += 3 + len as u64;
                    self.n_neg(n - 8, st, len);
                }
                _ => {
                    self.cycles += 3 + len as u64;
                    self.n_not(n - 12, st, len);
                }
            }
        }
    }
}
