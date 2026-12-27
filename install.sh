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

# Terminal width, from 40 columns up.
width() {
  w=$(tput cols 2>/dev/null || true)
  [ -n "$w" ] || w=$(stty size 2>/dev/null | awk '{print $2}')
  [ -n "$w" ] || w=80
  [ "$w" -ge 40 ] || w=40
  printf '%s' "$w"
}

# One line that updates in place: label [====----] 42% detail.
draw() {
  w=$(width)
  pct=$2; [ "$pct" -le 100 ] || pct=100; [ "$pct" -ge 0 ] || pct=0
  head="$1  "; detail=" $3"
  cells=$((w - ${#head} - ${#detail} - 6))
  [ "$cells" -ge 10 ] || cells=10
  filled=$((cells * pct / 100))
  bar=""; i=0
  while [ $i -lt $cells ]; do
    if [ $i -lt $filled ]; then bar="$bar="; else bar="$bar-"; fi
    i=$((i + 1))
  done
  line="$head[$bar] $pct%$detail"
  printf '\r%-*s' $((w - 1)) "$line" >&2
}

# Builds with a bar: cargo's JSON events count the finished crates, the resolved
# package set is the (upper-bound) total. Ends at 100% only when cargo exits 0.
progress_build() {
  manifest=$1
  total=$(cargo metadata --format-version 1 --manifest-path "$manifest" 2>/dev/null | grep -o '"id":"' | wc -l | tr -d ' ')
  if [ ! -t 2 ]; then
    # The caller already said what is happening; keep the log free of cargo's crate lines.
    cargo build --quiet --release --manifest-path "$manifest" -p veilbridge
    return $?
  fi
  cargo build --release --manifest-path "$manifest" -p veilbridge \
    --message-format=json-render-diagnostics > "$TMP/build.json" 2> "$TMP/build.err" &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    n=$(grep -c '"reason":"compiler-artifact"' "$TMP/build.json" 2>/dev/null || true)
    n=${n:-0}
    if [ "${total:-0}" -gt 0 ]; then pct=$((n * 99 / total)); else pct=0; fi
    draw "building" "$pct" "$n/$total crates"
    sleep 1
  done
  wait "$pid"; rc=$?
  if [ $rc = 0 ]; then
    draw "building" 100 "done"; printf '\n' >&2
  else
    printf '\r%-*s\n' "$(width)" "" >&2
    tail -5 "$TMP/build.err" >&2
  fi
  return $rc
}

# Downloads with an exact bar (the server's Content-Length is the total).
progress_download() {
  url=$1; out=$2
  if [ ! -t 2 ]; then
    say "downloading $(basename "$out")"
    curl -fsSL --retry 3 -o "$out" "$url" 2>/dev/null
    return $?
  fi
  size=$(curl -fsIL "$url" 2>/dev/null | awk 'tolower($1) == "content-length:" { v = $2 } END { print v + 0 }')
  curl -fsSL --retry 3 -o "$out" "$url" 2>/dev/null &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    got=$(wc -c < "$out" 2>/dev/null | tr -d ' '); got=${got:-0}
    if [ "${size:-0}" -gt 0 ]; then pct=$((got * 100 / size)); else pct=0; fi
    draw "downloading" "$pct" "$((got / 1024))/$((size / 1024)) KB"
    sleep 1
  done
  wait "$pid"; rc=$?
  if [ $rc = 0 ]; then draw "downloading" 100 "done"; printf '\n' >&2; else printf '\r%-*s\n' "$(width)" "" >&2; fi
  return $rc
}

# What a finished install says: where it went, and the three commands that follow.
# A path under the home folder is shown as ~/..., so no machine-specific path is printed.
finish() {
  case "$PREFIX" in
    "$HOME"/*) shown="~${PREFIX#"$HOME"}"; rel="${PREFIX#"$HOME"}" ;;
    *) shown="$PREFIX"; rel="" ;;
  esac
  say "installed $shown/veilbridge"
  case ":$PATH:" in
    *":$PREFIX:"*) ;;
    *) if [ -n "$rel" ]; then say "add it to PATH: export PATH=\"\$HOME$rel:\$PATH\""; else say "add it to PATH: export PATH=\"$PREFIX:\$PATH\""; fi ;;
  esac
  "$PREFIX/veilbridge" --version
  say ""
  say "next:"
  say "  veilbridge doctor                      check this machine"
  say "  veilbridge hooks install claude-code   or another agent"
  say "  veilbridge serve dashboard             the web console"
}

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
  say "macOS: building from source, this takes a few minutes"
  case "$VERSION" in
    latest) git clone --depth 1 "https://github.com/$REPO" "$TMP/src" 2>/dev/null || die "cannot download the source from https://github.com/$REPO" ;;
    *) git clone --depth 1 --branch "$VERSION" "https://github.com/$REPO" "$TMP/src" 2>/dev/null || die "cannot download $VERSION from https://github.com/$REPO" ;;
  esac
  : "${CARGO_TARGET_DIR:=$TMP/target}"
  export CARGO_TARGET_DIR
  progress_build "$TMP/src/Cargo.toml" || die "the build failed"
  mkdir -p "$PREFIX"
  install -m 0755 "$CARGO_TARGET_DIR/release/veilbridge" "$PREFIX/veilbridge"
  finish
  exit 0
fi

progress_download "$URL" "$TMP/$ASSET" || die "no release at $URL - that version does not exist, or no release has been published yet. GitHub's 'latest' skips pre-releases; pin one with VEILBRIDGE_VERSION=<tag> (see https://github.com/$REPO/releases)"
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
finish
