# Kore Cheatsheet (current implemented subset)

This cheatsheet documents the language features currently implemented by `korec`.
For the planned language direction, see [PRD.md](../PRD.md).

## Run / Build

```sh
korec run examples/hello.kr        # compile and run
korec examples/hello.kr            # compile only (outputs ./examples/hello and ./examples/hello.ll)
korec examples/hello.kr -o hello   # set output name
korec examples/hello.kr --emit-llvm # emit LLVM IR only
```

Requires: Rust (`cargo`) and `clang` 15+.

## Program Structure

```kore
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

```kore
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
| `?T` | optional |
| `[N]T` | fixed array |
| `[]T` | slice (basic) |
| `StructName` | user-defined struct type |

## Variables

```kore
i32 count = 10
i64 big = 9000000000
bool active = true
str name = "Kore"

count = count + 1
count += 1
```

Notes:
- Variables must be declared with a type.
- A variable name cannot be redeclared in the same scope.
- Assignment requires a matching type.

## Expressions

### Arithmetic (`integer`)

```kore
a + b
a - b
a * b
a / b
a % b
-a
```

Integer types cannot be mixed in one expression.

### Comparisons (result: `bool`)

```kore
a == b
a != b
a < b
a <= b
a > b
a >= b
```

`==`/`!=` also work on `bool`. `str` equality is not supported yet.

### Boolean Logic

```kore
!ok
a && b
a || b
```

### Grouping / Precedence

Precedence (high to low): unary (`-`, `!`, `&`, `*` deref), `* / %`, `+ -`, comparisons, `== !=`, `&&`, `||`, `??`.

## Control Flow

```kore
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

```kore
struct Point {
    i32 x
    i32 y
}

Point p = Point { x: 10, y: 20 }
println p.x
```

## Pointers

```kore
i32 value = 42
*i32 ptr = &value
println *ptr
*ptr = 100
```

Pointer field access:

```kore
*Point pp = &p
pp->x = 30
```

## Arrays and Slices (basic)

```kore
[4]i32 nums
nums[0] = 7
println nums[0]

[]i32 view = nums[:]
println view[0]
```

Current slice support is simplified (not a full fat pointer).

## Optionals (basic)

```kore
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

```kore
print "Hello"
println "Hello"          // adds a newline
println "a = ", a        // multiple arguments
println "Hello {name}"   // variable interpolation in string literals
println "{{escaped}}"    // prints {escaped}
```

`print`/`println` accept expressions (numbers, bools, strings, variables, computed expressions).
`{name}` interpolation is supported directly inside string literals in print/println.

## Return

```kore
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
| W001 | Warning code reserved (semicolon warning currently relaxed) |

## Not Yet Implemented / Partial

Modules/imports (`#using`/`#from`), FFI (`extern`), `defer`, full null narrowing, fat slices (ptr+len),
full cast/volatile semantics, stdlib/runtime layers (`core/alloc/std`), generics, package manager.
