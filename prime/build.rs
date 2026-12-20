//! Puts the 48G/GX ROM into the program. The ROM is HP's and not part of the
//! project: the build takes the file named by `HP48_ROM`, else the first file
//! in `../rom/` (but README.md).

use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-env-changed=HP48_ROM");
    println!("cargo::rerun-if-changed=../rom");
    let rom = find_rom().unwrap_or_else(|| {
        panic!(
            "\n\nNo HP 48 ROM. Put the HP 48G/GX ROM file (revision R: gxrom-r, 512 KiB) into \
             hp48/rom/, or name it with HP48_ROM=path. README.md says where to get it.\n\n"
        )
    });
    println!("cargo::rerun-if-changed={}", rom.display());
    let bytes = std::fs::read(&rom).unwrap_or_else(|e| panic!("can't read {}: {e}", rom.display()));
    if bytes.len() != 0x80000 && bytes.len() != 0x100000 {
        panic!(
            "\n\n{} has {} bytes: a 48G/GX ROM has 524288 (packed) or 1048576.\n\n",
            rom.display(),
            bytes.len()
        );
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("rom.bin");
    std::fs::write(out, bytes).unwrap();
}

fn find_rom() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HP48_ROM") {
        return Some(path.into());
    }
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?).join("../rom");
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
