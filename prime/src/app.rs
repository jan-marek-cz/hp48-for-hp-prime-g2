//! What the program does with the keys and the time, without the hardware:
//! the 48, the help screen, and what the screen, backlight and LED show.

use embassy_time::{Duration, Instant};
use embedded_graphics::prelude::Point;
use hp_prime_g2::keypad::{Key as PrimeKey, Keys};
use hp48_core::{Hp48, Key, Lcd};

use crate::emulator::Emulator;
use crate::keymap;
use crate::screen::{self, SPEEDS, View};

/// How long the 48 may run in one frame, so that the screen and the keys
/// stay quick.
const RUN_BUDGET: Duration = Duration::from_millis(10);

/// The backlight goes off when the 48's display has been off this long.
const BACKLIGHT_OFF_AFTER: Duration = Duration::from_millis(500);

/// How long the LED shows a beep.
const BEEP_LIGHT: Duration = Duration::from_millis(150);

pub enum Input {
    /// The Prime's keys that are down.
    Keys(Keys),
    On(bool),
    /// Where the first finger is, `None` once all are lifted.
    Touch(Option<Point>),
}

/// What to show after a frame.
pub struct Frame {
    pub view: View,
    pub backlight: bool,
    /// The LED for the 48's beeper.
    pub beep: bool,
}

pub struct App {
    pub emulator: Emulator,
    speed: u32,
    help: bool,
    prime_keys: Keys,
    /// Keys that were down when the help screen opened or closed: they
    /// count only after they were released.
    ignored: Keys,
    on_down: bool,
    on_ignored: bool,
    /// The menu key a finger holds.
    touch_key: Option<Key>,
    lcd: Lcd,
    display_off_since: Option<Instant>,
    beep_until: Instant,
}

impl App {
    pub fn new(hp: Hp48) -> Self {
        Self {
            emulator: Emulator::new(hp),
            speed: 1,
            help: false,
            prime_keys: Keys::default(),
            ignored: Keys::default(),
            on_down: false,
            on_ignored: false,
            touch_key: None,
            lcd: Lcd::default(),
            display_off_since: None,
            beep_until: Instant::MIN,
        }
    }

    /// Whether the help screen is open. Shift, then On turns the Prime off
    /// only there.
    pub fn help(&self) -> bool {
        self.help
    }

    pub fn input(&mut self, input: Input) {
        match input {
            Input::Keys(keys) => self.keys(keys),
            Input::On(down) => {
                self.on_down = down;
                if self.help || self.on_ignored {
                    self.on_ignored = down && !self.help;
                } else {
                    self.emulator.key(Key::On, down);
                }
            }
            Input::Touch(Some(point)) => {
                if !self.help && self.touch_key.is_none() {
                    self.touch_key = screen::menu_key_at(point);
                    if let Some(key) = self.touch_key {
                        self.emulator.key(key, true);
                    }
                }
            }
            Input::Touch(None) => {
                if let Some(key) = self.touch_key.take() {
                    self.emulator.key(key, false);
                }
            }
        }
    }

    fn keys(&mut self, keys: Keys) {
        let pressed = keys.difference(self.prime_keys);
        let released = self.prime_keys.difference(keys);
        self.prime_keys = keys;
        for key in released.iter().filter(|&key| !self.ignored.contains(key)) {
            if let Some(key) = keymap::key_48(key) {
                self.emulator.key(key, false);
            }
        }
        self.ignored = self.ignored.difference(released);
        for key in pressed.iter() {
            if self.help {
                if matches!(key, PrimeKey::Help | PrimeKey::Esc) {
                    // back to the 48
                    self.help = false;
                    self.ignored = self.prime_keys;
                    self.on_ignored = self.on_down;
                    return;
                }
                if let Some(choice) = SPEEDS.iter().find(|s| s.0 == key) {
                    self.speed = choice.1;
                    self.emulator.hp.set_speed(self.speed);
                }
            } else if key == PrimeKey::Help {
                self.help = true;
                self.emulator.release_all_keys();
                self.touch_key = None;
                self.ignored = self.prime_keys;
                return;
            } else if let Some(key) = keymap::key_48(key) {
                self.emulator.key(key, true);
            }
        }
    }

    /// Run the 48 up to `now` and say what to show.
    pub fn frame(&mut self, now: Instant) -> Frame {
        let behind = self.emulator.run(now, now + RUN_BUDGET);
        if self.emulator.hp.beeps() > 0 {
            self.beep_until = now + BEEP_LIGHT;
        }
        self.emulator.hp.render(&mut self.lcd);
        // the backlight is off while the 48 is
        if self.lcd.on || self.help {
            self.display_off_since = None;
        } else {
            self.display_off_since.get_or_insert(now);
        }
        let backlight = self
            .display_off_since
            .is_none_or(|since| now - since < BACKLIGHT_OFF_AFTER);
        let view = if self.help {
            View::Help { speed: self.speed }
        } else {
            View::Calculator {
                lcd: self.lcd.clone(),
                speed: self.speed,
                behind,
            }
        };
        Frame {
            view,
            backlight,
            beep: now < self.beep_until,
        }
    }
}
