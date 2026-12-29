# Changelog

All notable changes to this project are documented in this file.

The format is based on Keep a Changelog, and this project follows semantic versioning once releases begin.

## [Unreleased]

## [0.2.0] - 2026-12-29

### Added
- Basic FFI: `extern "C" { ... }` function declarations and calls.
- `defer` statements (including `defer { ... }` blocks) with LIFO execution.
- Basic module directives: `#using <...>` / `#from ...` parsing and `#using <io>` support.
- Basic local module file loading/merge via `#using "./file.qrx"`.
- Basic IO stream writes: `io.stderr <- ...` and `io.stdout <- ...`.
- Error-handling bootstrap syntax: `T name = expr else { ... }` for optional unwrapping (`!T` is parsed as a bootstrap alias for `?T`).
- Char literals (`'A'`, escapes).
- `volatile` variable storage/load/store behavior (basic).
- Inline assembly builtin `asm("...")` and `cpu.halt()` builtin.
- Attribute parsing for `#[no_mangle]`, `#[section("...")]`, and `#[packed]` (layout behavior is not fully implemented).
- `--freestanding` and `--target <triple>` CLI flags (initial codegen/compile path).
- `-s`/`--strip` flag to produce stripped binaries.
- Improved CLI help/error output (`--help`, `--version`, clearer error messages).
- M4 example (`examples/m4.qrx`) and M4 test coverage.
- M5 freestanding bootstrap: freestanding codegen path (no stdio/runtime declarations in freestanding mode), volatile loads/stores, inline `asm("...")`, and `cpu.halt()`.
- M5 atomics bootstrap: `atomic_load`, `atomic_store`, `atomic_add`, `atomic_sub`, `atomic_cas` (seq_cst).
- Kernel example (`examples/kernel/`) with multiboot boot stub + linker script; builds a QEMU-ready i386 ELF.
- M6 bootstrap: UDP socket example (`examples/udp.qrx`), matrix benchmark (`examples/matmul.qrx`), pthread thread example (`examples/thread.qrx`).
- M6 std modules (bootstrap): `std/net.qrx`, `std/alloc.qrx`, `std/core/simd.qrx` (`Vec4`, `dot`).
- Compiler support additions for M6: module resolution for `<...>` std paths, function-as-pointer value bootstrap, struct ABI/type fixes, integer cast truncation fix.
- Added `std/process.qrx` bootstrap module (`run`, `spawn`, `status`, `output`) for shell command execution and stdout capture.

### Changed
- `defer` now runs on scope exit (and on `return`) instead of only on `return`.
- README/docs updated for M4 features and current limitations.

### Notes
- M4 PRD criteria met (`io` and C FFI calls work). Local module file loading and bootstrap error handling are implemented.
- Namespace/alias module support added: `#using "file.qrx" as m` and `#from "file.qrx" using { name as alias }` (bootstrap resolution).
- `fail` statement added for bootstrap `!T/?T` error returns.
- Full `!T` error model (payload/binding/propagation) is still pending final spec.
- M5 bootstrap implemented: freestanding/volatile/asm/atomics and a buildable QEMU-ready kernel ELF. QEMU execution was not run in this environment (qemu not installed), but the kernel artifact builds successfully.
- M6 criteria met (bootstrap): UDP server/client roundtrip runs (`examples/udp.qrx`) and matrix benchmark runs (`examples/matmul.qrx`).

## [0.1.0] - 2026-12-28

### Added
- Initial `qorxc` compiler (Rust) that emits LLVM IR and links with `clang`.
- Lexer, parser, diagnostics with source spans, and code generation.
- Core language features: functions, integer/bool/str types, variables, arithmetic/comparisons/logic, control flow (`if`/`while`/`for`/`break`/`continue`).
- Pointers, structs, basic arrays/slices, and basic optionals (`?T`, `null`, `??`).
- `print`/`println` with string interpolation.
- Examples and test script for M1-M3 milestones.
