//! The keyboard (Emu48's keyboard.c and UpdateKdnBit in engine.c).

use crate::io::{KDN, RUN, SRQ2, TIMER2_CTRL};
use crate::{Hp48, T2_CYCLES};

macro_rules! keys {
    ($($name:ident $label:literal $out:literal $in:literal,)*) => {
        /// A key of the 48G+, named after what is printed on it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Key {
            $($name,)*
        }

        impl Key {
            /// All keys, row by row from the top.
            pub const ALL: &[Key] = &[$(Key::$name,)*];

            /// What is printed on the key.
            pub fn label(self) -> &'static str {
                match self {
                    $(Key::$name => $label,)*
                }
            }

            /// The keyboard matrix: output line and input bit (Emu48's KML
            /// "OutIn" of the 48G/GX).
            pub fn out_in(self) -> (u8, u16) {
                match self {
                    $(Key::$name => ($out, $in),)*
                }
            }
        }
    };
}

#[rustfmt::skip]
keys! {
    A "A" 1 16, B "B" 8 16, C "C" 8 8, D "D" 8 4, E "E" 8 2, F "F" 8 1,
    Mth "MTH" 2 16, Prg "PRG" 7 16, Cst "CST" 7 8, Var "VAR" 7 4, Up "▲" 7 2, Nxt "NXT" 7 1,
    Quote "'" 0 16, Sto "STO" 6 16, Eval "EVAL" 6 8, Left "◀" 6 4, Down "▼" 6 2, Right "▶" 6 1,
    Sin "SIN" 3 16, Cos "COS" 5 16, Tan "TAN" 5 8, Sqrt "√x" 5 4, Power "yˣ" 5 2, Inverse "1/x" 5 1,
    Enter "ENTER" 4 16, Neg "+/-" 4 8, Eex "EEX" 4 4, Del "DEL" 4 2, Backspace "←" 4 1,
    Alpha "α" 3 32, Num7 "7" 3 8, Num8 "8" 3 4, Num9 "9" 3 2, Divide "÷" 3 1,
    LeftShift "◀|" 2 32, Num4 "4" 2 8, Num5 "5" 2 4, Num6 "6" 2 2, Multiply "×" 2 1,
    RightShift "|▶" 1 32, Num1 "1" 1 8, Num2 "2" 1 4, Num3 "3" 1 2, Minus "-" 1 1,
    On "ON" 0 0x8000, Num0 "0" 0 8, Dot "." 0 4, Space "SPC" 0 2, Plus "+" 0 1,
}

impl Hp48 {
    /// Press or release a key (Emu48's KeyboardEvent). Emu48 then holds the
    /// key for at least 50 ms; the program around has to do that, see
    /// [`crate::KEY_MIN_HOLD`].
    pub fn key_event(&mut self, key: Key, pressed: bool) {
        let (out, input) = key.out_in();
        if input == 0x8000 {
            // ON key
            self.ir15x = if pressed { 0x8000 } else { 0 }; // refresh special ON key flag
        } else if pressed {
            self.keyboard_row[out as usize] |= input as u8; // set key marker in keyboard row
        } else {
            self.keyboard_row[out as usize] &= !(input as u8); // clear key marker
        }
        self.scan_keyboard(false, false); // update Chipset.in register by 1ms keyboard poll
    }

    /// Release all keys.
    pub fn release_all_keys(&mut self) {
        self.ir15x = 0;
        self.keyboard_row = [0; 9];
        self.scan_keyboard(false, false);
    }

    /// Keyboard_GetIR.
    fn keyboard_get_ir(&self) -> u16 {
        // OR[0:8] are wired on Clarke/Yorke chip
        if self.out == 0 {
            return 0;
        }
        let mut r = 0u16;
        for (row, &bits) in self.keyboard_row.iter().enumerate() {
            if self.out & (1 << row) != 0 {
                r |= u16::from(bits);
            }
        }
        r
    }

    /// ScanKeyboard. `active`: called by a direct read (A=IN, C=IN, RSI),
    /// else by the 1 ms keyboard poll; `reset`: reset the interrupt state.
    pub(crate) fn scan_keyboard(&mut self, active: bool, reset: bool) {
        // keyboard read not active?
        if !(active
            || self.shutdn
            || self.ir15x != 0
            || (self.intk && (self.io_ram[TIMER2_CTRL] & RUN) != 0))
        {
            self.in_ &= !0x8000; // remove ON key
            return;
        }

        let old_in = self.in_; // save old Chipset.in state

        self.update_kdn_bit(); // update KDN bit
        self.kdn_cycles = self.cycles as u32;

        self.in_ = self.keyboard_get_ir(); // update Chipset.in register
        self.in_ |= self.ir15x; // add ON key

        // interrupt for any new pressed keys?
        let mut kbd_int = (self.in_ != 0 && (old_in & 0x1FF) == 0) || self.ir15x != 0 || reset;

        // update keyboard interrupt pending flag when 1ms keyboard scan is disabled
        self.intd = self.intd || (kbd_int && !self.intk);

        // keyboard interrupt enabled?
        kbd_int = kbd_int && self.intk;

        // interrupt at ON key pressed
        kbd_int = kbd_int || self.ir15x != 0;

        // no interrupt if still inside interrupt service routine
        kbd_int = kbd_int && self.inte;

        if self.in_ != 0 {
            // any key pressed
            if kbd_int {
                // interrupt enabled
                self.soft_int = true; // interrupt request
                self.interrupt = true; // exit emulation loop
            }
            if self.shutdn {
                // cpu sleeping
                self.shutdn_wake = true; // wake up from SHUTDN mode
            }
        } else {
            self.intd = false; // no keyboard interrupt pending
        }
    }

    /// UpdateKdnBit.
    pub(crate) fn update_kdn_bit(&mut self) {
        if self.intk
            && (self.io_ram[TIMER2_CTRL] & RUN) != 0
            && (self.cycles as u32).wrapping_sub(self.kdn_cycles) > T2_CYCLES * 16
        {
            self.io_bit(SRQ2, KDN, self.in_ != 0);
        }
    }
}
