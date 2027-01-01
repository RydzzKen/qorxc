<div align="center">

# Qorx

<p>A small compiled systems language. <code>qorxc</code> emits LLVM IR and uses <code>clang</code> to build native binaries.</p>
<p>One language for high-level apps, heavy computation, and kernels — with no GC and no hidden runtime.</p>

<p>
  <a href="https://opensource.org/licenses/MIT"><img src="https://img.shields.io/badge/license-MIT-green.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/version-v0.3.3-blue.svg" alt="Version: v0.3.3">
  <img src="https://img.shields.io/badge/status-early--stage-orange.svg" alt="Status: early stage">
  <img src="https://img.shields.io/badge/built_with-Rust-b7410e.svg" alt="Built with Rust">
  <img src="https://img.shields.io/badge/clang-15%2B-555555.svg" alt="Clang 15+">
</p>

<p>
  <a href="#quick-start">Quick start</a> •
  <a href="#usage">Usage</a> •
  <a href="docs/cheatsheet.md">Cheatsheet</a> •
  <a href="#supported-so-far">Features</a> •
  <a href="#roadmap">Roadmap</a> •
  <a href="README-id.md">Bahasa Indonesia</a>
</p>

</div>

## Requirements

- **To use a prebuilt binary:** `clang` 15+ (for compile/link), Linux x86_64/aarch64.
- **To build from source:** Rust (cargo) and `clang` 15+.

## Quick start

Install the prebuilt self-hosted binary (recommended, no Rust/Cargo):

```sh
curl -fsSL https://raw.githubusercontent.com/RydzzKen/qorxc/master/scripts/install.sh | bash
```

Create and run a small program:

```sh
printf 'fn main() -> i32 {\n    println "Hello, Qorx!"\n    return 0\n}\n' > hello.qrx
qorxc run hello.qrx
```

Build/install from source instead (from this repo):

```sh
cargo install --path .
qorxc run examples/hello.qrx
```

## Self-hosted compiler / global install

The Qorx-written compiler at `selfhost/src/compiler.qrx` is a drop-in `qorxc` (CLI/driver, package manager, std tooling, embedded std). Install it globally with:

```sh
bash scripts/install-selfhost.sh --prefix "$HOME/.local"
# installs $HOME/.local/bin/qorxc and $HOME/.local/share/qorx/std
```

The script accepts `--bootstrap <path>` (or `QORXC`), `--bindir <dir>`, `--no-std`, and `--fixed-point` (rebuild the compiler with itself before installing). Once `<prefix>/bin` is on `PATH`, the selfhost compiler works as the default `qorxc` from any directory.

## Usage

```sh
qorxc run examples/hello.qrx           # compile and run a file
qorxc examples/hello.qrx               # compile a file (outputs native binary and .ll)
qorxc examples/hello.qrx -o hello      # set output name
qorxc examples/hello.qrx -o hello -s   # strip symbols
qorxc examples/hello.qrx --release     # optimize (-O2)
qorxc examples/hello.qrx --target windows --emit-llvm  # emit Windows-target IR

qorxc new myapp                        # create a package
qorxc build                            # build current package (qorx.toml)
qorxc run                              # build and run current package
qorxc run --manifest-path path/to/qorx.toml -- arg1  # run from any directory
qorxc std list                         # list bundled std modules
qorxc std install --prefix "$HOME/.local"   # install std sources to disk
qorxc std which process                # show where a module resolves from
qorxc std paths                        # show searched std directories
qorxc upgrade --check                  # check for compiler updates
qorxc upgrade                          # upgrade to the latest release
qorxc --help
```

### `--target` targets

`--target <triple>` accepts a clang target triple (for example `i386-unknown-none` or `aarch64-unknown-linux-gnu`) or one of these aliases:

| Alias | Expands to |
|-------|------------|
| `windows`, `win64`, `windows-x64` | `x86_64-pc-windows-gnu` |
| `windows-msvc` | `x86_64-pc-windows-msvc` |
| `windows-x86` | `i686-pc-windows-gnu` |
| `windows-arm64`, `windows-aarch64` | `aarch64-pc-windows-gnu` |
| `linux` | `x86_64-unknown-linux-gnu` |

Without `--target`, the host triple comes from `clang -dumpmachine` (falling back to `x86_64-pc-linux-gnu`); with `--freestanding`, the default target is `i386-unknown-none`. Windows targets default to a `.exe` output name, while freestanding builds default to `.o`. The selfhost compiler implements the same aliases and default/fallback behavior.

Note that `linux` means `x86_64-unknown-linux-gnu` (glibc), not "native Linux": on ARM, Android/Termux, or musl hosts omit `--target` to use the host toolchain, or pass the matching host triple. Cross-linking a different Linux target requires that target's sysroot with its C runtime (`Scrt1.o`, `crti.o`), libc, and libgcc; otherwise use `--emit-llvm` or `--freestanding`.

