# Qorx Cheatsheet (current implemented subset)

This cheatsheet documents the language features currently implemented by `qorxc`.
For milestones and planned features (including memory safety/ownership), see [ROADMAP.md](ROADMAP.md).
For the original design direction, see [PRD.md](../PRD.md).

## Table of Contents

- [Run / Build](#run--build)
- [Program Structure](#program-structure)
- [Comments](#comments)
- [Types](#types)
- [Variables](#variables)
- [Expressions](#expressions)
- [Control Flow](#control-flow)
- [Structs](#structs)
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
- [Process (bootstrap)](#process-bootstrap)
- [Freestanding / Kernel (M5 bootstrap)](#freestanding--kernel-m5-bootstrap)
- [Inline Assembly and Atomics (M5 bootstrap)](#inline-assembly-and-atomics-m5-bootstrap)
- [Not Yet Implemented / Partial](#not-yet-implemented--partial)

## Run / Build

```sh
qorxc run examples/hello.qrx         # compile and run
qorxc examples/hello.qrx             # compile only (outputs ./examples/hello and ./examples/hello.ll)
qorxc examples/hello.qrx -o hello    # set output name
qorxc examples/hello.qrx -o hello -s # strip symbols
qorxc examples/hello.qrx --emit-llvm # emit LLVM IR only
qorxc --help                         # show help
qorxc std list                       # list bundled std modules
qorxc std install [--user|--prefix <dir>]  # install bundled std to disk
qorxc std which process              # show where a module resolves from
qorxc std paths                      # show searched std directories
```

Requires: Rust (`cargo`) and `clang` 15+.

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

Errors/warnings use codes and source spans.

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

## Freestanding / Kernel (M5 bootstrap)

```sh
qorxc examples/kernel/kernel.qrx --freestanding --target i386-unknown-none -o kernel.o
clang -target i386-unknown-none -c examples/kernel/boot.S -o boot.o
ld.lld -T examples/kernel/linker.ld -o kernel.elf boot.o kernel.o
qemu-system-i386 -kernel kernel.elf
```

In freestanding mode, `print`/`println` and `io.* <- ...` are not available.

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
full stdlib/runtime layers (`core/alloc/std`), package manager, generics,
ownership/unsafe boundary and borrow checker (planned Phase 4 in [ROADMAP.md](ROADMAP.md)).
