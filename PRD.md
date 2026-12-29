# PRD Bahasa Qorx (v0.1)

Draf · 28 Desember 2026 · “Qorx” masih nama sementara

## 1. Ringkasan

Qorx (`.qrx`) adalah bahasa pemrograman *statically typed* yang dikompilasi ke kode native. Satu bahasa dipakai untuk aplikasi tingkat tinggi, komputasi berat, sampai kernel, tanpa GC dan tanpa runtime tersembunyi. Compiler-nya bernama `qorxc`.

## 2. Tujuan dan batasan

**Tujuan**

- Bisa menulis server, tool CLI, komputasi numerik, dan kernel bare-metal.
- Aman secara default: pointer non-null, tipe opsional eksplisit, error tidak bisa diabaikan diam-diam.
- Jalan di Linux x86\_64 dan Termux AArch64. Windows bersifat opsional.
- Pesan error jelas dan menunjuk tepat ke sumber masalah.

**Di luar cakupan v0.1**

- Garbage collector, interpreter, backend buatan sendiri.
- Generics, macro, package manager, borrow checker penuh.
- Self-hosting.

**Target pengguna:** pembuat bahasa sendiri, pelajar sistem operasi, dan programmer systems yang ingin sintaks ringkas.

## 3. Sintaks

### 3.1 Aturan dasar

- Newline mengakhiri statement, kecuali kurung belum ditutup atau baris berakhir dengan operator.
- `;` di akhir baris menghasilkan warning. `;` hanya dipakai di header `for`.
- Komentar memakai `//`.
- Kondisi `if`, `while`, dan `for` wajib pakai `( )`.

### 3.2 Modul dan atribut

```qorx
#using <io>
#using <net> as n
#from <core/simd> using { Vec4, dot as vec_dot }
#using "drivers/uart.qrx" as uart

#[no_mangle]
#[packed]
#[section(".text.boot")]
```

Nama modul default adalah segmen terakhir path: `<core/cpu>` dipanggil sebagai `cpu`.

### 3.3 Tipe dan variabel

| Kelompok | Tipe |
| --- | --- |
| Integer bertanda | `i8` `i16` `i32` `i64` `isize` |
| Integer tak bertanda | `u8` `u16` `u32` `u64` `usize` |
| Float | `f32` `f64` |
| Lainnya | `bool` `str` |

```qorx
i32 count = 100
const MAX_BUFFER = 4096
[1024]u8 buffer          // array
[]u8 view = buffer[:]    // slice: pointer + panjang
```

### 3.4 Pointer dan opsional

```qorx
i32 value = 42
*i32 ptr = &value
*ptr = 100

?i32 opt_timeout = null
i32 timeout = opt_timeout ?? 5000

?*u8 maybe = null
if (maybe != null) {
    u8 v = *maybe        // di blok ini tipenya menjadi *u8
}

volatile *u16 vga = 0xb8000 as *u16
```

- `*T` dijamin tidak null. `?T` boleh null.
- `volatile` mencegah compiler menghapus atau mengubah urutan akses hardware.

### 3.5 Struct

```qorx
struct ServerConfig {
    str host
    u16 port
    ?i32 timeout
}

ServerConfig cfg = { host: "0.0.0.0", port: 8080, timeout: null }
*ServerConfig p = &cfg
p->port = 9090           // lewat pointer
u16 port = cfg.port      // akses langsung
```

### 3.6 Fungsi, defer, FFI

```qorx
fn add(i64 a, i64 b) -> i64 {
    return a + b
}

extern "C" {
    fn sqrt(f64 x) -> f64
}
```

`defer` menjalankan statement saat scope berakhir, dengan urutan terbalik dari pendaftarannya.

### 3.7 Control flow

```qorx
for (usize i = 0; i < 10; i += 1) {
    if (i % 2 == 0) {
        continue
    }
    println "Ganjil: ", i
}
```

Tersedia juga `if / else if / else`, `while`, dan `break`.

### 3.8 Output dan stream

```qorx
print "Memulai... "
println "Port: ", cfg.port
io.stderr <- "Fatal\n"   // butuh #using <io>
uart_port <- 0x41
```

