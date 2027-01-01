# Qorx Roadmap

This is the living roadmap for Qorx (`qorxc`, `.qrx`).
[docs/archive/PRD.md](archive/PRD.md) holds the archived original design rationale and open decisions; this file tracks milestones and what is actually implemented.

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
| M8a | Generics (monomorphized functions/structs, explicit type args, basic inference) | Generic functions/structs compile and run with clear diagnostics | `[x]` bootstrap |
| M8b | Package manager (local path deps, lockfile, `qorxc new/init/build/run`) | A multi-package app builds/runs with transitive path deps and `qorx.lock` | `[x]` bootstrap |
| M8c | Windows target support | Windows-target IR/objects build; hosted binaries link when mingw-w64 is installed | `[x]` bootstrap |
| M8d1 | Self-hosting foundations (stdlib/compiler utilities) | `std/fs`, `std/string`, path/env/process helpers, and growable byte buffer utilities are usable for compiler code | `[x]` bootstrap |
| M8d2 | Language/stdlib prerequisites for compiler code | Enums/match (or equivalent tagged unions), collections/maps, and richer string/byte APIs needed by compiler data structures | `[x]` bootstrap |
| M8d3 | Self-hosted frontend prototype | Lexer + parser written in Qorx can parse a compiler subset and emit diagnostics/AST dumps | `[x]` |
| M8d4 | Self-hosted codegen/driver bootstrap | Qorx-written compiler subset can emit LLVM IR and drive clang for simple programs | `[x]` bootstrap |
| M8d5 | Full self-host | Qorx-written compiler can build the current compiler and pass the test suite | `[x]` bootstrap (A-F5 done) |
| M8e | Self-host compiler drop-in and global install (split E1-E4) | Self-hosted compiler reaches CLI/workflow parity for applicable `qorxc` use cases, can compile/run Qorx projects from any directory, and is installable as a global default compiler | `[x]` bootstrap (E1-E4 done) |

M6 bootstrap ships `std/net.qrx`, `std/alloc.qrx`, `std/core/simd.qrx`, and `std/process.qrx` with examples. APIs may become method-based/lower-level later.

M7 ships embedded stdlib (`build.rs` bundles `std/` into `qorxc`), `qorxc std list/install/which/paths`, `QORX_STD_PATH`, and informative `E201`/`E202` module diagnostics.

M8a ships monomorphized generic functions and structs, explicit type arguments, basic inference, nested generic args, and diagnostics (`E130`-`E133`).

M8b ships `qorx.toml`, local path dependencies (including transitive resolution), `qorx.lock`, package-root module resolution, and `qorxc new/init/build/run`.

M8c ships target aliases (`windows`/`win64`/`windows-x86`/`windows-arm64`/`linux`), clang `-target` forwarding, `.exe` output for Windows targets, freestanding Windows COFF object generation, and mingw-w64 sysroot/libgcc auto-detection for hosted Windows linking. Hosted Windows PE linking is covered by a guarded CI/test when mingw-w64 is available.

