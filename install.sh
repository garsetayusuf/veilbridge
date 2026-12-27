#!/bin/sh
# Install Veilbridge: download the release binary for this machine (Linux), or build it from
# source (macOS, where no binary is published), verify it, put it on PATH.
#
#   curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh
#
# Needs a published GitHub release (with the binary tarballs and SHASUMS256.txt);
# with none published yet it refuses with a clear message.
# Environment: VEILBRIDGE_VERSION (default latest), VEILBRIDGE_PREFIX (default ~/.local/bin),
# VEILBRIDGE_BASE_URL (the releases URL, for mirrors and tests).
# GitHub's "latest" skips pre-releases, so install one by pinning its tag:
#   VEILBRIDGE_VERSION=v0.8.3 sh install.sh
set -eu

REPO="garsetayusuf/veilbridge"
VERSION="${VEILBRIDGE_VERSION:-latest}"
PREFIX="${VEILBRIDGE_PREFIX:-$HOME/.local/bin}"
BASE="${VEILBRIDGE_BASE_URL:-https://github.com/$REPO/releases}"

say() { printf '%s\n' "$*" >&2; }
die() { say "veilbridge install: $*"; exit 1; }

# Linux downloads the published binary (x86_64 or aarch64). macOS has no published
# binary, so it builds from source. Anything else is refused by name.
case "$(uname -s)" in
  Linux) case "$(uname -m)" in
    x86_64|amd64) TARGET="x86_64-unknown-linux-gnu" ;;
    aarch64|arm64) TARGET="aarch64-unknown-linux-gnu" ;;
    *) die "no binary for this machine ($(uname -m)); builds are for x86_64 and aarch64 Linux" ;;
  esac ;;
  Darwin) TARGET="" ;;
  *) die "this release is for Linux, or built from source on macOS ($(uname -s) is not supported yet). See https://github.com/$REPO" ;;
esac

command -v curl >/dev/null 2>&1 || die "curl is needed"
command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 || die "sha256sum or shasum is needed"

ASSET="veilbridge-$TARGET.tar.gz"
# GitHub's layout: a tag lives at /releases/download/<tag>/<asset>, latest at /releases/latest/download/<asset>.
case "$VERSION" in
  latest) RELEASE="$BASE/latest/download" ;;
  *) RELEASE="$BASE/download/$VERSION" ;;
esac
URL="$RELEASE/$ASSET"
SUMS="$RELEASE/SHASUMS256.txt"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT INT TERM

# macOS: the releases are Linux binaries, so build the same source here.
if [ -z "$TARGET" ]; then
  command -v cargo >/dev/null 2>&1 || die "on macOS, install Rust first (https://rustup.rs) and run this again"
  command -v git >/dev/null 2>&1 || die "on macOS, git is needed (xcode-select --install)"
  say "macOS: building from source (the published releases are Linux binaries only)"
  case "$VERSION" in
    latest) git clone --depth 1 "https://github.com/$REPO" "$TMP/src" 2>/dev/null || die "cannot download the source from https://github.com/$REPO" ;;
    *) git clone --depth 1 --branch "$VERSION" "https://github.com/$REPO" "$TMP/src" 2>/dev/null || die "cannot download $VERSION from https://github.com/$REPO" ;;
  esac
  : "${CARGO_TARGET_DIR:=$TMP/target}"
  export CARGO_TARGET_DIR
  cargo build --release --manifest-path "$TMP/src/Cargo.toml" -p veilbridge || die "the build failed"
  mkdir -p "$PREFIX"
  install -m 0755 "$CARGO_TARGET_DIR/release/veilbridge" "$PREFIX/veilbridge"
  say "installed $PREFIX/veilbridge"
  case ":$PATH:" in
    *":$PREFIX:"*) ;;
    *) say "add it to PATH: export PATH=\"$PREFIX:\$PATH\"" ;;
  esac
  "$PREFIX/veilbridge" --version
  exit 0
fi

say "downloading $ASSET ($VERSION)"
curl -fsSL --retry 3 -o "$TMP/$ASSET" "$URL" 2>/dev/null || die "no release at $URL - that version does not exist, or no release has been published yet. GitHub's 'latest' skips pre-releases; pin one with VEILBRIDGE_VERSION=<tag> (see https://github.com/$REPO/releases)"
curl -fsSL --retry 3 -o "$TMP/SHASUMS256.txt" "$SUMS" || die "the release has no SHASUMS256.txt"

EXPECTED="$(grep " $ASSET\$" "$TMP/SHASUMS256.txt" | awk '{print $1}')"
[ -n "$EXPECTED" ] || die "the checksum list does not name $ASSET"
if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL="$(sha256sum "$TMP/$ASSET" | awk '{print $1}')"
else
  ACTUAL="$(shasum -a 256 "$TMP/$ASSET" | awk '{print $1}')"
fi
[ "$EXPECTED" = "$ACTUAL" ] || die "checksum mismatch: refusing to install (expected $EXPECTED, got $ACTUAL)"

tar -xzf "$TMP/$ASSET" -C "$TMP"
[ -x "$TMP/veilbridge" ] || die "the archive does not contain a veilbridge binary"
mkdir -p "$PREFIX"
install -m 0755 "$TMP/veilbridge" "$PREFIX/veilbridge"

say "installed $PREFIX/veilbridge"
case ":$PATH:" in
  *":$PREFIX:"*) ;;
  *) say "add it to PATH: export PATH=\"$PREFIX:\$PATH\"" ;;
esac
"$PREFIX/veilbridge" --version