### 3.9 Error handling

Fungsi yang bisa gagal mengembalikan `!T` (termasuk `!void`). Tipe error bawaan adalah `Error { i32 code, str message }`; `?T` tetap khusus untuk nilai opsional/null dan terpisah dari `!T`.

Pemanggil wajib menangani hasil `!T` dengan blok `else`. Handler harus keluar dari scope (`return`, `break`, `continue`, atau `fail`). Detail error bisa diambil lewat binding `else err` (tipe `Error`), sedangkan `fail <Error|i32>` menghentikan fungsi dengan error (integer sebagai shorthand kode error). Propagasi eksplisit memakai `fail err`. Defer tetap dijalankan saat sukses maupun gagal.

```qorx
fn buka(*u8 path) -> !i32 {
    if (path == null) {
        fail Error { code: 1, message: "path kosong" }
    }
    return 3
}

fn buka_atau_gagal(*u8 path) -> !i32 {
    i32 fd = buka(path) else err {
        fail err
    }
    return fd
}

fn main() -> i32 {
    i32 fd = buka_atau_gagal("x") else err {
        println "gagal: ", err.message
        return 1
    }
    println fd
    return 0
}
```

Untuk `!void`, panggil sebagai statement: `cek(ok) else err { ... }`. Pemakaian yang salah ditolak dengan diagnostik informatif: `E120` (`!T` tidak ditangani), `E121` (handler tidak keluar scope), `E122` (`fail` di luar fungsi `!T`/payload tidak valid), dan `E123` (binding error pada `?T`).

### 3.10 Fitur kernel

- Inline assembly (sintaks `asm` belum ditentukan).
- Atomics dan memory ordering lewat `<core/atomic>`.
- Mode `--freestanding` tanpa ketergantungan OS.

## 4. Contoh program

### 4.1 Server UDP

```qorx
#using <io>
#using <net>

fn main() -> i32 {
    net.UdpSocket sock = net.UdpSocket.bind("0.0.0.0", 8080) else {
        io.stderr <- "Gagal bind\n"
        return 1
    }
    defer sock.close()

    [1024]u8 buffer
    while (true) {
        usize n = sock.recv(buffer[:]) else {
            continue
        }
        println "Diterima ", n, " byte"
    }
    return 0
}
```

### 4.2 Kernel minimal (x86, mode teks VGA)

```qorx
#using <core/cpu>

#[packed]
struct VgaEntry {
    u8 ascii
    u8 color
}

#[no_mangle]
fn kernel_main() {
    volatile *VgaEntry vga = 0xb8000 as *VgaEntry
    vga->ascii = 'K'
    vga->color = 0x1F

    while (true) {
        cpu.halt()
    }
}
```

Contoh ini masih butuh boot code dan linker script, misalnya Multiboot untuk dijalankan di QEMU.

## 5. Modul standar

| Lapis | Syarat | Modul |
| --- | --- | --- |
| `core` | Tanpa OS dan heap | `core/mem`, `core/cpu`, `core/atomic`, `core/volatile`, `core/math`, `core/simd` |
| `alloc` | Butuh allocator | `alloc/heap`, `alloc/list`, `alloc/map`, `alloc/string` |
| `std` | Butuh OS | `io`, `fs`, `net`, `thread`, `sync`, `process`, `env`, `time`, `math`, `sys/signal`, `sys/socket` |

`std` boleh memakai `alloc` dan `core`. `alloc` hanya boleh memakai `core`. Modul v0.1: `core/mem`, `core/cpu`, `core/volatile`, `io`.

### 5.1 Usulan API `process` (belum final)

Modul `process` (lapis `std`) untuk menjalankan perintah/proses OS. Dua mode utama:

- `output()` / `run()` — **capture**: stdout/stderr ditangkap ke buffer, tidak langsung tampil ke terminal.
- `spawn()` — **inherit stdio**: stdin/stdout/stderr dipakai langsung oleh proses anak (tampil ke terminal).

