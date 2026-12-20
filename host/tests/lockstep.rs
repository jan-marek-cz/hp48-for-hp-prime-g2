//! The port against Emu48's own code: both run the same steps, and their
//! whole state must be the same after every step.
//!
//! The tests need the ROM (see `hp48_host::find_rom`); without it they say
//! so and pass.

use std::collections::VecDeque;

use hp48_core::{Hp48, Key, State, TIME_PER_SECOND};
use hp48_host::reference::Reference;
use hp48_host::{find_rom, unpack_rom};

fn rom() -> Option<Vec<u8>> {
    let Some(path) = find_rom() else {
        eprintln!("no ROM: put one into hp48/rom or name it with HP48_ROM; test skipped");
        return None;
    };
    Some(unpack_rom(&std::fs::read(path).expect("ROM file")))
}

/// The lines of `{:#?}` that differ, with the field they belong to.
fn differences(port: &State, emu48: &State) -> String {
    let a = format!("{port:#?}");
    let b = format!("{emu48:#?}");
    let mut field = "";
    let mut out = String::new();
    for (x, y) in a.lines().zip(b.lines()) {
        if x.starts_with("    ") && !x.starts_with("     ") {
            field = x.trim();
        }
        if x != y {
            out += &format!(
                "  {field}\n    port:  {}\n    Emu48: {}\n",
                x.trim(),
                y.trim()
            );
        }
    }
    out
}

struct Pair {
    port: Hp48,
    emu48: Reference,
    steps: u64,
    /// The last program counters, for the report.
    trail: VecDeque<u32>,
}

impl Pair {
    fn new(rom: &[u8], card_kb: u32) -> Self {
        let port = Hp48::new(rom, card_kb).expect("ROM");
        let emu48 = Reference::new(rom, card_kb);
        let pair = Pair {
            port,
            emu48,
            steps: 0,
            trail: VecDeque::new(),
        };
        pair.check("at the start");
        pair.check_memory("at the start");
        pair
    }

    fn report(&self, what: &str, details: &str) -> ! {
        let trail: Vec<String> = self.trail.iter().map(|pc| format!("{pc:05X}")).collect();
        panic!(
            "{what}, step {}:\n{details}last program counters: {}",
            self.steps,
            trail.join(" ")
        );
    }

    fn check(&self, what: &str) {
        let (a, b) = (self.port.state(), self.emu48.state());
        if a != b {
            self.report(what, &differences(&a, &b));
        }
    }

    fn check_memory(&self, what: &str) {
        for write in [false, true] {
            let (a, b) = (self.port.map_entries(write), self.emu48.map_entries(write));
            if let Some(page) = (0..256).find(|&i| a[i] != b[i]) {
                let kind = if write { "write" } else { "read" };
                self.report(
                    what,
                    &format!(
                        "{kind} map, page {page:02X}: port {:?}, Emu48 {:?}\n",
                        a[page], b[page]
                    ),
                );
            }
        }
        for (name, a, b) in [
            ("RAM", self.port.ram(), self.emu48.ram()),
            ("card", self.port.card(), self.emu48.card()),
        ] {
            if let Some(i) = (0..a.len()).find(|&i| a[i] != b[i]) {
                self.report(
                    what,
                    &format!("{name} nibble {i:05X}: port {:X}, Emu48 {:X}\n", a[i], b[i]),
                );
            }
        }
    }

    fn step(&mut self) {
        if self.trail.len() == 24 {
            self.trail.pop_front();
        }
        self.trail.push_back(self.port.pc());
        self.port.step();
        self.emu48.step();
        self.steps += 1;
        self.check("after a step");
        if self.steps.is_multiple_of(4096) {
            self.check_memory("after a step");
        }
    }

    fn run(&mut self, seconds: f64) {
        let end = self.port.time() + (seconds * TIME_PER_SECOND as f64) as u64;
        while self.port.time() < end {
            self.step();
        }
        self.check_memory("after a run");
    }

