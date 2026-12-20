//! An HP 48G+ on the HP Prime G2.
//!
//! cargo run --release
//!
//! The 48 is `hp48-core`, a port of Emu48's 48GX emulation; this program
//! gives it the Prime's keys, screen and time. It runs the 48 at its real
//! speed (or faster, see Help), shows its LCD at twice the size, and turns
//! the backlight off while the 48 is off. Which Prime key is which 48 key
//! is in `keymap.rs` and on the help screen (Help).
//!
//! Shift and On are the 48's: ON+C, ON+A+F and the like need On. Shift, then
//! On turns the Prime off only on the help screen. The 48's memory is lost
//! then, as on every restart: it lives in the Prime's RAM only.
//!
//! Three tasks read the keys, the On key and the touchscreen and send what
//! happens to the main task, which runs the 48.

#![no_std]
#![no_main]

extern crate alloc;

mod app;
mod emulator;
mod keymap;
mod screen;

use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};
use embassy_time::{Instant, Timer};
use hp_prime_g2::{
    Board, Spawner, display::Canvas, keypad::Keypad, leds::Led, system, touch::Touch,
};
use hp48_core::Hp48;

use app::{App, Input};

/// The 48G/GX ROM, from build.rs.
static ROM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rom.bin"));

const BRIGHTNESS: u8 = 50;

static INPUTS: Channel<CriticalSectionRawMutex, Input, 16> = Channel::new();

#[hp_prime_g2::main]
async fn main(spawner: Spawner, board: Board) {
    // the 48 needs Shift and On
    system::set_shift_on_turns_off(false);
    spawner.spawn(read_keys(board.keypad).unwrap());
    spawner.spawn(read_on_key().unwrap());
    spawner.spawn(read_touch(board.touch).unwrap());
    let mut display = board.display;
    let mut leds = board.leds;
    let mut canvas = Canvas::new();

    let hp = match Hp48::new(ROM, 0) {
        Ok(hp) => hp,
        Err(error) => panic!("This ROM is no HP 48G/GX ROM: {error:?}"),
    };
    let mut app = App::new(hp);
    let mut shown = None;
    let mut backlight = true;

    loop {
        while let Ok(input) = INPUTS.try_receive() {
            app.input(input);
        }
        if system::shift_on_turns_off() != app.help() {
            system::set_shift_on_turns_off(app.help());
        }
        let frame = app.frame(Instant::now());
        leds.set(Led::Red, frame.beep);
        if frame.backlight != backlight {
            backlight = frame.backlight;
            display.set_brightness(if backlight { BRIGHTNESS } else { 0 });
        }
        if shown.as_ref() != Some(&frame.view) {
            screen::draw(&mut canvas, &frame.view);
            display.show(&canvas).await;
            shown = Some(frame.view);
        } else {
            display.next_frame().await;
        }
    }
}

#[embassy_executor::task]
async fn read_keys(mut keypad: Keypad) {
    loop {
        let keys = keypad.changed().await;
        INPUTS.send(Input::Keys(keys)).await;
    }
}

/// On is not part of the keypad: look at it every 10 ms.
#[embassy_executor::task]
async fn read_on_key() {
    let mut down = system::on_key_down();
    loop {
        Timer::after_millis(10).await;
        if system::on_key_down() != down {
            down = !down;
            INPUTS.send(Input::On(down)).await;
        }
    }
}

#[embassy_executor::task]
async fn read_touch(mut touch: Touch) {
    let mut touched = false;
    loop {
        // After an error, the next call tries again. The keys work anyway.
        let Ok(fingers) = touch.changed().await else {
            if touched {
                touched = false;
                INPUTS.send(Input::Touch(None)).await;
            }
            continue;
        };
        match fingers.first() {
            Some(finger) if !touched => {
                touched = true;
                INPUTS.send(Input::Touch(Some(finger.position))).await;
            }
            None if touched => {
                touched = false;
                INPUTS.send(Input::Touch(None)).await;
            }
            _ => {}
        }
    }
}
