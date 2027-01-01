# Changelog

All notable changes to this project are documented in this file.

The format is based on Keep a Changelog, and this project follows semantic versioning once releases begin.

## [Unreleased]

### Changed
- Unified Rust and selfhost diagnostic/help formatting: labels use `Error[E...]:` / `Warning[W...]:` in bright red/yellow, spans and source snippets are colored, `= help:` hints are cyan, CLI help/output is aligned and colorized, and color follows TTY + `NO_COLOR` behavior (empty `NO_COLOR` does not disable color).
- Expanded actionable `= help:` hints for common lexer, parser, CLI, semantic, and codegen errors; the selfhost compiler now emits coded semantic diagnostics with source spans and help text.

## [0.3.3] - 2027-01-01

### Added
- M12c: `qorxc upgrade` command (Rust and selfhost compilers) with `--check`, `--force`, `-y|--yes`, and `--version <tag>`.
- Upgrade flow: GitHub release lookup, version/tag normalization, release asset download, `SHA256SUMS` verification, and atomic binary replacement.
- Upgrade UX: wrong-tag error lists available versions (marks latest) and suggests a close match (`Did you mean?`); reinstall/downgrade requires `--force`.

## [0.3.2] - 2027-01-01

### Added
- M11a: `llc -filetype=obj` object emission path for freestanding and hosted builds (with clang compatibility fallback for hosted object emission).
- M11b: hosted linking via `ld.lld`/system linker (no clang link step), with Termux/Android and Linux GNU CRT/lib path handling and Windows GNU (mingw-w64) best-effort support.
- M11c: LLVM tool discovery via `QORX_LLVM_TOOLS` and `PATH`, with actionable diagnostics and clang fallback when required tools are unavailable.
- M11d: no-`clang`-in-`PATH` driver tests for normal and freestanding builds (Rust and selfhost compilers).

### Changed
- Host target detection now falls back when `clang -dumpmachine` is unavailable (Rust and selfhost compilers).
- Archived `PRD.md` to `docs/archive/PRD.md` and updated documentation references.

## [0.3.1] - 2026-12-31

### Added
- H1 release hygiene and path hiding: `-s`/`--strip` now links with `--strip-all` and `--build-id=none`; `--obf-paths` hashes source and std paths to random 8-character IDs for LLVM `source_filename` and compile diagnostics in both the Rust and selfhost compilers, with `qorxc build`/`run` forwarding and integration coverage for stripped binaries and path-free IR/binaries.
- H2 string literal protection: `--obf-strings` encrypts user string literals with a random per-compilation XOR key, decrypts to stack buffers at runtime, and wipes temporary print/format buffers after use in both the Rust and selfhost compilers; `--obfuscate` enables available obfuscation (H1+H2) and implies `--strip`.
- `std/stdio` module: buffer-based stdin input (`read_stdin`, `read_line`), secret input (`read_password` no-echo, `read_password_masked`), and prompt helpers (`prompt_line`, `prompt_password`).
- Windows hosted linking fix (M8c): auto-detect mingw-w64 sysroot/libgcc paths for `windows-gnu` targets in both Rust and selfhost compilers, with guarded CI/test coverage.
- Binary distribution (M12): GitHub release workflow for `x86_64`/`aarch64` Linux binaries plus `scripts/install.sh` one-liner installer with checksum verification.

## [0.3.0] - 2026-12-31