    fn key(&mut self, key: Key, pressed: bool) {
        self.port.key_event(key, pressed);
        self.emu48.key_event(key, pressed);
        self.check(&format!(
            "after {key:?} {}",
            if pressed { "down" } else { "up" }
        ));
    }

    /// Press and release a key, as a person does.
    fn press(&mut self, key: Key) {
        self.key(key, true);
        self.run(0.1);
        self.key(key, false);
        self.run(0.2);
    }

    fn set_speed(&mut self, factor: u32) {
        self.port.set_speed(factor);
        self.emu48.set_speed(factor);
        self.check("after the speed change");
    }
}

/// Keys that use much of the ROM: menus, the stack, the editor, numbers,
/// a program, the clock, and a warm start (ON+C).
fn session(pair: &mut Pair) {
    use Key::*;
    pair.run(3.0);
    pair.press(F); // "Try To Recover Memory?" NO
    pair.run(1.0);
    for key in [
        Num1, Num2, Enter, Num3, Plus, Num2, Divide, Sin, Enter, Multiply, Inverse, Sqrt, Neg, Eex,
    ] {
        pair.press(key);
    }
    pair.press(Backspace);
    pair.press(Backspace);
    for key in [
        Mth, A, B, Nxt, Nxt, Prg, Cst, Var, Up, Up, Down, Left, Right,
    ] {
        pair.press(key);
    }
    pair.press(On); // cancel
    // a program « 2 * », run on 21: « 2 * » ENTER 21 ENTER SWAP EVAL
    pair.press(LeftShift);
    pair.press(Minus);
    for key in [Num2, Multiply, Enter, Num2, Num1, Enter, Right, Eval] {
        pair.press(key);
    }
    pair.run(1.0);
    // the clock on the display (TIME menu: right shift 9)
    pair.press(RightShift);
    pair.press(Num9);
    pair.run(3.0);
    pair.press(On);
    // warm start: ON and C together
    pair.key(On, true);
    pair.run(0.1);
    pair.key(C, true);
    pair.run(0.1);
    pair.key(C, false);
    pair.run(0.05);
    pair.key(On, false);
    pair.run(4.0);
    pair.press(Enter);
    pair.run(2.0);
}

#[test]
fn session_48g_plus() {
    let Some(rom) = rom() else { return };
    let mut pair = Pair::new(&rom, 0);
    session(&mut pair);
    eprintln!(
        "48G+: {} steps alike, {} cycles",
        pair.steps,
        pair.port.cycles()
    );
}

#[test]
fn session_48gx_with_card() {
    let Some(rom) = rom() else { return };
    let mut pair = Pair::new(&rom, 128);
    session(&mut pair);
    eprintln!(
        "48GX: {} steps alike, {} cycles",
        pair.steps,
        pair.port.cycles()
    );
}

#[test]
fn session_fast() {
    let Some(rom) = rom() else { return };
    let mut pair = Pair::new(&rom, 0);
    pair.set_speed(7);
    session(&mut pair);
    eprintln!(
        "speed 7: {} steps alike, {} cycles",
        pair.steps,
        pair.port.cycles()
    );
}

// ---- single opcodes from random states ----

/// xorshift64*, enough for test cases.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn nibble(&mut self) -> u8 {
        (self.next() >> 32) as u8 & 0xF
    }
    fn chance(&mut self, one_in: u64) -> bool {
        self.below(one_in) == 0
    }
}

/// Opcode starts to give the rare long opcodes their share.
const PREFIXES: &[&[u8]] = &[
    &[0x0],
    &[0x0, 0xE],
    &[0x1],
    &[0x1, 0x3],
    &[0x1, 0x4],
    &[0x1, 0x5],
    &[0x3],
    &[0x8],
    &[0x8, 0x0],
    &[0x8, 0x0, 0x8],
    &[0x8, 0x0, 0xB],
    &[0x8, 0x1],
    &[0x8, 0x1, 0x8],
    &[0x8, 0x1, 0x9],
    &[0x8, 0x1, 0xA],
    &[0x8, 0x1, 0xB],
    &[0x8, 0xA],
    &[0x8, 0xB],
    &[0x9],
    &[0xA],
    &[0xB],
    &[0xC],
    &[0xD],
    &[0xE],
    &[0xF],
];