```qorx
#using <io>
#using <process>

fn main() -> i32 {
    // capture
    process.Output out = process.command("ls").arg("-la").output() else {
        io.stderr <- "gagal menjalankan command\n"
        return 1
    }
    print out.stdout

    // inherit stdio (langsung ke terminal)
    i32 code = process.spawn("make", ["build"]) else {
        return 1
    }
    return code
}
```

Catatan: detail final (nama tipe/fungsi, ownership buffer output, blocking/async, argv vs shell string) masih perlu diputuskan.

### 5.2 Resolusi dan pemasangan modul std (draft)

Untuk modul builtin/stdlib dengan bentuk `#using <name>`:

- Compiler mencari modul di lokasi yang deterministik, misalnya:
  - `./std/<name>.qrx` atau `./std/<name>/mod.qrx` (relatif direktori proyek/file sumber)
  - `std/` relatif direktori kerja
  - `std/` relatif lokasi binary `qorxc`
  - path sistem seperti `/usr/share/qorx/std/` (atau lokasi install yang setara di OS lain)
- `cargo install --path .` saat ini hanya memasang binary; pemasangan stdlib harus menjadi bagian dari proses install/paket distribusi (`qorxc` + `std/`).
- Tooling install stdlib otomatis: stdlib di-embed ke binary `qorxc` (dibangun dari `std/`), sehingga `#using <...>` langsung jalan setelah `cargo install` tanpa menyalin manual.
- Perintah `qorxc std list`, `qorxc std install` (`--user` / `--system` / `--prefix <dir>`), `qorxc std which <module>`, dan `qorxc std paths`; override path pencarian lewat `QORX_STD_PATH`.
- Error modul harus informatif: `E201` untuk modul tidak ditemukan (menyebut path yang dicari, daftar modul bundled, dan solusi), `E202` untuk item `#from` yang tidak ada (menyebut item yang tersedia).

## 6. Pesan error

### 6.1 Format

