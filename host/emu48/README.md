These are Emu48's own source files, unchanged, from
https://github.com/dgis/emu48android (app/src/main/cpp/core, commit
9807d454fdf2fbcc8b9894c8ad99df7195c1b1a3), Emu48 version 1.68+.
GPL-2.0-or-later, Copyright (C) 1995 Sebastien Carlier and Christoph Gießelink.

They are not part of the emulator: the tests build them, with the stand-in
headers in ../shim and the glue in ../reference.c, into the reference the
Rust port is compared with.
