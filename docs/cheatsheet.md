# Qorx Cheatsheet (current implemented subset)

This cheatsheet documents the language features currently implemented by `qorxc`.
For milestones and planned features (including memory safety/ownership), see [ROADMAP.md](ROADMAP.md).
For the archived original design draft, see [docs/archive/PRD.md](archive/PRD.md).

## Table of Contents

- [Run / Build](#run--build)
- [Program Structure](#program-structure)
- [Comments](#comments)
- [Types](#types)
- [Variables](#variables)
- [Expressions](#expressions)
- [Control Flow](#control-flow)
- [Structs](#structs)
- [Generics (M8 bootstrap)](#generics-m8-bootstrap)
- [Pointers](#pointers)
- [Arrays and Slices (basic)](#arrays-and-slices-basic)
- [Optionals (basic)](#optionals-basic)
- [Print](#print)
- [Return](#return)
- [Diagnostics](#diagnostics)
- [FFI (basic)](#ffi-basic)
- [Defer](#defer)
- [Error Handling (!T)](#error-handling-t)
- [IO (basic)](#io-basic)
- [Modules (basic)](#modules-basic)
- [Package Manager (M8 bootstrap)](#package-manager-m8-bootstrap)
- [Self-hosted compiler and global install (M8e)](#self-hosted-compiler-and-global-install-m8e)
- [Process (bootstrap)](#process-bootstrap)
- [FS / String / Env / Path / Buffer std (M8d1 foundations)](#fs--string--env--path--buffer-std-m8d1-foundations)
- [Freestanding / Kernel (M5 bootstrap)](#freestanding--kernel-m5-bootstrap)
- [Enums and Match (M8d2 bootstrap)](#enums-and-match-m8d2-bootstrap)
- [Vec and StrMap std (M8d2 bootstrap)](#vec-and-strmap-std-m8d2-bootstrap)
- [Inline Assembly and Atomics (M5 bootstrap)](#inline-assembly-and-atomics-m5-bootstrap)
- [Not Yet Implemented / Partial](#not-yet-implemented--partial)

## Run / Build

```sh
qorxc run examples/hello.qrx         # compile and run a file
qorxc examples/hello.qrx             # compile a file (outputs native binary and .ll)
qorxc examples/hello.qrx -o hello    # set output name
qorxc examples/hello.qrx -o hello -s # strip symbols and disable build ID
qorxc examples/hello.qrx --release   # optimize (-O2)
qorxc examples/hello.qrx --emit-llvm # emit LLVM IR only
qorxc examples/hello.qrx --obf-paths # hash source/std paths (8-char IDs)
qorxc examples/hello.qrx --obf-strings # encrypt string literals
qorxc examples/hello.qrx --obfuscate # enable available obfuscation (implies --strip)
qorxc examples/hello.qrx --target windows --emit-llvm  # emit Windows-target IR
qorxc --help                         # show help

qorxc new myapp                      # create a package
qorxc init                           # initialize current directory as a package
qorxc build [--release] [--strip] [--obf-paths]  # build current package (qorx.toml)
qorxc run [--release] [--strip] [--obf-paths] [-- args...]  # build and run current package

qorxc std list                       # list bundled std modules
qorxc std install [--user|--system|--prefix <dir>]  # install bundled std to disk
qorxc std which process              # show where a module resolves from
qorxc std paths                      # show searched std directories
```

Requires: Rust (`cargo`) and `clang` 15+.

### Release hygiene and path hiding (H1)

- `-s` / `--strip` passes `--strip-all` and `--build-id=none` to the linker, producing a stripped binary without a build-id note.
- `--obf-paths` hashes source and std paths to random 8-character hexadecimal IDs per compilation. The hashed ID is used for LLVM `source_filename` and compile diagnostics, so the emitted IR, binaries, and diagnostics do not contain local source paths. It works for direct compiles and is forwarded by `qorxc build` / `qorxc run`, in both the Rust and selfhost compilers.
- `--obf-strings` encrypts user string literals with a random per-compilation XOR key, decrypts them to stack buffers at runtime, and wipes temporary print/format buffers after use. Binaries compiled with `--obf-strings` still run correctly but do not leak those literals in `strings`.
- `--obfuscate` enables the available obfuscation passes (currently H1 + H2) and implies `--strip`.

## Program Structure

```qorx
fn add(i32 a, i32 b) -> i32 {
    return a + b
}

fn main() -> i32 {
    println add(2, 3)
    return 0
}
```

- Top-level functions are supported.
- `main` must end with `return` (an `i32` value).
- Functions may return `void` (no `-> type`) and use `return`.

## Comments

```qorx
// line comment
```

## Types

| Type | Meaning |
|------|---------|
| `i32`, `i64` | signed integers |
| `i8`, `i16`, `u8`, `u16`, `u32`, `u64`, `usize`, `isize` | integer type names (basic support) |
| `bool` | `true` / `false` |
| `str` | string value |
| `*T` | pointer |
| `?T` | optional (`null` value) |
| `!T` | fallible return type (`T` on success, error on failure; `!void` allowed) |
| `Error` | built-in error struct `{ i32 code, str message }` |
| `[N]T` | fixed array |
| `[]T` | slice (basic) |
| `StructName` | user-defined struct type |

## Variables

```qorx
i32 count = 10
i64 big = 9000000000
bool active = true
str name = "Qorx"

count = count + 1
count += 1
```

Notes:
- Variables must be declared with a type.
- A variable name cannot be redeclared in the same scope.
- Assignment requires a matching type.

## Expressions

### Arithmetic (`integer`)

```qorx
a + b
a - b
a * b
a / b
a % b
-a
```

Integer types cannot be mixed in one expression.

### Comparisons (result: `bool`)

```qorx
a == b
a != b
a < b
a <= b
a > b
a >= b
```

`==`/`!=` also work on `bool`. `str` equality is not supported yet.

### Boolean Logic

```qorx
!ok
a && b
a || b
```

### Grouping / Precedence

Precedence (high to low): unary (`-`, `!`, `&`, `*` deref), `* / %`, `+ -`, comparisons, `== !=`, `&&`, `||`, `??`.

## Control Flow

```qorx
if (x > 0) {
    println "positive"
} else if (x == 0) {
    println "zero"
} else {
    println "negative"
}

while (i < 10) {
    i += 1
}

for (i32 i = 0; i < 10; i += 1) {
    if (i == 3) { continue }
    if (i == 8) { break }
    println i
}
```

Conditions use parentheses: `if (...)`, `while (...)`, `for (...; ...; ...)`.

## Structs

```qorx
struct Point {
    i32 x
    i32 y
}

Point p = Point { x: 10, y: 20 }
println p.x
```

## Generics (M8 bootstrap)

Generic functions and structs are monomorphized at compile time.

```qorx
struct Box<T> {
    T value
}

fn identity<T>(T x) -> T {
    return x
}

fn unwrap<T>(Box<T> b) -> T {
    return b.value
}

fn main() -> i32 {
    i32 a = identity(7)            // inferred
    i64 b = identity<i64>(9)       // explicit type arg
    Box<i32> box = Box<i32> { value: 55 }
    println unwrap(box)
    return 0
}
```

Current behavior:
- Type arguments can be explicit (`name<i64>(...)`, `Box<i32> { ... }`).
- Type arguments can often be inferred from arguments / expected return context.
- Generic structs can be nested (`Wrap<i64> { inner: Box<i64> { ... } }`).
- Diagnostics: `E130` cannot infer type parameter, `E131` wrong type-arg count / not generic, `E132` missing type args in type application, `E133` recursive generic struct (not supported).

## Pointers

```qorx
i32 value = 42
*i32 ptr = &value
println *ptr
*ptr = 100
```

Pointer field access:

```qorx
*Point pp = &p
pp->x = 30
```

## Arrays and Slices (basic)

```qorx
[4]i32 nums
nums[0] = 7
println nums[0]

[]i32 view = nums[:]
println view[0]
```

Current slice support is simplified (not a full fat pointer).

## Optionals (basic)

```qorx
?i32 x = null
if (x == null) {
    println "none"
}
i32 y = x ?? 42
```

Current null-safety checks:
- `null` cannot be assigned to a non-optional type (`E104`)
- optional values cannot be used where a non-optional is expected
- unwrap/default with `??`

Limitations: no full null narrowing inside `if (x != null)` blocks.

## Print

```qorx
print "Hello"
println "Hello"          // adds a newline
println "a = ", a        // multiple arguments
println "Hello {name}"   // variable interpolation in string literals
println "{{escaped}}"    // prints {escaped}
```

`print`/`println` accept expressions (numbers, bools, strings, variables, computed expressions).
`{name}` interpolation is supported directly inside string literals in print/println.

## Return

```qorx
return 0
return a + b
return
```

## Diagnostics

Errors/warnings use codes and source spans, rendered as `Error[E...]:` / `Warning[W...]:` with `--> file:line:col`, a source snippet, `^` carets, and optional `= help:` hints. ANSI colors are used only when the output stream is a TTY and `NO_COLOR` is unset or empty (`NO_COLOR=1` disables color). The Rust and selfhost compilers follow the same diagnostic and help formatting conventions.

Common codes (current):

| Code | Meaning |
|------|---------|
| E001-E008 | Lexer/syntax errors (unknown char, unterminated string/char, bad escape, bad number, etc.) |
| E010-E015 | Parse errors (expected token/name/value/newline, etc.) |
| E101-E108 | Name/type/codegen checks (undeclared var, type mismatch, null-safety, out of range, etc.) |
| E120-E123 | `!T` error handling (unhandled fallible call, handler must exit, `fail` misuse, optional error binding) |
| W001 | Warning code reserved (semicolon warning currently relaxed) |

## FFI (basic)

```qorx
extern "C" {
    fn puts(*i8 s) -> i32
}

fn main() -> i32 {
    puts("hello")
    return 0
}
```

## Defer

```qorx
fn main() -> i32 {
    defer println "cleanup"
    if (true) {
        defer println "inner"
        println "work"
    }
    return 0
}
```

Deferred statements run when scope exits (including `return`), in reverse order (LIFO).

## Error Handling (!T)

`!T` is a fallible return type; `?T` stays optional/null. `Error` is built in as `{ i32 code, str message }`.

```qorx
fn open(bool ok) -> !i32 {
    defer println "cleanup"
    if (!ok) {
        fail Error { code: 7, message: "boom" }
    }
    return 42
}

fn wrap(bool ok) -> !i32 {
    i32 v = open(ok) else err {
        fail err
    }
    return v
}

fn check(bool ok) -> !void {
    if (!ok) {
        fail Error { code: 9, message: "bad check" }
    }
}

fn main() -> i32 {
    i32 v = wrap(true) else {
        return 1
    }
    println v

    wrap(false) else err {
        println "error: ", err.code, " ", err.message
        return 0
    }

    check(true) else err {
        return 1
    }
    return 0
}
```

Semantics and diagnostics:
- `T v = call() else { ... }` handles failure/missing value; the handler must exit the scope with `return`, `break`, `continue`, or `fail`.
- `else err { ... }` binds an `Error` value (only for `!T`; using it on `?T` is `E123`).
- `fail Error { code: ..., message: "..." }` fails with a payload; `fail 1` is shorthand for code `1` with message `"error"`.
- `fail err` explicitly propagates a caught error; `?`-style implicit propagation is not used.
- `!void` functions are handled as statements: `check(ok) else err { ... }`.
- Defers run on success, `return`, and `fail`.
- Unhandled `!T` calls report `E120`; non-exiting handlers `E121`; invalid `fail` usage `E122`.

## IO (basic)

```qorx
#using <io>

fn main() -> i32 {
    io.stderr <- "error\n"
    io.stdout <- "ok\n"
    return 0
}
```

## Stdio / Input (basic)

```qorx
#using <stdio> as stdio

fn main() -> i32 {
    [128]u8 name
    i64 n = stdio.prompt_line("Name: ", &name[0], 128)
    if (n >= 0) {
        println &name[0]
    }

    [128]u8 pw
    stdio.prompt_password("Password: ", &pw[0], 128)      // no echo
    stdio.read_password_masked(&pw[0], 128, 42)            // '*' mask
    return 0
}
```

Buffer-based helpers: `read_stdin`, `read_line` (strips `\n`/`\r`), `read_password` (no echo), `read_password_masked` (mask char, TTY fallback to plain read), `prompt_line`, `prompt_password`.

## Modules (basic)

```qorx
#using <io>
#using "./math.qrx"
#using "./math.qrx" as m
#from "./math.qrx" using { add2, add2 as plus }

fn main() -> i32 {
    println add2(1, 2)
    println m.add2(1, 2)
    println plus(1, 2)
    return 0
}
```

Current support: builtin directives (`<io>`), local file import/merge, alias namespace (`as`), selective import (`#from ... using { ... }`), and std module resolution (`<name>` -> `std/<name>.qrx`).

The standard library is embedded in the `qorxc` binary (built from `std/`), so `#using <process>` works right after `cargo install`. `qorxc std install` can also write `std/` to disk (`--user`, `--prefix <dir>`, or default system dir with user fallback). Use `QORX_STD_PATH` to override filesystem std search. Missing modules report `E201` with searched paths + available bundled modules; missing `#from` imports report `E202` with available items.

In package builds (`qorxc build/run` in a directory with `qorx.toml`), dependency package names and the current package name are also resolvable as module roots (for example `#using <mylib>` or `#using <app/helper>`).

## Process (bootstrap)

```qorx
#using <process> as process

fn main() -> i32 {
    i32 code = process.run("echo hello")

    [256]u8 buf
    i64 n = process.output("printf qorx", &buf[0], 256)
    println n
    return code
}
```

Bootstrap API (`std/process.qrx`): `run(cmd)`, `spawn(cmd)`, `status(cmd)`, `output(cmd, buf, cap)`.

## Package Manager (M8 bootstrap)

```sh
qorxc new myapp
cd myapp
qorxc run
qorxc build --release
```

`qorx.toml` example:

```toml
[package]
name = "app"
version = "0.1.0"
main = "src/main.qrx"

[dependencies]
mylib = { path = "../mylib" }
```

Current behavior:
- `qorxc new <dir>` creates a package skeleton (`qorx.toml`, `src/main.qrx`).
- `qorxc init [dir]` initializes a package manifest/skeleton.
- `qorxc build` resolves local path dependencies (transitively), writes `qorx.lock`, then compiles the package entry. It accepts `--release`, `--strip`, `--target <target>`, and `--manifest-path <qorx.toml>`.
- `qorxc run` builds and runs the package binary. Extra program arguments go after `--`; it also accepts `--manifest-path <qorx.toml>` to run a package from another directory.
- Package module resolution includes dependency package roots and the current package root; `QORX_PKG_ROOTS` can provide extra package roots.

Current limits:
- Local path dependencies only (no registry/version solver).
- Simple TOML subset parser for `qorx.toml`.

## Self-hosted compiler and global install (M8e)

```sh
bash scripts/install-selfhost.sh --prefix "$HOME/.local"
# -> $HOME/.local/bin/qorxc
# -> $HOME/.local/share/qorx/std
```

The Qorx-written compiler in `selfhost/src/compiler.qrx` is a drop-in `qorxc` with CLI/driver parity, the package manager, `std list/install/which/paths`, `QORX_STD_PATH` support (override replaces default filesystem search), executable-relative std layout search (`<prefix>/bin/qorxc` finds `<prefix>/share/qorx/std`), and embedded std (`selfhost/src/std_bundle.qrx`, generated from `std/` by `scripts/gen-selfhost-std-bundle.py`). The install script supports `--bootstrap <path>`/`QORXC`, `--bindir <dir>`, `--no-std`, and `--fixed-point` (rebuild with itself before installing). For example, to override an existing cargo-installed `qorxc`:

```sh
bash scripts/install-selfhost.sh --prefix /usr/local --bindir "$HOME/.cargo/bin"
```

## FS / String / Env / Path / Buffer std (M8d1 foundations)

```qorx
#using <fs> as fs
#using <string> as st
#using <env> as env
#using <path> as path
#using <buf> as buf
```

Bootstrap APIs:
- `fs.read_file(path, buf, cap) -> i64` (`-1` on error)
- `fs.write_file(path, data, len) -> i64` (`-1` on error)
- `fs.remove_file(path) -> i64`
- `fs.exists(path) -> bool`, `fs.is_file(path) -> bool`, `fs.is_dir(path) -> bool`, `fs.file_size(path) -> i64`, `fs.file_info(path) -> FileInfo`
- `st.str_length(s) -> i64`
- `st.str_equal(a, b) -> bool`
- `st.str_copy(dst, src, cap) -> i64`
- `st.index_of(haystack, needle) -> i64`, `st.substr(s, start, len, out, cap) -> i64`, `st.find_byte_from(s, needle, start) -> i64`, `st.count_byte(s, needle) -> i64`
- `env.get(name) -> *u8` (`null` when missing)
- `env.run(command) -> i32`
- `env.exit_process(status)`
- `env.args_load() -> ArgList`, `env.args_free(a)`, `env.argc(a) -> i64`, `env.argv(a, index) -> *u8`
- `path.basename(path, out, cap) -> i64`
- `path.dirname(path, out, cap) -> i64`
- `path.join(a, b, out, cap) -> i64`
- `buf.new_buf() -> ByteBuf`, `buf.free_buf(&b)`, `buf.reserve(&b, need)`, `buf.push_byte(&b,c)`, `buf.push_bytes(&b,ptr,n)`, `buf.push_cstr(&b,s)`, `buf.push_i64(&b, value)`, `buf.cstr(&b)`, `buf.clear(&b)`
- `vec.vec_new<T>()`, `vec.vec_push<T>(&v, value)`, `vec.vec_get<T>(&v, i)`, `vec.vec_set<T>(&v, i, value)`, `vec.vec_len<T>(&v)`, `vec.vec_pop<T>(&v, out)`, `vec.vec_clear<T>(&v)`, `vec.vec_free<T>(&v)`

## Enums and Match (M8d2 bootstrap)

```qorx
enum Color { Red, Green, Blue }

enum Value {
    Num(i64),
    Text(*u8),
    None
}

fn main() -> i32 {
    Color c = Color.Blue
    match (c) {
        Color.Red => { println "red" }
        _ => { println "other" }
    }

    Value v = Value.Num(42)
    match (v) {
        Value.Num(n): { println n }
        Value.Text(s): { println s }
        Value.None: { println 0 }
        _: { }
    }
    return 0
}
```

Current support: C-like enums (i32 variants, optional explicit values), payload variants (`Variant(Type)`, constructor `Enum.Variant(x)`), `match` statement with integer/enum patterns, integer ranges (`1..=3`, `4..9`), or-patterns (`Color.Red | Color.Blue`), payload binding (`Variant(x)`), and `_` wildcard, `sizeof(T)` / `alignof(T)`.

## Vec and StrMap std (M8d2 bootstrap)

```qorx
#using <vec> as vec
#using <map> as m

fn main() -> i32 {
    vec.Vec<i32> v = vec.vec_new<i32>()
    vec.vec_push<i32>(&v, 10)
    println vec.vec_get<i32>(&v, 0)
    vec.vec_free<i32>(&v)

    m.StrMapI64 mp = m.sm_new()
    mp = m.sm_set(mp, "foo", 42)
    bool ok = false
    println m.sm_get(mp, "foo", &ok)
    mp = m.sm_remove(mp, "foo")
    m.sm_free(mp)

    m.StrMapPtr pm = m.smp_new()
    pm = m.smp_set(pm, "key", "value")
    println m.smp_get(pm, "key", &ok)
    m.smp_free(pm)
    return 0
}
```

`std/map` also provides `sm_clear`, `sm_value_at`, `smp_has`, `smp_clear`, and `smp_remove`. `std/string` also includes bootstrap helpers like `starts_with`, `ends_with`, `find_byte`, `contains_byte`, `contains`, `last_index_of_byte`, `index_of`, `substr`, `find_byte_from`, `count_byte`, `copy_n`, `append`, `trim`, `parse_i64`, `is_alpha_byte`, `is_digit_byte`, and `is_alnum_byte`.


These are small C-interop wrappers intended as foundations for future self-hosting work.

## Freestanding / Kernel (M5 bootstrap)

```sh
qorxc examples/kernel/kernel.qrx --freestanding --target i386-unknown-none -o kernel.o
clang -target i386-unknown-none -c examples/kernel/boot.S -o boot.o
ld.lld -T examples/kernel/linker.ld -o kernel.elf boot.o kernel.o
qemu-system-i386 -kernel kernel.elf
```

In freestanding mode, `print`/`println` and `io.* <- ...` are not available.

### `--target` aliases

`--target <triple>` forwards any clang target triple (for example `i386-unknown-none`) and recognizes these aliases in both the Rust and selfhost compilers:

| Alias | Triple |
|-------|--------|
| `windows`, `win64`, `windows-x64` | `x86_64-pc-windows-gnu` |
| `windows-msvc` | `x86_64-pc-windows-msvc` |
| `windows-x86` | `i686-pc-windows-gnu` |
| `windows-arm64`, `windows-aarch64` | `aarch64-pc-windows-gnu` |
| `linux` | `x86_64-unknown-linux-gnu` |

The default target is the host triple from `clang -dumpmachine` (fallback `x86_64-pc-linux-gnu`), or `i386-unknown-none` with `--freestanding`. Windows targets default to a `.exe` output; freestanding builds default to `.o`. The `linux` alias specifically means `x86_64-unknown-linux-gnu` (glibc); on ARM, Android/Termux, or musl hosts omit `--target` to use the host toolchain. Cross-linking needs the target sysroot (`Scrt1.o`, `crti.o`, libc, libgcc); otherwise use `--emit-llvm` or `--freestanding`.

## Inline Assembly and Atomics (M5 bootstrap)

```qorx
asm("hlt")

i32 x = 0
atomic_store(&x, 1)
i32 v = atomic_load(&x)
i32 old = atomic_add(&x, 2)
bool ok = atomic_cas(&x, 3, 10)
```

Builtins: `asm("...")`, `cpu.halt()`, `atomic_load(ptr)`, `atomic_store(ptr, value)`, `atomic_add(ptr, value)`, `atomic_sub(ptr, value)`, `atomic_cas(ptr, expected, new)`.
Current atomics use `seq_cst` ordering.

## Not Yet Implemented / Partial

Fat slices (ptr+len), full cast/volatile semantics, richer atomics/memory-order API (`core/atomic` module),
full stdlib/runtime layers (`core/alloc/std`), package registry/version solver, full generic constraints/where-clauses,
self-hosted compiler (M8d), Windows hosted linking toolchain automation,
ownership/unsafe boundary and borrow checker (planned Phase 4 in [ROADMAP.md](ROADMAP.md)).
