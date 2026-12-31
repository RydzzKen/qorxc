#!/usr/bin/env bash
# Build and install the Qorx self-hosted compiler as a drop-in `qorxc`.
#
# The installed binary embeds the standard library, so it can compile and run
# projects from any directory. By default this script also writes the std
# sources to <prefix>/share/qorx/std so the executable-relative search layout
# works and the files are available for inspection.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$script_dir/.." && pwd)"

prefix="${PREFIX:-}"
bindir=""
bootstrap=""
install_std=1
fixed_point=0

usage() {
  cat <<'EOF'
Usage: scripts/install-selfhost.sh [options]

Build the self-hosted Qorx compiler (selfhost/src/compiler.qrx) and install it
as `qorxc`.

Options:
  --prefix <dir>     Install prefix (default: $PREFIX or $HOME/.local)
  --bindir <dir>     Binary directory (default: <prefix>/bin)
  --bootstrap <path> Bootstrap qorxc binary (default: $QORXC or target/)
  --no-std           Do not install std/ files to <prefix>/share/qorx/std
  --fixed-point      Rebuild the compiler with itself before installing
  -h, --help         Show this help

Environment:
  QORXC              Bootstrap compiler path
  PREFIX             Default install prefix
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --prefix)
      [ "$#" -ge 2 ] || { echo "error: missing value for --prefix" >&2; exit 1; }
      prefix="$2"
      shift 2
      ;;
    --prefix=*)
      prefix="${1#*=}"
      shift
      ;;
    --bindir)
      [ "$#" -ge 2 ] || { echo "error: missing value for --bindir" >&2; exit 1; }
      bindir="$2"
      shift 2
      ;;
    --bindir=*)
      bindir="${1#*=}"
      shift
      ;;
    --bootstrap)
      [ "$#" -ge 2 ] || { echo "error: missing value for --bootstrap" >&2; exit 1; }
      bootstrap="$2"
      shift 2
      ;;
    --bootstrap=*)
      bootstrap="${1#*=}"
      shift
      ;;
    --no-std)
      install_std=0
      shift
      ;;
    --fixed-point)
      fixed_point=1
      shift
      ;;
    *)
      echo "error: unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

if [ -z "$prefix" ]; then
  if [ -n "${HOME:-}" ]; then
    prefix="$HOME/.local"
  else
    prefix="/usr/local"
  fi
fi

if [ -z "$bindir" ]; then
  bindir="$prefix/bin"
fi

find_bootstrap() {
  if [ -n "$bootstrap" ]; then
    if [ -x "$bootstrap" ]; then
      printf '%s\n' "$bootstrap"
      return 0
    fi
    echo "error: bootstrap compiler is not executable: $bootstrap" >&2
    return 1
  fi
  if [ -n "${QORXC:-}" ]; then
    if [ -x "$QORXC" ]; then
      printf '%s\n' "$QORXC"
      return 0
    fi
    echo "error: QORXC is not executable: $QORXC" >&2
    return 1
  fi
  if [ -x "$root/target/release/qorxc" ]; then
    printf '%s\n' "$root/target/release/qorxc"
    return 0
  fi
  if [ -x "$root/target/debug/qorxc" ]; then
    printf '%s\n' "$root/target/debug/qorxc"
    return 0
  fi
  if command -v qorxc >/dev/null 2>&1; then
    command -v qorxc
    return 0
  fi
  if command -v cargo >/dev/null 2>&1; then
    (cd "$root" && cargo build --release --quiet) >&2
    printf '%s\n' "$root/target/release/qorxc"
    return 0
  fi
  echo "error: no bootstrap qorxc found; set QORXC or pass --bootstrap <path>" >&2
  return 1
}

bootstrap_bin="$(find_bootstrap)"

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/qorx-selfhost-install.XXXXXX")"
cleanup() {
  rm -rf "$tmpdir"
}
trap cleanup EXIT

stage1="$tmpdir/qorxc-stage1"
"$bootstrap_bin" "$root/selfhost/src/compiler.qrx" --release -o "$stage1"

install_bin="$stage1"
if [ "$fixed_point" -eq 1 ]; then
  stage2="$tmpdir/qorxc-stage2"
  "$stage1" "$root/selfhost/src/compiler.qrx" --release -o "$stage2"
  install_bin="$stage2"
fi

version_out="$("$install_bin" --version)"
case "$version_out" in
  qorxc\ *) ;;
  *)
    echo "error: built selfhost compiler did not report a qorxc version: $version_out" >&2
    exit 1
    ;;
esac

mkdir -p "$prefix" "$bindir"
prefix="$(cd "$prefix" && pwd)"
bindir="$(cd "$bindir" && pwd)"

tmp_install="$bindir/.qorxc.install.$$"
cp "$install_bin" "$tmp_install"
chmod 755 "$tmp_install"
mv -f "$tmp_install" "$bindir/qorxc"

echo "installed qorxc (selfhost) to $bindir/qorxc"

if [ "$install_std" -eq 1 ]; then
  std_out="$("$bindir/qorxc" std install --prefix "$prefix")"
  echo "$std_out"
fi

case ":$PATH:" in
  *":$bindir:"*) ;;
  *)
    echo "note: add $bindir to PATH to use qorxc as the default compiler"
    ;;
esac