M8d (self-hosting) is split into stages:
- M8d1 foundations (bootstrap complete): `std/fs.qrx`, `std/string.qrx`, `std/env.qrx`, `std/path.qrx`, and `std/buf.qrx` provide file read/write/remove, path basename/dirname/join, env/process helpers, growable `ByteBuf` (including `push_i64`), argv/argc helpers (`args_load`, `argc`, `argv`, `args_free`), and file metadata (`exists`, `is_file`, `is_dir`, `file_size`, `file_info`).
- M8d2 prerequisites (bootstrap complete): C-like `enum` + `match`, enum payloads with match binding (`Variant(x)`), `match` ergonomics (or-patterns `A | B` and integer ranges `a..=b` / `a..b` in both `qorxc` and the selfhost compiler), `sizeof/alignof`, generic `std/vec.qrx` (`pop`, `clear`, and reserve/push/get/set/len), `std/map.qrx` (`StrMapI64` and `StrMapPtr` with remove/clear/value-at), and richer compiler-oriented `std/string` helpers (`index_of`, `substr`, `find_byte_from`, `count_byte`, `is_alpha_byte`, `is_digit_byte`, `is_alnum_byte`).
- M8d3 frontend prototype: `selfhost/src/main.qrx` implements a lexer + recursive-descent parser in Qorx for a compiler subset (fn/struct/enum/extern/using/let/if/while/match/expr basics), emits AST dumps + diagnostics, and self-parses to `== OK ==`.
- M8d4 split (bootstrap codegen/driver in Qorx, `selfhost/src/compiler.qrx`):
  - [x] **M8d4-A**: minimal codegen+driver (`fn main`, `print/println` string/int, `return`, emit LLVM IR, drive `clang`)
  - [x] **M8d4-B**: locals/assignment/arithmetic/comparisons + control flow + functions/calls/recursion
  - [x] **M8d4-C**: `extern "C"` declarations/calls (string/pointer boundary) + basic `struct` (literal, field read/write)
  - [x] **M8d4-D**: pointer/byte ops, arrays/indexing, globals, more string/IO/runtime calls for tool-like programs (bootstrap subset)
  - [x] **M8d4-E**: enums/match, modules/imports, richer types/casts/signatures needed by compiler code (bootstrap subset)
  - [x] **M8d4-F**: compile real compiler-subset programs end-to-end (bootstrap gate before M8d5)
- M8d4 notes:
  - M8d4 is complete as a bootstrap: the selfhost compiler implements A-F and its subset tests cover LLVM IR emission/clang driving, arrays/pointers/byte ops/globals, casts, enums/match, and local module imports; M8d5 later extended the same compiler to full typed codegen/self-host parity.
  - M8d4-E covers bootstrap-level enum ordinals/payload match, module imports/aliases, casts, and richer decl/extern signatures; the remaining full-parity work is tracked under M8d5.
  - M8d4-F gate is satisfied: the selfhost compiler builds and runs real compiler-subset programs including the mini-lexer; full self-hosting is tracked under M8d5.
- M8d4 codegen/driver bootstrap: emit LLVM IR and invoke clang from Qorx.
- M8d5 split (full self-host):
  - [x] **M8d5-A**: Qorx-written frontend parity for compiler-needed syntax (lexer/parser/AST, diagnostics baseline)
  - [x] **M8d5-B**: semantic/name resolution + type system core in Qorx (bootstrap subset)
  - [x] **M8d5-C**: LLVM codegen parity in Qorx for required features (struct/enum/match/ptr/arrays/slices/casts/calls/extern)
  - [x] **M8d5-D**: driver/CLI/module-import/file IO/build flow parity (can build multi-file Qorx projects)
  - [x] **M8d5-E**: bootstrap compile of Qorx compiler source with Qorx compiler (self-build succeeds)
  - [x] **M8d5-F1**: core language/codegen parity (scalars/unsigned/casts, operators, control flow, functions/recursion, structs/arrays/slices/pointers/strings, defer, println/builtins); selfhost compiler passes M2/M3/M4 core tests
  - [x] **M8d5-F2**: full error model and diagnostics parity (`?T`/`!T`, `else`/`else err`, `fail`/propagation, defer-on-failure, E120-E123 with help notes); passes M4 error-model/diagnostic tests
  - [x] **M8d5-F3**: modules/FFI/runtime/target parity (`#using`/`#from`, std/package resolution, extern ABI/variadic, freestanding, atomics, SIMD, thread/process/net, Windows target); passes M4 module + M5-M7 tests
  - [x] **M8d5-F4**: generics and CLI/tooling parity (monomorphized generic functions/structs, explicit/inferred type args, nested generics, E130-E133; driver/package commands used by tests); passes M8 generics/package/target and selfhost driver tests
  - [x] **M8d5-F5**: full self-host test-suite stabilization (entire `tests/run.sh` passes with the selfhost compiler where applicable, fixed-point self-build remains stable, regressions fixed, docs/changelog updated)