/// Opcodes with a field code 8 to 14 (length 0), which Emu48 does not
/// handle (its loops run "forever" on a length of 0); the 48's ROM never
/// uses them.
fn undefined(i: &[u8]) -> bool {
    let bad = |f: u8| (8..=14).contains(&f);
    match i {
        [0x0, 0xE, f, ..] => bad(*f),
        [0x1, 0x5, x, a, ..] => *x < 8 && bad(*a),
        [0x8, 0x1, 0x8..=0xA, f, ..] => bad(*f),
        _ => false,
    }
}

fn random_opcode(rnd: &mut Random) -> [u8; 21] {
    loop {
        let mut i = [0u8; 21];
        i.iter_mut().for_each(|n| *n = rnd.nibble());
        if rnd.chance(2) {
            let prefix = PREFIXES[rnd.below(PREFIXES.len() as u64) as usize];
            i[..prefix.len()].copy_from_slice(prefix);
        }
        if !undefined(&i) {
            return i;
        }
    }
}

fn random_address(rnd: &mut Random, io_base: u32) -> u32 {
    match rnd.below(8) {
        0..=2 => 0x80000 + rnd.below(0x40000) as u32, // RAM in a 48G+ after the start
        3..=4 => {
            (io_base + rnd.below(0x40) as u32).wrapping_sub(if rnd.chance(4) { 16 } else { 0 })
        }
        _ => rnd.below(0x100000) as u32,
    }
}

fn randomize(s: &mut State, rnd: &mut Random) {
    let decimal = rnd.chance(4);
    for reg in s.r.iter_mut() {
        for n in reg.iter_mut() {
            *n = if decimal && !rnd.chance(16) {
                rnd.below(10) as u8
            } else {
                rnd.nibble()
            };
        }
    }
    s.mode_dec = decimal.into();
    s.p = rnd.nibble();
    s.carry = rnd.chance(2).into();
    for st in s.st.iter_mut() {
        *st = rnd.nibble();
    }
    s.hst = rnd.nibble();
    let io_base = s.io_base;
    s.d0 = random_address(rnd, io_base) & 0xFFFFF;
    s.d1 = random_address(rnd, io_base) & 0xFFFFF;
    for r in s.rstk.iter_mut() {
        *r = rnd.below(0x100000) as u32;
    }
    s.rstkp = rnd.below(8) as u32;
    if rnd.chance(2) {
        s.out = rnd.below(0x1000) as u16;
    }
    if rnd.chance(4) {
        s.in_ = rnd.next() as u16;
        for row in s.keyboard_row.iter_mut() {
            *row = rnd.below(64) as u8 & if rnd.chance(3) { 0xFF } else { 0 };
        }
        s.ir15x = if rnd.chance(8) { 0x8000 } else { 0 };
    }
    s.inte = (!rnd.chance(4)).into();
    s.intk = rnd.chance(2).into();
    s.intd = rnd.chance(4).into();
    s.soft_int = 0;
    s.interrupt = 0;
    s.shutdn = 0;
    s.sleeping = 0;
    s.shutdn_wake = 0;
    if rnd.chance(8) {
        // timers about to wrap
        s.t2 = rnd.below(4) as u32;
        s.t1 = rnd.nibble();
    }
    if rnd.chance(16) {
        s.kdn_cycles = (s.cycles as u32).wrapping_sub(rnd.below(4000) as u32);
    }
    if rnd.chance(8) {
        // other I/O register contents (UART, timers, display, cards ...)
        for _ in 0..1 + rnd.below(4) {
            s.io_ram[rnd.below(64) as usize] = rnd.nibble();
        }
    }
    // later, between two timer ticks (246 time units apart)
    s.time += rnd.below(TIME_PER_SECOND);
    s.next_tick = (s.time / 246 + 1) * 246;
}

