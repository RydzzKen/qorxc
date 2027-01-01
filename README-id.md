<div align="center">

# Qorx

<p>Bahasa pemrograman sistem kecil yang dikompilasi. <code>qorxc</code> menghasilkan LLVM IR dan memakai <code>clang</code> untuk membangun binary native.</p>
<p>Satu bahasa untuk aplikasi tingkat tinggi, komputasi berat, sampai kernel — tanpa GC dan tanpa runtime tersembunyi.</p>

<p>
  <a href="https://opensource.org/licenses/MIT"><img src="https://img.shields.io/badge/license-MIT-green.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/version-v0.3.3-blue.svg" alt="Version: v0.3.3">
  <img src="https://img.shields.io/badge/status-early--stage-orange.svg" alt="Status: early stage">
  <img src="https://img.shields.io/badge/built_with-Rust-b7410e.svg" alt="Built with Rust">
  <img src="https://img.shields.io/badge/clang-15%2B-555555.svg" alt="Clang 15+">
</p>

<p>
  <a href="#mulai-cepat">Mulai cepat</a> •
  <a href="#penggunaan">Penggunaan</a> •
  <a href="docs/cheatsheet.md">Cheatsheet</a> •
  <a href="#yang-sudah-didukung">Fitur</a> •
  <a href="#roadmap">Roadmap</a> •
  <a href="README.md">English</a>
</p>

</div>

## Kebutuhan

- **Pakai binary siap pakai:** `clang` 15+ (untuk compile/link), Linux x86_64/aarch64.
- **Build dari source:** Rust (cargo) dan `clang` 15+.

## Mulai cepat

Pasang binary self-hosted yang sudah jadi (disarankan, tanpa Rust/Cargo):

```sh
curl -fsSL https://raw.githubusercontent.com/RydzzKen/qorxc/master/scripts/install.sh | bash
```

Buat dan jalankan program kecil:

```sh
printf 'fn main() -> i32 {\n    println "Halo, Qorx!"\n    return 0\n}\n' > halo.qrx
qorxc run halo.qrx
```

Atau build/pasang dari source (dari repo ini):

```sh
cargo install --path .
qorxc run examples/hello.qrx
```

## Compiler self-hosted / instal global

Compiler yang ditulis dengan Qorx di `selfhost/src/compiler.qrx` bisa menggantikan `qorxc` (CLI/driver, package manager, tooling std, std ter-embed). Install global dengan:

```sh
bash scripts/install-selfhost.sh --prefix "$HOME/.local"
# memasang $HOME/.local/bin/qorxc dan $HOME/.local/share/qorx/std
```

Script mendukung `--bootstrap <path>` (atau `QORXC`), `--bindir <dir>`, `--no-std`, dan `--fixed-point` (build ulang compiler dengan dirinya sendiri sebelum dipasang). Setelah `<prefix>/bin` ada di `PATH`, compiler selfhost bisa dipakai sebagai `qorxc` default dari direktori mana pun.

## Penggunaan

```sh
qorxc run examples/hello.qrx           # kompilasi lalu jalankan
qorxc examples/hello.qrx               # kompilasi saja (output ./examples/hello dan ./examples/hello.ll)
qorxc examples/hello.qrx -o hello      # set nama output
qorxc examples/hello.qrx -o hello -s   # strip simbol
qorxc examples/hello.qrx --release     # optimasi (-O2)
qorxc examples/hello.qrx --target windows --emit-llvm  # IR target Windows

qorxc new myapp                        # buat package
qorxc build                            # build package saat ini (qorx.toml)
qorxc run                              # build lalu jalankan package saat ini
qorxc run --manifest-path path/to/qorx.toml -- arg1  # jalankan dari direktori mana pun
qorxc std list                         # daftar modul std bawaan
qorxc std install --prefix "$HOME/.local"   # pasang source std ke disk
qorxc std which process                # tampilkan lokasi resolusi modul
qorxc std paths                        # tampilkan direktori std yang dicari
qorxc upgrade --check                  # cek update compiler
qorxc upgrade                          # upgrade ke rilis terbaru
qorxc --help
```

### Target `--target`

`--target <triple>` menerima target triple clang (misalnya `i386-unknown-none` atau `aarch64-unknown-linux-gnu`) atau salah satu alias berikut:

| Alias | Menjadi |
|-------|---------|
| `windows`, `win64`, `windows-x64` | `x86_64-pc-windows-gnu` |
| `windows-msvc` | `x86_64-pc-windows-msvc` |
| `windows-x86` | `i686-pc-windows-gnu` |
| `windows-arm64`, `windows-aarch64` | `aarch64-pc-windows-gnu` |
| `linux` | `x86_64-unknown-linux-gnu` |

Tanpa `--target`, target host diambil dari `clang -dumpmachine` (fallback `x86_64-pc-linux-gnu`); dengan `--freestanding`, target default adalah `i386-unknown-none`. Target Windows memakai output `.exe` secara default, sedangkan build freestanding memakai `.o`. Compiler selfhost mengimplementasikan alias dan perilaku default/fallback yang sama.

Perlu dicatat: `linux` berarti `x86_64-unknown-linux-gnu` (glibc), bukan "Linux native". Di ARM, Android/Termux, atau host musl, hilangkan `--target` agar memakai toolchain host, atau pakai target triple host yang sesuai. Cross-link ke target Linux lain membutuhkan sysroot target tersebut beserta C runtime-nya (`Scrt1.o`, `crti.o`), libc, dan libgcc; jika tidak ada, gunakan `--emit-llvm` atau `--freestanding`.

