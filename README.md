<div align="center">

# Qorx

<p>A small compiled systems language. <code>qorxc</code> emits LLVM IR and uses <code>clang</code> to build native binaries.</p>
<p>One language for high-level apps, heavy computation, and kernels — with no GC and no hidden runtime.</p>

<p>
  <a href="https://opensource.org/licenses/MIT"><img src="https://img.shields.io/badge/license-MIT-green.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/version-v0.2.0-blue.svg" alt="Version: v0.2.0">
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

Rust (cargo) and clang 15 or newer.

## Quick start

```sh
cargo install --path .
qorxc run examples/hello.qrx
```

## Usage

```sh
qorxc run examples/hello.qrx           # compile and run
qorxc examples/hello.qrx               # compile only (outputs ./examples/hello and ./examples/hello.ll)
qorxc examples/hello.qrx -o hello      # set output name
qorxc examples/hello.qrx -o hello -s   # strip symbols
qorxc --help
```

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
- [ ] M8: generics, package manager, Windows, self-hosting
- [ ] M9-M10 (Phase 4): memory safety without GC/performance loss — ownership + `unsafe` boundary, then safe references/lifetimes/borrow checking

## Not yet

Richer module system semantics, fat slices, full casts/volatile semantics, richer atomics/memory-order API, full stdlib/runtime layers.

See [docs/ROADMAP.md](docs/ROADMAP.md) for the full living roadmap and criteria, [PRD.md](PRD.md) for the original design direction, and [CHANGELOG.md](CHANGELOG.md) for changes.

## License

[MIT](LICENSE)
