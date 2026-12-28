# Kore (nama sementara)

Bahasa pemrograman systems yang masih tahap awal. `korec` menghasilkan LLVM IR, lalu memakai `clang` untuk membuat binary native.

[English](README.md)

## Kebutuhan

Rust (cargo) dan clang 15 atau lebih baru.

## Cara pakai

    cargo install --path .
    korec run examples/hello.kr
    korec examples/hello.kr -o hello

## Yang sudah didukung

- `fn main() -> i32` dan fungsi buatan pengguna (parameter/return)
- Variabel `i32`, `i64`, `bool`, `str` (dan nama tipe integer dasar) serta assignment
- Operasi aritmatika, perbandingan, logika boolean, dan pengelompokan (`+ - * / %`, `== != < <= > >=`, `&& || !`, unary `-`/`!`, tanda kurung)
- Control flow: `if`/`else if`/`else`, `while`, `for`, `break`, `continue`
- Pointer: `*T`, `&value`, dereference, assignment lewat pointer
- Struct: definisi, literal, akses field (`.`), akses field via pointer (`->`)
- Array/slice (dasar): `[N]T`, `[]T`, indexing, `buffer[:]`
- Optional (dasar): `?T`, `null`, `== null`/`!= null`, `??`
- `print`, `println`, dan interpolasi `{nama}` di dalamnya

Belum ada: modul/import, FFI, `defer`, null narrowing penuh, fat slice, semantik cast/volatile penuh, layer stdlib/runtime.
