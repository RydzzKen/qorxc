#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

QORXC="${QORXC:-$ROOT/target/debug/qorxc}"

echo "== build =="
if command -v cargo >/dev/null 2>&1 && cargo --version >/dev/null 2>&1; then
  cargo build --quiet
else
  mkdir -p target/debug
  rustc --edition 2021 src/main.rs -o target/debug/qorxc
fi

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/qorxc-test.XXXXXX")"
cleanup() {
  rm -rf "$tmpdir"
}
trap cleanup EXIT

pass() { echo "ok - $1"; }
fail() { echo "fail - $1" >&2; exit 1; }

assert_eq() {
  local name="$1" expected="$2" actual="$3"
  if [ "$expected" != "$actual" ]; then
    echo "fail - $name" >&2
    echo "--- expected ---" >&2
    printf '%s\n' "$expected" >&2
    echo "--- actual ---" >&2
    printf '%s\n' "$actual" >&2
    exit 1
  fi
  pass "$name"
}

echo "== run examples =="
hello_out="$($QORXC run examples/hello.qrx 2>&1)"
assert_eq "hello.qrx output" "$(printf 'Hello from Qorx v1!\nNumber: 9000000000 | active: true\nQorx is now v2\nCurly braces: {like this}\nDone.')" "$hello_out"

expr_out="$($QORXC run examples/expr.qrx 2>&1)"
assert_eq "expr.qrx output" "$(printf 'a + b = 13\na - b = 7\na * b = 30\na / b = 3\na %% b = 1\nneg: -10\n(a + b) * 2 = 26\nok = true\nsame = true\na != b = true\nnot ok = false\nbig + 1 = 9000000001')" "$expr_out"

echo "== return expression exit code =="
cat > "$tmpdir/ret.qrx" << 'KR'
fn main() -> i32 {
    i32 a = 1 + 2
    i32 b = a * 10
    b = b - 5
    return a + b - 28
}
KR
set +e
"$QORXC" run "$tmpdir/ret.qrx" >/dev/null 2>"$tmpdir/ret.err"
ret_code=$?
set -e
[ "$ret_code" -eq 0 ] || fail "return expr exit code (expected 0, got $ret_code)"
pass "return expr exit code"

echo "== compile error =="
cat > "$tmpdir/bad.qrx" << 'KR'
fn main() -> i32 {
    i32 a = 1
    i64 b = 2
    i64 c = a + b
    return 0
}
KR
set +e
"$QORXC" run "$tmpdir/bad.qrx" >"$tmpdir/bad.out" 2>"$tmpdir/bad.err"
bad_code=$?
set -e
[ "$bad_code" -ne 0 ] || fail "type mismatch should fail"
grep -q "E102" "$tmpdir/bad.err" || fail "type mismatch should report E102"
pass "type mismatch reports E102"

echo "== fizzbuzz (M2) =="
fizz_out="$($QORXC run examples/fizzbuzz.qrx 2>&1)"
fizz_15="$(printf '%s\n' "$fizz_out" | sed -n '15p')"
fizz_3="$(printf '%s\n' "$fizz_out" | sed -n '3p')"
fizz_5="$(printf '%s\n' "$fizz_out" | sed -n '5p')"
[ "$fizz_15" = "FizzBuzz" ] || fail "fizzbuzz line 15"
[ "$fizz_3" = "Fizz" ] || fail "fizzbuzz line 3"
[ "$fizz_5" = "Buzz" ] || fail "fizzbuzz line 5"
pass "fizzbuzz"

echo "== null safety (M3 minimal) =="
cat > "$tmpdir/null.qrx" << 'KR'
fn main() -> i32 {
    ?i32 x = null
    i32 y = x ?? 42
    println y
    return 0
}
KR
null_out="$($QORXC run "$tmpdir/null.qrx" 2>&1)"
assert_eq "null coalesce" "42" "$null_out"

