#!/usr/bin/env bash
# Install a prebuilt Qorx (qorxc) binary from GitHub Releases.
#
# No Rust/Cargo required. The self-hosted qorxc binary embeds the standard
# library. A C compiler/linker (clang) is still required at runtime until the
# LLVM toolchain driver (Phase 6 / M11) lands.
set -euo pipefail

REPO="${QORX_REPO:-RydzzKen/qorxc}"
VERSION="${QORX_VERSION:-latest}"
INSTALL_DIR="${QORX_INSTALL_DIR:-}"
DRY_RUN=0

usage() {
  cat <<'EOF'
Usage: scripts/install.sh [options]

Install a prebuilt qorxc binary from GitHub Releases (no Rust/Cargo needed).

Options:
  --version <tag>        Release tag to install (default: latest)
  --install-dir <dir>    Directory to install qorxc into (default: ~/.local/bin)
  --repo <owner/repo>    GitHub repository (default: RydzzKen/qorxc)
  --dry-run              Show what would be done without installing
  -h, --help             Show this help

Environment:
  QORX_VERSION           Same as --version
  QORX_INSTALL_DIR       Same as --install-dir
  QORX_REPO              Same as --repo
  NO_COLOR               Disable colored output

Examples:
  curl -fsSL https://raw.githubusercontent.com/RydzzKen/qorxc/master/scripts/install.sh | bash
  curl -fsSL https://raw.githubusercontent.com/RydzzKen/qorxc/master/scripts/install.sh | bash -s -- --version v0.3.0
  QORX_INSTALL_DIR=/usr/local/bin bash scripts/install.sh
EOF
}

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-}" != "dumb" ]; then
  BOLD="$(printf '\033[1m')"; GREEN="$(printf '\033[32m')"
  YELLOW="$(printf '\033[33m')"; RED="$(printf '\033[91m')"
  CYAN="$(printf '\033[36m')"; RESET="$(printf '\033[0m')"
else
  BOLD=""; GREEN=""; YELLOW=""; RED=""; CYAN=""; RESET=""
fi

info() { printf '%s==>%s %s\n' "$CYAN" "$RESET" "$*"; }
ok()   { printf '%sok%s  %s\n' "$GREEN" "$RESET" "$*"; }
warn() { printf '%swarn%s %s\n' "$YELLOW" "$RESET" "$*" >&2; }
err()  { printf '%sError:%s %s\n' "$RED" "$RESET" "$*" >&2; }

need_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    err "required command not found: $1"
    return 1
  fi
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --version)
      [ "$#" -ge 2 ] || { err "missing value for --version"; exit 1; }
      VERSION="$2"; shift 2 ;;
    --version=*)
      VERSION="${1#*=}"; shift ;;
    --install-dir)
      [ "$#" -ge 2 ] || { err "missing value for --install-dir"; exit 1; }
      INSTALL_DIR="$2"; shift 2 ;;
    --install-dir=*)
      INSTALL_DIR="${1#*=}"; shift ;;
    --repo)
      [ "$#" -ge 2 ] || { err "missing value for --repo"; exit 1; }
      REPO="$2"; shift 2 ;;
    --repo=*)
      REPO="${1#*=}"; shift ;;
    --dry-run)
      DRY_RUN=1; shift ;;
    *)
      err "unknown option: $1"
      usage >&2
      exit 1
      ;;
  esac
done

if [ -z "$INSTALL_DIR" ]; then
  if [ -n "${HOME:-}" ]; then
    INSTALL_DIR="$HOME/.local/bin"
  else
    err "HOME is not set; pass --install-dir <dir>"
    exit 1
  fi
fi

detect_target() {
  local os arch
  os="$(uname -s 2>/dev/null || echo unknown)"
  arch="$(uname -m 2>/dev/null || echo unknown)"
  case "$os" in
    Linux) os="linux" ;;
    *)
      err "unsupported OS: $os (supported for now: Linux)"
      printf '     Supported targets: x86_64-linux, aarch64-linux\n' >&2
      exit 1
      ;;
  esac
  case "$arch" in
    x86_64|amd64) arch="x86_64" ;;
    aarch64|arm64) arch="aarch64" ;;
    *)
      err "unsupported architecture: $arch"
      printf '     Supported targets: x86_64-linux, aarch64-linux\n' >&2
      exit 1
      ;;
  esac
  printf '%s-unknown-%s-gnu\n' "$arch" "$os"
}

download() {
  local url="$1" out="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --proto '=https' --tlsv1.2 -o "$out" "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$out" "$url"
  else
    err "need curl or wget to download releases"
    exit 1
  fi
}

resolve_latest() {
  local effective tag
  if ! command -v curl >/dev/null 2>&1; then
    err "curl is required to resolve latest release tag (or pass --version vX.Y.Z)"
    exit 1
  fi
  effective="$(curl -fsSL -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest")" || {
    err "could not resolve latest release from https://github.com/${REPO}/releases/latest"
    printf '     Pass --version vX.Y.Z to install a specific release.\n' >&2
    exit 1
  }
  tag="${effective##*/}"
  if [ -z "$tag" ] || [ "$tag" = "latest" ]; then
    err "could not determine latest release tag"
    exit 1
  fi
  printf '%s\n' "$tag"
}

