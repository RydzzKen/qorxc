#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

KOREC="${KOREC:-$ROOT/target/debug/korec}"

echo "== build =="
cargo build --quiet

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/korec-test.XXXXXX")"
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
hello_out="$($KOREC run examples/hello.kr 2>&1)"
assert_eq "hello.kr output" "$(printf 'Hello from Kore v1!\nNumber: 9000000000 | active: true\nKore is now v2\nCurly braces: {like this}\nDone.')" "$hello_out"

expr_out="$($KOREC run examples/expr.kr 2>&1)"
assert_eq "expr.kr output" "$(printf 'a + b = 13\na - b = 7\na * b = 30\na / b = 3\na %% b = 1\nneg: -10\n(a + b) * 2 = 26\nok = true\nsame = true\na != b = true\nnot ok = false\nbig + 1 = 9000000001')" "$expr_out"

echo "== return expression exit code =="
cat > "$tmpdir/ret.kr" << 'KR'
fn main() -> i32 {
    i32 a = 1 + 2
    i32 b = a * 10
    b = b - 5
    return a + b - 28
}
KR
set +e
"$KOREC" run "$tmpdir/ret.kr" >/dev/null 2>"$tmpdir/ret.err"
ret_code=$?
set -e
[ "$ret_code" -eq 0 ] || fail "return expr exit code (expected 0, got $ret_code)"
pass "return expr exit code"

echo "== compile error =="
cat > "$tmpdir/bad.kr" << 'KR'
fn main() -> i32 {
    i32 a = 1
    i64 b = 2
    i64 c = a + b
    return 0
}
KR
set +e
"$KOREC" run "$tmpdir/bad.kr" >"$tmpdir/bad.out" 2>"$tmpdir/bad.err"
bad_code=$?
set -e
[ "$bad_code" -ne 0 ] || fail "type mismatch should fail"
grep -q "E102" "$tmpdir/bad.err" || fail "type mismatch should report E102"
pass "type mismatch reports E102"

echo "== fizzbuzz (M2) =="
fizz_out="$($KOREC run examples/fizzbuzz.kr 2>&1)"
fizz_15="$(printf '%s\n' "$fizz_out" | sed -n '15p')"
fizz_3="$(printf '%s\n' "$fizz_out" | sed -n '3p')"
fizz_5="$(printf '%s\n' "$fizz_out" | sed -n '5p')"
[ "$fizz_15" = "FizzBuzz" ] || fail "fizzbuzz line 15"
[ "$fizz_3" = "Fizz" ] || fail "fizzbuzz line 3"
[ "$fizz_5" = "Buzz" ] || fail "fizzbuzz line 5"
pass "fizzbuzz"

echo "== null safety (M3 minimal) =="
cat > "$tmpdir/null.kr" << 'KR'
fn main() -> i32 {
    ?i32 x = null
    i32 y = x ?? 42
    println y
    return 0
}
KR
null_out="$($KOREC run "$tmpdir/null.kr" 2>&1)"
assert_eq "null coalesce" "42" "$null_out"

cat > "$tmpdir/nullbad.kr" << 'KR'
fn main() -> i32 {
    i32 x = null
    return 0
}
KR
set +e
"$KOREC" run "$tmpdir/nullbad.kr" >"$tmpdir/nullbad.out" 2>"$tmpdir/nullbad.err"
nullbad_code=$?
set -e
[ "$nullbad_code" -ne 0 ] || fail "null to non-optional should fail"
grep -q "E104" "$tmpdir/nullbad.err" || fail "null safety should report E104"
pass "null safety rejects null assignment to non-optional"

echo "== m3 smoke =="
m3_out="$($KOREC run examples/m3.kr 2>&1)"
assert_eq "m3 output" "$(printf 'value=100\np.x=10\np.y=20\nnums[0]=7\nnums[1]=8\ngot=99\nmaybe is null')" "$m3_out"

echo "== lex smoke (PRD examples) =="
cargo test --quiet -- --nocapture >/dev/null
pass "cargo test"

echo "all tests passed"