- M8d5 notes:
  - M8d5-A is bootstrap frontend parity: selfhost parser accepts all current repo `.qrx` syntax (generics, for/else-if/match/loop, defer/fail/break/continue, `%`/compound-assign, `!T`/slice/generic types, variadic extern, use/import/module/const/static/global) and emits structured parse events with line diagnostics.
  - M8d5-B started: selfhost compiler now has a pre-codegen semantic pass (symbol collection for fn/extern/struct/enum/alias, duplicate fn/struct/enum detection, direct-call arity checks for known user/extern functions, unknown direct-call detection with builtin/extern allowlist, basic void-return-value check, per-function param/local scope tracking for let and typed local declarations).
  - M8d5-C: selfhost codegen now uses typed local metadata and real byte layouts for structs/arrays/payload enums, field/arrow/index/slice access, by-value aggregate calls/returns (hidden sret), typed integer casts, compound assignment/logical operators, enum/match payload bindings, and C ABI mapping for extern declarations/calls (ptr/i8/i16/i32/i64/void, variadic arguments).
  - M8d5-D: selfhost compiler now has a minimal driver/CLI (`run`, `-o`, `--emit-llvm`, `--target`, `--freestanding`, `--release/--strip`) with `/proc/self/cmdline` parsing plus env fallback, merges local/stdlib modules (`#using`/`#from`, aliases, transitive imports, `QORX_STD_PATH`/`std/` resolution) before sem/codegen, and emits deterministic `.ll` output next to the output base.
  - M8d5-E: bootstrap self-build works: the selfhost compiler compiles `selfhost/src/compiler.qrx` into a working second-generation compiler binary. Bootstrap fixes included struct field alignment/layout, branch-local aggregate storage redeclaration, `{{`/`}}` string escapes, `break`/`continue` control-flow branches, duplicate extern declaration dedup, semantic arity counting around nested brackets, and faster compiler parsing.
  - M8d5-F1: selfhost codegen core parity: C-style `for` loops with `continue` targeting the step label, `??` null coalescing, `println`/`print` string interpolation with escaped braces, scoped `defer` tracking (LIFO on scope exit, return, break, and continue), and optional `else` handlers; selfhost now passes the M2/M3/M4 core language tests.
  - M8d5-F2: selfhost error-model parity: `?T`/`!T` are preserved as distinct parsed types; built-in `Error { code, message }` layout/fields; hidden-sret fallible result ABI for `!T`/`!void`; `else`/`else err` handlers on declarations and call statements; explicit `fail` payloads, integer shorthand, and `fail err` propagation; defers on failure; and `E120`-`E123` diagnostics with help notes on stderr and nonzero exits.
  - M8d5-F3: selfhost module/FFI/runtime/target parity: builtin module resolution for `io`/`core/*`, `io.stderr`/`io.stdout` ` <- ` write lowering, atomics (`atomic_load/store/add/sub/cas`), function pointers as values, `#[packed]` struct layout + attribute skipping, `volatile` local decl parsing, `cpu.halt()`/`asm()` builtin handling, and target-triple IR emission for freestanding/targeted builds.
  - M8d5-F4: selfhost generics parity: pre-codegen monomorphization for generic structs/functions, explicit type args, basic inference for calls/literals/ident types, nested generic args, and E130/E131/E133 diagnostics.
  - M8d5-F5: stabilization/fixed-point: full `tests/run.sh` passes, and self-build fixed point is verified (gen1 -> gen2 -> gen3, with gen3 compiling a smoke program).
  - M8d5-F is split into F1-F5: core language/codegen parity, error/diagnostics parity, modules/FFI/runtime/target parity, generics/CLI parity, and full self-host test-suite stabilization/fixed-point.
  - This is a large milestone; B-E are bootstrap/capability work, F1-F5 are the full self-host parity and stabilization loop.
