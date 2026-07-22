# tinycc-rs

A self-contained, C-free C compiler in safe Rust, born as an incremental
migration of [TinyCC](https://repo.or.cz/tinycc.git). `tinycc-rs` preprocesses
and parses C, generates x86-64 machine code, emits Linux ELF executables or
relocatable objects, and supplies its runtime directly from Rust-generated code
and Linux system calls. It never invokes TinyCC, a system C compiler, assembler,
linker, or C runtime. `tcc-coverage` is the all-Rust implementation of TinyCC's
coverage-report writer.

The compatibility suite covers broad TinyCC behavior including macro expansion,
the C type system, aggregates and designated initializers, floating point, varargs,
atomics, TLS, constructors, cleanup attributes, computed goto, GNU `asm goto`,
file-scope assembly forms, object emission, and multi-translation-unit compilation,
validated against the upstream TinyCC test programs vendored in `upstream/`.
The compiler currently targets x86-64 Linux.

## Usage

```sh
cargo build --release                      # binaries in target/release/
tinycc-rs demo.c -o demo                   # compile to a native ELF executable
tinycc-rs -run demo.c                      # compile and execute in one step
tinycc-rs -E demo.c                        # preprocess only
tinycc-rs -c demo.c                        # emit an ELF relocatable object
```

The driver also supports command-line macro definitions (`-D`, `-U`), include
and static-library search paths (`-I`, `-L`, `-l`), `-std=`, `-pthread`, and
all-Rust linking of mixed C source, ELF object, and `ar` archive inputs.

## Development

```sh
cargo test --workspace                     # full suite (execution tests need x86-64 Linux)
cargo clippy --workspace --all-targets
cargo fmt --check
```

## Status

The migration is still active. Remaining work includes general external ELF object,
archive, and shared-library linking; complete runtime and debug/coverage behavior;
unimplemented GNU/target-specific assembly forms; wider command-line compatibility;
and non-x86-64/other operating-system backends.

## License

LGPL-2.0-or-later, the same license as TinyCC (see `COPYING`). The programs
under `upstream/tests/tests2/` are vendored unmodified from the TinyCC source
tree and remain under its license.