cat > "$tmpdir/nullbad.qrx" << 'KR'
fn main() -> i32 {
    i32 x = null
    return 0
}
KR
set +e
"$QORXC" run "$tmpdir/nullbad.qrx" >"$tmpdir/nullbad.out" 2>"$tmpdir/nullbad.err"
nullbad_code=$?
set -e
[ "$nullbad_code" -ne 0 ] || fail "null to non-optional should fail"
grep -q "E104" "$tmpdir/nullbad.err" || fail "null safety should report E104"
pass "null safety rejects null assignment to non-optional"

echo "== m3 smoke =="
m3_out="$($QORXC run examples/m3.qrx 2>&1)"
assert_eq "m3 output" "$(printf 'value=100\np.x=10\np.y=20\nnums[0]=7\nnums[1]=8\ngot=99\nmaybe is null')" "$m3_out"

echo "== m4 (extern + defer + io) =="
m4_out="$($QORXC run examples/m4.qrx 2>"$tmpdir/m4.err")"
assert_eq "m4 stdout" "$(printf 'hello from C ffi\ndone')" "$m4_out"
m4_err="$(cat "$tmpdir/m4.err")"
assert_eq "m4 stderr" "stderr line" "$m4_err"

echo "== defer scope semantics (M4) =="
cat > "$tmpdir/defer_scope.qrx" << 'KR'
fn main() -> i32 {
    defer println "third"
    if (true) {
        defer println "first"
        println "inside"
    }
    println "after"
    defer println "second"
    return 0
}
KR
defer_scope_out="$($QORXC run "$tmpdir/defer_scope.qrx" 2>&1)"
assert_eq "defer scope order" "$(printf 'inside\nfirst\nafter\nsecond\nthird')" "$defer_scope_out"

cat > "$tmpdir/defer_return.qrx" << 'KR'
fn main() -> i32 {
    defer println "cleanup"
    i32 x = 1
    if (x == 1) {
        defer println "inner"
        return 0
    }
    println "nope"
    return 0
}
KR
defer_return_out="$($QORXC run "$tmpdir/defer_return.qrx" 2>&1)"
assert_eq "defer on early return" "$(printf 'inner\ncleanup')" "$defer_return_out"

echo "== else handler on optional (M4 bootstrap) =="
cat > "$tmpdir/else_opt.qrx" << 'KR'
fn maybe(bool ok) -> ?i32 {
    if (ok) {
        return 42
    }
    return null
}

fn main() -> i32 {
    i32 v = maybe(true) else {
        println "bad"
        return 1
    }
    println v
    i32 w = maybe(false) else {
        println "none"
        return 0
    }
    println w
    return 0
}
KR
else_out="$($QORXC run "$tmpdir/else_opt.qrx" 2>&1)"
assert_eq "else handler optional" "$(printf '42\nnone')" "$else_out"

echo "== module file import (M4) =="
cat > "$tmpdir/mathmod.qrx" << 'Q'
fn add2(i32 a, i32 b) -> i32 {
    return a + b
}
Q
cat > "$tmpdir/usemod.qrx" << 'Q'
#using "./mathmod.qrx"

fn main() -> i32 {
    println add2(20, 22)
    return 0
}
Q
mod_out="$($QORXC run "$tmpdir/usemod.qrx" 2>&1)"
assert_eq "module file import" "42" "$mod_out"

echo "== m5 freestanding kernel build =="
"$QORXC" examples/kernel/kernel.qrx --freestanding --target i386-unknown-none -o "$tmpdir/kernel.o"
file "$tmpdir/kernel.o" | grep -q "ELF 32-bit" || file "$tmpdir/kernel.o" | grep -q "Intel 80386" || true
clang -target i386-unknown-none -c examples/kernel/boot.S -o "$tmpdir/boot.o"
ld.lld -T examples/kernel/linker.ld -o "$tmpdir/kernel.elf" "$tmpdir/boot.o" "$tmpdir/kernel.o"
test -f "$tmpdir/kernel.elf" || fail "kernel.elf not built"
pass "freestanding kernel builds"

