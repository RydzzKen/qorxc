# Qorx Roadmap

This is the living roadmap for Qorx (`qorxc`, `.qrx`).
[PRD.md](../PRD.md) holds the original design rationale and open decisions; this file tracks milestones and what is actually implemented.

## Direction

Qorx targets high-level application code, heavy computation, and bare-metal kernels with one compiled language.

- No garbage collector and no hidden runtime.
- Memory safety without sacrificing performance and without requiring a garbage collector (long-term goal, delivered incrementally).
- Clear, precise diagnostics.
- Freestanding/kernel support as a first-class target.
- LLVM IR + `clang` native builds.

## Status legend

- `[x]` done / bootstrap complete
- `[~]` partial / bootstrap with known gaps
- `[ ]` planned

## Phase 0 — Bootstrap compiler

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| M0 | Lexer, spans, basic diagnostics | All examples in the design document tokenize | `[x]` |
| M1 | Parser, minimal type checking, codegen | `fn main() -> i32 { return 0 }` builds into a binary | `[x]` |

## Phase 1 — Core language

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| M2 | Variables, functions, control flow, `println` | FizzBuzz runs on Linux and Termux | `[x]` |
| M3 | Pointers, structs, arrays, slices, optionals | Null-safety tests pass | `[x]` |

## Phase 2 — Systems and interoperability

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| M4 | Modules, FFI, `defer`, error handling | `io` and C FFI calls work; `!T` errors are bound/propagated safely | `[x]` |
| M5 | `--freestanding`, `volatile`, atomics, `asm` | Kernel prints text in QEMU | `[x]` bootstrap |

M4 includes local module loading (`#using "./file.qrx"`), namespace/alias modules, the `io`/FFI path, and the full `!T` error model: `?T` and `!T` are distinct types, `Error { code, message }` is built in, callers handle fallible results with `else` / `else err { ... }`, errors propagate explicitly with `fail err`, `!void` is supported, defers run on failure, and misuses produce `E120`-`E123` diagnostics with `= help:` notes.

## Phase 3 — Ecosystem

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| M6 | `net`, `thread`, SIMD, `alloc` | UDP server and matrix benchmark run | `[x]` bootstrap |
| M7 | Std/module resolution and automatic installation (`qorxc` + `std/`), distribution tooling | `#using <...>` works after install without manual copying | `[x]` |
| M8 | Generics, package manager, Windows, self-hosting | Redesigned after M6 | `[ ]` |

M6 bootstrap ships `std/net.qrx`, `std/alloc.qrx`, `std/core/simd.qrx`, and `std/process.qrx` with examples. APIs may become method-based/lower-level later.

M7 ships embedded stdlib (`build.rs` bundles `std/` into `qorxc`), `qorxc std list/install/which/paths`, `QORX_STD_PATH`, and informative `E201`/`E202` module diagnostics.

## Phase 4 — Memory safety and ownership (planned)

**Goal: memory safety without sacrificing performance and without requiring a garbage collector.**

This is the Rust-inspired direction for Qorx: compile-time safety with zero/cost-equivalent runtime overhead, while preserving raw-pointer escape hatches for FFI, MMIO, and kernels.

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| M9 | Ownership and `unsafe` boundary: move/drop semantics for resources, explicit `unsafe` for raw pointers/FFI/MMIO, safe buffers/slices | Safe buffers/files release resources without GC; FFI/kernel code still works through explicit `unsafe` | `[ ]` |
| M10 | Safe references, lifetimes, and borrow checking (`&T` / `&mut T`, aliasing rules, borrow checker subset to full) | Use-after-free, double-free, and mutable-aliasing bugs are rejected at compile time with zero runtime cost | `[ ]` |

Current safety foundation already present: non-null `*T`, explicit `?*T`, optional checks, `defer`, explicit FFI, and `volatile`/atomics.

Open design decisions:
- How strict the ownership/aliasing model should be, and how much ergonomics/lifetime inference to support.
- Interaction between ownership, generics/collections (M8), and `unsafe` APIs in `std`.
- Whether basic ownership/move rules should land earlier alongside M8 generics/collections, before the full borrow checker in Phase 4.

## Related documents

- [PRD.md](../PRD.md) — original design draft and open decisions (temporary; may be archived/removed later).
- [README.md](../README.md) — project overview and quick start.
- [docs/cheatsheet.md](cheatsheet.md) — implemented language subset reference.
- [CHANGELOG.md](../CHANGELOG.md) — change history.