### Added
- M8 generics (bootstrap): generic functions and structs with monomorphization (`fn id<T>(...)`, `struct Box<T> { ... }`), explicit type arguments (`id<i64>(1)`), basic inference from arguments/return context, nested generic type arguments, and diagnostics (`E130` cannot infer, `E131` wrong arity/not generic, `E132` missing type args, `E133` recursive generic struct).
- M8 package manager (bootstrap): `qorxc new/init/build/run` with `qorx.toml` manifests, local path dependencies (including transitive deps), generated `qorx.lock`, package-root module resolution (`#using <dep>` / `<dep/...>` and `<package/...>`), `--release`, and `--manifest-path`.
- M8 Windows target bootstrap: target aliases (`windows`, `win64`, `windows-x86`, `windows-arm64`, `linux`), clang `-target` forwarding, `.exe` default output for Windows targets, and freestanding Windows COFF object builds; hosted Windows linking gives an actionable mingw-w64 hint when toolchain libs are missing.
- Self-hosting foundations (M8d1 bootstrap): new bundled std modules `std/fs.qrx` (`read_file`, `write_file`, `remove_file`), `std/string.qrx` (`str_length`, `str_equal`, `str_copy`), `std/env.qrx` (`get`, `run`, `exit_process`), `std/path.qrx` (`basename`, `dirname`, `join`), and `std/buf.qrx` (growable `ByteBuf` + push/cstr helpers).
- M8d2 bootstrap: C-like `enum` declarations (including payload variants with match binding), `match` statements (integer/enum patterns + `_`), `sizeof()`/`alignof()` builtins, qualified generic calls (`alias.fn<T>(...)`), and generic `std/vec.qrx` (`Vec<T>`).
- M8d2 std bootstrap additions: `std/map.qrx` (`StrMapI64`) and richer `std/string` APIs (`starts_with`, `ends_with`, `find_byte`, `contains_byte`, `copy_n`, `append`, `trim`, `parse_i64`, `contains`, `last_index_of_byte`).
- M8d1 bootstrap closure: `std/env.qrx` adds process argument helpers (`args_load`, `args_free`, `argc`, `argv`), `std/fs.qrx` adds metadata helpers (`exists`, `is_file`, `is_dir`, `file_size`, `FileInfo`/`file_info`), `std/buf.qrx` adds `push_i64`, and std modules use unaliased `<alloc>` imports so multiple std modules can be composed together.
- M8d2 bootstrap closure: `match` supports or-patterns (`A | B`) and integer range patterns (`1..=3`, `4..9`) in both `qorxc` and the selfhost compiler; `std/string` adds `index_of`, `substr`, `find_byte_from`, `count_byte`, and byte-class helpers; `std/map` adds `sm_remove`/`sm_clear`/`sm_value_at` and `StrMapPtr`; `std/vec` adds `vec_pop`/`vec_clear`.
- M8d3 bootstrap: added `selfhost/src/main.qrx` (Qorx-written frontend prototype) with a lexer and recursive-descent parser for a compiler subset, AST dump output, and basic diagnostics; self-parse reaches `== OK ==`.
- Fixed codegen layout for nested structs/arrays (layout-aware GEP/type emission), fixing nested struct by-value corruption cases.
- M8d4 bootstrap subset: added/expanded `selfhost/src/compiler.qrx` (Qorx-written compiler subset) that emits LLVM IR and drives `clang` for a small subset (multiple functions/calls/recursion, i64 locals/assignment, arithmetic, comparisons, if/else, while, print/println, return, extern "C" calls with string/pointer args, basic struct literal/field access).
- M8d4-D: added pointer deref/address-of/indexing, `load8`/`store8` helpers, top-level global i64 (with basic local-shadowing rule), and variadic extern declaration parsing in selfhost compiler.
- M8d4-E: added bootstrap enum ordinals, simple `match` equality arms, `as` cast parsing (i64 model), richer decl/extern signature parsing, and top-level struct/enum/extern skipping.
- M8d4-F: added end-to-end bootstrap gate test (selfhost compiler compiles and runs a small compiler-like subset program).
- M8d4 complete: finalized the selfhost codegen/driver bootstrap milestone with explicit subset coverage for `--emit-llvm` IR output, arrays/indexing, pointer/byte ops, globals, casts, enum/match, and local module imports, plus the compiler-like mini-lexer gate; M8d5 continues full self-host parity.
- M8d5-A: expanded selfhost frontend parser (main.qrx) to parse all current repo .qrx syntax (generics, for/else-if/match/loop, defer/fail/break/continue, %, compound assignment, !/slice/generic types, variadic extern, use/import/module/const/static/global) with line diagnostics; fixed generic-vs-comparison parsing hang.
- M8d5-B: added bootstrap semantic/name-resolution + type-core pass in selfhost compiler (symbol table, duplicate fn/struct/enum/param checks, per-function param/local scope with basic type kinds, unknown direct-call detection with conservative allowlist, user/extern arity checks, bool/int assignment mismatch and return-shape checks) with tests.
- M8d5-C: LLVM codegen parity in selfhost compiler for typed structs/arrays/payload enums with real layout and field/index/arrow/slice access, enum/match payload bindings, pointer/cast/compound-assignment handling, by-value aggregate calls/returns (sret), multi-arg and variadic calls, and extern ABI lowering (ptr/i8/i16/i32/i64/void) with end-to-end tests.
- M8d5-D: selfhost compiler driver/module flow parity (bootstrap): CLI args (`run`, `-o`, `--emit-llvm`, `--target`, `--freestanding`, `--release`, `--strip`, `--help/--version`) with env fallback, local/stdlib module loading+merge (`#using`/`#from`, alias/selective import, transitive dedup, `QORX_STD_PATH`), and deterministic `.ll`/build output paths.
- M8d5-E: selfhost compiler bootstrap self-build succeeds (compiles `selfhost/src/compiler.qrx` into a working second-generation compiler); fixed selfhost struct field alignment/layout offsets, branch-local aggregate storage redeclaration, `{{`/`}}` string escapes, loop `break`/`continue` branches, duplicate extern declarations, semantic arity comma counting across nested brackets, and added fast paths for self-compilation.
- M8d5-F1: selfhost codegen core parity: C-style `for` loops with step-label `continue`, `??` null coalescing, `print`/`println` string interpolation and escaped braces, scoped `defer` execution (LIFO on scope exit, return, break, and continue), and optional `else` handlers; selfhost compiler passes the M2/M3/M4 core tests.
- M8d5-F2: selfhost full error-model parity: distinct `?T`/`!T` parsed types, built-in `Error { code, message }`, fallible result ABI for `!T` and `!void`, `else`/`else err` declaration and call handlers, `fail` payloads/shorthand/propagation, defers on failure, and `E120`-`E123` diagnostics with help notes and nonzero exits; selfhost compiler passes the M4 error-model/diagnostic tests.
- M8d5-F3: selfhost module/FFI/runtime/target parity: builtin `io`/`core/*` module resolution, `io.stderr`/`io.stdout` stream writes, atomics intrinsics, function pointer values for C callbacks, `#[packed]` struct layout and attribute skipping, `volatile` local declarations, `cpu.halt()` builtin, and target-triple IR emission for freestanding/target builds.
- M8d5-F4: selfhost generics and driver parity (bootstrap): pre-codegen monomorphization for generic structs/functions, explicit type arguments, basic inference, nested generic args, and E130/E131/E133 diagnostics; selfhost compiler passes M8 generics cases and selfhost F4 driver/target checks.
- M8d5-F5: self-host stabilization/fixed-point: full `tests/run.sh` passes and fixed-point self-build is verified (gen1 -> gen2 -> gen3 smoke compile/run).
- M8e split in `docs/ROADMAP.md`: E1 CLI/driver parity, E2 package manager in Qorx, E3 std resolution/tooling, E4 global install/drop-in packaging.
- M8e-E1: selfhost compiler CLI/driver parity: `/proc/self/cmdline` option parsing and validation, `--help`/`--version`, direct file compile/run dispatch, output defaults/extensions, host target detection via `clang -dumpmachine`, env fallback preservation, stderr diagnostics/nonzero exits, and program exit-code propagation.
- M8e-E2: selfhost compiler package manager in Qorx: `qorx.toml` parsing, transitive path dependencies with cycle/duplicate-path diagnostics, deterministic `qorx.lock`, `new`/`init`/`build`/`run`, `--release`/`--strip`/`--target`/`--manifest-path`, program argument passthrough, and `QORX_PKG_ROOTS` package-root module resolution.
- M8e-E3: selfhost compiler std resolution/tooling parity: generated embedded std bundle (`scripts/gen-selfhost-std-bundle.py` -> `selfhost/src/std_bundle.qrx`), `std list/install/which/paths` (plus `install-std`/`--help-std`), `QORX_STD_PATH` override, executable-relative/XDG/HOME/system std search, bundled module loading without disk std files, and informative stderr `E201`/`E202` diagnostics with searched paths, bundled modules, and hints.
- M8e-E4: global install/drop-in packaging via `scripts/install-selfhost.sh` (prefix/bindir selection, optional fixed-point rebuild, default std install to `<prefix>/share/qorx/std`, global `qorxc` binary usable from any directory with the executable-relative std layout).
- M4 full error model: `?T` and `!T` are distinct types; built-in `Error { code, message }`; `else err { ... }` captures an `Error`; `fail` accepts `Error` or an integer shorthand; explicit propagation with `fail err`; `!void` support; defers run on failure; `!T` calls used as statements (`call() else { ... }`).
- Informative error-model diagnostics with `= help:` notes: `E120` unhandled `!T` call, `E121` `else` handler must exit scope, `E122` invalid `fail` usage/payload, `E123` error binding on optional `?T`.
- `docs/ROADMAP.md`: living roadmap with phases, milestone criteria, and planned Phase 4 memory-safety work (memory safety without GC and without sacrificing performance: ownership/`unsafe` boundary, then references/lifetimes/borrow checking).
- M7 std/module tooling: stdlib is embedded into the `qorxc` binary (generated by `build.rs`), so `#using <...>` works after `cargo install` without copying `std/` manually.
- New `qorxc std` commands: `list`, `install` (`--user`, `--system`, `--prefix <dir>`), `which <module>`, `paths`. Also `qorxc install-std` alias.
- `QORX_STD_PATH` override for custom std search directories.
- Informative module diagnostics: `E201` for missing modules (with searched paths, bundled module list, and remedies), `E202` for missing `#from` exports (with available items), plus diagnostic `= help:` notes.
- Module resolution now searches executable-relative, user data, and system std directories in addition to project/cwd paths.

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
