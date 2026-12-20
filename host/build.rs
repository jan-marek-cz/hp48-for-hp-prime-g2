//! Builds the reference: Emu48's core files (emu48/, unchanged) with the
//! stand-in headers (shim/) and the glue (reference.c).

fn main() {
    let files = [
        "emu48/opcodes.c",
        "emu48/fetch.c",
        "emu48/mops.c",
        "emu48/keyboard.c",
        "reference.c",
    ];
    cc::Build::new()
        .files(files)
        // the stand-ins first: Emu48's own pch.h and Emu48.h are Windows'
        .include("shim")
        .include("emu48")
        // 64 bit cycle counter, as Emu48's DLL version and the port
        .define("_USRDLL", None)
        .opt_level(2)
        .warnings(false)
        // as Rust's objects (else the linker warns of newer ones)
        .flag_if_supported("-mmacosx-version-min=11.0")
        .compile("emu48ref");
    for dir in ["emu48", "shim"] {
        println!("cargo::rerun-if-changed={dir}");
    }
    println!("cargo::rerun-if-changed=reference.c");
}
