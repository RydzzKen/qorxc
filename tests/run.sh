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

echo "== m4 full error model (!T) =="
cat > "$tmpdir/errfull.qrx" << 'Q'
fn open(bool ok) -> !i32 {
    defer println "cleanup"
    if (!ok) {
        fail Error { code: 7, message: "boom" }
    }
    return 42
}

fn wrap(bool ok) -> !i32 {
    i32 v = open(ok) else err {
        println "wrapped"
        fail err
    }
    return v
}

fn main() -> i32 {
    i32 v = wrap(true) else {
        println "unexpected"
        return 1
    }
    println v
    i32 w = wrap(false) else err {
        println err.code
        println err.message
        return 0
    }
    println w
    return 1
}
Q
errfull_out="$($QORXC run "$tmpdir/errfull.qrx" 2>&1)"
assert_eq "error payload + propagation + defers on fail" "$(printf 'cleanup\n42\ncleanup\nwrapped\n7\nboom')" "$errfull_out"

cat > "$tmpdir/errvoid.qrx" << 'Q'
fn check(bool ok) -> !void {
    if (!ok) {
        fail Error { code: 9, message: "bad check" }
    }
    println "check ok"
}

fn main() -> i32 {
    check(true) else err {
        println err.code
        return 1
    }
    check(false) else err {
        println err.code
        println err.message
        return 0
    }
    return 2
}
Q
errvoid_out="$($QORXC run "$tmpdir/errvoid.qrx" 2>&1)"
assert_eq "!void fallible call handling" "$(printf 'check ok\n9\nbad check')" "$errvoid_out"

echo "== m4 full error diagnostics =="
cat > "$tmpdir/errunhandled.qrx" << 'Q'
fn f() -> !i32 {
    fail 1
}

fn main() -> i32 {
    i32 x = f()
    return 0
}
Q
set +e
"$QORXC" run "$tmpdir/errunhandled.qrx" >"$tmpdir/errunhandled.out" 2>"$tmpdir/errunhandled.err"
errunhandled_code=$?
set -e
[ "$errunhandled_code" -ne 0 ] || fail "unhandled !T should fail"
grep -q "E120" "$tmpdir/errunhandled.err" || fail "unhandled !T reports E120"
grep -q "must be handled with \`else\`" "$tmpdir/errunhandled.err" || fail "unhandled !T explains else"
grep -q "else err" "$tmpdir/errunhandled.err" || fail "unhandled !T help shows binding form"
pass "unhandled !T informative error"

cat > "$tmpdir/errnoexit.qrx" << 'Q'
fn f() -> !i32 {
    fail 1
}

fn main() -> i32 {
    i32 x = f() else {
        println "ignored"
    }
    return 0
}
Q
set +e
"$QORXC" run "$tmpdir/errnoexit.qrx" >"$tmpdir/errnoexit.out" 2>"$tmpdir/errnoexit.err"
errnoexit_code=$?
set -e
[ "$errnoexit_code" -ne 0 ] || fail "handler without exit should fail"
grep -q "E121" "$tmpdir/errnoexit.err" || fail "handler without exit reports E121"
grep -q "must exit the scope" "$tmpdir/errnoexit.err" || fail "handler diagnostic explains exit requirement"
pass "else handler must exit informative error"

cat > "$tmpdir/errfailnormal.qrx" << 'Q'
fn main() -> i32 {
    fail 1
}
Q
set +e
"$QORXC" run "$tmpdir/errfailnormal.qrx" >"$tmpdir/errfailnormal.out" 2>"$tmpdir/errfailnormal.err"
errfailnormal_code=$?
set -e
[ "$errfailnormal_code" -ne 0 ] || fail "fail in non-fallible function should fail"
grep -q "E122" "$tmpdir/errfailnormal.err" || fail "fail outside !T reports E122"
grep -q "returning \`!T\`" "$tmpdir/errfailnormal.err" || fail "fail diagnostic mentions !T return"
grep -q -- "-> !i32" "$tmpdir/errfailnormal.err" || fail "fail diagnostic shows !T help"
pass "fail outside !T informative error"

cat > "$tmpdir/erroptbind.qrx" << 'Q'
fn f() -> ?i32 {
    return null
}

fn main() -> i32 {
    i32 x = f() else err {
        return 1
    }
    return 0
}
Q
set +e
"$QORXC" run "$tmpdir/erroptbind.qrx" >"$tmpdir/erroptbind.out" 2>"$tmpdir/erroptbind.err"
erroptbind_code=$?
set -e
[ "$erroptbind_code" -ne 0 ] || fail "binding error on optional should fail"
grep -q "E123" "$tmpdir/erroptbind.err" || fail "else err on optional reports E123"
grep -q "optional \`?T\`" "$tmpdir/erroptbind.err" || fail "optional binding diagnostic explains ?T"
grep -q "only \`!T\` supports" "$tmpdir/erroptbind.err" || fail "optional binding help mentions !T"
pass "optional cannot bind error payload"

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

echo "== m7 std tooling =="
list_out="$("$QORXC" std list 2>&1)"
echo "$list_out" | grep -q "process" || fail "std list mentions process"
echo "$list_out" | grep -q "core/simd" || fail "std list mentions core/simd"
pass "std list"

which_out="$(QORX_STD_PATH="" "$QORXC" std which process 2>&1)"
echo "$which_out" | grep -q "<std>/process.qrx" || fail "std which embedded process (got: $which_out)"
pass "std which embedded std"

prefix="$tmpdir/prefix"
install_out="$("$QORXC" std install --prefix "$prefix" 2>&1)"
echo "$install_out" | grep -q "installed" || fail "std install --prefix output"
[ -f "$prefix/share/qorx/std/process.qrx" ] || fail "std install process.qrx"
[ -f "$prefix/share/qorx/std/core/simd.qrx" ] || fail "std install core/simd.qrx"
pass "std install --prefix"

xdg="$tmpdir/xdg"
user_install_out="$(XDG_DATA_HOME="$xdg" HOME="$tmpdir/home" "$QORXC" std install --user 2>&1)"
echo "$user_install_out" | grep -q "installed" || fail "std install --user output"
[ -f "$xdg/qorx/std/process.qrx" ] || fail "std install --user process.qrx"
pass "std install --user"

echo "== std stdio =="
cat > "$tmpdir/stdio_test.qrx" << 'Q'
#using <stdio> as stdio

fn main() -> i32 {
    [128]u8 buf
    i64 n = stdio.read_line(&buf[0], 128)
    println n
    println &buf[0]
    return 0
}
Q
stdio_out="$(printf "hello\n" | "$QORXC" run "$tmpdir/stdio_test.qrx" 2>&1)"
assert_eq "stdio read_line" $'5\nhello' "$stdio_out"

cat > "$tmpdir/stdio_pw.qrx" << 'Q'
#using <stdio> as stdio

fn main() -> i32 {
    [128]u8 buf
    i64 n = stdio.prompt_password("pw: ", &buf[0], 128)
    println n
    println &buf[0]
    return 0
}
Q
pw_out="$(printf "secret\n" | "$QORXC" run "$tmpdir/stdio_pw.qrx" 2>&1)"
assert_eq "stdio prompt_password (non-tty fallback)" $'pw: 6\nsecret' "$pw_out"

cat > "$tmpdir/stdio_mask.qrx" << 'Q'
#using <stdio> as stdio

fn main() -> i32 {
    [128]u8 buf
    i64 n = stdio.read_password_masked(&buf[0], 128, 42)
    println n
    println &buf[0]
    return 0
}
Q
mask_out="$(printf "abc\n" | "$QORXC" run "$tmpdir/stdio_mask.qrx" 2>&1)"
assert_eq "stdio read_password_masked (non-tty fallback)" $'3\nabc' "$mask_out"
pass "std stdio input helpers"

# Isolated binary cwd with no std/ nearby: bundled std must still work.
iso="$tmpdir/isolated"
work="$tmpdir/work"
mkdir -p "$iso" "$work"
cp "$QORXC" "$iso/qorxc"
cat > "$work/usestd.qrx" << 'Q'
#using <process> as process

fn main() -> i32 {
    i32 rc = process.run("true")
    println rc
    return 0
}
Q
iso_out="$(cd "$work" && QORX_STD_PATH="" "$iso/qorxc" run usestd.qrx 2>&1)"
assert_eq "bundled std works after isolated install" "0" "$iso_out"

echo "== m7 informative module errors =="
cat > "$tmpdir/badmod.qrx" << 'Q'
#using <no_such_module> as m

fn main() -> i32 {
    return 0
}
Q
set +e
QORX_STD_PATH="" "$QORXC" run "$tmpdir/badmod.qrx" >"$tmpdir/badmod.out" 2>"$tmpdir/badmod.err"
badmod_code=$?
set -e
[ "$badmod_code" -ne 0 ] || fail "unknown module should fail"
grep -q "E201" "$tmpdir/badmod.err" || fail "unknown module reports E201"
grep -q "module \`no_such_module\` not found" "$tmpdir/badmod.err" || fail "unknown module names module"
grep -q "Bundled modules:" "$tmpdir/badmod.err" || fail "unknown module lists bundled modules"
grep -q "qorxc std list" "$tmpdir/badmod.err" || fail "unknown module hints std list"
grep -q "QORX_STD_PATH" "$tmpdir/badmod.err" || fail "unknown module hints QORX_STD_PATH"
pass "unknown std module informative error"

cat > "$tmpdir/badlocal.qrx" << 'Q'
#using "./missing_file.qrx"

fn main() -> i32 {
    return 0
}
Q
set +e
"$QORXC" run "$tmpdir/badlocal.qrx" >"$tmpdir/badlocal.out" 2>"$tmpdir/badlocal.err"
badlocal_code=$?
set -e
[ "$badlocal_code" -ne 0 ] || fail "missing local module should fail"
grep -q "E201" "$tmpdir/badlocal.err" || fail "missing local module reports E201"
grep -q "cannot find module \`./missing_file.qrx\`" "$tmpdir/badlocal.err" || fail "missing local module names path"
grep -q "relative to" "$tmpdir/badlocal.err" || fail "missing local module shows base dir"
pass "missing local module informative error"

cat > "$tmpdir/baditem.qrx" << 'Q'
#from <process> using { not_a_symbol }

fn main() -> i32 {
    return 0
}
Q
set +e
QORX_STD_PATH="" "$QORXC" run "$tmpdir/baditem.qrx" >"$tmpdir/baditem.out" 2>"$tmpdir/baditem.err"
baditem_code=$?
set -e
[ "$baditem_code" -ne 0 ] || fail "missing export should fail"
grep -q "E202" "$tmpdir/baditem.err" || fail "missing export reports E202"
grep -q "not_a_symbol" "$tmpdir/baditem.err" || fail "missing export names symbol"
grep -q "available items" "$tmpdir/baditem.err" || fail "missing export lists available items"
pass "missing module export informative error"

echo "== m8 generics =="
cat > "$tmpdir/generics.qrx" << 'Q'
struct Box<T> {
    T value
}

struct Pair<A, B> {
    A first
    B second
}

fn identity<T>(T x) -> T {
    return x
}

fn choose<T>(bool ok, T a, T b) -> T {
    if (ok) {
        return a
    }
    return b
}

fn unwrap<T>(Box<T> b) -> T {
    return b.value
}

fn maybe<T>(bool ok, T v) -> !T {
    if (!ok) {
        fail Error { code: 4, message: "nope" }
    }
    return v
}

fn main() -> i32 {
    i32 a = identity(7)
    println a
    i64 b = identity<i64>(9)
    println b
    i64 c = choose(true, b, 3)
    println c
    Box<i32> box = Box<i32> { value: 55 }
    println unwrap(box)
    Pair<i32, i64> pair = Pair<i32, i64> { first: 3, second: 9000000000 }
    println pair.first
    println pair.second
    i32 x = maybe(true, 77) else err {
        println err.code
        return 1
    }
    println x
    i32 y = maybe(false, 1) else err {
        println err.code
        println err.message
        return 0
    }
    return 2
}
Q
gen_out="$($QORXC run "$tmpdir/generics.qrx" 2>&1)"
assert_eq "generic functions and generic structs" "$(printf '7\n9\n9\n55\n3\n9000000000\n77\n4\nnope')" "$gen_out"

cat > "$tmpdir/genuninfer.qrx" << 'Q'
fn make<T>() -> T {
    T x
    return x
}

fn main() -> i32 {
    make()
    return 0
}
Q
set +e
"$QORXC" run "$tmpdir/genuninfer.qrx" >"$tmpdir/genuninfer.out" 2>"$tmpdir/genuninfer.err"
genuninfer_code=$?
set -e
[ "$genuninfer_code" -ne 0 ] || fail "uninferred generic call should fail"
grep -q "E130" "$tmpdir/genuninfer.err" || fail "uninferred generic reports E130"
grep -q "cannot infer generic type parameter" "$tmpdir/genuninfer.err" || fail "E130 explains inference"
pass "generic inference diagnostic"

cat > "$tmpdir/genarity.qrx" << 'Q'
fn identity<T>(T x) -> T {
    return x
}

fn main() -> i32 {
    i32 x = identity<i32, i64>(1)
    return 0
}
Q
set +e
"$QORXC" run "$tmpdir/genarity.qrx" >"$tmpdir/genarity.out" 2>"$tmpdir/genarity.err"
genarity_code=$?
set -e
[ "$genarity_code" -ne 0 ] || fail "wrong generic arity should fail"
grep -q "E131" "$tmpdir/genarity.err" || fail "wrong generic arity reports E131"
grep -q "expects 1 type argument" "$tmpdir/genarity.err" || fail "E131 explains arity"
pass "generic arity diagnostic"

cat > "$tmpdir/gennested.qrx" << 'Q'
struct Box<T> {
    T value
}

struct Wrap<T> {
    Box<T> inner
}

fn unwrap<T>(Box<T> b) -> T {
    return b.value
}

fn unwrap_wrap<T>(Wrap<T> w) -> T {
    return w.inner.value
}

fn negative<T>(T x) -> T {
    return x
}

fn main() -> i32 {
    println unwrap(Box<i32> { value: 77 })
    Wrap<i64> w = Wrap<i64> { inner: Box<i64> { value: 9000000000 } }
    println unwrap_wrap(w)
    println negative(-5)
    return 0
}
Q
gen_nested_out="$($QORXC run "$tmpdir/gennested.qrx" 2>&1)"
assert_eq "nested/direct generic inference" "$(printf '77\n9000000000\n-5')" "$gen_nested_out"

cat > "$tmpdir/genrecursive.qrx" << 'Q'
struct Node<T> {
    T value
    *Node<T> next
}

fn main() -> i32 {
    Node<i32> n
    return 0
}
Q
set +e
"$QORXC" run "$tmpdir/genrecursive.qrx" >"$tmpdir/genrecursive.out" 2>"$tmpdir/genrecursive.err"
genrecursive_code=$?
set -e
[ "$genrecursive_code" -ne 0 ] || fail "recursive generic struct should fail"
grep -q "E133" "$tmpdir/genrecursive.err" || fail "recursive generic struct reports E133"
grep -q "recursive generic struct" "$tmpdir/genrecursive.err" || fail "E133 explains recursion"
pass "recursive generic struct diagnostic"

echo "== m8 package manager =="
pkgroot="$tmpdir/pkg"
mkdir -p "$pkgroot"
(
  cd "$pkgroot"
  "$QORXC" new mylib >/dev/null
  "$QORXC" new app >/dev/null
)
cat > "$pkgroot/mylib/src/mylib.qrx" << 'Q'
fn twice(i32 x) -> i32 {
    return x * 2
}
Q
cat > "$pkgroot/app/qorx.toml" << 'Q'
[package]
name = "app"
version = "0.1.0"
main = "src/main.qrx"

[dependencies]
mylib = { path = "../mylib" }
Q
cat > "$pkgroot/app/src/main.qrx" << 'Q'
#using <mylib> as lib

fn main() -> i32 {
    println lib.twice(21)
    return 0
}
Q
pkg_build="$(cd "$pkgroot/app" && "$QORXC" build 2>&1)"
echo "$pkg_build" | grep -q "built app" || fail "package build output"
[ -x "$pkgroot/app/build/app" ] || fail "package build binary"
[ -f "$pkgroot/app/qorx.lock" ] || fail "package lockfile written"
grep -q 'name = "mylib"' "$pkgroot/app/qorx.lock" || fail "lockfile records dependency"
grep -q 'path = "../mylib"' "$pkgroot/app/qorx.lock" || fail "lockfile records dependency path"
pass "package new/build/lockfile with path dependency"

pkg_run="$(cd "$pkgroot/app" && "$QORXC" run 2>&1)"
assert_eq "package run with dependency module" "42" "$pkg_run"
pkg_run_rel="$(cd "$pkgroot/app" && "$QORXC" run --release 2>&1)"
assert_eq "package release run" "42" "$pkg_run_rel"

pkg_init="$tmpdir/pkginit"
mkdir -p "$pkg_init"
"$QORXC" init "$pkg_init" >/dev/null
[ -f "$pkg_init/qorx.toml" ] || fail "qorxc init manifest"
[ -f "$pkg_init/src/main.qrx" ] || fail "qorxc init main"
pass "package init"

