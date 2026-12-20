//! Timer 1 (4 bits, 16 Hz) and timer 2 (32 bits, 8192 Hz), Emu48's timer.c.
//!
//! Emu48 runs the timers from the computer's clock. Here they run from the
//! virtual time: `timer_tick` is called 8192 times a virtual second. Timer 2
//! counts down on every tick, timer 1 on every 512th. CheckT1 and CheckT2 are
//! Emu48's; they run where Emu48 runs them: timer 1 on each of its steps,
//! timer 2 when it passes zero (Emu48's timer event), and on every read and
//! write of a timer.

use crate::Hp48;
use crate::io::{INTR, RUN, SRQ, SRQ1, TIMER1_CTRL, TIMER2_CTRL, TSRQ, WKE};

/// Timer 2 ticks in one step of timer 1.
const T1_PERIOD: u32 = 512;

impl Hp48 {
    /// One 8192 Hz tick of the running timers.
    pub(crate) fn timer_tick(&mut self) {
        if !self.timers_started {
            return;
        }
        let old = self.t2;
        self.t2 = self.t2.wrapping_sub(1);
        if old == 0 {
            // timer2 overrun, test timer2 control bits
            self.check_t2(self.t2);
        }
        self.t1_divider -= 1;
        if self.t1_divider == 0 {
            self.t1_divider = T1_PERIOD;
            self.t1 = self.t1.wrapping_sub(1) & 0xF; // decrement timer value
            self.check_t1(self.t1); // test timer1 control bits
        }
    }

    /// CheckT1.
    fn check_t1(&mut self, t1: u8) {
        // implementation of TSRQ
        self.nint2_t1 = (self.io_ram[TIMER1_CTRL] & INTR) != 0 && (t1 & 8) != 0;
        self.io_bit(SRQ1, TSRQ, self.nint2_t1 || self.nint2_t2);

        if (t1 & 8) == 0 {
            // timer1 MSB not set
            self.io_ram[TIMER1_CTRL] &= !SRQ; // clear SRQ bit
            return;
        }

        // timer MSB and INT or WAKE bit is set
        if (self.io_ram[TIMER1_CTRL] & (WKE | INTR)) != 0 {
            self.io_ram[TIMER1_CTRL] |= SRQ; // set SRQ
        }
        // cpu not sleeping and T1 -> Interrupt
        if (!self.shutdn || (self.io_ram[TIMER1_CTRL] & WKE) != 0)
            && (self.io_ram[TIMER1_CTRL] & INTR) != 0
        {
            self.soft_int = true;
            self.interrupt = true;
        }
        // cpu sleeping and T1 -> Wake Up
        if self.shutdn && (self.io_ram[TIMER1_CTRL] & WKE) != 0 {
            self.io_ram[TIMER1_CTRL] &= !WKE; // clear WKE bit
            self.shutdn_wake = true; // wake up from SHUTDN mode
        }
    }

    /// CheckT2.
    fn check_t2(&mut self, t2: u32) {
        // implementation of TSRQ
        self.nint2_t2 = (self.io_ram[TIMER2_CTRL] & INTR) != 0 && (t2 & 0x8000_0000) != 0;
        self.io_bit(SRQ1, TSRQ, self.nint2_t1 || self.nint2_t2);

        if (t2 & 0x8000_0000) == 0 {
            // timer2 MSB not set
            self.io_ram[TIMER2_CTRL] &= !SRQ; // clear SRQ bit
            return;
        }

        // timer MSB and INT or WAKE bit is set
        if (self.io_ram[TIMER2_CTRL] & (WKE | INTR)) != 0 {
            self.io_ram[TIMER2_CTRL] |= SRQ; // set SRQ
        }
        // cpu not sleeping and T2 -> Interrupt
        if (!self.shutdn || (self.io_ram[TIMER2_CTRL] & WKE) != 0)
            && (self.io_ram[TIMER2_CTRL] & INTR) != 0
        {
            self.soft_int = true;
            self.interrupt = true;
        }
        // cpu sleeping and T2 -> Wake Up
        if self.shutdn && (self.io_ram[TIMER2_CTRL] & WKE) != 0 {
            self.io_ram[TIMER2_CTRL] &= !WKE; // clear WKE bit
            self.shutdn_wake = true; // wake up from SHUTDN mode
        }
    }

    /// StartTimers.
    pub(crate) fn start_timers(&mut self) {
        if self.timers_started {
            return; // timer running
        }
        if (self.io_ram[TIMER2_CTRL] & RUN) != 0 {
            // start timer1 and timer2
            self.timers_started = true;
            // initialisation of NINT2 lines
            self.nint2_t1 = (self.io_ram[TIMER1_CTRL] & INTR) != 0 && (self.t1 & 8) != 0;
            self.nint2_t2 = (self.io_ram[TIMER2_CTRL] & INTR) != 0 && (self.t2 & 0x8000_0000) != 0;
            self.check_t1(self.t1); // check for timer1 interrupts
            self.check_t2(self.t2); // check for timer2 interrupts
            self.t1_divider = T1_PERIOD; // set timer1 with given period
        }
    }

    /// StopTimers.
    pub(crate) fn stop_timers(&mut self) {
        self.timers_started = false;
    }

    /// ReadT2.
    pub(crate) fn read_t2(&mut self) -> u32 {
        let t2 = self.t2;
        self.check_t2(t2); // update timer2 control bits
        t2
    }

    /// SetT2.
    pub(crate) fn set_t2(&mut self, value: u32) {
        self.t2 = value; // set new value
        self.check_t2(value); // test timer2 control bits
    }

    /// ReadT1.
    pub(crate) fn read_t1(&mut self) -> u8 {
        let t1 = self.t1;
        self.check_t1(t1); // update timer1 control bits
        t1
    }

    /// SetT1.
    pub(crate) fn set_t1(&mut self, value: u8) {
        if self.t1 == value {
            return; // same value doesn't restart timer period
        }
        self.t1 = value; // set new timer1 value
        self.check_t1(value); // test timer1 control bits
        if self.timers_started {
            // restart timer1 to get full period of frequency
            self.t1_divider = T1_PERIOD;
        }
    }
}