```text
error[E004]: expected '(' after 'while' keyword
  --> src/server.qrx:14:11
   |
14 |     while true {
   |           ^^^^ expected '(' before condition
   |
   = help: write `while (true) {`
```

Diagnostik bisa punya label sekunder, misalnya untuk menunjuk lokasi deklarasi variabel.

### 6.2 Warna

| Elemen | Gaya | Kode ANSI |
| --- | --- | --- |
| `error` | Merah tebal | `\x1b[1;31m` |
| `warning` | Kuning tebal | `\x1b[1;33m` |
| `note`, pesan utama | Putih tebal | `\x1b[1;37m` |
| `help` | Cyan tebal | `\x1b[1;36m` |
| Gutter | Biru tebal | `\x1b[1;34m` |

Warna mati jika `stderr` bukan terminal atau `NO_COLOR` diisi nilai apa pun yang tidak kosong.

### 6.3 Registri kode

| Rentang | Kategori |
| --- | --- |
| E001–E099 | Lexer dan parser |
| E100–E199 | Tipe dan null-safety |
| E200–E299 | Memori, pointer, ownership |
| E300–E399 | Modul dan FFI |
| E400–E499 | Mode freestanding |
| W001 dst. | Warning |

| Kode | Arti |
| --- | --- |
| E004 | Kurang `(` pada kondisi |
| E104 | `null` diberikan ke tipe non-opsional |
| E108 | Dereference pointer opsional tanpa pengecekan |
| E110 | Memakai `.` pada pointer, seharusnya `->` |
| E120 | Hasil `!T` tidak ditangani dengan `else` |
| E121 | Handler `else` tidak keluar scope |
| E122 | `fail` di luar fungsi `!T` atau payload tidak valid |
| E123 | Binding error pada nilai opsional `?T` |
| E302 | Simbol tidak ditemukan di modul |
| E401 | Fitur OS (`println`, modul `std`) dipakai di freestanding |
| W001 | `;` tidak diperlukan |

### 6.4 Exit code

| Kode | Arti |
| --- | --- |
| 0 | Sukses |
| 1 | Kompilasi gagal |
| 130 | Dihentikan dengan Ctrl+C |

## 7. Arsitektur compiler

`main.qrx → Lexer → Parser → Type checker → Qorx IR → LLVM IR (.ll) → clang → binary`

- Ditulis dengan Rust.
- LLVM dipakai lewat file teks `.ll`, tanpa link ke library LLVM.
- Setiap token menyimpan `(file_id, byte_start, byte_end)`. Setiap node AST menyimpan span gabungan.
- Parser pulih di batas statement agar beberapa error muncul sekaligus.
- Kode khusus OS hanya ada di `std`.

**CLI yang direncanakan**

```bash
qorxc main.qrx -o app
qorxc boot.qrx --freestanding -o kernel.o
qorxc main.qrx --emit-llvm
```

## 8. Platform dan distribusi

| Platform | Prioritas | Catatan |
| --- | --- | --- |
| Linux x86\_64 | Utama | Tempat pengembangan |
| Termux AArch64 | Utama | Libc Bionic, butuh `clang` |
| Bare metal x86 | Tahap kernel | Diuji di QEMU |
| Windows | Opsional | ABI, socket, dan signal berbeda |

Binary untuk Termux dibuat di PC dengan `cargo ndk` atau lewat GitHub Actions. Di HP tidak perlu `rustc`.

## 9. Fase pengembangan

Setiap fase/tahap selesai jika kriterianya terpenuhi.

### Fase 0 — Bootstrap compiler

Fokus: compiler end-to-end paling minimal.

| Tahap | Isi | Kriteria selesai |
| --- | --- | --- |
| M0 | Lexer, span, diagnostik dasar | Semua contoh di dokumen ini bisa di-tokenize |
| M1 | Parser, type checker minimal, codegen | `fn main() -> i32 { return 0 }` jadi binary |

### Fase 1 — Inti bahasa

Fokus: fitur bahasa inti untuk program umum.

| Tahap | Isi | Kriteria selesai |
| --- | --- | --- |
| M2 | Variabel, fungsi, control flow, `println` | Program FizzBuzz jalan di Linux dan Termux |
| M3 | Pointer, struct, array, slice, opsional | Test null-safety lulus |

### Fase 2 — Sistem dan interoperabilitas

Fokus: modul, FFI, dan fondasi kernel/bare-metal.

| Tahap | Isi | Kriteria selesai |
| --- | --- | --- |
| M4 | Modul, FFI, `defer`, error handling | `io` dan pemanggilan fungsi C jalan |
| M5 | `--freestanding`, volatile, atomics, asm | Kernel menampilkan teks di QEMU |

### Fase 3 — Ekosistem

Fokus: stdlib, performa, dan tooling lanjutan.

| Tahap | Isi | Kriteria selesai |
| --- | --- | --- |
| M6 | `net`, `thread`, SIMD, `alloc` | Server UDP dan benchmark matriks jalan |
| M7 | Resolusi/pemasangan `std` dan modul otomatis (`qorxc` + `std/`), tooling distribusi/install | `#using <...>` bisa dipakai setelah install tanpa copy manual |
| M8 | Generics, package manager, Windows, self-hosting | Dirancang ulang setelah M6 |

## 10. Ukuran keberhasilan

- Semua contoh di PRD ini berhasil dikompilasi.
- Performa benchmark komputasi mendekati C dengan optimasi yang setara.
- Setiap kode error punya minimal satu test.
- Test suite lulus di x86\_64 dan AArch64.

## 11. Risiko

| Risiko | Mitigasi |
| --- | --- |
| Cakupan terlalu besar | Kerjakan per tahap, tahan fitur baru sampai M4 |
| Perbedaan versi LLVM di device | Hasilkan IR sederhana, uji di kedua platform |
| Sintaks sering berubah | Bekukan spesifikasi per tahap |

## 12. Keputusan yang masih terbuka

- Nama final bahasa.
- Detail error handling `!T`.
- Model ownership dan seberapa ketat keamanan memori.
- Sintaks inline assembly.
- Perilaku overflow integer.
- Aturan visibilitas (`pub`) antar modul.
- Generics: dibutuhkan lebih awal atau tidak, karena koleksi di `alloc` dan `Vec4` bergantung padanya.
