# Kore (working name)

An early-stage compiled systems language. `korec` emits LLVM IR and uses `clang` to build native binaries.

[Bahasa Indonesia](README-id.md)

## Requirements

Rust (cargo) and clang 15 or newer.

## Usage

    cargo install --path .
    korec run examples/hello.kr
    korec examples/hello.kr -o hello

## Supported so far

- `fn main() -> i32` and user-defined functions (params/return)
- `i32`, `i64`, `bool`, `str` (and basic integer type names) variables and reassignment
- Arithmetic, comparisons, boolean logic, and grouping (`+ - * / %`, `== != < <= > >=`, `&& || !`, unary `-`/`!`, parentheses)
- Control flow: `if`/`else if`/`else`, `while`, `for`, `break`, `continue`
- Pointers: `*T`, `&value`, dereference, pointer assignment
- Structs: definition, literals, field access (`.`), pointer field access (`->`)
- Arrays/slices (basic): `[N]T`, `[]T`, indexing, `buffer[:]`
- Optionals (basic): `?T`, `null`, `== null`/`!= null`, `??`
- `print`, `println`, and `{name}` interpolation inside them

Not yet: modules/imports, FFI, `defer`, full null narrowing, fat slices, full casts/volatile semantics, stdlib/runtime layers.
