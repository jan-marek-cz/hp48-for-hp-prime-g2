//! The LCD (Emu48's display.c in black and white mode): what the 48 shows.

use crate::Hp48;
use crate::io::{ANNCTRL, AON, BITOFFSET, DON, RUN, TIMER2_CTRL};

/// The LCD's width in pixels.
pub const LCD_WIDTH: usize = 131;
/// The LCD's height in pixels, the menu line included.
pub const LCD_HEIGHT: usize = 64;

/// A picture of the LCD.
#[derive(Clone, PartialEq, Eq)]
pub struct Lcd {
    /// The pixels, `true` for dark.
    pub pixels: [[bool; LCD_WIDTH]; LCD_HEIGHT],
    /// The display is on.
    pub on: bool,
    /// The contrast the 48 set, 0 (light) to 31 (dark); 9 to 14 are usual.
    pub contrast: u8,
    /// The annunciators above the LCD, bit 0 to 5: left shift, right shift,
    /// alpha, alert (alarm), busy, transmitting.
    pub annunciators: u8,
}

impl Default for Lcd {
    fn default() -> Self {
        Self {
            pixels: [[false; LCD_WIDTH]; LCD_HEIGHT],
            on: false,
            contrast: 0,
            annunciators: 0,
        }
    }
}

impl Hp48 {
    /// What the LCD shows now (Emu48's UpdateMainDisplay, UpdateMenuDisplay,
    /// UpdateAnnunciators). Reads the memory without side effects.
    pub fn render(&self, lcd: &mut Lcd) {
        lcd.on = (self.io_ram[BITOFFSET] & DON) != 0;
        lcd.contrast = self.contrast;
        let a = self.io_ram[ANNCTRL] | (self.io_ram[ANNCTRL + 1] << 4);
        // switch annunciators off if timer stopped
        lcd.annunciators = if (a & AON) == 0 || (self.io_ram[TIMER2_CTRL] & RUN) == 0 {
            0
        } else {
            a & 0x3F
        };
        if !lcd.on {
            lcd.pixels = [[false; LCD_WIDTH]; LCD_HEIGHT];
            return;
        }

        // UpdateDisplayPointers
        let main_height = if self.lcounter == 0 {
            64
        } else {
            self.lcounter as usize + 1
        };
        let menu_height = LCD_HEIGHT - main_height.min(LCD_HEIGHT);
        let width = (34 + i32::from(self.loffset) + (self.boffset as i32 / 4) * 2) & !1;

        // main display: 36 nibbles a line, seen from pixel boffset on
        let mut d = self.start1;
        let mut buf = [0u8; 36];
        for row in lcd.pixels.iter_mut().take(main_height.min(LCD_HEIGHT)) {
            self.peek_quiet(&mut buf, d);
            for (x, pixel) in row.iter_mut().enumerate() {
                let bit = x + self.boffset as usize;
                *pixel = buf[bit / 4] & (1 << (bit % 4)) != 0;
            }
            d = (d as i32).wrapping_add(width) as u32 & 0xFFFFF;
        }

        // menu: 34 nibbles a line
        let mut d = self.start2;
        for row in lcd.pixels.iter_mut().skip(main_height).take(menu_height) {
            self.peek_quiet(&mut buf[..34], d);
            for (x, pixel) in row.iter_mut().enumerate() {
                *pixel = buf[x / 4] & (1 << (x % 4)) != 0;
            }
            d = (d + 34) & 0xFFFFF;
        }
    }

    /// Whether the 48's display is on. When the 48 is off, it is off.
    pub fn display_on(&self) -> bool {
        (self.io_ram[BITOFFSET] & DON) != 0
    }
}
