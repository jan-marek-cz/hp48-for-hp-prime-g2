//! Tools and tests for the emulator on the computer.
//!
//! [`reference`] is Emu48's own code, built from its C sources, to compare
//! the port with.

pub mod reference;

use std::path::PathBuf;

/// The ROM for the tests and tools: the file named by `HP48_ROM`, else the
/// first file in the `rom` folder next to `host` (but its README). `None` if there is none;
/// the ROM is HP's and is not part of the project.
pub fn find_rom() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HP48_ROM") {
        return Some(path.into());
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rom");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            path.is_file() && !name.starts_with('.') && !name.ends_with(".md")
        })
        .collect();
    files.sort();
    files.into_iter().next()
}

/// The ROM a nibble a byte, from a packed (512 KiB) or unpacked (1 MiB) file.
pub fn unpack_rom(rom: &[u8]) -> Vec<u8> {
    match rom.len() {
        0x80000 => rom
            .iter()
            .flat_map(|byte| [byte & 0xF, byte >> 4])
            .collect(),
        0x100000 => rom.to_vec(),
        len => panic!("a ROM has 512 KiB or 1 MiB, this one {len} bytes"),
    }
}