## Contoh

```qorx
fn main() -> i32 {
    println "Halo, Qorx!"
    return 0
}
```

## Yang sudah didukung

- Fungsi, parameter, nilai balik
- Tipe: `i32`, `i64`, `bool`, `str`, tipe integer dasar
- Aritmatika, perbandingan, logika boolean
- Control flow: `if`/`else if`/`else`, `while`, `for`, `break`, `continue`
- Pointer: `*T`, `&value`, dereference, assignment pointer
- Struct: definisi, literal, akses field (`.`), akses field lewat pointer (`->`)
- Array/slice (dasar): `[N]T`, `[]T`, indexing, `buffer[:]`
- Optional (dasar): `?T`, `null`, `== null`/`!= null`, `??`
- FFI (dasar): `extern "C" { ... }`
- `defer` (saat scope keluar, LIFO; juga saat `return`)
- Modul dasar: `#using <io>`, import file lokal `#using "./file.qrx"`, dan tulis `io.stderr`/`io.stdout` via `<-`
- Error handling (`!T`): tipe bawaan `Error { code, message }`, binding error `else err { ... }`, `fail` dengan `Error` atau shorthand integer, propagasi eksplisit `fail err`, `!void`, defer saat gagal, diagnostik informatif `E120`-`E123`
- Bootstrap freestanding: `--freestanding --target ...` (tanpa runtime OS), `volatile`, inline `asm("...")`, `cpu.halt()`
- Bootstrap atomics: `atomic_load/store/add/sub/cas` (`seq_cst`)
- Bootstrap std/runtime M6: UDP socket (`net` via extern C), thread pthread, `core/simd` (`Vec4`/`dot`), `alloc` (malloc/free)
- Bootstrap modul process (`std/process.qrx`): `run`/`spawn`/`status`/`output`
- Stdlib bawaan & tooling modul: `qorxc std list/install/which/paths`, `std/` ter-embed jadi langsung jalan setelah `cargo install`, override `QORX_STD_PATH`, diagnostik modul E201/E202 informatif
- `std/stdio` (dasar): helper stdin berbasis buffer (`read_line`, `read_stdin`, `read_password`, `read_password_masked`, `prompt_line`, `prompt_password`)
- Generics (M8): fungsi dan struct generic monomorphized (`fn id<T>(T x) -> T`, `struct Box<T> { T value }`), argumen tipe eksplisit (`id<i64>(1)`), dan inferensi dasar
- Package manager (bootstrap M8): `qorxc new/init/build/run`, manifest `qorx.toml`, dependency path lokal, dependency transitif, dan `qorx.lock`
- Compiler self-hosted drop-in (M8e): `selfhost/src/compiler.qrx` mengimplementasikan CLI/driver, package manager, resolusi/tooling std (`std list/install/which/paths`, `QORX_STD_PATH`, std ter-embed), dan instal global lewat `scripts/install-selfhost.sh`
- Dukungan target Windows (bootstrap M8): alias target (`windows`, `windows-arm64`, dll.), penerusan `-target` ke clang, output `.exe`, object COFF freestanding Windows
- Tambahan stdlib untuk fondasi self-hosting: `std/fs.qrx`, `std/string.qrx`, `std/env.qrx`, `std/path.qrx`, dan `std/buf.qrx` (helper file/string/env/path/byte-buffer)
- `print`, `println`, dan interpolasi `{name}`

## Roadmap

- [x] M0-M3: bootstrap compiler, inti bahasa, pointer/struct/array/optional
- [x] M4 (bootstrap): FFI, defer, `io` dasar/pemanggilan C (kriteria terpenuhi)
- [x] M4 (inti): loading modul file lokal dasar (`#using "./file.qrx"`)
- [x] M4 (lanjutan): namespace/alias module (`as`, `#from ... using { ... }`) dan bootstrap `fail` untuk `!T`
- [x] M4 penuh final: model error `!T` penuh (payload binding, propagasi, `!void`, defer saat gagal, diagnostik)
- [x] M5 (bootstrap): `--freestanding`, volatile, atomics, asm; kernel ELF bisa dibangun (siap QEMU)
- [x] M6 (bootstrap): `net` (UDP via extern C), `thread` (pthread), SIMD (`core/simd` Vec4/dot), `alloc` (malloc/free)
- [x] M7: bundled std/module resolution, auto-install tooling (`qorxc std list/install/which/paths`), informative module errors
- [x] M8: generics, package manager bootstrap, target Windows bootstrap, self-hosting M8d1-M8d5 bootstrap selesai, dan M8e compiler selfhost drop-in/instal global (CLI/driver, package manager, tooling std/std ter-embed, installer)
- [ ] M9-M10 (Fase 4): keamanan memori tanpa mengorbankan performa dan tanpa GC — ownership + batas `unsafe`, lalu referensi aman/lifetime/borrow checker

## Belum ada

Semantik modul lebih lengkap, fat slice, semantik cast/volatile penuh, API atomics/memory-order lebih lengkap, layer stdlib/runtime penuh.

Lihat [docs/ROADMAP.md](docs/ROADMAP.md) untuk roadmap hidup lengkap beserta kriterianya, [docs/archive/PRD.md](docs/archive/PRD.md) untuk draf desain awal yang diarsipkan, dan [CHANGELOG.md](CHANGELOG.md) untuk perubahan.

## Lisensi

[MIT](LICENSE)