- M8e split (self-host compiler drop-in and global install):
  - [x] **M8e-E1**: CLI/driver parity in the selfhost compiler (option validation, command dispatch, help/version, output defaults and extension checks, exit-code and direct file compile/run behavior, env fallback).
  - [x] **M8e-E2**: package manager in Qorx (minimal `qorx.toml` parser, transitive path dependencies, cycle/duplicate-path checks, deterministic `qorx.lock`, `new`/`init`/`build`/`run`, `--manifest-path` from any directory, package-root module resolution via `QORX_PKG_ROOTS`).
  - [x] **M8e-E3**: std resolution/tooling parity (`std list/install/which/paths`, `QORX_STD_PATH`, search from any cwd and bundled layout).
  - [x] **M8e-E4**: global install/drop-in packaging.
- M8e notes:
  - E1: `selfhost/src/compiler.qrx` now reads `/proc/self/cmdline` and validates options like `qorxc` (`--help`, `--version`, `-o`, `--target`, `--freestanding`, `--emit-llvm`, `--release`, `--strip`), reports missing/unknown options and wrong file extensions on stderr with nonzero exits, derives host target triples from `clang -dumpmachine`, preserves `QORX_SELFHOST_INPUT`/`QORX_SELFHOST_OUT` fallback for existing tests, propagates program exit codes, and chooses default outputs (`.o` freestanding, `.exe` Windows, base name otherwise).
  - E2: the selfhost compiler now implements the package manager in Qorx: `qorxc new/init/build/run`, inline-table and `[dependencies.<name>]` path manifests, transitive path dependency plans, dependency name/path/cycle validation, lockfile writing, package builds to `build/<name>`, `--release`/`--strip`/`--target`/`--manifest-path`, argument passthrough after `--`, and `<package>`/`<package/module>` resolution from `QORX_PKG_ROOTS`.
  - E3: the selfhost compiler embeds a generated std bundle (`scripts/gen-selfhost-std-bundle.py` -> `selfhost/src/std_bundle.qrx`), implements `std list/install/which/paths` plus `install-std`/`--help-std`, honors `QORX_STD_PATH` (override replaces default filesystem search), searches base/cwd/executable-relative (`std`, `../std`, `../../std`, `../share/qorx/std`, `../lib/qorx/std`), XDG/HOME, and system std directories, and emits informative `E201`/`E202` diagnostics on stderr with searched paths, bundled modules, and hints.
  - E4: `scripts/install-selfhost.sh` builds the selfhost compiler with a bootstrap `qorxc` (or `QORXC`/`--bootstrap`), installs it as `<prefix>/bin/qorxc` (default `$HOME/.local`), writes std to `<prefix>/share/qorx/std` by default, supports `--bindir`, `--no-std`, and `--fixed-point`, and works as a drop-in global compiler from any directory with the executable-relative std layout and embedded std.

### Optional ecosystem backlog

- `[ ]` (optional) Type introspection helper (`std/type` or builtin): compile-time type name/id for an expression or type (example idea: `type.data_id("hello")` -> `<id 'str'>`) for debugging/logging. Requires compiler intrinsic support in Rust and selfhost compilers (not a pure std module and not runtime reflection); API/name/format still to be decided.

## Phase 4 — Memory safety and ownership (planned)

**Goal: memory safety without sacrificing performance and without requiring a garbage collector.**

This is the Rust-inspired direction for Qorx: compile-time safety with zero/cost-equivalent runtime overhead, while preserving raw-pointer escape hatches for FFI, MMIO, and kernels.

The safety model must remain compile-time only (no GC, no hidden runtime, no borrow-check runtime) and must stay compatible with hosted, freestanding/kernel, and future WASM targets.

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| M9 | Ownership and `unsafe` boundary: move/drop semantics for resources, explicit `unsafe` for raw pointers/FFI/MMIO, safe buffers/slices | Safe buffers/files release resources without GC; FFI/kernel code still works through explicit `unsafe` | `[ ]` |
| M10 | Safe references, lifetimes, and borrow checking (`&T` / `&mut T`, aliasing rules, borrow checker subset to full) | Use-after-free, double-free, and mutable-aliasing bugs are rejected at compile time with zero runtime cost | `[ ]` |

Current safety foundation already present: non-null `*T`, explicit `?*T`, optional checks, `defer`, explicit FFI, and `volatile`/atomics.