sha256_check() {
  local file="$1" expected="$2"
  local actual
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$file" | awk '{print $1}')"
  elif command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "$file" | awk '{print $1}')"
  else
    err "need sha256sum or shasum to verify downloads"
    exit 1
  fi
  if [ "$actual" != "$expected" ]; then
    err "checksum mismatch for $(basename "$file")"
    printf '     expected: %s\n' "$expected" >&2
    printf '     actual:   %s\n' "$actual" >&2
    exit 1
  fi
}

TARGET="$(detect_target)"
PLATFORM_LABEL="$(uname -m)-linux"

echo
info "${BOLD}Qorx installer${RESET}"
info "Repository: ${BOLD}${REPO}${RESET}"
info "Detected platform: ${BOLD}${PLATFORM_LABEL}${RESET} (${TARGET})"

if [ "$VERSION" = "latest" ]; then
  info "Resolving latest release..."
  VERSION="$(resolve_latest)"
fi

case "$VERSION" in
  v*) ;;
  *) VERSION="v$VERSION" ;;
esac

ASSET="qorxc-${VERSION}-${TARGET}.tar.gz"
BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
ASSET_URL="${BASE_URL}/${ASSET}"
SUMS_URL="${BASE_URL}/SHA256SUMS"

info "Version: ${BOLD}${VERSION}${RESET}"
info "Install dir: ${BOLD}${INSTALL_DIR}${RESET}"
info "Asset: ${BOLD}${ASSET}${RESET}"

if [ "$DRY_RUN" -eq 1 ]; then
  echo
  ok "dry-run: would download ${ASSET_URL}"
  ok "dry-run: would verify SHA256 from ${SUMS_URL}"
  ok "dry-run: would install qorxc to ${INSTALL_DIR}/qorxc"
  exit 0
fi

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/qorx-install.XXXXXX")"
cleanup() { rm -rf "$tmpdir"; }
trap cleanup EXIT

info "Downloading ${ASSET}..."
download "$ASSET_URL" "$tmpdir/$ASSET"
ok "downloaded"

info "Downloading SHA256SUMS..."
download "$SUMS_URL" "$tmpdir/SHA256SUMS"

expected="$(awk -v name="$ASSET" '$2 == name || $2 == "*"name { print $1; exit }' "$tmpdir/SHA256SUMS")"
if [ -z "$expected" ]; then
  err "checksum entry not found for ${ASSET} in SHA256SUMS"
  exit 1
fi
info "Verifying SHA256 checksum..."
sha256_check "$tmpdir/$ASSET" "$expected"
ok "checksum verified"

info "Extracting..."
tar -xzf "$tmpdir/$ASSET" -C "$tmpdir"

bin_src=""
if [ -f "$tmpdir/qorxc-${VERSION}-${TARGET}/qorxc" ]; then
  bin_src="$tmpdir/qorxc-${VERSION}-${TARGET}/qorxc"
elif [ -f "$tmpdir/qorxc" ]; then
  bin_src="$tmpdir/qorxc"
else
  bin_src="$(find "$tmpdir" -type f -name qorxc | head -n 1 || true)"
fi

if [ -z "$bin_src" ] || [ ! -f "$bin_src" ]; then
  err "qorxc binary not found in archive"
  exit 1
fi

mkdir -p "$INSTALL_DIR"
tmp_install="$INSTALL_DIR/.qorxc.install.$$"
cp "$bin_src" "$tmp_install"
chmod 755 "$tmp_install"
mv -f "$tmp_install" "$INSTALL_DIR/qorxc"
ok "qorxc ${VERSION} installed to ${INSTALL_DIR}/qorxc"

# Show version if the installed binary runs on this host.
if "$INSTALL_DIR/qorxc" --version >/dev/null 2>&1; then
  installed_ver="$("$INSTALL_DIR/qorxc" --version 2>/dev/null || true)"
  if [ -n "$installed_ver" ]; then
    ok "$installed_ver"
  fi
fi

echo
info "Checking runtime dependencies"
if command -v clang >/dev/null 2>&1; then
  clang_ver="$(clang --version 2>/dev/null | head -n 1 || true)"
  if [ -n "$clang_ver" ]; then
    ok "clang found (${clang_ver})"
  else
    ok "clang found"
  fi
else
  warn "clang not found. qorxc currently requires clang to compile/link programs."
  printf '     Install it with one of:\n' >&2
  printf '       Ubuntu/Debian: %ssudo apt install clang%s\n' "$CYAN" "$RESET" >&2
  printf '       Fedora:        %ssudo dnf install clang%s\n' "$CYAN" "$RESET" >&2
  printf '       Arch:          %ssudo pacman -S clang%s\n' "$CYAN" "$RESET" >&2
  printf '       Termux:        %spkg install clang%s\n' "$CYAN" "$RESET" >&2
fi

case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *)
    echo
    warn "${INSTALL_DIR} is not in PATH."
    printf '     Add this to your shell profile:\n' >&2
    printf '       %sexport PATH="%s:$PATH"%s\n' "$CYAN" "$INSTALL_DIR" "$RESET" >&2
    ;;
esac

echo
if command -v clang >/dev/null 2>&1; then
  printf '%sQorx is ready!%s\n' "$BOLD" "$RESET"
  printf '  Run: %sqorxc --version%s\n' "$CYAN" "$RESET"
else
  printf '%sQorx is installed.%s Install clang, then you'\''re ready.\n' "$BOLD" "$RESET"
  printf '  Run: %sqorxc --version%s\n' "$CYAN" "$RESET"
fi
