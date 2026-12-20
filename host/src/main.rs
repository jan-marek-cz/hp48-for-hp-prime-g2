//! Run the emulator on the computer and print the LCD.
//!
//! `hp48-host [ROM] STEP...`: a step is a number of seconds to run, or a key
//! (by its name in `hp48_core::Key`, e.g. `F`, `Num1`, `Enter`) to press for
//! 0.1 s and release. `show` prints the LCD; it is printed at the end too.
//! Without ROM, the one in `rom/` (or `HP48_ROM`).

use hp48_core::{Hp48, Key, Lcd, TIME_PER_SECOND};

fn print_lcd(hp: &Hp48) {
    let mut lcd = Lcd::default();
    hp.render(&mut lcd);
    println!(
        "on={} contrast={} annunciators={:06b}",
        lcd.on, lcd.contrast, lcd.annunciators
    );
    for y in (0..64).step_by(2) {
        let line: String = (0..131)
            .map(|x| match (lcd.pixels[y][x], lcd.pixels[y + 1][x]) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            })
            .collect();
        println!("|{line}|");
    }
}

fn run(hp: &mut Hp48, seconds: f64) {
    let end = hp.time() + (seconds * TIME_PER_SECOND as f64) as u64;
    hp.run_until(end, u32::MAX);
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!(
            "This is the 48 on the computer, for tests. The program for the calculator is in\n\
             prime/: cd prime && cargo run --release\n\n\
             Usage: cargo run --release -p hp48-host -- [ROM] STEP...\n\
             A step is seconds to run (3), a key to press (F, Num1, Enter, ...) or show.\n\
             Example: cargo run --release -p hp48-host -- 3 F 3 Num1 Num2 Enter show"
        );
        std::process::exit(2);
    }
    let rom_path = if std::path::Path::new(&args[0]).is_file() {
        std::path::PathBuf::from(args.remove(0))
    } else {
        hp48_host::find_rom().unwrap_or_else(|| {
            eprintln!("No ROM: put the 48G/GX ROM into rom/ or name it with HP48_ROM (README.md).");
            std::process::exit(1);
        })
    };
    let rom = std::fs::read(&rom_path)
        .unwrap_or_else(|e| panic!("can't read {}: {e}", rom_path.display()));
    let mut hp = Hp48::new(&rom, 0).unwrap_or_else(|e| panic!("{}: {e:?}", rom_path.display()));
    let start = std::time::Instant::now();
    for step in args {
        if let Ok(seconds) = step.parse::<f64>() {
            run(&mut hp, seconds);
        } else if step == "show" {
            print_lcd(&hp);
        } else {
            let key = *Key::ALL
                .iter()
                .find(|k| format!("{k:?}") == step)
                .unwrap_or_else(|| panic!("no key {step}"));
            hp.key_event(key, true);
            run(&mut hp, 0.1);
            hp.key_event(key, false);
            run(&mut hp, 0.1);
        }
    }
    eprintln!(
        "{:?}, virtual {:.2} s, pc={:05X}, cycles={}, sleeping={}",
        start.elapsed(),
        hp.time() as f64 / TIME_PER_SECOND as f64,
        hp.pc(),
        hp.cycles(),
        hp.is_sleeping()
    );
    print_lcd(&hp);
}