Open design decisions:
- How strict the ownership/aliasing model should be, and how much ergonomics/lifetime inference to support.
- Interaction between ownership, generics/collections (M8), and `unsafe` APIs in `std`.
- Whether basic ownership/move rules should land earlier alongside M8 generics/collections, before the full borrow checker in Phase 4.
- How `defer` and explicit `unsafe` interoperate with ownership/borrowing in low-level freestanding/kernel code and future WASM targets.

## Phase 5 — Hardening and release tooling (planned, optional)

Optional opt-in hardening for distributed binaries, independent of the language milestones above. Obfuscation raises the cost of static reverse engineering; it is not a cryptographic security boundary, and hardcoded secrets can still be recovered at runtime.

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| H1 | Release hygiene and path hiding: `-s/--strip` passes `--strip-all` and `--build-id=none` to the linker; `--obf-paths` hashes source and std paths to random 8-character IDs for `source_filename` and runtime/compile diagnostics | `--obf-paths` binaries and IR contain no local paths; integration tests verify with `strings` | `[x]` |
| H2 | String literal protection: `--obf-strings` encrypts literals with a random compile-time XOR key, decrypts on the stack at runtime, and wipes buffers with `llvm.memset` after use | A test binary compiled with `--obf-strings` still runs correctly and leaks no literal strings in `strings` | `[x]` |
| H3 | Control-flow and instruction obfuscation: `--obf-flow` (flattening and bogus branches) and `--obf-sub` (MBA arithmetic/logic substitution) implemented as IR passes | Correctness suite passes with `--obf-flow` and `--obf-sub`; output remains semantically equivalent | `[ ]` |

`--obfuscate` enables full obfuscation (paths + strings + flow + sub) and implies `-s/--strip`. It may land incrementally as H1–H3 become available and remains opt-in.

## Phase 6 — Toolchain independence (planned, optional)

Optional path to stop requiring the external `clang` executable while keeping **LLVM as the backend** and **Qorx as the frontend**. `clang` is currently only the driver that turns LLVM IR into an object and links it; the compiler already emits LLVM IR text. M11 does not introduce a custom backend or change the frontend architecture.

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| M11 | LLVM toolchain driver without `clang`: replace the `clang` invocation with `llc` (`-filetype=obj`) plus `ld.lld` or the system linker, with target-triple forwarding, hosted/freestanding link paths, tool detection/fallback, and selfhost parity | `qorxc` and the selfhost compiler can build and run Qorx programs with `clang` absent from `PATH` while still emitting LLVM IR; tests cover the `llc` + linker pipeline and the fixed-point self-build remains stable | `[ ]` optional |

M11 split (all optional):
- **M11a**: object emission via `llc -filetype=obj`, forwarding `--target`/triple and `--release` optimization settings; validate `.ll -> .o` output against the current `clang` path.
- **M11b**: linking via `ld.lld` or the system linker: freestanding first, then hosted Linux/Termux with correct CRT/libc paths; Windows hosted linking via `lld-link`/mingw-w64 when available.
- **M11c**: driver detection and diagnostics: locate LLVM tools via `PATH` or `QORX_LLVM_TOOLS`, choose `llc` + linker when available, optionally fall back to `clang`, and report actionable errors when tools are missing.
- **M11d**: selfhost compiler parity for the `llc` + linker driver, plus tests that hide `clang` from `PATH` and verify normal and freestanding builds.
- **M11e** (separate, larger option): embed LLVM through its C API/libraries for a single-binary `qorxc` with no external LLVM tools; this changes the current PRD choice of text `.ll` without linking LLVM.

M11 depends on M8e being usable as the default compiler, but is independent of M9/M10 language work and can be scheduled alongside or after Phase 4. M11a–M11d preserve the current LLVM IR text pipeline; only M11e changes the compiler's dependency model.

## Phase 7 — Binary distribution (planned)