# Transitive path dependencies and package-lock coverage.
mkdir -p "$tmpdir/pkgtrans/base/src" "$tmpdir/pkgtrans/mid/src" "$tmpdir/pkgtrans/app/src"
cat > "$tmpdir/pkgtrans/base/qorx.toml" << 'Q'
[package]
name = "base"
version = "0.1.0"
main = "src/base.qrx"
Q
cat > "$tmpdir/pkgtrans/base/src/base.qrx" << 'Q'
fn baseval() -> i32 {
    return 10
}
Q
cat > "$tmpdir/pkgtrans/mid/qorx.toml" << 'Q'
[package]
name = "mid"
version = "0.1.0"
main = "src/mid.qrx"

[dependencies]
base = { path = "../base" }
Q
cat > "$tmpdir/pkgtrans/mid/src/mid.qrx" << 'Q'
#using <base> as base

fn midval(i32 x) -> i32 {
    return base.baseval() + x
}
Q
cat > "$tmpdir/pkgtrans/app/qorx.toml" << 'Q'
[package]
name = "app"
version = "0.1.0"
main = "src/main.qrx"

[dependencies]
mid = { path = "../mid" }
Q
cat > "$tmpdir/pkgtrans/app/src/helper.qrx" << 'Q'
fn bump(i32 x) -> i32 {
    return x + 1
}
Q
cat > "$tmpdir/pkgtrans/app/src/main.qrx" << 'Q'
#using <app/helper> as helper
#using <mid> as m

fn main() -> i32 {
    println helper.bump(m.midval(5))
    return 0
}
Q
pkg_trans_out="$(cd "$tmpdir/pkgtrans/app" && "$QORXC" run 2>&1)"
assert_eq "transitive package dependencies and root modules" "16" "$pkg_trans_out"
grep -q 'name = "base"' "$tmpdir/pkgtrans/app/qorx.lock" || fail "lockfile includes transitive dependency"
grep -q 'name = "mid"' "$tmpdir/pkgtrans/app/qorx.lock" || fail "lockfile includes direct dependency"
pass "package transitive dependencies"

# Dependency cycles must be rejected with a useful error.
mkdir -p "$tmpdir/pkgcycle/one/src" "$tmpdir/pkgcycle/two/src"
cat > "$tmpdir/pkgcycle/one/qorx.toml" << 'Q'
[package]
name = "one"
version = "0.1.0"
main = "src/main.qrx"

[dependencies]
two = { path = "../two" }
Q
cat > "$tmpdir/pkgcycle/two/qorx.toml" << 'Q'
[package]
name = "two"
version = "0.1.0"
main = "src/main.qrx"

[dependencies]
one = { path = "../one" }
Q
printf 'fn main() -> i32 { return 0 }\n' > "$tmpdir/pkgcycle/one/src/main.qrx"
printf 'fn main() -> i32 { return 0 }\n' > "$tmpdir/pkgcycle/two/src/main.qrx"
set +e
(cd "$tmpdir/pkgcycle/one" && "$QORXC" build) >"$tmpdir/pkgcycle.out" 2>"$tmpdir/pkgcycle.err"
pkgcycle_code=$?
set -e
[ "$pkgcycle_code" -ne 0 ] || fail "dependency cycle should fail"
grep -q "dependency cycle" "$tmpdir/pkgcycle.err" || fail "dependency cycle diagnostic"
pass "package dependency cycle diagnostic"

echo "== m8 windows target =="
"$QORXC" examples/hello.qrx --emit-llvm --target windows -o "$tmpdir/winhello"
grep -q 'target triple = "x86_64-pc-windows-gnu"' "$tmpdir/winhello.ll" || fail "windows target triple"
pass "windows target IR emission"

"$QORXC" examples/hello.qrx --emit-llvm --target windows-arm64 -o "$tmpdir/winarm"
grep -q 'target triple = "aarch64-pc-windows-gnu"' "$tmpdir/winarm.ll" || fail "windows-arm64 target triple"
pass "windows arm64 target alias"

"$QORXC" examples/hello.qrx --emit-llvm --target linux -o "$tmpdir/winlin"
grep -q 'target triple = "x86_64-unknown-linux-gnu"' "$tmpdir/winlin.ll" || fail "linux target alias"
pass "linux target alias"

cat > "$tmpdir/winobj.qrx" << 'Q'
fn main() -> i32 {
    return 0
}
Q
"$QORXC" "$tmpdir/winobj.qrx" --freestanding --target windows -o "$tmpdir/winobj.o"
[ -s "$tmpdir/winobj.o" ] || fail "windows freestanding object generated"
if command -v od >/dev/null 2>&1; then
  coff_magic="$(od -An -tx1 -N2 "$tmpdir/winobj.o" | tr -d ' \n')"
  [ "$coff_magic" = "6486" ] || fail "windows freestanding object is COFF (got $coff_magic)"
fi
pass "windows freestanding COFF object"

if command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
  "$QORXC" "$tmpdir/winobj.qrx" --target windows -o "$tmpdir/winhello.exe"
  [ -s "$tmpdir/winhello.exe" ] || fail "windows hosted exe generated"
  if command -v file >/dev/null 2>&1; then
    file "$tmpdir/winhello.exe" | grep -q "PE32+" || fail "windows hosted exe is PE32+"
  fi
  pass "windows hosted PE link (mingw-w64)"
else
  echo "SKIP: windows hosted PE link (mingw-w64 not found)"
fi

echo "== m8 selfhost std foundations =="
cat > "$tmpdir/fsstr.qrx" << Q
#using <fs> as fs
#using <string> as st

fn main() -> i32 {
    println st.str_length("qorx m8")

    [64]u8 copybuf
    i64 copied = st.str_copy(&copybuf[0], "qorx m8", 64)
    println copied
    println &copybuf[0]
    bool same = st.str_equal(&copybuf[0], &copybuf[0])
    println same

    i64 w = fs.write_file("$tmpdir/fsio.txt", "hello selfhost", 14)
    println w
    [64]u8 buf
    i64 n = fs.read_file("$tmpdir/fsio.txt", &buf[0], 63)
    println n
    *u8 end = (&buf[0] as i64 + n) as *u8
    *end = 0
    println &buf[0]
    i64 rm = fs.remove_file("$tmpdir/fsio.txt")
    println rm
    return 0
}
Q
fsstr_out="$($QORXC run "$tmpdir/fsstr.qrx" 2>&1)"
assert_eq "fs/string std modules" "$(printf '7\n7\nqorx m8\ntrue\n14\n14\nhello selfhost\n0')" "$fsstr_out"
[ ! -e "$tmpdir/fsio.txt" ] || fail "fs.remove_file removes file"
pass "std fs/string modules"

cat > "$tmpdir/m8d1.qrx" << 'Q'
#using <env> as env
#using <path> as path
#using <buf> as buf
#using <fs> as fs

fn main() -> i32 {
    [128]u8 out
    i64 n = path.basename("/tmp/hello.qrx", &out[0], 128)
    println n
    println &out[0]
    i64 dn = path.dirname("/tmp/hello.qrx", &out[0], 128)
    println dn
    println &out[0]
    i64 jn = path.join("/tmp", "hello.qrx", &out[0], 128)
    println jn
    println &out[0]

    buf.ByteBuf b = buf.new_buf()
    buf.push_cstr(&b, "hello")
    buf.push_byte(&b, 32)
    buf.push_cstr(&b, "qorx")
    *u8 s = buf.cstr(&b)
    println b.len
    println s

    i64 w = fs.write_file("/tmp/qorx-m8d1.txt", b.data, b.len)
    println w
    [64]u8 rb
    i64 rn = fs.read_file("/tmp/qorx-m8d1.txt", &rb[0], 63)
    *u8 end = (&rb[0] as i64 + rn) as *u8
    *end = 0
    println &rb[0]
    fs.remove_file("/tmp/qorx-m8d1.txt")
    buf.free_buf(&b)

    *u8 missing = env.get("QORX_M8D1_MISSING_12345")
    if (missing == 0 as *u8) {
        println "noenv"
    } else {
        println "env"
    }
    return 0
}
Q
m8d1_out="$($QORXC run "$tmpdir/m8d1.qrx" 2>&1)"
assert_eq "env/path/buf std foundations" "$(printf '9\nhello.qrx\n4\n/tmp\n14\n/tmp/hello.qrx\n10\nhello qorx\n10\nhello qorx\nnoenv')" "$m8d1_out"
pass "std env/path/buf modules"

# M8d1: argv/argc helpers and richer file metadata
cat > "$tmpdir/m8d1meta.qrx" << Q
#using <fs> as fs

fn main() -> i32 {
    i64 w = fs.write_file("$tmpdir/meta.txt", "abcdef", 6)
    println w
    println fs.exists("$tmpdir/meta.txt")
    println fs.is_file("$tmpdir/meta.txt")
    println fs.is_dir("$tmpdir/meta.txt")
    println fs.file_size("$tmpdir/meta.txt")
    println fs.is_dir("$tmpdir")
    println fs.is_file("$tmpdir")
    println fs.exists("$tmpdir/no-such-m8d1-file")
    fs.FileInfo fi = fs.file_info("$tmpdir/meta.txt")
    println fi.exists
    println fi.is_file
    println fi.size
    fs.FileInfo di = fs.file_info("$tmpdir")
    println di.is_dir
    fs.FileInfo mi = fs.file_info("$tmpdir/no-such-m8d1-file")
    println mi.exists
    println mi.size
    fs.remove_file("$tmpdir/meta.txt")
    println fs.exists("$tmpdir/meta.txt")
    return 0
}
Q
m8d1meta_out="$($QORXC run "$tmpdir/m8d1meta.qrx" 2>&1)"
assert_eq "fs metadata std api" "$(printf '6\ntrue\ntrue\nfalse\n6\ntrue\nfalse\nfalse\ntrue\ntrue\n6\ntrue\nfalse\n-1\nfalse')" "$m8d1meta_out"
pass "std fs metadata api"

cat > "$tmpdir/m8d1args.qrx" << 'Q'
#using <env> as env

fn main() -> i32 {
    env.ArgList args = env.args_load()
    println env.argc(args)
    println env.argv(args, 1)
    println env.argv(args, 2)
    bool oob = env.argv(args, 9) == 0 as *u8
    println oob
    env.args_free(args)
    return 0
}
Q
"$QORXC" "$tmpdir/m8d1args.qrx" -o "$tmpdir/m8d1args_bin" >/tmp/qorxc_m8d1args.log 2>&1
m8d1args_out="$("$tmpdir/m8d1args_bin" alpha beta 2>&1)"
assert_eq "env argc/argv std api" "$(printf '3\nalpha\nbeta\ntrue')" "$m8d1args_out"
pass "std env argc/argv api"

echo "== m8d2 enums/match/sizeof/vec =="
cat > "$tmpdir/m8d2.qrx" << 'Q'
enum Color {
    Red,
    Green,
    Blue
}

fn name(Color c) -> i32 {
    match (c) {
        Color.Red => { return 10 }
        Color.Green => { return 20 }
        _ => { return 30 }
    }
}

struct Pair {
    i64 a
    i64 b
}

fn main() -> i32 {
    Color c = Color.Blue
    println c
    println name(c)
    println name(Color.Red)
    println sizeof(i32)
    println sizeof(Pair)
    println alignof(Pair)
    return 0
}
Q
m8d2_out="$($QORXC run "$tmpdir/m8d2.qrx" 2>&1)"
assert_eq "enum/match/sizeof" "$(printf '2\n30\n10\n4\n16\n8')" "$m8d2_out"

cat > "$tmpdir/m8d2vec.qrx" << 'Q'
#using <vec> as vec

fn main() -> i32 {
    vec.Vec<i32> v = vec.vec_new<i32>()
    vec.vec_push<i32>(&v, 10)
    vec.vec_push<i32>(&v, 20)
    vec.vec_push<i32>(&v, 30)
    println vec.vec_len<i32>(&v)
    println vec.vec_get<i32>(&v, 0)
    println vec.vec_get<i32>(&v, 2)
    vec.vec_set<i32>(&v, 1, 99)
    println vec.vec_get<i32>(&v, 1)
    vec.vec_free<i32>(&v)
    return 0
}
Q
m8d2vec_out="$($QORXC run "$tmpdir/m8d2vec.qrx" 2>&1)"
assert_eq "generic vec std" "$(printf '3\n10\n30\n99')" "$m8d2vec_out"

pass "std generic vec module"

cat > "$tmpdir/m8d2payload.qrx" << 'Q'
enum Value {
    Num(i64),
    Text(*u8),
    None
}

fn main() -> i32 {
    Value a = Value.Num(42)
    Value b = Value.Text("hi")
    Value c = Value.None
    match (a) {
        Value.Num(v): { println v }
        Value.Text(s): { println s }
        Value.None: { println 0 }
        _: { println 9 }
    }
    match (b) {
        Value.Num(v): { println v }
        Value.Text(s): { println s }
        Value.None: { println 0 }
        _: { println 9 }
    }
    match (c) {
        Value.Num(v): { println v }
        Value.Text(s): { println s }
        Value.None: { println 0 }
        _: { println 9 }
    }
    return 0
}
Q
m8d2payload_out="$($QORXC run "$tmpdir/m8d2payload.qrx" 2>&1)"
assert_eq "enum payload + match binding" "$(printf '42\nhi\n0')" "$m8d2payload_out"
pass "enum payload match"

cat > "$tmpdir/m8d2payload_struct.qrx" << 'Q'
struct Pair { i64 a
    i64 b
}
enum V { P(Pair), N(i64) }
fn main() -> i32 {
    Pair p = Pair { a: 7, b: 8 }
    V v = V.P(p)
    V n = V.N(9)
    match (v) {
        V.P(x): { println x.a; println x.b }
        V.N(x): { println x }
        _: { println 0 }
    }
    match (n) {
        V.P(x): { println x.a }
        V.N(x): { println x }
        _: { println 0 }
    }
    return 0
}
Q
m8d2payload_struct_out="$($QORXC run "$tmpdir/m8d2payload_struct.qrx" 2>&1)"
assert_eq "enum payload struct" "$(printf '7\n8\n9')" "$m8d2payload_struct_out"
pass "enum payload struct"

cat > "$tmpdir/m8d2map.qrx" << 'Q'
#using <map> as m
#using <string> as st

fn main() -> i32 {
    m.StrMapI64 mp = m.sm_new()
    mp = m.sm_set(mp, "foo", 10)
    mp = m.sm_set(mp, "bar", 20)
    mp = m.sm_set(mp, "foo", 30)
    bool ok = false
    i64 v = m.sm_get(mp, "foo", &ok)
    println v
    println ok
    bool ok2 = false
    m.sm_get(mp, "baz", &ok2)
    println ok2
    println m.sm_len(mp)
    println st.starts_with("hello.qrx", "hello")
    println st.ends_with("hello.qrx", ".qrx")
    println st.contains_byte("hello.qrx", 46)
    [32]u8 out
    st.str_copy(&out[0], "hello", 32)
    st.append(&out[0], " world", 32)
    println &out[0]
    bool pok = false
    println st.parse_i64("-42", &pok)
    println pok
    [32]u8 t
    st.trim("  hi  ", &t[0], 32)
    println &t[0]
    m.sm_free(mp)
    return 0
}
Q
m8d2map_out="$($QORXC run "$tmpdir/m8d2map.qrx" 2>&1)"
assert_eq "strmap + string api" "$(printf '30\ntrue\nfalse\n2\ntrue\ntrue\ntrue\nhello world\n-42\ntrue\nhi')" "$m8d2map_out"
pass "strmap + richer string api"

# M8d2: or-patterns and integer range patterns in match
cat > "$tmpdir/m8d2patterns.qrx" << 'Q'
enum Color { Red, Green, Blue }

fn classify(Color c) -> i64 {
    match (c) {
        Color.Red | Color.Blue: { return 1 }
        Color.Green: { return 2 }
        _: { return 0 }
    }
    return -1
}

fn bucket(i64 x) -> i64 {
    match (x) {
        0 => { return 100 }
        1..=3 => { return 200 }
        4..9 => { return 300 }
        -5..=-1 => { return 400 }
        _ => { return 500 }
    }
    return 0
}

fn main() -> i32 {
    println classify(Color.Red)
    println classify(Color.Green)
    println classify(Color.Blue)
    println bucket(0)
    println bucket(1)
    println bucket(3)
    println bucket(4)
    println bucket(8)
    println bucket(9)
    println bucket(-3)
    println bucket(-1)
    println bucket(10)
    return 0
}
Q
m8d2patterns_out="$($QORXC run "$tmpdir/m8d2patterns.qrx" 2>&1)"
assert_eq "match or/range patterns" "$(printf '1\n2\n1\n100\n200\n200\n300\n300\n500\n400\n400\n500')" "$m8d2patterns_out"
pass "match or/range patterns"