## Example

```qorx
fn main() -> i32 {
    println "Hello, Qorx!"
    return 0
}
```

## Supported so far

- Functions, parameters, return values
- Types: `i32`, `i64`, `bool`, `str`, basic integer types
- Arithmetic, comparisons, boolean logic
- Control flow: `if`/`else if`/`else`, `while`, `for`, `break`, `continue`
- Pointers: `*T`, `&value`, dereference, pointer assignment
- Structs: definition, literals, field access (`.`), pointer field access (`->`)
- Arrays/slices (basic): `[N]T`, `[]T`, indexing, `buffer[:]`
- Optionals (basic): `?T`, `null`, `== null`/`!= null`, `??`
- FFI (basic): `extern "C" { ... }`
- `defer` (scope-exit, LIFO; also runs on `return`)
- Basic modules: `#using <io>`, local file imports `#using "./file.qrx"`, and `io.stderr`/`io.stdout` write via `<-`
- Error handling (`!T`): built-in `Error { code, message }`, `else err { ... }` error binding, `fail` with `Error` or integer shorthand, explicit `fail err` propagation, `!void`, defers on failure, informative `E120`-`E123` diagnostics
- Freestanding bootstrap: `--freestanding --target ...` (no OS runtime), `volatile`, inline `asm("...")`, `cpu.halt()`
- Atomics bootstrap: `atomic_load/store/add/sub/cas` (`seq_cst`)
- M6 bootstrap std/runtime examples: UDP sockets (`net` via extern C), pthread threads, `core/simd` (`Vec4`/`dot`), `alloc` (malloc/free)
- Process module bootstrap (`std/process.qrx`): `run`/`spawn`/`status`/`output`
- Bundled stdlib & module tooling: `qorxc std list/install/which/paths`, embedded `std/` works after `cargo install`, `QORX_STD_PATH` override, informative E201/E202 module diagnostics
- `std/stdio` (basic): buffer-based stdin helpers (`read_line`, `read_stdin`, `read_password`, `read_password_masked`, `prompt_line`, `prompt_password`)
- Generics (M8): monomorphized generic functions and structs (`fn id<T>(T x) -> T`, `struct Box<T> { T value }`), explicit type args (`id<i64>(1)`), and basic inference
- Package manager (M8 bootstrap): `qorxc new/init/build/run`, `qorx.toml` manifest, local path dependencies, transitive deps, and `qorx.lock`
- Self-hosted drop-in compiler (M8e): `selfhost/src/compiler.qrx` implements CLI/driver, package manager, std resolution/tooling (`std list/install/which/paths`, `QORX_STD_PATH`, embedded std), and global install via `scripts/install-selfhost.sh`
- Windows target support (M8 bootstrap): target aliases (`windows`, `windows-arm64`, etc.), clang `-target` forwarding, `.exe` output, freestanding Windows COFF objects
- Stdlib additions for self-hosting foundations: `std/fs.qrx`, `std/string.qrx`, `std/env.qrx`, `std/path.qrx`, and `std/buf.qrx` (file/string/env/path/byte-buffer helpers)
- `print`, `println`, and `{name}` interpolation

## Roadmap

- [x] M0-M3: bootstrap compiler, core language, pointers/structs/arrays/optionals
- [x] M4 (bootstrap): FFI, defer, basic `io`/C calls (criteria met)
- [x] M4 (core): basic local module file loading (`#using "./file.qrx"`)
- [x] M4 (continued): namespace/alias modules (`as`, `#from ... using { ... }`) and bootstrap `fail` for `!T`
- [x] M4 final: full `!T` error model (payload binding, propagation, `!void`, defers on fail, diagnostics)
- [x] M5 (bootstrap): `--freestanding`, volatile, atomics, asm; kernel ELF builds (QEMU-ready)
- [x] M6 (bootstrap): `net` (UDP via extern C), `thread` (pthread), SIMD (`core/simd` Vec4/dot), `alloc` (malloc/free)
- [x] M7: bundled std/module resolution, auto-install tooling (`qorxc std list/install/which/paths`), informative module errors
- [x] M8: generics, package manager bootstrap, Windows target bootstrap, self-hosting M8d1-M8d5 bootstrap complete, and M8e selfhost drop-in/global install (CLI/driver, package manager, std tooling/embedded std, installer)
- [ ] M9-M10 (Phase 4): memory safety without GC/performance loss — ownership + `unsafe` boundary, then safe references/lifetimes/borrow checking

## Not yet

Richer module system semantics, fat slices, full casts/volatile semantics, richer atomics/memory-order API, full stdlib/runtime layers.

See [docs/ROADMAP.md](docs/ROADMAP.md) for the full living roadmap and criteria, [docs/archive/PRD.md](docs/archive/PRD.md) for the archived original design draft, and [CHANGELOG.md](CHANGELOG.md) for changes.

## License

[MIT](LICENSE)