/// Writes the opcode at a RAM address both map alike, and points PC to it.
fn place_opcode(pair: &mut Pair, s: &mut State, rnd: &mut Random, opcode: &[u8; 21]) -> bool {
    let read = pair.port.map_entries(false);
    let write = pair.port.map_entries(true);
    let ram_page = |page: usize| match (read[page], write[page]) {
        (hp48_core::MapEntry::Ram(a), hp48_core::MapEntry::Ram(b)) if a == b => Some(a),
        _ => None,
    };
    let pages: Vec<usize> = (0..256).filter(|&p| ram_page(p).is_some()).collect();
    if pages.is_empty() {
        return false;
    }
    let page = pages[rnd.below(pages.len() as u64) as usize];
    let pc = (page as u32) << 12 | rnd.below(0x1000) as u32;
    // the I/O registers cover RAM where they are configured
    let io = |d: u32| s.io_cfig != 0 && (d & 0xFFFC0) == s.io_base;
    for (k, &n) in opcode.iter().enumerate() {
        let d = (pc + k as u32) & 0xFFFFF;
        let Some(base) = ram_page((d >> 12) as usize) else {
            return k > 0;
        };
        if io(d) {
            return k > 0;
        }
        let at = (base + (d & 0xFFF)) as usize;
        pair.port.ram_mut()[at] = n;
        pair.emu48.ram_mut()[at] = n;
    }
    s.pc = pc;
    true
}

fn fuzz(card_kb: u32, cases: u64, seed: u64) {
    let Some(rom) = rom() else { return };
    let mut pair = Pair::new(&rom, card_kb);
    // a 48 that has started and waits for keys
    pair.run(3.0);
    pair.press(Key::F);
    pair.run(1.0);
    let base = pair.port.state();
    let base_ram = pair.port.ram().to_vec();
    let base_card = pair.port.card().to_vec();
    // HP48_FUZZ_SEED: other cases than the usual ones
    let seed = std::env::var("HP48_FUZZ_SEED")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(seed);
    let mut rnd = Random(seed | 1);
    // HP48_FUZZ_TRACE=1: name each case before it runs (to find a crash)
    let trace = std::env::var_os("HP48_FUZZ_TRACE").is_some();
    let mut done = 0;
    for case in 0..cases {
        // back to the start state
        pair.port.set_state(&base);
        pair.emu48.set_state(&base);
        pair.port.ram_mut().copy_from_slice(&base_ram);
        pair.emu48.ram_mut().copy_from_slice(&base_ram);
        pair.port.card_mut().copy_from_slice(&base_card);
        pair.emu48.card_mut().copy_from_slice(&base_card);
        let mut s = base;
        randomize(&mut s, &mut rnd);
        let opcode = random_opcode(&mut rnd);
        if !place_opcode(&mut pair, &mut s, &mut rnd, &opcode) {
            continue;
        }
        pair.port.set_state(&s);
        pair.emu48.set_state(&s);
        pair.check(&format!("case {case}: set up"));
        pair.trail.clear();
        let opcode_text: String = opcode.iter().map(|n| format!("{n:X}")).collect();
        let what = format!("case {case}, opcode {opcode_text} at {:05X}", s.pc);
        if trace {
            eprintln!("{what}");
        }
        pair.step();
        // then the interrupt or SHUTDN handling, but no next opcode (the
        // nibbles after this opcode may be undefined ones)
        for _ in 0..3 {
            let s = pair.port.state();
            if s.interrupt == 0 && s.sleeping == 0 {
                break;
            }
            pair.step();
        }
        pair.check_memory(&what);
        done += 1;
    }
    eprintln!("{done} opcodes alike");
}

#[test]
fn opcodes_48g_plus() {
    let cases = std::env::var("HP48_FUZZ_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(100_000);
    fuzz(0, cases, 0x486C_7573);
}

#[test]
fn opcodes_48gx_with_card() {
    let cases = std::env::var("HP48_FUZZ_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(100_000)
        / 4;
    fuzz(128, cases, 0x4758_4341_5244);
}
