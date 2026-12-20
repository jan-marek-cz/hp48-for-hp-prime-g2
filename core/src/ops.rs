//! Nibble arithmetic on the registers (Emu48's ops.h).
//!
//! The registers hold a nibble a byte, A..D and R0..R4 in `Hp48::r`. The
//! functions take register numbers, so that A=A+A reads each source nibble
//! after its destination changed, as Emu48's pointer code does. Arithmetic is
//! on bytes with wrap-around, like C's `BYTE`.

use crate::{Hp48, SB};

pub(crate) const A: usize = 0;
pub(crate) const B: usize = 1;
pub(crate) const C: usize = 2;
pub(crate) const D: usize = 3;
pub(crate) const R0: usize = 4;

/// Field starts and lengths (Emu48's F_s and F_l); P and WP depend on P.
const F_S: [u8; 16] = [0, 0, 2, 0, 15, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const F_L: [u8; 16] = [1, 1, 1, 3, 1, 12, 2, 16, 0, 0, 0, 0, 0, 0, 0, 5];

pub(crate) fn npack(a: &[u8], s: usize) -> u32 {
    let mut r = 0u32;
    for i in (0..s).rev() {
        r = (r << 4) | u32::from(a[i]);
    }
    r
}

pub(crate) fn nunpack(a: &mut [u8], mut b: u32, s: usize) {
    for x in a.iter_mut().take(s) {
        *x = (b & 0xF) as u8;
        b >>= 4;
    }
}

impl Hp48 {
    /// Start of field `f`.
    pub(crate) fn fs(&self, f: u8) -> usize {
        if f == 0 {
            self.p as usize
        } else {
            F_S[f as usize] as usize
        }
    }

    /// Length of field `f`.
    pub(crate) fn fl(&self, f: u8) -> usize {
        if f == 1 {
            self.p as usize + 1
        } else {
            F_L[f as usize] as usize
        }
    }

    pub(crate) fn npack_r(&self, r: usize, s: usize) -> u32 {
        npack(&self.r[r], s)
    }

    pub(crate) fn nunpack_r(&mut self, r: usize, v: u32, s: usize) {
        nunpack(&mut self.r[r], v, s);
    }

    /// Nxchg on two registers.
    pub(crate) fn n_xchg(&mut self, a: usize, b: usize, st: usize, s: usize) {
        for i in st..st + s {
            let x = self.r[b][i];
            self.r[b][i] = self.r[a][i];
            self.r[a][i] = x;
        }
    }

    pub(crate) fn n_copy(&mut self, a: usize, b: usize, st: usize, s: usize) {
        for i in st..st + s {
            self.r[a][i] = self.r[b][i];
        }
    }

    pub(crate) fn n_zero(&mut self, a: usize, st: usize, s: usize) {
        self.r[a][st..st + s].fill(0);
    }

    /// Ninc(a, s, d): add one to `s` nibbles from `d`.
    pub(crate) fn n_inc(&mut self, a: usize, s: usize, d: usize) {
        let a = &mut self.r[a];
        if self.mode_dec {
            let mut c = 1u8;
            for x in &mut a[d..s + d] {
                // illegal number in dec mode
                if *x >= 10 {
                    *x &= 0x7;
                }
                *x = x.wrapping_add(c);
                c = u8::from(*x >= 10);
                if c != 0 {
                    *x = x.wrapping_sub(10);
                }
            }
            self.carry = c == 1;
        } else {
            for x in &mut a[d..s + d] {
                *x = x.wrapping_add(1);
                if *x < 16 {
                    self.carry = false;
                    return;
                }
                *x = x.wrapping_sub(16);
            }
            self.carry = true;
        }
    }

    /// Ninc16: add one in hex, wrapping around the register.
    pub(crate) fn n_inc16(&mut self, a: usize, s: usize, d: usize) {
        let a = &mut self.r[a];
        for i in d..s + d {
            let j = i & 0xF;
            a[j] = a[j].wrapping_add(1);
            if a[j] < 16 {
                self.carry = false;
                return;
            }
            a[j] = a[j].wrapping_sub(16);
        }
        self.carry = true;
    }

    /// Nincx: add one in hex to `s` nibbles from the start.
    pub(crate) fn n_incx(&mut self, a: usize, s: usize) {
        let a = &mut self.r[a];
        for x in a.iter_mut().take(s) {
            *x = x.wrapping_add(1);
            if *x < 16 {
                self.carry = false;
                return;
            }
            *x = x.wrapping_sub(16);
        }
        self.carry = true;
    }

    /// Ndec(a, s, d).
    pub(crate) fn n_dec(&mut self, a: usize, s: usize, d: usize) {
        let base = if self.mode_dec { 10u8 } else { 16 };
        let a = &mut self.r[a];
        for x in a.iter_mut().skip(d).take(s) {
            *x = x.wrapping_sub(1);
            if (*x & 0xF0) == 0 {
                // check overflow
                self.carry = false;
                return;
            }
            *x = x.wrapping_add(base);
        }
        self.carry = true;
    }

    /// Ndec16: subtract one in hex, wrapping around the register.
    pub(crate) fn n_dec16(&mut self, a: usize, s: usize, d: usize) {
        let a = &mut self.r[a];
        for i in d..s + d {
            let j = i & 0xF;
            a[j] = a[j].wrapping_sub(1);
            if a[j] < 16 {
                self.carry = false;
                return;
            }
            a[j] = a[j].wrapping_add(16);
        }
        self.carry = true;
    }

    /// Nadd: a = a + b. `a` may be `b`.
    pub(crate) fn n_add(&mut self, a: usize, b: usize, st: usize, s: usize) {
        let base = if self.mode_dec { 10u8 } else { 16 };
        let mut c = 0u8;
        for i in st..st + s {
            // illegal number in dec mode
            if self.r[a][i] >= base {
                self.r[a][i] &= 0x7;
            }
            let bi = self.r[b][i];
            self.r[a][i] = self.r[a][i].wrapping_add(bi.wrapping_add(c));
            if self.r[a][i] >= base {
                self.r[a][i] = self.r[a][i].wrapping_sub(base);
                c = 1;
            } else {
                c = 0;
            }
        }
        self.carry = c == 1;
    }

    /// Nsub: a = a - b.
    pub(crate) fn n_sub(&mut self, a: usize, b: usize, st: usize, s: usize) {
        let base = if self.mode_dec { 10u8 } else { 16 };
        let mut c = 0u8;
        for i in st..st + s {
            let bi = self.r[b][i];
            let x = &mut self.r[a][i];
            *x = x.wrapping_sub(bi).wrapping_sub(c);
            if (*x & 0xF0) != 0 {
                // check overflow
                *x = x.wrapping_add(base);
                // illegal number in dec mode
                if (*x & 0xF0) != 0 {
                    *x &= 0x7;
                }
                c = 1;
            } else {
                c = 0;
            }
        }
        self.carry = c == 1;
    }

    /// Nrsub: a = b - a.
    pub(crate) fn n_rsub(&mut self, a: usize, b: usize, st: usize, s: usize) {
        let base = if self.mode_dec { 10u8 } else { 16 };
        let mut c = 0u8;
        for i in st..st + s {
            let bi = self.r[b][i];
            let x = &mut self.r[a][i];
            *x = bi.wrapping_sub(*x).wrapping_sub(c);
            if (*x & 0xF0) != 0 {
                *x = x.wrapping_add(base);
                if (*x & 0xF0) != 0 {
                    *x &= 0x7;
                }
                c = 1;
            } else {
                c = 0;
            }
        }
        self.carry = c == 1;
    }

    pub(crate) fn n_and(&mut self, a: usize, b: usize, st: usize, s: usize) {
        for i in st..st + s {
            self.r[a][i] &= self.r[b][i];
        }
    }

    pub(crate) fn n_or(&mut self, a: usize, b: usize, st: usize, s: usize) {
        for i in st..st + s {
            self.r[a][i] |= self.r[b][i];
        }
    }

    /// Nnot: a = -a-1.
    pub(crate) fn n_not(&mut self, a: usize, st: usize, s: usize) {
        let base = if self.mode_dec { 9u8 } else { 15 };
        for x in self.r[a][st..st + s].iter_mut().rev() {
            *x = base.wrapping_sub(*x);
            if (*x & 0xF0) != 0 {
                // check overflow (dec mode only)
                *x &= 0x7;
            }
        }
        self.carry = false;
    }

    /// Nneg: a = -a.
    pub(crate) fn n_neg(&mut self, a: usize, st: usize, s: usize) {
        let a = &mut self.r[a][st..st + s];
        // search for non-zero digit
        let mut i = 0;
        while i < s && a[i] == 0 {
            i += 1;
        }
        self.carry = i != s;
        if self.carry {
            // value was non-zero
            let base = if self.mode_dec { 9u8 } else { 15 };
            a[i] = a[i].wrapping_sub(1);
            for x in a[i..].iter_mut() {
                *x = base.wrapping_sub(*x);
                if (*x & 0xF0) != 0 {
                    // check overflow (dec mode only)
                    *x &= 0x7;
                }
            }
        }
    }

    /// Nsl: shift left a nibble, in a zero.
    pub(crate) fn n_sl(&mut self, a: usize, st: usize, s: usize) {
        let a = &mut self.r[a][st..st + s];
        a.copy_within(0..s - 1, 1);
        a[0] = 0;
    }

    /// Nslc: rotate left a nibble.
    pub(crate) fn n_slc(&mut self, a: usize, s: usize) {
        self.r[a][..s].rotate_right(1);
    }

    /// Nsr: shift right a nibble, sets SB when a non-zero nibble falls out.
    pub(crate) fn n_sr(&mut self, a: usize, st: usize, s: usize) {
        let a = &mut self.r[a][st..st + s];
        if a[0] != 0 {
            self.hst |= SB;
        }
        a.copy_within(1..s, 0);
        a[s - 1] = 0;
    }

    /// Nsrc: rotate right a nibble, sets SB when a non-zero nibble goes round.
    pub(crate) fn n_src(&mut self, a: usize, s: usize) {
        let a = &mut self.r[a][..s];
        if a[0] != 0 {
            self.hst |= SB;
        }
        a.rotate_left(1);
    }

    /// Nsrb: shift right a bit, sets SB when a 1 falls out.
    pub(crate) fn n_srb(&mut self, a: usize, st: usize, s: usize) {
        let a = &mut self.r[a][st..st + s];
        if a[0] & 1 != 0 {
            self.hst |= SB;
        }
        for i in 0..s - 1 {
            a[i] >>= 1;
            a[i] |= (a[i + 1] & 1) << 3;
        }
        a[s - 1] >>= 1;
    }

    /// Nbit0/Nbit1/Tbit0/Tbit1 on a register.
    pub(crate) fn r_bit(&mut self, a: usize, b: u8, value: bool) {
        let mask = 1u8 << (b & 3);
        let x = &mut self.r[a][(b >> 2) as usize];
        if value {
            *x |= mask;
        } else {
            *x &= !mask;
        }
    }

    pub(crate) fn r_test_bit(&self, a: usize, b: u8) -> bool {
        self.r[a][(b >> 2) as usize] & (1u8 << (b & 3)) != 0
    }

    /// Te: carry = (a == b).
    pub(crate) fn t_e(&mut self, a: usize, b: usize, st: usize, s: usize) {
        self.carry = self.r[a][st..st + s] == self.r[b][st..st + s];
    }

    /// Tne: carry = (a != b).
    pub(crate) fn t_ne(&mut self, a: usize, b: usize, st: usize, s: usize) {
        self.carry = self.r[a][st..st + s] != self.r[b][st..st + s];
    }

    /// Tz: carry = (a == 0).
    pub(crate) fn t_z(&mut self, a: usize, st: usize, s: usize) {
        self.carry = self.r[a][st..st + s].iter().all(|&x| x == 0);
    }

    /// Tnz: carry = (a != 0).
    pub(crate) fn t_nz(&mut self, a: usize, st: usize, s: usize) {
        self.carry = self.r[a][st..st + s].iter().any(|&x| x != 0);
    }

    /// The nibble where a and b differ first, from the top; nibble 0 if they
    /// are equal (as Ta, Tb, Tae and Tbe find it).
    fn first_difference(&self, a: usize, b: usize, st: usize, s: usize) -> (u8, u8) {
        let mut i = s - 1;
        while i > 0 && self.r[a][st + i] == self.r[b][st + i] {
            i -= 1;
        }
        (self.r[a][st + i], self.r[b][st + i])
    }

    pub(crate) fn t_a(&mut self, a: usize, b: usize, st: usize, s: usize) {
        let (x, y) = self.first_difference(a, b, st, s);
        self.carry = x > y;
    }

    pub(crate) fn t_b(&mut self, a: usize, b: usize, st: usize, s: usize) {
        let (x, y) = self.first_difference(a, b, st, s);
        self.carry = x < y;
    }

    pub(crate) fn t_ae(&mut self, a: usize, b: usize, st: usize, s: usize) {
        let (x, y) = self.first_difference(a, b, st, s);
        self.carry = x >= y;
    }

    pub(crate) fn t_be(&mut self, a: usize, b: usize, st: usize, s: usize) {
        let (x, y) = self.first_difference(a, b, st, s);
        self.carry = x <= y;
    }
}
