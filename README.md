# HP 48G+ for the HP Prime G2

An HP 48G+ emulator that runs on the HP Prime G2 by itself, with no operating
system, on the [hp-prime-g2](https://github.com/jan-marek-cz/rust-sdk-hp-prime-g2) framework. The 48 is a port of
the HP 48GX emulation in Emu48 (version 1.68+, as in
[emu48android](https://github.com/dgis/emu48android)) to Rust.

The 48's LCD is shown at twice its size, with its annunciators above it and a
short key legend below. The Help key shows all keys and the speed setting.

## Status

- **The emulator core** (`core/`) behaves exactly as Emu48. The tests run
  Emu48's own C code next to it and compare the whole state after every
  step. This covers the 48 starting, menus, a program, the clock and a warm
  start (15 million steps), and 2.25 million random single instructions.
- **The calculator program** (`prime/`) has so far only run on the computer.
  There, its own code drew the screens with the framework's screen and clock
  replaced. It has not run on a real Prime yet.

## What you need

- Everything from the [framework's README](https://github.com/jan-marek-cz/rust-sdk-hp-prime-g2), "Running an example": rustup, `uuu`,
  and the calculator in recovery mode.
- **The 48's ROM.** It is HP's and is not part of this project. hpcalc.org
  offers the HP 48GX ROM, revision R, with HP's permission ("HP graciously
  began allowing this to be downloaded in mid-2000"):
  [hpcalc.org/details/4368](https://www.hpcalc.org/details/4368), the file is
  [gxrom-r.zip](https://www.hpcalc.org/hp48/pc/emulators/gxrom-r.zip).
  The 48G+ uses the same ROM. Unzip it and put the file (`gxrom-r`, 512 KiB)
  into `rom/`, or name it with `HP48_ROM=/path/to/gxrom-r`. The build puts it
  into the program; `rom/` is ignored by git.

## Running it

```sh
cd prime
cargo run --release
```

This uploads the program to the calculator's RAM, as the framework's
examples do. Nothing is written to the flash. `prime install` (see the
framework's README) can put it into the flash; the image has about 650 KiB,
so it takes 6 blocks of 128 KiB.

The 48 starts as after a memory reset: "Try To Recover Memory?". Press LOG
(the 48's F, under "NO"), or touch "NO".

## Keys

Keys with the same label are the same key: digits, `.`, `+ - × ÷`, Space,
Enter, `+/-`, EEX, SIN, COS, TAN, the arrows, Backspace (←) and ALPHA (α). The
others:

| Prime | 48 | | Prime | 48 |
|---|---|---|---|---|
| Vars | A | | Num | ' |
| Toolbox | B | | View | STO |
| Template | C | | CAS | EVAL |
| x,t,θ,n | D | | x² | √x |
| a b/c | E | | x^y | y^x |
| LOG | F | | LN | 1/x |
| Apps | MTH | | ( ) | DEL |
| Symb | PRG | | Shift | left shift (◀) |
| Plot | CST | | , | right shift (▶) |
| Home | VAR | | On, Esc | ON |
| Menu | NXT | | Help | this program's help |

- **A to F** also work by touching the menu labels at the bottom of the 48's
  screen.
- **Turning the 48 off:** `,` (right shift), then On. On turns it on again.
  While the 48 is off, the backlight is off. The Prime keeps running: the
  48's memory is kept.
- **Turning the Prime off:** on the help screen (Help), Shift, then On.
  Elsewhere Shift and On belong to the 48 (ON+C, ON+A+F, ...).
- Holding Esc while the calculator starts leads to recovery mode, as in every
  program made with the framework.

## Help screen

Help shows all keys and the speed: the keys 1, 2, 4 and 8 let the 48's
processor run that many times faster, and 0 as fast as the Prime can. The
48's clock and timers keep their real speed. When the Prime can't keep up,
"too slow" shows at the bottom right and the 48's time falls behind.
Help or Esc goes back to the 48.

## What the emulated 48 doesn't have

- **Its memory is lost when the Prime turns off or restarts.** It lives in the
  Prime's RAM only. (Keeping it in the flash would mean writing the flash
  regularly; that is not done.)
- No serial port and no infrared: the 48 sees a port with nothing connected.
- No sound: the red LED lights up while the 48 beeps.
- Its clock starts at the 48's own start date, not at the Prime's time.
- No cards: the 48G+ has 128 KB of RAM and no card slots.

## The parts

- `core/`: the emulator, `no_std`. The CPU, memory controller, I/O registers,
  timers and keyboard follow Emu48's code closely; the comments name the Emu48
  function each part comes from. Time is virtual (CPU cycles), so a run is
  the same every time; the program around keeps it in step with real time.
- `prime/`: the calculator program. `app.rs` decides what keys, time and screen
  do, `emulator.rs` runs the 48 in real time, `keymap.rs` maps the keys,
  `screen.rs` draws, and `main.rs` connects it to the hardware.
- `host/`: on the computer. A command-line tool that runs the 48 and prints
  its LCD, and the tests. `host/emu48/` holds unchanged Emu48 source files.
  `host/reference.c` is the glue that builds them into the reference: timers,
  line counter, serial port and engine loop as the port has them.
- `rom/`: your ROM file.

## Tests on the computer

```sh
cargo test                      # needs the ROM; about 20 s
HP48_FUZZ_CASES=1000000 HP48_FUZZ_SEED=7 cargo test opcodes
cargo run --release -p hp48-host -- rom/gxrom-r 3 F 3 Num1 Num2 Enter show
```

The tests are optimized but keep Rust's overflow checks, which found a jump
that C wraps silently. The command-line tool takes seconds to run, key names of `hp48_core::Key`
(each pressed for 0.1 s) and `show`.

The random instructions avoid encodings that no 48 ROM uses and that Emu48
doesn't handle (field codes 8 to 14 in a few opcodes): with those, Emu48's
loops run past their buffers.

## Licenses

GPL-2.0-or-later, see `LICENSE`, as Emu48, from which the emulator is
derived: Emu48 is Copyright (C) 1995 Sebastien Carlier and, from 1998 on,
Christoph Gießelink (the years differ from file to file). The files in `host/emu48/` are Emu48's, unchanged, from
[emu48android](https://github.com/dgis/emu48android) (commit `9807d454`).
The hp-prime-g2 framework is a separate project under the MIT license, used
as a library: the build takes it from [GitHub](https://github.com/jan-marek-cz/rust-sdk-hp-prime-g2), at the commit in
`prime/Cargo.lock` (`cargo update` takes the newest).

HP, HP 48 and HP Prime are trademarks of HP. This project is not affiliated
with HP. The ROM is HP's and is not distributed with it.
