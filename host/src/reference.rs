//! Emu48's own CPU, memory, I/O and keyboard code, built by build.rs from
//! `emu48/` with the glue in `reference.c`, as the reference for the port.
//!
//! The C code keeps its state in global variables: there is one reference at
//! a time ([`Reference::new`] waits for the last one to go).

use std::sync::{Mutex, MutexGuard};

use hp48_core::{Key, MapEntry, State};

unsafe extern "C" {
    fn ref_new(rom: *const u8, card_kb: u32) -> i32;
    fn ref_step();
    fn ref_set_speed(factor: u32);
    fn ref_key(out: u32, input: u32, pressed: i32);
    fn ref_state_layout(out: *mut u32);
    fn ref_get_state(state: *mut State);
    fn ref_set_state(state: *const State);
    fn ref_ram() -> *mut u8;
    fn ref_card() -> *mut u8;
    fn ref_map_entry(write: i32, page: u32, kind: *mut u32, offset: *mut u32);
}

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Emu48 running a 48GX (with a RAM card in port 1) or a 48G+ (without).
pub struct Reference {
    _only_one: MutexGuard<'static, ()>,
    card_kb: u32,
}

const RAM_NIBBLES: usize = 128 * 2048;

impl Reference {
    /// `rom`: the ROM a nibble a byte (1 MiB).
    pub fn new(rom: &[u8], card_kb: u32) -> Self {
        assert_eq!(rom.len(), 0x100000, "the ROM a nibble a byte");
        let only_one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let mut layout = [0u32; 4];
        unsafe { ref_state_layout(layout.as_mut_ptr()) };
        assert_eq!(
            layout,
            [
                size_of::<State>() as u32,
                std::mem::offset_of!(State, r) as u32,
                std::mem::offset_of!(State, io_ram) as u32,
                std::mem::offset_of!(State, rx_buffer) as u32,
            ],
            "State in reference.c and in the core differ"
        );
        unsafe { ref_new(rom.as_ptr(), card_kb) };
        Reference {
            _only_one: only_one,
            card_kb,
        }
    }

    pub fn step(&mut self) {
        unsafe { ref_step() }
    }

    pub fn set_speed(&mut self, factor: u32) {
        unsafe { ref_set_speed(factor) }
    }

    pub fn key_event(&mut self, key: Key, pressed: bool) {
        let (out, input) = key.out_in();
        unsafe { ref_key(out.into(), input.into(), pressed.into()) }
    }

    pub fn state(&self) -> State {
        let mut state = std::mem::MaybeUninit::<State>::zeroed();
        unsafe {
            ref_get_state(state.as_mut_ptr());
            state.assume_init()
        }
    }

    pub fn set_state(&mut self, state: &State) {
        unsafe { ref_set_state(state) }
    }

    pub fn ram(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(ref_ram(), RAM_NIBBLES) }
    }

    pub fn ram_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(ref_ram(), RAM_NIBBLES) }
    }

    pub fn card(&self) -> &[u8] {
        if self.card_kb == 0 {
            return &[];
        }
        unsafe { std::slice::from_raw_parts(ref_card(), self.card_kb as usize * 2048) }
    }

    pub fn card_mut(&mut self) -> &mut [u8] {
        if self.card_kb == 0 {
            return &mut [];
        }
        unsafe { std::slice::from_raw_parts_mut(ref_card(), self.card_kb as usize * 2048) }
    }

    /// Where the 256 pages point to, as [`hp48_core::Hp48::map_entries`].
    pub fn map_entries(&self, write: bool) -> [MapEntry; 256] {
        std::array::from_fn(|page| {
            let (mut kind, mut offset) = (0u32, 0u32);
            unsafe { ref_map_entry(write.into(), page as u32, &mut kind, &mut offset) };
            match kind {
                0 => MapEntry::Unmapped,
                1 => MapEntry::Rom(offset),
                2 => MapEntry::Ram(offset),
                3 => MapEntry::Card(offset),
                _ => panic!("page {page:02X} of Emu48 points outside its memory"),
            }
        })
    }
}
