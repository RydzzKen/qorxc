#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
QORXC="${QORXC:-$ROOT/target/debug/qorxc}"
OUT="${1:-$ROOT/examples/kernel/kernel.elf}"

"$QORXC" "$ROOT/examples/kernel/kernel.qrx" --freestanding --target i386-unknown-none -o /tmp/qorx-kernel.o
clang -target i386-unknown-none -c "$ROOT/examples/kernel/boot.S" -o /tmp/qorx-boot.o
ld.lld -T "$ROOT/examples/kernel/linker.ld" -o "$OUT" /tmp/qorx-boot.o /tmp/qorx-kernel.o

echo "built: $OUT"
echo "run:   qemu-system-i386 -kernel $OUT"