Goal: make the self-hosted `qorxc` installable as a prebuilt binary so end users do not need Rust/Cargo.

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| M12a | Release artifacts: GitHub Actions builds the self-hosted `qorxc` for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` on version tags, runs smoke tests, and publishes tarballs plus `SHA256SUMS` | A tagged release publishes downloadable binaries for both Linux targets with verified checksums | `[x]` |
| M12b | Binary installer: add `scripts/install.sh` that detects OS/arch, downloads the matching release asset, verifies SHA256, installs `qorxc` to a user-local bin by default, warns when `clang` is missing (no auto-install), and uses TTY-aware color with `NO_COLOR` support | Users can install `qorxc` with one command without Cargo/Rust; installer is clear in TTY and plain in CI/logs | `[x]` |
| M12c | Self-upgrade command: `qorxc upgrade [--force] [-y\|--yes] [--version <tag>] [--check]` fetches release metadata/assets from GitHub Releases, verifies `SHA256SUMS`, and atomically replaces the local self-hosted `qorxc` binary | Users can check/upgrade/reinstall/downgrade `qorxc` safely from the CLI (with explicit `--force` for reinstall/downgrade) in both Rust and selfhost compilers | `[x]` |
| M12d | Self-host compiler modularization: split `selfhost/src/compiler.qrx` into focused modules (lexer/parser/AST, sema/types, codegen, driver/CLI, package/std helpers) with no behavior changes | Self-hosted compiler is easier to maintain and extend; module split passes full tests and fixed-point bootstrap remains stable | `[ ]` |

Notes:
- Initial targets are `x86_64-linux` and `aarch64-linux` (native CI runners).
- The distributed artifact is the self-hosted compiler binary; std is embedded, so no separate std install is required.
- `qorxc` still requires `clang` at runtime until M11 lands; runtime dependency checks are isolated so Phase 6/M11 can adjust them later.
- `scripts/install-selfhost.sh` remains the source/bootstrap install path for developers.
- M12c plan: `--check` reports current/latest target status without installing; default upgrade installs the latest release; `--version <tag>` targets a specific release (accept `vX.Y.Z` or `X.Y.Z`); reinstall/downgrade requires `--force`; wrong tags should show available versions (mark latest) and a "Did you mean?" suggestion when close.
- M12d plan: do this as a mechanical refactor after M12c (no behavior changes), split incrementally with `tests/run.sh` and fixed-point self-build checks after each step.

## Phase 8 — Platform targets and app delivery (planned)

Goal: follow a Rust-like delivery path for Qorx (native, kernel, and web/app targets) while keeping the core promise: no GC and no hidden runtime.

| Milestone | Content | Done when | Status |
| --- | --- | --- | --- |
| M13a | WebAssembly target bootstrap: `wasm32`/`wasm32-wasi` target support in the driver/codegen pipeline (LLVM IR/object/output naming), freestanding-friendly runtime assumptions | Qorx programs can be compiled to a `.wasm` artifact for a supported wasm target | `[ ]` |
| M13b | WASM/host interop without hidden runtime: explicit imports/exports, C ABI/extern conventions where applicable, and minimal host bindings (WASI/browser host) defined by the program | A Qorx WASM module can call host functions and expose exports with no GC and no hidden runtime | `[ ]` |
| M13c | Web and app delivery workflow: examples/tooling for backend (native) and frontend (WASM) apps, plus packaging/docs for supported deployment targets | Sample backend and WASM frontend apps build and run using documented Qorx workflows | `[ ]` |

Notes:
- Native backend remains the primary path for servers/CLI/compute-heavy services; WASM is the primary path for browser/frontend delivery.
- Web/frontend support must not introduce a hidden runtime; host integration is explicit (imports/exports/WASI/browser APIs).
- Memory-safety features from Phase 4 apply to hosted, freestanding/kernel, and WASM targets.
- Mobile/desktop app packaging may be added later as follow-up milestones after the WASM/native delivery path is stable.

## Related documents

- [docs/archive/PRD.md](archive/PRD.md) — archived original design draft and open decisions.
- [README.md](../README.md) — project overview and quick start.
- [docs/cheatsheet.md](cheatsheet.md) — implemented language subset reference.
- [CHANGELOG.md](../CHANGELOG.md) — change history.