# M8d2: broader collections and compiler-oriented byte/string helpers
cat > "$tmpdir/m8d2collections.qrx" << 'Q'
#using <map> as m
#using <string> as st
#using <buf> as buf
#using <vec> as vec

fn main() -> i32 {
    m.StrMapI64 mp = m.sm_new()
    mp = m.sm_set(mp, "foo", 30)
    mp = m.sm_set(mp, "bar", 20)
    mp = m.sm_set(mp, "baz", 40)
    mp = m.sm_remove(mp, "bar")
    println m.sm_len(mp)
    println m.sm_has(mp, "bar")
    println m.sm_value_at(mp, 0)
    println m.sm_value_at(mp, 1)
    m.sm_clear(&mp)
    println m.sm_len(mp)
    m.sm_free(mp)

    m.StrMapPtr pm = m.smp_new()
    pm = m.smp_set(pm, "a", "first")
    pm = m.smp_set(pm, "b", "second")
    pm = m.smp_set(pm, "a", "updated")
    bool ok = false
    println m.smp_get(pm, "a", &ok)
    println ok
    pm = m.smp_remove(pm, "b")
    println m.smp_len(pm)
    bool ok2 = false
    m.smp_get(pm, "b", &ok2)
    println ok2
    m.smp_free(pm)

    println st.index_of("abcabc", "bc")
    println st.index_of("abc", "z")
    [16]u8 sub
    i64 sn = st.substr("hello world", 6, 5, &sub[0], 16)
    println sn
    println &sub[0]
    println st.count_byte("banana", 97)
    println st.find_byte_from("banana", 97, 2)
    println st.is_alpha_byte(95)
    println st.is_digit_byte(57)
    println st.is_alnum_byte(95)

    buf.ByteBuf b = buf.new_buf()
    buf.push_i64(&b, 0)
    buf.push_byte(&b, 58)
    buf.push_i64(&b, -123)
    buf.push_byte(&b, 58)
    buf.push_i64(&b, 9000000000)
    *u8 bs = buf.cstr(&b)
    println bs
    buf.free_buf(&b)

    vec.Vec<i64> v = vec.vec_new<i64>()
    vec.vec_push<i64>(&v, 10)
    vec.vec_push<i64>(&v, 20)
    i64 popped = 0
    bool pok = vec.vec_pop<i64>(&v, &popped)
    println pok
    println popped
    println vec.vec_len<i64>(&v)
    bool pok2 = vec.vec_pop<i64>(&v, &popped)
    println pok2
    bool pok3 = vec.vec_pop<i64>(&v, &popped)
    println pok3
    vec.vec_push<i64>(&v, 7)
    vec.vec_clear<i64>(&v)
    println vec.vec_len<i64>(&v)
    vec.vec_free<i64>(&v)
    return 0
}
Q
m8d2collections_out="$($QORXC run "$tmpdir/m8d2collections.qrx" 2>&1)"
assert_eq "broader collections + byte/string helpers" "$(printf '2\nfalse\n30\n40\n0\nupdated\ntrue\n1\nfalse\n1\n-1\n5\nworld\n3\n3\ntrue\ntrue\ntrue\n0:-123:9000000000\ntrue\n20\n1\ntrue\nfalse\n0')" "$m8d2collections_out"
pass "broader collections + compiler helpers"

cat > "$tmpdir/nested_struct.qrx" << 'Q'
struct A { *i64 p
    i64 n
}
struct Inner { i64 a
    i64 b
    i64 c }
struct Outer { Inner x
    i64 y }
struct B { A a }
fn mk() -> B { return B { a: A { p: 0 as *i64, n: 7 } } }
fn main() -> i32 {
    B b = mk()
    println b.a.n
    Outer o = Outer { x: Inner { a: 1, b: 2, c: 3 }, y: 4 }
    println o.x.a
    println o.x.b
    println o.x.c
    println o.y
    return 0
}
Q
nested_out="$($QORXC run "$tmpdir/nested_struct.qrx" 2>&1)"
assert_eq "nested struct codegen" "$(printf '7\n1\n2\n3\n4')" "$nested_out"
pass "nested struct codegen"

# M8d4 bootstrap: self-hosted compiler subset can emit LLVM IR and drive clang
"$QORXC" selfhost/src/compiler.qrx --release -o "$tmpdir/qorxselfc"
cat > "$tmpdir/hs_hello.qrx" << 'Q'
extern "C" {
    fn strlen(*u8 s) -> i64
    fn puts(*u8 s) -> i64
    fn malloc(i64 n) -> i64
}

struct Pair {
    i64 a
    i64 b
}

let g = 3

fn add(i64 a, i64 b) -> i64 {
    return a + b
}

fn fib(i64 n) -> i64 {
    if (n <= 1) { return n }
    return fib(n - 1) + fib(n - 2)
}

fn sum_pair(Pair p) -> i64 {
    return p.a + p.b
}