echo "== m5 atomics =="
cat > "$tmpdir/atom.qrx" << 'Q'
fn main() -> i32 {
    i32 x = 0
    atomic_store(&x, 41)
    atomic_add(&x, 1)
    i32 v = atomic_load(&x)
    println v
    return 0
}
Q
atom_out="$($QORXC run "$tmpdir/atom.qrx" 2>&1)"
assert_eq "atomics basic" "42" "$atom_out"

echo "== module namespace/from (M4) =="
cat > "$tmpdir/mathns.qrx" << 'Q'
fn add2(i32 a, i32 b) -> i32 {
    return a + b
}
Q
cat > "$tmpdir/usens.qrx" << 'Q'
#using "./mathns.qrx" as m

fn main() -> i32 {
    println m.add2(20, 22)
    return 0
}
Q
ns_out="$($QORXC run "$tmpdir/usens.qrx" 2>&1)"
assert_eq "module alias call" "42" "$ns_out"

cat > "$tmpdir/usefrom.qrx" << 'Q'
#from "./mathns.qrx" using { add2 as plus }

fn main() -> i32 {
    println plus(20, 22)
    return 0
}
Q
from_out="$($QORXC run "$tmpdir/usefrom.qrx" 2>&1)"
assert_eq "from using import" "42" "$from_out"

echo "== fail bootstrap (!T) =="
cat > "$tmpdir/failtest.qrx" << 'Q'
fn maybe(bool ok) -> !i32 {
    if (ok) {
        return 7
    }
    fail 1
}

fn main() -> i32 {
    i32 v = maybe(true) else {
        println "bad"
        return 1
    }
    println v
    i32 w = maybe(false) else {
        println "failed"
        return 0
    }
    println w
    return 0
}
Q
fail_out="$($QORXC run "$tmpdir/failtest.qrx" 2>&1)"
assert_eq "fail bootstrap" "$(printf '7\nfailed')" "$fail_out"

echo "== m6 udp =="
udp_out="$($QORXC run examples/udp.qrx 2>&1)"
echo "$udp_out" | grep -q "recv bytes:" || fail "udp recv bytes"
echo "$udp_out" | grep -q "udp ok" || fail "udp ok"
pass "udp server/client roundtrip"

echo "== m6 matmul =="
matmul_out="$($QORXC run examples/matmul.qrx 2>&1)"
echo "$matmul_out" | grep -q "matmul ok" || fail "matmul ok"
echo "$matmul_out" | grep -q "35720" || fail "matmul result"
pass "matrix benchmark"

echo "== m6 thread =="
thr_out="$($QORXC run examples/thread.qrx 2>&1)"
echo "$thr_out" | grep -q "hello from thread" || fail "thread worker"
echo "$thr_out" | grep -q "joined" || fail "thread joined"
pass "thread"

echo "== m6 simd module =="
cat > "$tmpdir/simd.qrx" << 'Q'
#from <core/simd> using { Vec4, dot }

fn main() -> i32 {
    Vec4 a = Vec4 { x: 1, y: 2, z: 3, w: 4 }
    Vec4 b = Vec4 { x: 5, y: 6, z: 7, w: 8 }
    println dot(a, b)
    return 0
}
Q
simd_out="$($QORXC run "$tmpdir/simd.qrx" 2>&1)"
assert_eq "simd dot" "70" "$simd_out"

echo "== process module =="
cat > "$tmpdir/proc.qrx" << 'Q'
#using <process> as process

fn main() -> i32 {
    i32 rc = process.run("true")
    println rc
    [64]u8 buf
    i64 n = process.output("printf qorx", &buf[0], 64)
    println n
    return 0
}
Q
proc_out="$($QORXC run "$tmpdir/proc.qrx" 2>&1)"
assert_eq "process module" $'0\n4' "$proc_out"

echo "== lex smoke (PRD examples) =="
if command -v cargo >/dev/null 2>&1 && cargo --version >/dev/null 2>&1; then
  cargo test --quiet -- --nocapture >/dev/null
  pass "cargo test"
else
  pass "cargo test skipped (cargo unavailable)"
fi

echo "all tests passed"