fn main() -> i32 {
    println "hello from qorx selfhost compiler"
    let a = 10
    i64 b = 32
    let c = add(a, b)
    println c
    b = b + 8
    println b
    let i = 0
    let sum = 0
    while (i < 5) {
        sum = sum + i
        i = i + 1
    }
    println sum
    println fib(6)
    if (sum == 10) { println "ok" } else { println "bad" }
    puts("extern-ok")
    println strlen("abcde")
    let p = Pair { a: 7, b: 35 }
    println sum_pair(p)
    p.a = p.a + 1
    println p.a
    let buf = malloc(16)
    store8(buf, 0, 65)
    store8(buf, 1, 66)
    println load8(buf, 0)
    println load8(buf, 1)
    g = g + 4
    println g
    let px = &g
    println *px
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_hello.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_test.log 2>&1
hs_out="$($tmpdir/hs_out 2>&1)"
assert_eq "selfhost compiler subset" "$(printf 'hello from qorx selfhost compiler\n42\n40\n10\n8\nok\nextern-ok\n5\n42\n8\n65\n66\n7\n7')" "$hs_out"
pass "selfhost compiler subset"

# M8d4-A/D/E: CLI --emit-llvm, arrays/indexing, pointers, globals, casts, enums/match, modules
cat > "$tmpdir/hs_m8d4_util.qrx" << 'Q'
fn bump(i64 x) -> i64 {
    return x + 2
}
Q
cat > "$tmpdir/hs_m8d4_features.qrx" << 'Q'
#using "./hs_m8d4_util.qrx" as helper

extern "C" {
    fn strlen(*u8 s) -> i64
}

enum Color { Red, Green = 5, Blue }

struct Pair {
    i64 a
    i64 b
}

let g = 4

fn sum_pair(Pair p) -> i64 {
    return p.a + p.b
}

fn color_id(Color c) -> i64 {
    match (c) {
        Color.Red: { return 0 }
        Color.Green: { return 5 }
        Color.Blue: { return 6 }
        _: { return -1 }
    }
    return -1
}

fn main() -> i32 {
    let buf = "abc"
    println strlen(buf)
    [4]i64 arr
    arr[0] = 7
    arr[1] = g
    arr[2] = helper.bump(8)
    arr[3] = arr[0] + arr[1]
    println arr[0] + arr[1] + arr[2] + arr[3]
    Pair p = Pair { a: 3, b: 9 }
    println sum_pair(p)
    p.b = p.b as i32 as i64 + 1
    println p.b
    println color_id(Color.Red)
    println color_id(Color.Green)
    println color_id(Color.Blue)
    *i64 px = &arr[0]
    *px = 11
    println arr[0]
    *u8 s = &buf[0]
    println load8(s, 0)
    return 0
}
Q
"$tmpdir/qorxselfc" "$tmpdir/hs_m8d4_features.qrx" --emit-llvm -o "$tmpdir/hs_m8d4_features_ir" >/tmp/qorxselfc_m8d4_ir.log 2>&1
[ -f "$tmpdir/hs_m8d4_features_ir.ll" ] || fail "selfhost M8d4 --emit-llvm output"
grep -q "define i32 @main" "$tmpdir/hs_m8d4_features_ir.ll" || fail "selfhost M8d4 --emit-llvm IR"
"$tmpdir/qorxselfc" "$tmpdir/hs_m8d4_features.qrx" -o "$tmpdir/hs_m8d4_features" >/tmp/qorxselfc_m8d4_features.log 2>&1
hs_m8d4_features_out="$("$tmpdir/hs_m8d4_features" 2>&1)"
assert_eq "selfhost compiler M8d4 full subset" "$(printf '3\n32\n12\n10\n0\n5\n6\n11\n97')" "$hs_m8d4_features_out"
pass "selfhost M8d4 full subset + IR"

# M8d4-F: compile a small compiler-like subset program end-to-end
cat > "$tmpdir/hs_mini.qrx" << 'Q'
extern "C" {
    fn strlen(*u8 s) -> i64
    fn puts(*u8 s) -> i64
}

fn is_digit(i64 c) -> i64 {
    if (c >= 48) {
        if (c <= 57) { return 1 }
    }
    return 0
}

fn count_digits(*u8 s) -> i64 {
    let i = 0
    let n = 0
    let len = strlen(s)
    while (i < len) {
        let c = load8(s, i)
        if (is_digit(c) == 1) { n = n + 1 }
        i = i + 1
    }
    return n
}

fn main() -> i32 {
    let s = "a1b2c3d4"
    puts(s)
    println count_digits(s)
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_mini.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_mini_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_mini.log 2>&1
hs_mini_out="$($tmpdir/hs_mini_out 2>&1)"
assert_eq "selfhost compiler subset mini-lexer" "$(printf 'a1b2c3d4\n4')" "$hs_mini_out"
pass "selfhost compiler subset mini-lexer"

# M8d5-B: semantic diagnostics in selfhost compiler
cat > "$tmpdir/hs_sem_bad.qrx" << 'Q'
fn f(i64 a) {
}
fn main() -> i32 {
    f(1, 2)
    return 0
}
Q
if env QORX_SELFHOST_INPUT="$tmpdir/hs_sem_bad.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_sem_bad_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_sem.log 2>&1; then
  fail "selfhost semantic arity check"
fi
if ! grep -q "arity mismatch" /tmp/qorxselfc_sem.log; then
  fail "selfhost semantic arity check message"
fi
pass "selfhost semantic arity check"

cat > "$tmpdir/hs_sem_unknown.qrx" << 'Q'
fn main() -> i32 {
    no_such_fn(1)
    return 0
}
Q
if env QORX_SELFHOST_INPUT="$tmpdir/hs_sem_unknown.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_sem_unknown_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_sem2.log 2>&1; then
  fail "selfhost semantic unknown call check"
fi
if ! grep -q "unknown function call" /tmp/qorxselfc_sem2.log; then
  fail "selfhost semantic unknown call message"
fi
pass "selfhost semantic unknown call check"

cat > "$tmpdir/hs_sem_type.qrx" << 'Q'
fn main() -> i32 {
    bool x = true
    x = 1
    return 0
}
Q
if env QORX_SELFHOST_INPUT="$tmpdir/hs_sem_type.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_sem_type_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_sem3.log 2>&1; then
  fail "selfhost semantic type mismatch check"
fi
if ! grep -q "type mismatch" /tmp/qorxselfc_sem3.log; then
  fail "selfhost semantic type mismatch message"
fi
pass "selfhost semantic type mismatch check"

cat > "$tmpdir/hs_sem_ret.qrx" << 'Q'
fn f() -> i64 {
    return
}
fn main() -> i32 {
    f()
    return 0
}
Q
if env QORX_SELFHOST_INPUT="$tmpdir/hs_sem_ret.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_sem_ret_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_sem4.log 2>&1; then
  fail "selfhost semantic return check"
fi
if ! grep -q "returns no value" /tmp/qorxselfc_sem4.log; then
  fail "selfhost semantic return message"
fi
pass "selfhost semantic return check"

echo "== diagnostic and help formatting parity =="
# Unified colored diagnostic labels/help and aligned help text in Rust and selfhost.
"$QORXC" --help >"$tmpdir/diag_help_rust.out" 2>&1
"$tmpdir/qorxselfc" --help >"$tmpdir/diag_help_sh.out" 2>&1
cmp -s "$tmpdir/diag_help_rust.out" "$tmpdir/diag_help_sh.out" || fail "plain --help parity"
grep -Fq "qorxc std" "$tmpdir/diag_help_rust.out" || fail "help mentions std"
grep -Fq "  qorxc new <dir>                  Create a new package" "$tmpdir/diag_help_rust.out" || fail "help new alignment"
grep -Fq "  --release          Optimize output (-O2)" "$tmpdir/diag_help_rust.out" || fail "help release alignment"
"$QORXC" std --help >"$tmpdir/diag_std_help_rust.out" 2>&1
"$tmpdir/qorxselfc" std --help >"$tmpdir/diag_std_help_sh.out" 2>&1
cmp -s "$tmpdir/diag_std_help_rust.out" "$tmpdir/diag_std_help_sh.out" || fail "plain std --help parity"
grep -Fq "qorxc std — standard library tooling" "$tmpdir/diag_std_help_rust.out" || fail "std help em dash"
grep -Fq "  qorxc std which <module>             Show where a module resolves from" "$tmpdir/diag_std_help_rust.out" || fail "std help which alignment"
pass "help text parity and alignment"

tty_capture() {
  local out="$1"
  shift
  local cmd
  printf -v cmd '%q ' "$@"
  env -u NO_COLOR script -qec "$cmd" /dev/null >"$out" 2>&1 || true
}
tty_capture "$tmpdir/diag_help_rust_ansi.out" "$QORXC" --help
tty_capture "$tmpdir/diag_help_sh_ansi.out" "$tmpdir/qorxselfc" --help
cmp -s "$tmpdir/diag_help_rust_ansi.out" "$tmpdir/diag_help_sh_ansi.out" || fail "ANSI --help parity"
grep -Fq $'\x1b[1;36mqorxc\x1b[0m' "$tmpdir/diag_help_rust_ansi.out" || fail "help cyan accent"
grep -Fq $'\x1b[32m--release\x1b[0m' "$tmpdir/diag_help_rust_ansi.out" || fail "help green option"
grep -Fq $'\x1b[33m<dir>\x1b[0m' "$tmpdir/diag_help_rust_ansi.out" || fail "help yellow placeholder"
tty_capture "$tmpdir/diag_std_help_rust_ansi.out" "$QORXC" std --help
tty_capture "$tmpdir/diag_std_help_sh_ansi.out" "$tmpdir/qorxselfc" std --help
cmp -s "$tmpdir/diag_std_help_rust_ansi.out" "$tmpdir/diag_std_help_sh_ansi.out" || fail "ANSI std --help parity"
pass "colored help parity"

cat >"$tmpdir/diag_badval.qrx" << 'Q'
fn main() -> i32 {
    let x = ?
    return 0
}
Q
set +e
env -u NO_COLOR "$QORXC" "$tmpdir/diag_badval.qrx" >"$tmpdir/diag_err_rust.out" 2>&1
diag_rc=$?
env -u NO_COLOR "$tmpdir/qorxselfc" "$tmpdir/diag_badval.qrx" >"$tmpdir/diag_err_sh.out" 2>&1
diag_sh_rc=$?
set -e
[ "$diag_rc" -ne 0 ] || fail "Rust parser diagnostic should fail"
[ "$diag_sh_rc" -ne 0 ] || fail "selfhost parser diagnostic should fail"
cmp -s "$tmpdir/diag_err_rust.out" "$tmpdir/diag_err_sh.out" || fail "plain parser diagnostic parity"
if grep -q $'\x1b' "$tmpdir/diag_err_rust.out"; then fail "non-TTY diagnostic has ANSI"; fi
if grep -q $'\x1b' "$tmpdir/diag_err_sh.out"; then fail "selfhost non-TTY diagnostic has ANSI"; fi
grep -Fq "Error[E013]: expected a value" "$tmpdir/diag_err_rust.out" || fail "parser error label"
grep -Fq -- "--> $tmpdir/diag_badval.qrx:2:13" "$tmpdir/diag_err_rust.out" || fail "parser error span"
grep -Fq "= help: expected an expression" "$tmpdir/diag_err_rust.out" || fail "parser error help"
pass "plain parser diagnostic parity"

tty_capture "$tmpdir/diag_err_rust_ansi.out" "$QORXC" "$tmpdir/diag_badval.qrx"
tty_capture "$tmpdir/diag_err_sh_ansi.out" "$tmpdir/qorxselfc" "$tmpdir/diag_badval.qrx"
cmp -s "$tmpdir/diag_err_rust_ansi.out" "$tmpdir/diag_err_sh_ansi.out" || fail "ANSI parser diagnostic parity"
grep -Fq $'\x1b[1;91mError[E013]:\x1b[0m expected a value' "$tmpdir/diag_err_rust_ansi.out" || fail "ANSI error label"
grep -Fq $'\x1b[1;34m-->\x1b[0m' "$tmpdir/diag_err_rust_ansi.out" || fail "ANSI span arrow"
grep -Fq $'\x1b[1;36m= help:\x1b[0m' "$tmpdir/diag_err_rust_ansi.out" || fail "ANSI help label"
pass "colored parser diagnostic parity"

# NO_COLOR disables color only when non-empty; empty behaves like unset.
tty_capture "$tmpdir/diag_nocolor_rust.out" env NO_COLOR=1 "$QORXC" "$tmpdir/diag_badval.qrx"
tty_capture "$tmpdir/diag_nocolor_sh.out" env NO_COLOR=1 "$tmpdir/qorxselfc" "$tmpdir/diag_badval.qrx"
if grep -q $'\x1b' "$tmpdir/diag_nocolor_rust.out"; then fail "Rust NO_COLOR=1 still colored"; fi
if grep -q $'\x1b' "$tmpdir/diag_nocolor_sh.out"; then fail "selfhost NO_COLOR=1 still colored"; fi
tty_capture "$tmpdir/diag_emptycolor_rust.out" env NO_COLOR= "$QORXC" "$tmpdir/diag_badval.qrx"
tty_capture "$tmpdir/diag_emptycolor_sh.out" env NO_COLOR= "$tmpdir/qorxselfc" "$tmpdir/diag_badval.qrx"
grep -Fq $'\x1b[1;91mError[E013]:\x1b[0m' "$tmpdir/diag_emptycolor_rust.out" || fail "Rust empty NO_COLOR should color"
grep -Fq $'\x1b[1;91mError[E013]:\x1b[0m' "$tmpdir/diag_emptycolor_sh.out" || fail "selfhost empty NO_COLOR should color"
pass "NO_COLOR behavior parity"

cat >"$tmpdir/diag_nobrace.qrx" << 'Q'
fn main() -> i32
    return 0
}
Q
set +e
env NO_COLOR=1 "$QORXC" "$tmpdir/diag_nobrace.qrx" >"$tmpdir/diag_nobrace_rust.out" 2>&1
env NO_COLOR=1 "$tmpdir/qorxselfc" "$tmpdir/diag_nobrace.qrx" >"$tmpdir/diag_nobrace_sh.out" 2>&1
set -e
grep -Fq "Error[E010]: expected \`{\`" "$tmpdir/diag_nobrace_rust.out" || fail "Rust missing brace code"
grep -Fq "= help:" "$tmpdir/diag_nobrace_rust.out" || fail "Rust missing brace help"
grep -Fq "Error[E010]: expected \`{\`" "$tmpdir/diag_nobrace_sh.out" || fail "selfhost missing brace code"
grep -Fq "= help:" "$tmpdir/diag_nobrace_sh.out" || fail "selfhost missing brace help"
pass "parser help hints parity"

cat >"$tmpdir/diag_dupfn.qrx" << 'Q'
fn f() { }
fn f() { }
fn main() -> i32 { return 0 }
Q
set +e
env NO_COLOR=1 "$QORXC" "$tmpdir/diag_dupfn.qrx" >"$tmpdir/diag_dupfn_rust.out" 2>&1
env NO_COLOR=1 "$tmpdir/qorxselfc" "$tmpdir/diag_dupfn.qrx" >"$tmpdir/diag_dupfn_sh.out" 2>&1
set -e
grep -Fq "Error[E106]:" "$tmpdir/diag_dupfn_rust.out" || fail "Rust duplicate fn code"
grep -Fq "= help: rename one of the functions" "$tmpdir/diag_dupfn_rust.out" || fail "Rust duplicate fn help"
grep -Fq "Error[E106]:" "$tmpdir/diag_dupfn_sh.out" || fail "selfhost duplicate fn code"
grep -Fq "= help: rename one of the functions" "$tmpdir/diag_dupfn_sh.out" || fail "selfhost duplicate fn help"
grep -Fq -- "--> $tmpdir/diag_dupfn.qrx:2:4" "$tmpdir/diag_dupfn_sh.out" || fail "selfhost duplicate fn span"

cat >"$tmpdir/diag_sem_type.qrx" << 'Q'
fn main() -> i32 {
    bool x = true
    x = 1
    return 0
}
Q
env NO_COLOR=1 "$QORXC" "$tmpdir/diag_sem_type.qrx" >"$tmpdir/diag_sem_type_rust.out" 2>&1 || true
env NO_COLOR=1 "$tmpdir/qorxselfc" "$tmpdir/diag_sem_type.qrx" >"$tmpdir/diag_sem_type_sh.out" 2>&1 || true
grep -Fq "Error[E102]:" "$tmpdir/diag_sem_type_sh.out" || fail "selfhost semantic type code"
grep -Fq -- "--> $tmpdir/diag_sem_type.qrx:3:9" "$tmpdir/diag_sem_type_sh.out" || fail "selfhost semantic type span"
grep -Fq "= help: assign \`true\` or \`false\`" "$tmpdir/diag_sem_type_sh.out" || fail "selfhost semantic type help"
grep -Fq "= help: use a value of type \`bool\`" "$tmpdir/diag_sem_type_rust.out" || fail "Rust semantic type help"

cat >"$tmpdir/diag_sem_unknown.qrx" << 'Q'
fn main() -> i32 {
    no_such_fn(1)
    return 0
}
Q
env NO_COLOR=1 "$QORXC" "$tmpdir/diag_sem_unknown.qrx" >"$tmpdir/diag_sem_unknown_rust.out" 2>&1 || true
env NO_COLOR=1 "$tmpdir/qorxselfc" "$tmpdir/diag_sem_unknown.qrx" >"$tmpdir/diag_sem_unknown_sh.out" 2>&1 || true
grep -Fq "Error[E101]:" "$tmpdir/diag_sem_unknown_sh.out" || fail "selfhost unknown function code"
grep -Fq -- "--> $tmpdir/diag_sem_unknown.qrx:2:5" "$tmpdir/diag_sem_unknown_sh.out" || fail "selfhost unknown function span"
grep -Fq "= help: declare the function" "$tmpdir/diag_sem_unknown_sh.out" || fail "selfhost unknown function help"
grep -Fq "= help: declare the function" "$tmpdir/diag_sem_unknown_rust.out" || fail "Rust unknown function help"

cat >"$tmpdir/diag_sem_ret.qrx" << 'Q'
fn f() -> i64 {
    return
}
fn main() -> i32 { return 0 }
Q
env NO_COLOR=1 "$QORXC" "$tmpdir/diag_sem_ret.qrx" >"$tmpdir/diag_sem_ret_rust.out" 2>&1 || true
env NO_COLOR=1 "$tmpdir/qorxselfc" "$tmpdir/diag_sem_ret.qrx" >"$tmpdir/diag_sem_ret_sh.out" 2>&1 || true
grep -Fq "Error[E107]:" "$tmpdir/diag_sem_ret_sh.out" || fail "selfhost missing return code"
grep -Fq -- "--> $tmpdir/diag_sem_ret.qrx:2:5" "$tmpdir/diag_sem_ret_sh.out" || fail "selfhost missing return span"
grep -Fq "= help: return a value of the declared type" "$tmpdir/diag_sem_ret_sh.out" || fail "selfhost missing return help"
grep -Fq "= help: return a value of the declared type" "$tmpdir/diag_sem_ret_rust.out" || fail "Rust missing return help"
cat >"$tmpdir/diag_undecl.qrx" << 'Q'
fn main() -> i32 {
    x = 1
    return 0
}
Q
env NO_COLOR=1 "$QORXC" "$tmpdir/diag_undecl.qrx" >"$tmpdir/diag_undecl_rust.out" 2>&1 || true
env NO_COLOR=1 "$tmpdir/qorxselfc" "$tmpdir/diag_undecl.qrx" >"$tmpdir/diag_undecl_sh.out" 2>&1 || true
grep -Fq "Error[E101]:" "$tmpdir/diag_undecl_rust.out" || fail "Rust undeclared variable assignment code"
grep -Fq "undeclared variable" "$tmpdir/diag_undecl_rust.out" || fail "Rust undeclared variable assignment message"
grep -Fq "Error[E101]:" "$tmpdir/diag_undecl_sh.out" || fail "selfhost undeclared variable assignment code"
grep -Fq "undeclared variable" "$tmpdir/diag_undecl_sh.out" || fail "selfhost undeclared variable assignment message"
grep -Fq "= help:" "$tmpdir/diag_undecl_sh.out" || fail "selfhost undeclared variable assignment help"

pass "semantic diagnostic codes, spans, and help"

cat >"$tmpdir/diag_nomain.qrx" << 'Q'
fn hello() -> i32 { return 0 }
Q
set +e
env NO_COLOR=1 "$QORXC" "$tmpdir/diag_nomain.qrx" -o "$tmpdir/diag_nomain_out" >"$tmpdir/diag_nomain_rust.out" 2>&1
diag_rc=$?
env NO_COLOR=1 "$tmpdir/qorxselfc" "$tmpdir/diag_nomain.qrx" -o "$tmpdir/diag_nomain_sh_out" >"$tmpdir/diag_nomain_sh.out" 2>&1
diag_sh_rc=$?
set -e
[ "$diag_rc" -ne 0 ] || fail "Rust missing main should fail"
[ "$diag_sh_rc" -ne 0 ] || fail "selfhost missing main should fail"
grep -Fq "Error[E109]: missing \`main\` function" "$tmpdir/diag_nomain_rust.out" || fail "Rust missing main diagnostic"
grep -Fq "Error[E109]: missing \`main\` function" "$tmpdir/diag_nomain_sh.out" || fail "selfhost missing main diagnostic"
grep -Fq "= help:" "$tmpdir/diag_nomain_rust.out" || fail "Rust missing main help"
grep -Fq "= help:" "$tmpdir/diag_nomain_sh.out" || fail "selfhost missing main help"
"$QORXC" "$tmpdir/diag_nomain.qrx" --emit-llvm -o "$tmpdir/diag_nomain_emit" >/dev/null 2>&1 || fail "missing main allowed with --emit-llvm"
"$QORXC" "$tmpdir/diag_nomain.qrx" --freestanding -o "$tmpdir/diag_nomain.o" >/dev/null 2>&1 || fail "missing main allowed with --freestanding"
"$tmpdir/qorxselfc" "$tmpdir/diag_nomain.qrx" --emit-llvm -o "$tmpdir/diag_nomain_emit_sh" >/dev/null 2>&1 || fail "selfhost missing main allowed with --emit-llvm"
"$tmpdir/qorxselfc" "$tmpdir/diag_nomain.qrx" --freestanding -o "$tmpdir/diag_nomain_sh.o" >/dev/null 2>&1 || fail "selfhost missing main allowed with --freestanding"
pass "missing main diagnostic"

echo "== selfhost codegen parity (M8d5-C) =="
# M8d5-C: LLVM codegen parity for struct/enum/match/ptr/arrays/slices/casts/calls/extern
cat > "$tmpdir/hs_m8d5c.qrx" << 'Q'
extern "C" {
    fn malloc(i64 n) -> *u8
    fn free(*u8 p)
    fn abs(i32 x) -> i32
    fn strlen(*u8 s) -> i64
    fn printf(*u8 fmt, ...) -> i32
}

struct Inner {
    i32 a
    i64 b
}
struct Outer {
    Inner in
    *i32 ptr
    [3]i32 arr
}
enum Color { Red, Green = 5, Blue }
enum Value { Num(i64), Pair(Inner), None }

fn add5(i64 a, i64 b, i64 c, i64 d, i64 e) -> i64 {
    return a + b + c + d + e
}
fn make_inner(i32 a, i64 b) -> Inner {
    return Inner { a: a, b: b }
}
fn bump([3]i32 a) -> i64 {
    a[0] = 99
    return a[0] + a[1] + a[2]
}
fn sum_slice([]i32 s, i64 n) -> i64 {
    i64 total = 0
    i64 i = 0
    while (i < n) {
        total = total + s[i]
        i = i + 1
    }
    return total
}
fn value_num(Value v) -> i64 {
    match (v) {
        Value.Num(n): { return n }
        Value.Pair(p): { return p.a as i64 + p.b }
        _: { return 0 }
    }
    return 0
}
fn main() -> i32 {
    Inner x = make_inner(7, 9000000000)
    println x.a
    println x.b
    *Inner xp = &x
    xp->a = 8
    println x.a
    Outer o
    o.in = x
    o.arr[0] = 10
    o.arr[1] = 20
    o.arr[2] = 30
    println o.in.a
    println o.in.b
    println o.arr[1]
    println sizeof(Inner)
    println alignof(Inner)
    println bump(o.arr)
    println o.arr[0]
    println sum_slice(o.arr[:], 3)
    o.ptr = malloc(12) as *i32
    o.ptr[0] = 100
    o.ptr[1] = 200
    o.ptr[2] = 300
    println o.ptr[2]
    println *((o.ptr as i64 + 4) as *i32)
    free(o.ptr as *u8)
    i64 z = 5
    *i64 zp = &z
    *zp = 11
    println z
    println add5(1, 2, 3, 4, 5)
    println strlen("abcd")
    println abs(-42 as i32)
    Color c = Color.Green
    match (c) {
        Color.Red => { println 1 }
        Color.Green: { println 2 }
        Color.Blue => { println 3 }
    }
    Value v = Value.Num(42)
    println value_num(v)
    Value v2 = Value.Pair(make_inner(5, 6))
    println value_num(v2)
    Value v3 = Value.None
    println value_num(v3)
    match (v2) {
        Value.Pair(p): { println p.a; println p.b }
        _: { println 0 }
    }
    bool ok = (3 < 4) && (5 > 2)
    println ok
    println !ok
    i32 small = 255 as i8
    println small
    u8 byte = 300 as u8
    println byte as i64
    printf("abi %lld %s\n", 77, "ok")
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_m8d5c.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_m8d5c_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5c.log 2>&1
hs_m8d5c_out="$($tmpdir/hs_m8d5c_out 2>&1)"
assert_eq "selfhost codegen parity" "$(printf '7\n9000000000\n8\n8\n9000000000\n20\n16\n8\n149\n10\n60\n300\n200\n11\n15\n4\n42\n2\n42\n11\n0\n5\n6\ntrue\nfalse\n-1\n44\nabi 77 ok')" "$hs_m8d5c_out"
pass "selfhost codegen parity"

echo "== selfhost module import/build flow (M8d5-D) =="
cat > "$tmpdir/hs_mod_math.qrx" << 'Q'
fn add2(i32 a, i32 b) -> i32 {
    return a + b
}
Q
cat > "$tmpdir/hs_mod_use.qrx" << 'Q'
#using "./hs_mod_math.qrx"

fn main() -> i32 {
    println add2(20, 22)
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_mod_use.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_mod_use_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5d1.log 2>&1
hs_mod_out="$($tmpdir/hs_mod_use_out 2>&1)"
assert_eq "selfhost module import" "42" "$hs_mod_out"

cat > "$tmpdir/hs_mod_alias_use.qrx" << 'Q'
#using "./hs_mod_math.qrx" as m

fn main() -> i32 {
    println m.add2(20, 22)
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_mod_alias_use.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_mod_alias_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5d2.log 2>&1
hs_mod_alias_out="$($tmpdir/hs_mod_alias_out 2>&1)"
assert_eq "selfhost module alias" "42" "$hs_mod_alias_out"

cat > "$tmpdir/hs_mod_from_use.qrx" << 'Q'
#from "./hs_mod_math.qrx" using { add2 as plus }

fn main() -> i32 {
    println plus(20, 22)
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_mod_from_use.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_mod_from_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5d3.log 2>&1
hs_mod_from_out="$($tmpdir/hs_mod_from_out 2>&1)"
assert_eq "selfhost module from" "42" "$hs_mod_from_out"

cat > "$tmpdir/hs_mod_mid.qrx" << 'Q'
#using "./hs_mod_math.qrx"

fn add3(i32 a, i32 b, i32 c) -> i32 {
    return add2(add2(a, b), c)
}
Q
cat > "$tmpdir/hs_mod_trans.qrx" << 'Q'
#using "./hs_mod_mid.qrx"

fn main() -> i32 {
    println add3(10, 20, 12)
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_mod_trans.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_mod_trans_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5d4.log 2>&1
hs_mod_trans_out="$($tmpdir/hs_mod_trans_out 2>&1)"
assert_eq "selfhost transitive module import" "42" "$hs_mod_trans_out"

cat > "$tmpdir/hs_mod_std.qrx" << 'Q'
#using <string> as st

fn main() -> i32 {
    println st.str_length("qorx")
    println st.str_equal("ab", "ab")
    println st.str_equal("ab", "ac")
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_mod_std.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_mod_std_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5d5.log 2>&1
hs_mod_std_out="$($tmpdir/hs_mod_std_out 2>&1)"
assert_eq "selfhost std module import" "$(printf '4\ntrue\nfalse')" "$hs_mod_std_out"

# M8d1/M8d2 bootstrap closures under the selfhost compiler
cat > "$tmpdir/hs_m8d_patterns.qrx" << 'Q'
enum Color { Red, Green, Blue }

fn classify(Color c) -> i64 {
    match (c) {
        Color.Red | Color.Blue => { return 1 }
        Color.Green => { return 2 }
        _ => { return 0 }
    }
    return -1
}

fn bucket(i64 x) -> i64 {
    match (x) {
        0 => { return 100 }
        1..=3 => { return 200 }
        4..9 => { return 300 }
        -5..=-1 => { return 400 }
        _ => { return 500 }
    }
    return 0
}

fn main() -> i32 {
    println classify(Color.Red)
    println classify(Color.Green)
    println classify(Color.Blue)
    println bucket(0)
    println bucket(2)
    println bucket(5)
    println bucket(-4)
    println bucket(20)
    return 0
}
Q
"$tmpdir/qorxselfc" "$tmpdir/hs_m8d_patterns.qrx" -o "$tmpdir/hs_m8d_patterns_out" >/tmp/qorxselfc_m8d_patterns.log 2>&1
hs_m8d_patterns_out="$("$tmpdir/hs_m8d_patterns_out" 2>&1)"
assert_eq "selfhost M8d2 or/range patterns" "$(printf '1\n2\n1\n100\n200\n300\n400\n500')" "$hs_m8d_patterns_out"
pass "selfhost M8d2 or/range patterns"

cat > "$tmpdir/hs_m8d_std.qrx" << Q
#using <fs> as fs
#using <string> as st
#using <buf> as buf
#using <map> as map

fn main() -> i32 {
    fs.write_file("$tmpdir/hs_m8d_std.txt", "abcdef", 6)
    println fs.file_size("$tmpdir/hs_m8d_std.txt")
    println fs.is_file("$tmpdir/hs_m8d_std.txt")
    println fs.is_dir("$tmpdir/hs_m8d_std.txt")
    [16]u8 sub
    i64 sn = st.substr("hello world", 6, 5, &sub[0], 16)
    println sn
    println &sub[0]
    println st.index_of("banana", "na")
    buf.ByteBuf b = buf.new_buf()
    buf.push_i64(&b, -7)
    println buf.cstr(&b)
    map.StrMapI64 mp = map.sm_new()
    mp = map.sm_set(mp, "k", 9)
    println map.sm_value_at(mp, 0)
    map.sm_free(mp)
    fs.remove_file("$tmpdir/hs_m8d_std.txt")
    return 0
}
Q
"$tmpdir/qorxselfc" "$tmpdir/hs_m8d_std.qrx" -o "$tmpdir/hs_m8d_std_out" >/tmp/qorxselfc_m8d_std.log 2>&1
hs_m8d_std_out="$("$tmpdir/hs_m8d_std_out" 2>&1)"
assert_eq "selfhost M8d1/M8d2 std additions" "$(printf '6\ntrue\nfalse\n5\nworld\n2\n-7\n9')" "$hs_m8d_std_out"
pass "selfhost M8d1/M8d2 std additions"

cat > "$tmpdir/hs_cli.qrx" << 'Q'
fn main() -> i32 {
    println "cli-ok"
    return 0
}
Q
"$tmpdir/qorxselfc" "$tmpdir/hs_cli.qrx" --emit-llvm -o "$tmpdir/hs_cli_emit" >/tmp/qorxselfc_m8d5d6.log 2>&1
[ -f "$tmpdir/hs_cli_emit.ll" ] || fail "selfhost --emit-llvm output"
grep -q "define " "$tmpdir/hs_cli_emit.ll" || fail "selfhost --emit-llvm has IR"
"$tmpdir/qorxselfc" "$tmpdir/hs_cli.qrx" -o "$tmpdir/hs_cli_bin" >/tmp/qorxselfc_m8d5d7.log 2>&1
hs_cli_bin_out="$($tmpdir/hs_cli_bin 2>&1)"
assert_eq "selfhost cli -o build" "cli-ok" "$hs_cli_bin_out"
pass "selfhost module import/build flow"

echo "== selfhost bootstrap self-build (M8d5-E) =="
# M8d5-E: the Qorx selfhost compiler compiles its own source into a working
# second-generation compiler binary.
env QORX_SELFHOST_INPUT="selfhost/src/compiler.qrx" QORX_SELFHOST_OUT="$tmpdir/qorxselfc_gen2" "$tmpdir/qorxselfc" --release >/tmp/qorxselfc_m8d5e.log 2>&1
[ -x "$tmpdir/qorxselfc_gen2" ] || fail "selfhost self-build output"
env QORX_SELFHOST_INPUT="$tmpdir/hs_cli.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_gen2_cli" "$tmpdir/qorxselfc_gen2" >/tmp/qorxselfc_m8d5e_run.log 2>&1
hs_gen2_cli_out="$("$tmpdir/hs_gen2_cli" 2>&1)"
assert_eq "selfhost generated compiler" "cli-ok" "$hs_gen2_cli_out"

# M8d5-F5: fixed-point self-build (gen2 -> gen3) remains stable.
env QORX_SELFHOST_INPUT="selfhost/src/compiler.qrx" QORX_SELFHOST_OUT="$tmpdir/qorxselfc_gen3" "$tmpdir/qorxselfc_gen2" --release >/tmp/qorxselfc_m8d5f5_gen3.log 2>&1
[ -x "$tmpdir/qorxselfc_gen3" ] || fail "selfhost fixed-point gen3 output"
env QORX_SELFHOST_INPUT="$tmpdir/hs_cli.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_gen3_cli" "$tmpdir/qorxselfc_gen3" >/tmp/qorxselfc_m8d5f5_run.log 2>&1
hs_gen3_cli_out="$("$tmpdir/hs_gen3_cli" 2>&1)"
assert_eq "selfhost fixed-point compiler" "cli-ok" "$hs_gen3_cli_out"
pass "selfhost bootstrap self-build"

echo "== selfhost core language parity (M8d5-F1) =="
# M8d5-F1: selfhost codegen parity for core language/codegen features:
# scalar/operator output, string interpolation, for loops, optionals/??,
# defer scope/early-return ordering, and optional else handlers.
env QORX_SELFHOST_INPUT="examples/hello.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f1_hello" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f1_hello.log 2>&1
hs_f1_hello="$("$tmpdir/hs_f1_hello" 2>&1)"
assert_eq "selfhost F1 print interpolation" "$(printf 'Hello from Qorx v1!\nNumber: 9000000000 | active: true\nQorx is now v2\nCurly braces: {like this}\nDone.')" "$hs_f1_hello"

env QORX_SELFHOST_INPUT="examples/expr.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f1_expr" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f1_expr.log 2>&1
hs_f1_expr="$("$tmpdir/hs_f1_expr" 2>&1)"
assert_eq "selfhost F1 operators" "$(printf 'a + b = 13\na - b = 7\na * b = 30\na / b = 3\na %% b = 1\nneg: -10\n(a + b) * 2 = 26\nok = true\nsame = true\na != b = true\nnot ok = false\nbig + 1 = 9000000001')" "$hs_f1_expr"

env QORX_SELFHOST_INPUT="examples/fizzbuzz.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f1_fizzbuzz" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f1_fizzbuzz.log 2>&1
hs_f1_fizz="$("$tmpdir/hs_f1_fizzbuzz" 2>&1)"
[ "$(printf '%s\n' "$hs_f1_fizz" | wc -l | tr -d ' ')" = "100" ] || fail "selfhost F1 fizzbuzz line count"
[ "$(printf '%s\n' "$hs_f1_fizz" | sed -n '3p')" = "Fizz" ] || fail "selfhost F1 fizzbuzz line 3"
[ "$(printf '%s\n' "$hs_f1_fizz" | sed -n '5p')" = "Buzz" ] || fail "selfhost F1 fizzbuzz line 5"
[ "$(printf '%s\n' "$hs_f1_fizz" | sed -n '15p')" = "FizzBuzz" ] || fail "selfhost F1 fizzbuzz line 15"
[ "$(printf '%s\n' "$hs_f1_fizz" | sed -n '100p')" = "Buzz" ] || fail "selfhost F1 fizzbuzz line 100"
pass "selfhost F1 for loop control flow"

env QORX_SELFHOST_INPUT="examples/m3.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f1_m3" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f1_m3.log 2>&1
hs_f1_m3="$("$tmpdir/hs_f1_m3" 2>&1)"
assert_eq "selfhost F1 structs/pointers/null coalesce" "$(printf 'value=100\np.x=10\np.y=20\nnums[0]=7\nnums[1]=8\ngot=99\nmaybe is null')" "$hs_f1_m3"

cat > "$tmpdir/hs_f1_core.qrx" << 'Q'
fn maybe(bool ok) -> ?i32 {
    if (ok) {
        return 42
    }
    return null
}

fn main() -> i32 {
    defer println "outer"
    ?i32 missing = null
    println missing ?? 42
    if (true) {
        defer println "inner"
        println "body"
    }
    i64 total = 0
    for (i64 i = 0; i < 5; i = i + 1) {
        defer println "step"
        if (i == 1) { continue }
        if (i == 3) { break }
        total = total + i
    }
    println total
    i32 ok = maybe(true) else {
        println "bad"
        return 1
    }
    println ok
    i32 nope = maybe(false) else {
        println "none"
        return 0
    }
    println nope
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_f1_core.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f1_core" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f1_core.log 2>&1
hs_f1_core="$("$tmpdir/hs_f1_core" 2>&1)"
assert_eq "selfhost F1 defer/optional else" "$(printf '42\nbody\ninner\nstep\nstep\nstep\nstep\n2\n42\nnone\nouter')" "$hs_f1_core"
pass "selfhost core language parity"

echo "== selfhost error model parity (M8d5-F2) =="
# M8d5-F2: selfhost parity for !T/?T handlers, Error payloads, fail/propagation,
# defer-on-failure, !void, and E120-E123 diagnostics.
cat > "$tmpdir/hs_f2_errfull.qrx" << 'Q'
fn open(bool ok) -> !i32 {
    defer println "cleanup"
    if (!ok) {
        fail Error { code: 7, message: "boom" }
    }
    return 42
}

fn wrap(bool ok) -> !i32 {
    i32 v = open(ok) else err {
        println "wrapped"
        fail err
    }
    return v
}

fn main() -> i32 {
    i32 v = wrap(true) else {
        println "unexpected"
        return 1
    }
    println v
    i32 w = wrap(false) else err {
        println err.code
        println err.message
        return 0
    }
    println w
    return 1
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_f2_errfull.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f2_errfull_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f2_errfull.log 2>&1
hs_f2_errfull="$("$tmpdir/hs_f2_errfull_out" 2>&1)"
assert_eq "selfhost F2 error payload + propagation + defers" "$(printf 'cleanup\n42\ncleanup\nwrapped\n7\nboom')" "$hs_f2_errfull"

cat > "$tmpdir/hs_f2_errvoid.qrx" << 'Q'
fn check(bool ok) -> !void {
    if (!ok) {
        fail Error { code: 9, message: "bad check" }
    }
    println "check ok"
}

fn main() -> i32 {
    check(true) else err {
        println err.code
        return 1
    }
    check(false) else err {
        println err.code
        println err.message
        return 0
    }
    return 2
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_f2_errvoid.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f2_errvoid_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f2_errvoid.log 2>&1
hs_f2_errvoid="$("$tmpdir/hs_f2_errvoid_out" 2>&1)"
assert_eq "selfhost F2 !void call handling" "$(printf 'check ok\n9\nbad check')" "$hs_f2_errvoid"

cat > "$tmpdir/hs_f2_errunhandled.qrx" << 'Q'
fn f() -> !i32 {
    fail 1
}

fn main() -> i32 {
    i32 x = f()
    return 0
}
Q
set +e
env QORX_SELFHOST_INPUT="$tmpdir/hs_f2_errunhandled.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f2_errunhandled_out" "$tmpdir/qorxselfc" >"$tmpdir/hs_f2_errunhandled.out" 2>"$tmpdir/hs_f2_errunhandled.err"
hs_f2_errunhandled_code=$?
set -e
[ "$hs_f2_errunhandled_code" -ne 0 ] || fail "selfhost unhandled !T should fail"
grep -q "E120" "$tmpdir/hs_f2_errunhandled.err" || fail "selfhost unhandled !T reports E120"
grep -q "must be handled with \`else\`" "$tmpdir/hs_f2_errunhandled.err" || fail "selfhost unhandled !T explains else"
grep -q "else err" "$tmpdir/hs_f2_errunhandled.err" || fail "selfhost unhandled !T help shows binding form"
pass "selfhost unhandled !T informative error"

cat > "$tmpdir/hs_f2_errnoexit.qrx" << 'Q'
fn f() -> !i32 {
    fail 1
}

fn main() -> i32 {
    i32 x = f() else {
        println "ignored"
    }
    return 0
}
Q
set +e
env QORX_SELFHOST_INPUT="$tmpdir/hs_f2_errnoexit.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f2_errnoexit_out" "$tmpdir/qorxselfc" >"$tmpdir/hs_f2_errnoexit.out" 2>"$tmpdir/hs_f2_errnoexit.err"
hs_f2_errnoexit_code=$?
set -e
[ "$hs_f2_errnoexit_code" -ne 0 ] || fail "selfhost handler without exit should fail"
grep -q "E121" "$tmpdir/hs_f2_errnoexit.err" || fail "selfhost handler without exit reports E121"
grep -q "must exit the scope" "$tmpdir/hs_f2_errnoexit.err" || fail "selfhost handler diagnostic explains exit requirement"
pass "selfhost else handler must exit informative error"

cat > "$tmpdir/hs_f2_errfailnormal.qrx" << 'Q'
fn main() -> i32 {
    fail 1
}
Q
set +e
env QORX_SELFHOST_INPUT="$tmpdir/hs_f2_errfailnormal.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f2_errfailnormal_out" "$tmpdir/qorxselfc" >"$tmpdir/hs_f2_errfailnormal.out" 2>"$tmpdir/hs_f2_errfailnormal.err"
hs_f2_errfailnormal_code=$?
set -e
[ "$hs_f2_errfailnormal_code" -ne 0 ] || fail "selfhost fail in non-fallible function should fail"
grep -q "E122" "$tmpdir/hs_f2_errfailnormal.err" || fail "selfhost fail outside !T reports E122"
grep -q "returning \`!T\`" "$tmpdir/hs_f2_errfailnormal.err" || fail "selfhost fail diagnostic mentions !T return"
grep -q -- "-> !i32" "$tmpdir/hs_f2_errfailnormal.err" || fail "selfhost fail diagnostic shows !T help"
pass "selfhost fail outside !T informative error"

cat > "$tmpdir/hs_f2_erroptbind.qrx" << 'Q'
fn f() -> ?i32 {
    return null
}

fn main() -> i32 {
    i32 x = f() else err {
        return 1
    }
    return 0
}
Q
set +e
env QORX_SELFHOST_INPUT="$tmpdir/hs_f2_erroptbind.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f2_erroptbind_out" "$tmpdir/qorxselfc" >"$tmpdir/hs_f2_erroptbind.out" 2>"$tmpdir/hs_f2_erroptbind.err"
hs_f2_erroptbind_code=$?
set -e
[ "$hs_f2_erroptbind_code" -ne 0 ] || fail "selfhost binding error on optional should fail"
grep -q "E123" "$tmpdir/hs_f2_erroptbind.err" || fail "selfhost else err on optional reports E123"
grep -q "optional \`?T\`" "$tmpdir/hs_f2_erroptbind.err" || fail "selfhost optional binding diagnostic explains ?T"
grep -q "only \`!T\` supports" "$tmpdir/hs_f2_erroptbind.err" || fail "selfhost optional binding help mentions !T"
pass "selfhost optional cannot bind error payload"
pass "selfhost error model parity"

echo "== selfhost module/ffi/runtime/target parity (M8d5-F3) =="
# M8d5-F3: selfhost parity for builtin modules/io writes, atomics, function pointer
# values, and freestanding/target kernel build.

cat > "$tmpdir/hs_f3_m4.qrx" << 'Q'
#using <io>
extern "C" {
    fn puts(*i8 s) -> i32
}
fn main() -> i32 {
    defer println "done"
    puts("hello from C ffi")
    io.stderr <- "stderr line\n"
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_f3_m4.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f3_m4_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f3_m4.log 2>&1
hs_f3_m4_out="$($tmpdir/hs_f3_m4_out 2>"$tmpdir/hs_f3_m4.stderr")"
hs_f3_m4_err="$(cat "$tmpdir/hs_f3_m4.stderr")"
assert_eq "selfhost F3 io/extern/defer stdout" "$(printf 'hello from C ffi\ndone')" "$hs_f3_m4_out"
assert_eq "selfhost F3 io stderr write" "stderr line" "$hs_f3_m4_err"

cat > "$tmpdir/hs_f3_atom.qrx" << 'Q'
fn main() -> i32 {
    i32 x = 0
    atomic_store(&x, 41)
    atomic_add(&x, 1)
    i32 v = atomic_load(&x)
    println v
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_f3_atom.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f3_atom_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f3_atom.log 2>&1
hs_f3_atom="$($tmpdir/hs_f3_atom_out 2>&1)"
assert_eq "selfhost F3 atomics" "42" "$hs_f3_atom"

cat > "$tmpdir/hs_f3_thread.qrx" << 'Q'
extern "C" {
    fn pthread_create(*i64 thread, *u8 attr, *u8 start_routine, *u8 arg) -> i32
    fn pthread_join(i64 thread, *u8 retval) -> i32
}
fn worker(*u8 arg) -> *u8 {
    println "hello from thread"
    return 0 as *u8
}
fn main() -> i32 {
    i64 tid = 0
    i32 rc = pthread_create(&tid, 0 as *u8, worker, 0 as *u8)
    if (rc != 0) {
        println "pthread_create failed"
        return 1
    }
    pthread_join(tid, 0 as *u8)
    println "joined"
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_f3_thread.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f3_thread_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f3_thread.log 2>&1
hs_f3_thread="$($tmpdir/hs_f3_thread_out 2>&1)"
assert_eq "selfhost F3 thread/function pointer arg" "$(printf 'hello from thread\njoined')" "$hs_f3_thread"

cat > "$tmpdir/hs_f3_kernel.qrx" << 'Q'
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
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_f3_kernel.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f3_kernel.o" "$tmpdir/qorxselfc" --freestanding --target i386-unknown-none >/tmp/qorxselfc_m8d5f3_kernel.log 2>&1
[ -s "$tmpdir/hs_f3_kernel.o" ] || fail "selfhost F3 freestanding kernel object"
grep -q 'target triple = "i386-unknown-none"' "$tmpdir/hs_f3_kernel.ll" || fail "selfhost F3 freestanding target triple"
pass "selfhost module/ffi/runtime/target parity"

echo "== selfhost generics and driver parity (M8d5-F4) =="

cat > "$tmpdir/hs_f4_generics.qrx" << 'Q'
struct Box<T> {
    T value
}

struct Pair<A, B> {
    A first
    B second
}

fn identity<T>(T x) -> T {
    return x
}

fn choose<T>(bool ok, T a, T b) -> T {
    if (ok) {
        return a
    }
    return b
}

fn unwrap<T>(Box<T> b) -> T {
    return b.value
}

fn maybe<T>(bool ok, T v) -> !T {
    if (!ok) {
        fail Error { code: 4, message: "nope" }
    }
    return v
}

fn main() -> i32 {
    i32 a = identity(7)
    println a
    i64 b = identity<i64>(9)
    println b
    i64 c = choose(true, b, 3)
    println c
    Box<i32> box = Box<i32> { value: 55 }
    println unwrap(box)
    Pair<i32, i64> pair = Pair<i32, i64> { first: 3, second: 9000000000 }
    println pair.first
    println pair.second
    i32 x = maybe(true, 77) else err {
        println err.code
        return 1
    }
    println x
    i32 y = maybe(false, 1) else err {
        println err.code
        println err.message
        return 0
    }
    return 2
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_f4_generics.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f4_generics_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f4_gen.log 2>&1
hs_f4_gen_out="$($tmpdir/hs_f4_generics_out 2>&1)"
assert_eq "selfhost F4 generics/functions/structs" "$(printf '7\n9\n9\n55\n3\n9000000000\n77\n4\nnope')" "$hs_f4_gen_out"

cat > "$tmpdir/hs_f4_nested.qrx" << 'Q'
struct Box<T> {
    T value
}

struct Wrap<T> {
    Box<T> inner
}

fn unwrap<T>(Box<T> b) -> T {
    return b.value
}

fn unwrap_wrap<T>(Wrap<T> w) -> T {
    return w.inner.value
}

fn negative<T>(T x) -> T {
    return x
}

fn main() -> i32 {
    println unwrap(Box<i32> { value: 77 })
    Wrap<i64> w = Wrap<i64> { inner: Box<i64> { value: 9000000000 } }
    println unwrap_wrap(w)
    println negative(-5)
    return 0
}
Q
env QORX_SELFHOST_INPUT="$tmpdir/hs_f4_nested.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f4_nested_out" "$tmpdir/qorxselfc" >/tmp/qorxselfc_m8d5f4_nested.log 2>&1
hs_f4_nested_out="$($tmpdir/hs_f4_nested_out 2>&1)"
assert_eq "selfhost F4 nested generics" "$(printf '77\n9000000000\n-5')" "$hs_f4_nested_out"

cat > "$tmpdir/hs_f4_e130.qrx" << 'Q'
fn make<T>() -> T {
    T x
    return x
}

fn main() -> i32 {
    make()
    return 0
}
Q
set +e
env QORX_SELFHOST_INPUT="$tmpdir/hs_f4_e130.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f4_e130_out" "$tmpdir/qorxselfc" >"$tmpdir/hs_f4_e130.out" 2>"$tmpdir/hs_f4_e130.err"
hs_f4_e130_code=$?
set -e
[ "$hs_f4_e130_code" -ne 0 ] || fail "selfhost F4 uninferred generic should fail"
grep -q "E130" "$tmpdir/hs_f4_e130.err" || fail "selfhost F4 reports E130"
grep -q "cannot infer generic type parameter" "$tmpdir/hs_f4_e130.err" || fail "selfhost F4 E130 message"

cat > "$tmpdir/hs_f4_e131.qrx" << 'Q'
fn identity<T>(T x) -> T {
    return x
}

fn main() -> i32 {
    i32 x = identity<i32, i64>(1)
    return 0
}
Q
set +e
env QORX_SELFHOST_INPUT="$tmpdir/hs_f4_e131.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f4_e131_out" "$tmpdir/qorxselfc" >"$tmpdir/hs_f4_e131.out" 2>"$tmpdir/hs_f4_e131.err"
hs_f4_e131_code=$?
set -e
[ "$hs_f4_e131_code" -ne 0 ] || fail "selfhost F4 wrong generic arity should fail"
grep -q "E131" "$tmpdir/hs_f4_e131.err" || fail "selfhost F4 reports E131"
grep -q "expects 1 type argument" "$tmpdir/hs_f4_e131.err" || fail "selfhost F4 E131 message"

cat > "$tmpdir/hs_f4_e133.qrx" << 'Q'
struct Node<T> {
    T value
    *Node<T> next
}

fn main() -> i32 {
    Node<i32> n
    return 0
}
Q
set +e
env QORX_SELFHOST_INPUT="$tmpdir/hs_f4_e133.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f4_e133_out" "$tmpdir/qorxselfc" >"$tmpdir/hs_f4_e133.out" 2>"$tmpdir/hs_f4_e133.err"
hs_f4_e133_code=$?
set -e
[ "$hs_f4_e133_code" -ne 0 ] || fail "selfhost F4 recursive generic should fail"
grep -q "E133" "$tmpdir/hs_f4_e133.err" || fail "selfhost F4 reports E133"
grep -q "recursive generic struct" "$tmpdir/hs_f4_e133.err" || fail "selfhost F4 E133 message"

# Driver parity: selfhost compiler can emit IR for a generic program with explicit target
env QORX_SELFHOST_INPUT="$tmpdir/hs_f4_generics.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_f4_generics_win" "$tmpdir/qorxselfc" --emit-llvm --target windows >/tmp/qorxselfc_m8d5f4_target.log 2>&1
grep -q 'target triple = "x86_64-pc-windows-gnu"' "$tmpdir/hs_f4_generics_win.ll" || fail "selfhost F4 target triple"

if command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
  cat > "$tmpdir/hs_winhost.qrx" << 'Q'
fn main() -> i32 {
    return 0
}
Q
  env QORX_SELFHOST_INPUT="$tmpdir/hs_winhost.qrx" QORX_SELFHOST_OUT="$tmpdir/hs_winhost.exe" "$tmpdir/qorxselfc" --target windows >/tmp/qorxselfc_m8_winhost.log 2>&1
  [ -s "$tmpdir/hs_winhost.exe" ] || fail "selfhost windows hosted exe generated"
  if command -v file >/dev/null 2>&1; then
    file "$tmpdir/hs_winhost.exe" | grep -q "PE32+" || fail "selfhost windows hosted exe is PE32+"
  fi
  pass "selfhost windows hosted PE link (mingw-w64)"
else
  echo "SKIP: selfhost windows hosted PE link (mingw-w64 not found)"
fi
pass "selfhost generics and driver parity"

echo "== selfhost CLI and package parity (M8e-E1/E2) =="
# M8e-E1: CLI option validation, help/version, direct compile/run defaults,
# exit-code propagation, and emit-llvm/run behavior in the selfhost compiler.
"$tmpdir/qorxselfc" --help >"$tmpdir/hs_e1_help.out" 2>&1
grep -q "Usage:" "$tmpdir/hs_e1_help.out" || fail "selfhost E1 help usage"
grep -q "qorxc build" "$tmpdir/hs_e1_help.out" || fail "selfhost E1 help package commands"
grep -q -- "--freestanding" "$tmpdir/hs_e1_help.out" || fail "selfhost E1 help options"
hs_e1_version="$("$tmpdir/qorxselfc" --version 2>&1)"
assert_eq "selfhost E1 version" "qorxc 0.3.2" "$hs_e1_version"

set +e
env -u QORX_SELFHOST_INPUT -u QORX_SELFHOST_OUT "$tmpdir/qorxselfc" --bogus >"$tmpdir/hs_e1_bogus.out" 2>"$tmpdir/hs_e1_bogus.err"
hs_e1_code=$?
set -e
[ "$hs_e1_code" -ne 0 ] || fail "selfhost E1 unknown option should fail"
grep -q "unknown option" "$tmpdir/hs_e1_bogus.err" || fail "selfhost E1 unknown option diagnostic"

set +e
env -u QORX_SELFHOST_INPUT -u QORX_SELFHOST_OUT "$tmpdir/qorxselfc" "$tmpdir/hs_missing.qrx" -o >"$tmpdir/hs_e1_miss.out" 2>"$tmpdir/hs_e1_miss.err"
hs_e1_code=$?
set -e
[ "$hs_e1_code" -ne 0 ] || fail "selfhost E1 missing option value should fail"
grep -q "missing value for" "$tmpdir/hs_e1_miss.err" || fail "selfhost E1 missing option value diagnostic"

printf 'fn main() -> i32 { return 0 }\n' >"$tmpdir/hs_e1_badext.txt"
set +e
env -u QORX_SELFHOST_INPUT -u QORX_SELFHOST_OUT "$tmpdir/qorxselfc" "$tmpdir/hs_e1_badext.txt" >"$tmpdir/hs_e1_ext.out" 2>"$tmpdir/hs_e1_ext.err"
hs_e1_code=$?
set -e
[ "$hs_e1_code" -ne 0 ] || fail "selfhost E1 wrong extension should fail"
grep -q "expected a .qrx source file" "$tmpdir/hs_e1_ext.err" || fail "selfhost E1 wrong extension diagnostic"

set +e
env -u QORX_SELFHOST_INPUT -u QORX_SELFHOST_OUT "$tmpdir/qorxselfc" >"$tmpdir/hs_e1_noargs.out" 2>"$tmpdir/hs_e1_noargs.err"
hs_e1_code=$?
set -e
[ "$hs_e1_code" -ne 0 ] || fail "selfhost E1 no args should fail"
grep -q "Usage:" "$tmpdir/hs_e1_noargs.err" || fail "selfhost E1 no args help"

set +e
env -u QORX_SELFHOST_INPUT -u QORX_SELFHOST_OUT "$tmpdir/qorxselfc" --release >"$tmpdir/hs_e1_none.out" 2>"$tmpdir/hs_e1_none.err"
hs_e1_code=$?
set -e
[ "$hs_e1_code" -ne 0 ] || fail "selfhost E1 missing input should fail"
grep -q "missing input file" "$tmpdir/hs_e1_none.err" || fail "selfhost E1 missing input diagnostic"

cat >"$tmpdir/hs_e1_direct.qrx" << 'Q'
fn main() -> i32 {
    println "e1-direct"
    return 7
}
Q
"$tmpdir/qorxselfc" "$tmpdir/hs_e1_direct.qrx" --emit-llvm >"$tmpdir/hs_e1_ir.log" 2>&1
[ -f "$tmpdir/hs_e1_direct.ll" ] || fail "selfhost E1 default emit-llvm output"
grep -q "define i32 @main" "$tmpdir/hs_e1_direct.ll" || fail "selfhost E1 emit-llvm IR"
"$tmpdir/qorxselfc" "$tmpdir/hs_e1_direct.qrx" >"$tmpdir/hs_e1_build.log" 2>&1
[ -x "$tmpdir/hs_e1_direct" ] || fail "selfhost E1 default binary output"
set +e
hs_e1_run_out="$("$tmpdir/qorxselfc" run "$tmpdir/hs_e1_direct.qrx" 2>"$tmpdir/hs_e1_run.err")"
hs_e1_code=$?
set -e
assert_eq "selfhost E1 direct run output" "e1-direct" "$hs_e1_run_out"
[ "$hs_e1_code" -eq 7 ] || fail "selfhost E1 direct run exit code"
"$tmpdir/qorxselfc" run "$tmpdir/hs_e1_direct.qrx" --emit-llvm -o "$tmpdir/hs_e1_emitrun" >"$tmpdir/hs_e1_emitrun.log" 2>&1
[ -f "$tmpdir/hs_e1_emitrun.ll" ] || fail "selfhost E1 run emit-llvm output"

cat >"$tmpdir/hs_e1_free.qrx" << 'Q'
fn main() -> i32 { return 0 }
Q
"$tmpdir/qorxselfc" "$tmpdir/hs_e1_free.qrx" --freestanding >"$tmpdir/hs_e1_free.log" 2>&1
[ -f "$tmpdir/hs_e1_free.o" ] || fail "selfhost E1 freestanding default output"
pass "selfhost E1 CLI/driver parity"

# M8e-E2: package manager in Qorx: new/init/build/run, lockfile, dependencies,
# package-root module resolution, manifest-path, args/exit propagation, cycles.
hs_e2="$tmpdir/hs_e2"
mkdir -p "$hs_e2"
(
  cd "$hs_e2"
  "$tmpdir/qorxselfc" new lib >/dev/null
  "$tmpdir/qorxselfc" new app >/dev/null
)
cat >"$hs_e2/lib/src/lib.qrx" << 'Q'
fn twice(i32 x) -> i32 {
    return x * 2
}
Q
cat >"$hs_e2/app/qorx.toml" << 'Q'
[package]
name = "app"
version = "0.1.0"
main = "src/main.qrx"

[dependencies]
lib = { path = "../lib" }
Q
cat >"$hs_e2/app/src/main.qrx" << 'Q'
#using <lib> as lib

fn main() -> i32 {
    println lib.twice(21)
    return 0
}
Q
hs_e2_build="$(cd "$hs_e2/app" && "$tmpdir/qorxselfc" build --release 2>&1)"
echo "$hs_e2_build" | grep -q "built app" || fail "selfhost E2 build output"
[ -x "$hs_e2/app/build/app" ] || fail "selfhost E2 built binary"
grep -q 'name = "lib"' "$hs_e2/app/qorx.lock" || fail "selfhost E2 lock dependency"
grep -q 'path = "../lib"' "$hs_e2/app/qorx.lock" || fail "selfhost E2 lock path"
assert_eq "selfhost E2 package run" "42" "$(cd "$hs_e2/app" && "$tmpdir/qorxselfc" run 2>&1)"

mkdir -p "$hs_e2/initdir"
"$tmpdir/qorxselfc" init "$hs_e2/initdir" >"$tmpdir/hs_e2_init.log" 2>&1
[ -f "$hs_e2/initdir/qorx.toml" ] || fail "selfhost E2 init manifest"
[ -f "$hs_e2/initdir/src/main.qrx" ] || fail "selfhost E2 init main"

mkdir -p "$hs_e2/emptyproj"
"$tmpdir/qorxselfc" new "$hs_e2/emptyproj" >"$tmpdir/hs_e2_empty.log" 2>&1
[ -f "$hs_e2/emptyproj/qorx.toml" ] || fail "selfhost E2 new existing empty dir"
set +e
"$tmpdir/qorxselfc" new "$hs_e2/emptyproj" >"$tmpdir/hs_e2_nonempty.out" 2>"$tmpdir/hs_e2_nonempty.err"
hs_e2_code=$?
set -e
[ "$hs_e2_code" -ne 0 ] || fail "selfhost E2 new existing non-empty dir should fail"
grep -q "already exists" "$tmpdir/hs_e2_nonempty.err" || fail "selfhost E2 new existing dir diagnostic"

mkdir -p "$hs_e2/trans/base/src" "$hs_e2/trans/mid/src" "$hs_e2/trans/app/src"
cat >"$hs_e2/trans/base/qorx.toml" << 'Q'
[package]
name = "base"
version = "0.1.0"
main = "src/base.qrx"
Q
cat >"$hs_e2/trans/base/src/base.qrx" << 'Q'
fn baseval() -> i32 {
    return 10
}
Q
cat >"$hs_e2/trans/mid/qorx.toml" << 'Q'
[package]
name = "mid"
version = "0.1.0"
main = "src/mid.qrx"

[dependencies.base]
path = "../base"
Q
cat >"$hs_e2/trans/mid/src/mid.qrx" << 'Q'
#using <base> as base

fn midval(i32 x) -> i32 {
    return base.baseval() + x
}
Q
cat >"$hs_e2/trans/app/qorx.toml" << 'Q'
[package]
name = "app"
version = "0.1.0"
main = "src/main.qrx"

[dependencies]
mid = { path = "../mid" }
Q
cat >"$hs_e2/trans/app/src/helper.qrx" << 'Q'
fn bump(i32 x) -> i32 {
    return x + 1
}
Q
cat >"$hs_e2/trans/app/src/main.qrx" << 'Q'
#using <app/helper> as helper
#using <mid> as m

fn main() -> i32 {
    println helper.bump(m.midval(5))
    return 0
}
Q
hs_e2_trans="$(cd "$hs_e2" && "$tmpdir/qorxselfc" run --manifest-path "$hs_e2/trans/app/qorx.toml" 2>&1)"
assert_eq "selfhost E2 transitive deps + manifest-path" "16" "$hs_e2_trans"
grep -q 'name = "base"' "$hs_e2/trans/app/qorx.lock" || fail "selfhost E2 lock transitive"
grep -q 'name = "mid"' "$hs_e2/trans/app/qorx.lock" || fail "selfhost E2 lock direct"

mkdir -p "$hs_e2/retpkg/src"
cat >"$hs_e2/retpkg/qorx.toml" << 'Q'
[package]
name = "retpkg"
version = "0.1.0"
main = "src/main.qrx"
Q
cat >"$hs_e2/retpkg/src/main.qrx" << 'Q'
fn main() -> i32 {
    println "pkg-args-ok"
    return 5
}
Q
set +e
hs_e2_ret="$("$tmpdir/qorxselfc" run --manifest-path "$hs_e2/retpkg/qorx.toml" -- --not-a-compiler-flag 2>"$tmpdir/hs_e2_ret.err")"
hs_e2_code=$?
set -e
assert_eq "selfhost E2 package program args" "pkg-args-ok" "$hs_e2_ret"
[ "$hs_e2_code" -eq 5 ] || fail "selfhost E2 package exit code propagation"

mkdir -p "$hs_e2/cycle/one/src" "$hs_e2/cycle/two/src"
cat >"$hs_e2/cycle/one/qorx.toml" << 'Q'
[package]
name = "one"
version = "0.1.0"
main = "src/main.qrx"

[dependencies]
two = { path = "../two" }
Q
cat >"$hs_e2/cycle/two/qorx.toml" << 'Q'
[package]
name = "two"
version = "0.1.0"
main = "src/main.qrx"

[dependencies]
one = { path = "../one" }
Q
printf 'fn main() -> i32 { return 0 }\n' >"$hs_e2/cycle/one/src/main.qrx"
printf 'fn main() -> i32 { return 0 }\n' >"$hs_e2/cycle/two/src/main.qrx"
set +e
(cd "$hs_e2/cycle/one" && "$tmpdir/qorxselfc" build) >"$tmpdir/hs_e2_cycle.out" 2>"$tmpdir/hs_e2_cycle.err"
hs_e2_code=$?
set -e
[ "$hs_e2_code" -ne 0 ] || fail "selfhost E2 dependency cycle should fail"
grep -q "dependency cycle" "$tmpdir/hs_e2_cycle.err" || fail "selfhost E2 dependency cycle diagnostic"

mkdir -p "$hs_e2/roots/mylib/src" "$hs_e2/roots_entry"
cat >"$hs_e2/roots/mylib/src/mylib.qrx" << 'Q'
fn twice(i32 x) -> i32 {
    return x * 2
}
Q
cat >"$hs_e2/roots_entry/main.qrx" << 'Q'
#using <mylib> as lib

fn main() -> i32 {
    println lib.twice(21)
    return 0
}
Q
hs_e2_roots="$(printf 'mylib\t%s\n' "$hs_e2/roots/mylib/src")"
hs_e2_root_out="$(env QORX_PKG_ROOTS="$hs_e2_roots" "$tmpdir/qorxselfc" run "$hs_e2/roots_entry/main.qrx" -o "$hs_e2/roots_entry/prog" 2>&1)"
assert_eq "selfhost E2 QORX_PKG_ROOTS resolution" "42" "$hs_e2_root_out"
pass "selfhost E2 package manager parity"

echo "== selfhost std resolution/tooling parity (M8e-E3) =="
# M8e-E3: std list/which/paths/install, QORX_STD_PATH override, executable-
# relative std layout, bundled std without disk files, and module diagnostics.
hs_e3_list="$("$tmpdir/qorxselfc" std list 2>&1)"
echo "$hs_e3_list" | grep -q "Bundled standard modules:" || fail "selfhost E3 std list heading"
for hs_e3_key in alloc buf core/simd env fs map net path process string vec; do
  echo "$hs_e3_list" | grep -q "  $hs_e3_key" || fail "selfhost E3 std list missing $hs_e3_key"
done

hs_e3_which="$(QORX_STD_PATH="" "$tmpdir/qorxselfc" std which process 2>&1)"
assert_eq "selfhost E3 std which embedded" "<std>/process.qrx" "$hs_e3_which"
hs_e3_which_simd="$(QORX_STD_PATH="" "$tmpdir/qorxselfc" std which core/simd 2>&1)"
assert_eq "selfhost E3 std which nested embedded" "<std>/core/simd.qrx" "$hs_e3_which_simd"
hs_e3_which_angle="$(QORX_STD_PATH="" "$tmpdir/qorxselfc" std which ' <process> ' 2>&1)"
assert_eq "selfhost E3 std which trims angle brackets" "<std>/process.qrx" "$hs_e3_which_angle"
hs_e3_which_builtin="$("$tmpdir/qorxselfc" std which io 2>&1)"
assert_eq "selfhost E3 std which builtin" "builtin" "$hs_e3_which_builtin"

set +e
QORX_STD_PATH="" "$tmpdir/qorxselfc" std which >"$tmpdir/hs_e3_which_missing.out" 2>"$tmpdir/hs_e3_which_missing.err"
hs_e3_code=$?
set -e
[ "$hs_e3_code" -ne 0 ] || fail "selfhost E3 std which missing name should fail"
grep -q "missing module name" "$tmpdir/hs_e3_which_missing.err" || fail "selfhost E3 std which missing name diagnostic"

set +e
QORX_STD_PATH="" "$tmpdir/qorxselfc" std which process extra >"$tmpdir/hs_e3_which_extra.out" 2>"$tmpdir/hs_e3_which_extra.err"
hs_e3_code=$?
set -e
[ "$hs_e3_code" -ne 0 ] || fail "selfhost E3 std which extra arg should fail"
grep -q "unexpected argument: extra" "$tmpdir/hs_e3_which_extra.err" || fail "selfhost E3 std which extra arg diagnostic"

mkdir -p "$tmpdir/hs_e3_dir_a"
hs_e3_paths="$(QORX_STD_PATH="$tmpdir/hs_e3_dir_a:$tmpdir/hs_e3_dir_b" "$tmpdir/qorxselfc" std paths 2>&1)"
echo "$hs_e3_paths" | grep -q "QORX_STD_PATH override is active:" || fail "selfhost E3 std paths override heading"
echo "$hs_e3_paths" | grep -q "  $tmpdir/hs_e3_dir_a \[exists\]" || fail "selfhost E3 std paths existing dir"
echo "$hs_e3_paths" | grep -q "  $tmpdir/hs_e3_dir_b \[missing\]" || fail "selfhost E3 std paths missing dir"
hs_e3_paths_empty="$(QORX_STD_PATH="" "$tmpdir/qorxselfc" std paths 2>&1)"
echo "$hs_e3_paths_empty" | grep -q "QORX_STD_PATH override is active:" || fail "selfhost E3 std paths empty override heading"
echo "$hs_e3_paths_empty" | grep -q "no filesystem directories; bundled std still available" || fail "selfhost E3 std paths empty override note"

hs_e3_prefix="$tmpdir/hs_e3_prefix"
hs_e3_install="$("$tmpdir/qorxselfc" std install --prefix "$hs_e3_prefix" 2>&1)"
echo "$hs_e3_install" | grep -q "installed 12 std modules to $hs_e3_prefix/share/qorx/std" || fail "selfhost E3 std install --prefix output"
[ -f "$hs_e3_prefix/share/qorx/std/process.qrx" ] || fail "selfhost E3 std install process.qrx"
[ -f "$hs_e3_prefix/share/qorx/std/core/simd.qrx" ] || fail "selfhost E3 std install core/simd.qrx"

hs_e3_xdg="$tmpdir/hs_e3_xdg"
hs_e3_home="$tmpdir/hs_e3_home"
mkdir -p "$hs_e3_home"
hs_e3_install_user="$(XDG_DATA_HOME="$hs_e3_xdg" HOME="$hs_e3_home" "$tmpdir/qorxselfc" std install --user 2>&1)"
echo "$hs_e3_install_user" | grep -q "installed 12 std modules to $hs_e3_xdg/qorx/std" || fail "selfhost E3 std install --user output"
[ -f "$hs_e3_xdg/qorx/std/process.qrx" ] || fail "selfhost E3 std install --user process.qrx"
hs_e3_install_home="$(env -u XDG_DATA_HOME HOME="$hs_e3_home" "$tmpdir/qorxselfc" std install --user 2>&1)"
echo "$hs_e3_install_home" | grep -q "installed 12 std modules to $hs_e3_home/.local/share/qorx/std" || fail "selfhost E3 std install HOME fallback output"
[ -f "$hs_e3_home/.local/share/qorx/std/process.qrx" ] || fail "selfhost E3 std install HOME fallback file"

set +e
"$tmpdir/qorxselfc" std install --bogus >"$tmpdir/hs_e3_inst_bogus.out" 2>"$tmpdir/hs_e3_inst_bogus.err"
hs_e3_code=$?
set -e
[ "$hs_e3_code" -ne 0 ] || fail "selfhost E3 std install unknown option should fail"
grep -q "unknown option for \`std install\`: --bogus" "$tmpdir/hs_e3_inst_bogus.err" || fail "selfhost E3 std install unknown option diagnostic"

set +e
"$tmpdir/qorxselfc" std install --prefix >"$tmpdir/hs_e3_inst_pmiss.out" 2>"$tmpdir/hs_e3_inst_pmiss.err"
hs_e3_code=$?
set -e
[ "$hs_e3_code" -ne 0 ] || fail "selfhost E3 std install missing prefix value should fail"
grep -q "missing value for \`--prefix\`" "$tmpdir/hs_e3_inst_pmiss.err" || fail "selfhost E3 std install missing prefix diagnostic"

set +e
"$tmpdir/qorxselfc" std install --user --system >"$tmpdir/hs_e3_inst_conflict.out" 2>"$tmpdir/hs_e3_inst_conflict.err"
hs_e3_code=$?
set -e
[ "$hs_e3_code" -ne 0 ] || fail "selfhost E3 std install conflicting options should fail"
grep -q "choose only one of \`--user\`, \`--system\`, or \`--prefix <dir>\`" "$tmpdir/hs_e3_inst_conflict.err" || fail "selfhost E3 std install conflict diagnostic"

# Executable-relative installed layout: <prefix>/bin/qorxc finds
# <prefix>/share/qorx/std from any working directory.
mkdir -p "$hs_e3_prefix/bin" "$tmpdir/hs_e3_cwd"
cp "$tmpdir/qorxselfc" "$hs_e3_prefix/bin/qorxc"
hs_e3_layout_which="$(cd "$tmpdir/hs_e3_cwd" && env -u QORX_STD_PATH HOME="$hs_e3_home" XDG_DATA_HOME="$hs_e3_xdg" "$hs_e3_prefix/bin/qorxc" std which process 2>&1)"
assert_eq "selfhost E3 exe-relative std layout" "$hs_e3_prefix/bin/../share/qorx/std/process.qrx" "$hs_e3_layout_which"

# QORX_STD_PATH override can add local modules from another directory.
mkdir -p "$tmpdir/hs_e3_custom"
cat > "$tmpdir/hs_e3_custom/custommod.qrx" << 'Q'
fn custom_answer() -> i32 {
    return 88
}
Q
cat > "$tmpdir/hs_e3_custom_use.qrx" << 'Q'
#using <custommod> as cm

fn main() -> i32 {
    println cm.custom_answer()
    return 0
}
Q
hs_e3_custom_out="$(QORX_STD_PATH="$tmpdir/hs_e3_custom" "$tmpdir/qorxselfc" run "$tmpdir/hs_e3_custom_use.qrx" -o "$tmpdir/hs_e3_custom_use" 2>&1)"
assert_eq "selfhost E3 QORX_STD_PATH module" "88" "$hs_e3_custom_out"
hs_e3_custom_which="$(QORX_STD_PATH="$tmpdir/hs_e3_custom" "$tmpdir/qorxselfc" std which custommod 2>&1)"
assert_eq "selfhost E3 std which QORX_STD_PATH" "$tmpdir/hs_e3_custom/custommod.qrx" "$hs_e3_custom_which"

# Isolated binary with no std/ near cwd: embedded std modules compile and run.
hs_e3_iso="$tmpdir/hs_e3_iso"
hs_e3_work="$tmpdir/hs_e3_work"
mkdir -p "$hs_e3_iso" "$hs_e3_work"
cp "$tmpdir/qorxselfc" "$hs_e3_iso/qorxc"
cat > "$hs_e3_work/embedded_std.qrx" << 'Q'
#using <process> as process
#using <string> as st
#using <core/simd> as simd
#using <map> as map

fn main() -> i32 {
    println process.run("true")
    println st.str_length("qorx")
    simd.Vec4 a = simd.vec4(1, 2, 3, 4)
    println simd.dot(a, a)
    map.StrMapI64 mp = map.sm_new()
    mp = map.sm_set(mp, "k", 9)
    bool ok = false
    println map.sm_get(mp, "k", &ok)
    map.sm_free(mp)
    return 0
}
Q
hs_e3_embedded_out="$(cd "$hs_e3_work" && env -u QORX_STD_PATH QORX_STD_PATH="" HOME="$tmpdir/hs_e3_empty_home" XDG_DATA_HOME="$tmpdir/hs_e3_empty_xdg" "$hs_e3_iso/qorxc" run embedded_std.qrx -o "$hs_e3_work/embedded_std" 2>&1)"
assert_eq "selfhost E3 isolated bundled std compile" "$(printf '0\n4\n30\n9')" "$hs_e3_embedded_out"

cat > "$hs_e3_work/missing_mod.qrx" << 'Q'
#using <no_such_module> as m

fn main() -> i32 {
    return 0
}
Q
set +e
(cd "$hs_e3_work" && env -u QORX_STD_PATH QORX_STD_PATH="" HOME="$tmpdir/hs_e3_empty_home" XDG_DATA_HOME="$tmpdir/hs_e3_empty_xdg" "$hs_e3_iso/qorxc" run missing_mod.qrx) >"$tmpdir/hs_e3_missing.out" 2>"$tmpdir/hs_e3_missing.err"
hs_e3_code=$?
set -e
[ "$hs_e3_code" -ne 0 ] || fail "selfhost E3 missing module should fail"
grep -q "E201" "$tmpdir/hs_e3_missing.err" || fail "selfhost E3 missing module reports E201"
grep -q "module \`no_such_module\` not found" "$tmpdir/hs_e3_missing.err" || fail "selfhost E3 missing module names module"
grep -q "Bundled modules:" "$tmpdir/hs_e3_missing.err" || fail "selfhost E3 missing module lists bundled modules"
grep -q "qorxc std list" "$tmpdir/hs_e3_missing.err" || fail "selfhost E3 missing module hints std list"
grep -q "QORX_STD_PATH" "$tmpdir/hs_e3_missing.err" || fail "selfhost E3 missing module hints QORX_STD_PATH"

cat > "$hs_e3_work/missing_item.qrx" << 'Q'
#from <process> using { not_a_symbol }

fn main() -> i32 {
    return 0
}
Q
set +e
(cd "$hs_e3_work" && env -u QORX_STD_PATH QORX_STD_PATH="" HOME="$tmpdir/hs_e3_empty_home" XDG_DATA_HOME="$tmpdir/hs_e3_empty_xdg" "$hs_e3_iso/qorxc" run missing_item.qrx) >"$tmpdir/hs_e3_item.out" 2>"$tmpdir/hs_e3_item.err"
hs_e3_code=$?
set -e
[ "$hs_e3_code" -ne 0 ] || fail "selfhost E3 missing export should fail"
grep -q "E202" "$tmpdir/hs_e3_item.err" || fail "selfhost E3 missing export reports E202"
grep -q "not_a_symbol" "$tmpdir/hs_e3_item.err" || fail "selfhost E3 missing export names symbol"
grep -q "available items" "$tmpdir/hs_e3_item.err" || fail "selfhost E3 missing export lists available items"
pass "selfhost E3 std resolution/tooling parity"

echo "== selfhost global install/drop-in packaging (M8e-E4) =="
# M8e-E4: install the selfhost compiler as a global `qorxc` with std layout,
# then use it as the default compiler from unrelated directories/packages.
bash "$ROOT/scripts/install-selfhost.sh" --help >"$tmpdir/hs_e4_help.out" 2>&1
grep -q -- "--prefix" "$tmpdir/hs_e4_help.out" || fail "selfhost E4 installer help"
hs_e4_prefix="$tmpdir/hs_e4_prefix"
hs_e4_install="$(QORXC="$QORXC" bash "$ROOT/scripts/install-selfhost.sh" --prefix "$hs_e4_prefix" 2>&1)"
echo "$hs_e4_install" | grep -q "installed qorxc (selfhost) to $hs_e4_prefix/bin/qorxc" || fail "selfhost E4 installer binary output"
[ -x "$hs_e4_prefix/bin/qorxc" ] || fail "selfhost E4 installed binary"
[ -f "$hs_e4_prefix/share/qorx/std/process.qrx" ] || fail "selfhost E4 installed std process.qrx"
[ -f "$hs_e4_prefix/share/qorx/std/core/simd.qrx" ] || fail "selfhost E4 installed std core/simd.qrx"
assert_eq "selfhost E4 installed version" "qorxc 0.3.2" "$("$hs_e4_prefix/bin/qorxc" --version 2>&1)"

hs_e4_work="$tmpdir/hs_e4_work"
hs_e4_home="$tmpdir/hs_e4_home"
hs_e4_xdg="$tmpdir/hs_e4_xdg"
mkdir -p "$hs_e4_work" "$hs_e4_home"
hs_e4_which="$(cd "$hs_e4_work" && env -u QORX_STD_PATH HOME="$hs_e4_home" XDG_DATA_HOME="$hs_e4_xdg" "$hs_e4_prefix/bin/qorxc" std which process 2>&1)"
assert_eq "selfhost E4 installed std layout" "$hs_e4_prefix/bin/../share/qorx/std/process.qrx" "$hs_e4_which"
cat > "$hs_e4_work/hello.qrx" << 'Q'
#using <process> as process
#using <string> as st

fn main() -> i32 {
    println st.str_length("qorx")
    println process.run("true")
    return 0
}
Q
hs_e4_hello="$(cd "$hs_e4_work" && env -u QORX_STD_PATH PATH="$hs_e4_prefix/bin:$PATH" HOME="$hs_e4_home" XDG_DATA_HOME="$hs_e4_xdg" qorxc run hello.qrx -o "$hs_e4_work/hello" 2>&1)"
assert_eq "selfhost E4 drop-in compile from any cwd" "$(printf '4\n0')" "$hs_e4_hello"

(cd "$hs_e4_work" && env -u QORX_STD_PATH PATH="$hs_e4_prefix/bin:$PATH" HOME="$hs_e4_home" XDG_DATA_HOME="$hs_e4_xdg" qorxc new app >/dev/null)
cat > "$hs_e4_work/app/src/main.qrx" << 'Q'
#using <string> as st
#using <process> as process

fn main() -> i32 {
    println st.str_length("qorx")
    println process.run("true")
    return 0
}
Q
hs_e4_pkg="$(cd "$hs_e4_work/app" && env -u QORX_STD_PATH PATH="$hs_e4_prefix/bin:$PATH" HOME="$hs_e4_home" XDG_DATA_HOME="$hs_e4_xdg" qorxc run 2>&1)"
assert_eq "selfhost E4 drop-in package run" "$(printf '4\n0')" "$hs_e4_pkg"
[ -f "$hs_e4_work/app/qorx.lock" ] || fail "selfhost E4 package lockfile"
pass "selfhost E4 global install/drop-in packaging"

echo "== release hygiene and path hiding (H1) =="
# H1: -s/--strip uses --strip-all + --build-id=none; --obf-paths hashes
# source/std paths to random 8-char IDs in IR, binaries, and diagnostics.
h1_root="$tmpdir/h1"
mkdir -p "$h1_root"
cat > "$h1_root/h1_secret_name.qrx" << 'Q'
fn main() -> i32 {
    println "h1-ok"
    return 0
}
Q

run_h1_checks() {
  local name="$1"
  local comp="$2"
  local work="$h1_root/$name"
  mkdir -p "$work"
  cp "$h1_root/h1_secret_name.qrx" "$work/h1_secret_name.qrx"

  # IR contains a random 8-char source_filename and no local paths.
  "$comp" "$work/h1_secret_name.qrx" --emit-llvm --obf-paths -o "$work/obf_ir" >"$work/ir.log" 2>&1 || fail "$name H1 IR compile"
  [ -f "$work/obf_ir.ll" ] || fail "$name H1 IR output missing"
  local sid
  sid="$(grep -m1 '^source_filename = "' "$work/obf_ir.ll" | sed 's/^source_filename = "//; s/"$//')"
  printf '%s' "$sid" | grep -Eq '^[0-9a-f]{8}$' || fail "$name H1 source_filename is random 8-char hex (got: $sid)"
  if grep -F "$tmpdir" "$work/obf_ir.ll" >/dev/null; then fail "$name H1 IR leaked local path"; fi
  if grep -F "h1_secret_name" "$work/obf_ir.ll" >/dev/null; then fail "$name H1 IR leaked source filename"; fi
  "$comp" "$work/h1_secret_name.qrx" --emit-llvm --obf-paths -o "$work/obf_ir2" >"$work/ir2.log" 2>&1 || fail "$name H1 second IR compile"
  local sid2
  sid2="$(grep -m1 '^source_filename = "' "$work/obf_ir2.ll" | sed 's/^source_filename = "//; s/"$//')"
  [ "$sid" != "$sid2" ] || fail "$name H1 source_filename should be random per compile"

  # Obfuscated binary runs and leaks neither temp paths nor source filenames.
  "$comp" "$work/h1_secret_name.qrx" --obf-paths -o "$work/obf_bin" >"$work/bin.log" 2>&1 || fail "$name H1 obf binary compile"
  assert_eq "$name H1 obf binary runs" "h1-ok" "$("$work/obf_bin" 2>&1)"
  if strings "$work/obf_bin" | grep -F "$tmpdir" >/dev/null; then fail "$name H1 binary leaked local path"; fi
  if strings "$work/obf_bin" | grep -F "h1_secret_name" >/dev/null; then fail "$name H1 binary leaked source filename"; fi

  # Compile diagnostics hide local paths; Rust also prints the hashed file id.
  cat > "$work/h1_bad.qrx" << 'Q'
fn main() -> i32 {
    bool x = true
    x = 1
    return 0
}
Q
  set +e
  "$comp" "$work/h1_bad.qrx" --obf-paths -o "$work/bad_out" >"$work/bad.out" 2>"$work/bad.err"
  local h1_rc=$?
  set -e
  [ "$h1_rc" -ne 0 ] || fail "$name H1 bad compile should fail"
  cat "$work/bad.out" "$work/bad.err" > "$work/bad.all"
  grep -qi "type mismatch" "$work/bad.all" || fail "$name H1 bad compile reports type mismatch"
  if grep -F "$tmpdir" "$work/bad.all" >/dev/null; then fail "$name H1 compile diagnostic leaked local path"; fi
  if grep -F "h1_bad" "$work/bad.all" >/dev/null; then fail "$name H1 compile diagnostic leaked source filename"; fi
  if [ "$name" = "rust" ]; then
    grep -Eq -- '--> [0-9a-f]{8}:[0-9]+:[0-9]+' "$work/bad.err" || fail "rust H1 diagnostic uses hashed source id"
  fi

  # Module and std-search diagnostics hash searched paths too.
  cat > "$work/h1_missing_mod.qrx" << 'Q'
#using "./missing_module_xyz.qrx"
fn main() -> i32 { return 0 }
Q
  set +e
  "$comp" "$work/h1_missing_mod.qrx" --obf-paths -o "$work/missing_out" >"$work/missing.out" 2>"$work/missing.err"
  h1_rc=$?
  set -e
  [ "$h1_rc" -ne 0 ] || fail "$name H1 missing local module should fail"
  grep -q "E201" "$work/missing.err" || fail "$name H1 missing local module reports E201"
  if grep -F "$tmpdir" "$work/missing.err" >/dev/null; then fail "$name H1 module diagnostic leaked local path"; fi
  grep -Eq '[0-9a-f]{8}' "$work/missing.err" || fail "$name H1 module diagnostic has hashed path id"

  mkdir -p "$work/fake_std"
  cat > "$work/h1_missing_std.qrx" << 'Q'
#using <h1_no_such_std_module>
fn main() -> i32 { return 0 }
Q
  set +e
  QORX_STD_PATH="$work/fake_std" "$comp" "$work/h1_missing_std.qrx" --obf-paths -o "$work/missing_std_out" >"$work/missing_std.out" 2>"$work/missing_std.err"
  h1_rc=$?
  set -e
  [ "$h1_rc" -ne 0 ] || fail "$name H1 missing std module should fail"
  grep -q "E201" "$work/missing_std.err" || fail "$name H1 missing std module reports E201"
  if grep -F "$tmpdir" "$work/missing_std.err" >/dev/null; then fail "$name H1 std diagnostic leaked local path"; fi
  if grep -F "fake_std" "$work/missing_std.err" >/dev/null; then fail "$name H1 std diagnostic leaked std search path"; fi
  grep -Eq '[0-9a-f]{8}' "$work/missing_std.err" || fail "$name H1 std diagnostic has hashed path id"

  # Package build/run forward --obf-paths and emit path-free output.
  mkdir -p "$work/h1pkg/src"
  cat > "$work/h1pkg/qorx.toml" << 'Q'
[package]
name = "h1pkg"
version = "0.1.0"
main = "src/main.qrx"
Q
  cat > "$work/h1pkg/src/main.qrx" << 'Q'
fn main() -> i32 {
    println "h1-pkg"
    return 0
}
Q
  assert_eq "$name H1 package run --obf-paths" "h1-pkg" "$(cd "$work/h1pkg" && "$comp" run --obf-paths 2>&1)"
  (cd "$work/h1pkg" && "$comp" build --obf-paths >"$work/pkg_build.log" 2>&1) || fail "$name H1 package build --obf-paths"
  [ -f "$work/h1pkg/build/h1pkg.ll" ] || fail "$name H1 package IR output"
  grep -Eq '^source_filename = "[0-9a-f]{8}"' "$work/h1pkg/build/h1pkg.ll" || fail "$name H1 package IR hashed source_filename"
  if grep -F "$tmpdir" "$work/h1pkg/build/h1pkg.ll" >/dev/null; then fail "$name H1 package IR leaked local path"; fi
  if strings "$work/h1pkg/build/h1pkg" | grep -F "$tmpdir" >/dev/null; then fail "$name H1 package binary leaked local path"; fi

  # -s/--strip removes symbol table and build-id note; output still runs.
  "$comp" "$work/h1_secret_name.qrx" --strip -o "$work/stripped_bin" >"$work/strip.log" 2>&1 || fail "$name H1 strip compile"
  if readelf -S "$work/stripped_bin" | grep -q '\.symtab'; then fail "$name H1 stripped binary has .symtab"; fi
  if readelf -S "$work/stripped_bin" | grep -q '\.note\.gnu\.build-id'; then fail "$name H1 stripped binary has build-id"; fi
  assert_eq "$name H1 stripped binary runs" "h1-ok" "$("$work/stripped_bin" 2>&1)"

  pass "$name H1 release hygiene and path hiding"
}

run_h1_checks rust "$QORXC"
run_h1_checks selfhost "$tmpdir/qorxselfc"

echo "== string literal protection (H2) =="
# H2: --obf-strings encrypts string literals (XOR), decrypts on stack at runtime,
# wipes buffers after temporary print/format use. Binary must still run and must not leak literals in strings.
h2_root="$tmpdir/h2"
mkdir -p "$h2_root"
cat > "$h2_root/h2_secret.qrx" << 'Q'
fn main() -> i32 {
    str name = "TopSecretName"
    println "Hello, {name}"
    println "H2_SECRET_LITERAL_123"
    return 0
}
Q

run_h2_checks() {
  local name="$1"
  local comp="$2"
  local work="$h2_root/$name"
  mkdir -p "$work"
  cp "$h2_root/h2_secret.qrx" "$work/h2_secret.qrx"

  # Baseline: without --obf-strings, literals may appear in strings (sanity for test).
  "$comp" "$work/h2_secret.qrx" -o "$work/plain_bin" >"$work/plain.log" 2>&1 || fail "$name H2 plain compile"
  assert_eq "$name H2 plain runs" "$(printf 'Hello, TopSecretName\nH2_SECRET_LITERAL_123')" "$("$work/plain_bin" 2>&1)"

  # Obfuscated strings: runs correctly and does not leak user literals.
  "$comp" "$work/h2_secret.qrx" --obf-strings -o "$work/obf_bin" >"$work/obf.log" 2>&1 || fail "$name H2 obf compile"
  assert_eq "$name H2 obf runs" "$(printf 'Hello, TopSecretName\nH2_SECRET_LITERAL_123')" "$("$work/obf_bin" 2>&1)"
  if strings "$work/obf_bin" | grep -F "TopSecretName" >/dev/null; then fail "$name H2 binary leaked literal TopSecretName"; fi
  if strings "$work/obf_bin" | grep -F "H2_SECRET_LITERAL_123" >/dev/null; then fail "$name H2 binary leaked literal H2_SECRET_LITERAL_123"; fi
  if strings "$work/obf_bin" | grep -F "Hello, " >/dev/null; then fail "$name H2 binary leaked literal Hello"; fi

  # --obfuscate implies strip + obf-paths + obf-strings (incremental H1+H2).
  "$comp" "$work/h2_secret.qrx" --obfuscate -o "$work/full_bin" >"$work/full.log" 2>&1 || fail "$name H2 obfuscate compile"
  assert_eq "$name H2 obfuscate runs" "$(printf 'Hello, TopSecretName\nH2_SECRET_LITERAL_123')" "$("$work/full_bin" 2>&1)"
  if strings "$work/full_bin" | grep -F "TopSecretName" >/dev/null; then fail "$name H2 obfuscate leaked literal"; fi
  if strings "$work/full_bin" | grep -F "$tmpdir" >/dev/null; then fail "$name H2 obfuscate leaked local path"; fi
  if readelf -S "$work/full_bin" | grep -q '\.symtab'; then fail "$name H2 obfuscate binary has .symtab"; fi
  if readelf -S "$work/full_bin" | grep -q '\.note\.gnu\.build-id'; then fail "$name H2 obfuscate binary has build-id"; fi

  pass "$name H2 string literal protection"
}

run_h2_checks rust "$QORXC"
run_h2_checks selfhost "$tmpdir/qorxselfc"

echo "== lex smoke (PRD examples) =="
if command -v cargo >/dev/null 2>&1 && cargo --version >/dev/null 2>&1; then
  cargo test --quiet -- --nocapture >/dev/null
  pass "cargo test"
else
  pass "cargo test skipped (cargo unavailable)"
fi

echo "== m11 llc+lld driver (no clang in PATH) =="
run_m11d_checks() {
  local name="$1" compiler="$2"
  local work="$tmpdir/m11d-$name"
  mkdir -p "$work"

  local llc_path ld_path
  llc_path="$(command -v llc 2>/dev/null || true)"
  ld_path="$(command -v ld.lld 2>/dev/null || command -v ld 2>/dev/null || true)"
  if [ -z "$llc_path" ] || [ -z "$ld_path" ]; then
    echo "SKIP: $name M11d no-clang driver (llc/lld not found)"
    return 0
  fi

  local tooldir noclang
  tooldir="$(dirname "$llc_path")"
  noclang="$work/bin"
  mkdir -p "$noclang"
  local f base
  for f in "$tooldir"/*; do
    base="$(basename "$f")"
    case "$base" in
      clang*|*clang*) continue ;;
    esac
    ln -sf "$f" "$noclang/$base" 2>/dev/null || true
  done
  # ensure common system tools are available if needed
  for f in /usr/bin/env /usr/bin/sh /bin/sh; do
    [ -e "$f" ] || continue
    base="$(basename "$f")"
    [ -e "$noclang/$base" ] || ln -sf "$f" "$noclang/$base" 2>/dev/null || true
  done

  if env PATH="$noclang" command -v clang >/dev/null 2>&1; then
    echo "SKIP: $name M11d no-clang driver (clang still present in restricted PATH)"
    return 0
  fi

  cat > "$work/hello.qrx" << 'Q'
fn main() -> i32 {
    println "m11d-ok"
    return 0
}
Q

  env PATH="$noclang" "$compiler" "$work/hello.qrx" -o "$work/hello" >/dev/null 2>"$work/hello.err"
  [ -x "$work/hello" ] || fail "$name M11d hosted build without clang"
  "$work/hello" > "$work/hello.out"
  assert_eq "$name M11d hosted run without clang" "m11d-ok" "$(cat "$work/hello.out")"

  cat > "$work/freestanding.qrx" << 'Q'
fn main() -> i32 {
    return 0
}
Q
  env PATH="$noclang" "$compiler" "$work/freestanding.qrx" --freestanding -o "$work/freestanding.o" >/dev/null 2>"$work/free.err"
  [ -s "$work/freestanding.o" ] || fail "$name M11d freestanding object without clang"
  pass "$name M11d no-clang driver"
}

run_m11d_checks rust "$QORXC"
run_m11d_checks selfhost "$tmpdir/qorxselfc"

echo "all tests passed"

