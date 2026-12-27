#!/bin/sh
# Install Veilbridge: download the release binary for this machine (Linux), or build it from
# source (macOS, where no binary is published), verify it, put it on PATH.
#
#   curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh
#
# Needs a published GitHub release (with the binary tarballs and SHASUMS256.txt);
# with none published yet it refuses with a clear message.
# Environment: VEILBRIDGE_VERSION (default latest), VEILBRIDGE_PREFIX (default ~/.veilbridge/bin),
# VEILBRIDGE_BASE_URL (the releases URL, for mirrors and tests).
# GitHub's "latest" skips pre-releases, so install one by pinning its tag:
#   VEILBRIDGE_VERSION=v0.8.4 sh install.sh
set -eu

REPO="garsetayusuf/veilbridge"
VERSION="${VEILBRIDGE_VERSION:-latest}"
PREFIX="${VEILBRIDGE_PREFIX:-$HOME/.veilbridge/bin}"
BASE="${VEILBRIDGE_BASE_URL:-https://github.com/$REPO/releases}"

TMP=""
CHILD_PID=""

say() { printf '%s\n' "$*" >&2; }
die() { say "veilbridge install: $*"; exit 1; }

cleanup() {
  if [ -n "$TMP" ] && [ -e "$TMP" ]; then
    rm -rf "$TMP" 2>/dev/null || :
  fi
}

# Stops the running download or build, removes the temp folder, and exits with the
# signal's status (130 for INT, 143 for TERM).
on_signal() {
  set +e
  trap - EXIT INT TERM
  if [ -n "$CHILD_PID" ]; then
    kill "$CHILD_PID" 2>/dev/null
    wait "$CHILD_PID" 2>/dev/null
  fi
  cleanup
  exit "$1"
}

# A download worked only when curl succeeded and the server answered 2xx.
http_ok() {
  case "${1:-}" in
    2[0-9][0-9]) return 0 ;;
    *) return 1 ;;
  esac
}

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
  line="${head}[$bar] $pct%$detail"
  printf '\r%-*s' $((w - 1)) "$line" >&2
}

# Builds with a bar: cargo's JSON events count the finished crates, the resolved
# package set is the (upper-bound) total. Ends at 100% only when cargo exits 0.
progress_build() {
  manifest=$1
  total=$(cargo metadata --format-version 1 --manifest-path "$manifest" 2>/dev/null | grep -o '"id":"' | wc -l | tr -d ' ')
  if [ ! -t 2 ]; then
    # The caller already said what is happening; keep the log free of cargo's crate lines.
    cargo build --quiet --locked --release --manifest-path "$manifest" -p veilbridge &
    CHILD_PID=$!
    if wait "$CHILD_PID"; then rc=0; else rc=$?; fi
    CHILD_PID=""
    return $rc
  fi
  cargo build --locked --release --manifest-path "$manifest" -p veilbridge \
    --message-format=json-render-diagnostics > "$TMP/build.json" 2> "$TMP/build.err" &
  pid=$!
  CHILD_PID=$pid
  while kill -0 "$pid" 2>/dev/null; do
    n=$(grep -c '"reason":"compiler-artifact"' "$TMP/build.json" 2>/dev/null || true)
    n=${n:-0}
    if [ "${total:-0}" -gt 0 ]; then pct=$((n * 99 / total)); else pct=0; fi
    draw "building" "$pct" "$n/$total crates"
    sleep 1
  done
  if wait "$pid"; then rc=0; else rc=$?; fi
  CHILD_PID=""
  if [ $rc = 0 ]; then
    draw "building" 100 "done"; printf '\n' >&2
  else
    printf '\r%-*s\n' "$(width)" "" >&2
    tail -5 "$TMP/build.err" >&2
  fi
  return $rc
}

# Fetches url into out. The HTTP status is written to $TMP/curl.code and curl's own
# message to $TMP/curl.err. With a label on a terminal, draws a progress bar (the
# server's Content-Length is the total).
fetch() {
  url=$1; out=$2; label=${3:-}
  : > "$TMP/curl.code"
  : > "$TMP/curl.err"
  if [ -n "$label" ] && [ -t 2 ]; then
    size=$(curl -fsIL "$url" 2>/dev/null | awk 'tolower($1) == "content-length:" { v = $2 } END { print v + 0 }')
    curl -fsSL --retry 3 -o "$out" -w '%{http_code}' "$url" > "$TMP/curl.code" 2> "$TMP/curl.err" &
    pid=$!
    CHILD_PID=$pid
    while kill -0 "$pid" 2>/dev/null; do
      got=$(wc -c < "$out" 2>/dev/null | tr -d ' '); got=${got:-0}
      if [ "${size:-0}" -gt 0 ]; then pct=$((got * 100 / size)); else pct=0; fi
      draw "$label" "$pct" "$((got / 1024))/$((size / 1024)) KB"
      sleep 1
    done
    if wait "$pid"; then rc=0; else rc=$?; fi
    CHILD_PID=""
    if [ "$rc" = 0 ] && http_ok "$(cat "$TMP/curl.code" 2>/dev/null || true)"; then
      draw "$label" 100 "done"; printf '\n' >&2
    else
      printf '\r%-*s\n' "$(width)" "" >&2
    fi
    return $rc
  fi
  if [ -n "$label" ]; then say "downloading $(basename "$out")"; fi
  curl -fsSL --retry 3 -o "$out" -w '%{http_code}' "$url" > "$TMP/curl.code" 2> "$TMP/curl.err" &
  CHILD_PID=$!
  if wait "$CHILD_PID"; then rc=0; else rc=$?; fi
  CHILD_PID=""
  return $rc
}

# Fetches url into out, or stops with the reason: a missing release (404) gets the
# message for that case, and any other failure shows curl's own message.
fetch_or_die() { # url out [label] [message when 404]
  url=$1; out=$2; label=${3:-}; missing=${4:-}
  rc=0
  fetch "$url" "$out" "$label" || rc=$?
  code=$(cat "$TMP/curl.code" 2>/dev/null || true)
  if [ "$rc" = 0 ] && http_ok "$code"; then return 0; fi
  err=$(awk 'NF && !seen[$0]++' "$TMP/curl.err" 2>/dev/null | tr '\n' ' ' | sed 's/[[:space:]]*$//')
  not_found=0
  if [ "$code" = 404 ]; then not_found=1; fi
  case "$err" in *"error: 404"*) not_found=1 ;; esac
  if [ "$not_found" = 1 ] && [ -n "$missing" ]; then die "$missing"; fi
  if [ -z "$err" ]; then err="curl failed with status $rc (HTTP ${code:-no response})"; fi
  die "downloading $url failed: $err"
}

# The PATH line is the absolute path: readable on its own, no variable to look up.
path_ref() {
  printf '%s' "$PREFIX"
}

# Append one line to a shell file unless it is already there.
# Returns 0 when the line is in the file (ADDED=1 if just added), 1 when the file
# cannot be written.
add_line() {
  f=$1; l=$2
  if [ -f "$f" ]; then
    grep -qF "$l" "$f" 2>/dev/null && { ADDED=0; return 0; }
  else
    mkdir -p "$(dirname "$f")" 2>/dev/null && : > "$f" 2>/dev/null || return 1
  fi
  printf '\n# added by the veilbridge installer\n%s\n' "$l" >> "$f" 2>/dev/null || return 1
  ADDED=1
}

# The bash startup file to edit. A macOS login shell reads the first existing of
# .bash_profile, .bash_login and .profile, so reuse that one: creating a new
# .bash_profile would hide an existing ~/.profile.
bash_rc_file() {
  if [ "$1" = Darwin ]; then
    for f in "$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.profile"; do
      if [ -e "$f" ]; then
        printf '%s' "$f"
        return 0
      fi
    done
    printf '%s' "$HOME/.bash_profile"
  else
    printf '%s' "$HOME/.bashrc"
  fi
}

# Puts the folder on PATH in the shell files this machine has (zsh, bash, fish),
# once each. A file that cannot be written leaves one line to add by hand, and the
# reload command for the current shell is named (a script cannot reload your shell).
add_to_path() {
  CHANGED=""; FAILED=""; ref=$(path_ref)
  bash_file=$(bash_rc_file "$(uname -s)")
  write() { # file, line
    if add_line "$1" "$2"; then
      if [ "$ADDED" = 1 ]; then CHANGED="$CHANGED $1"; fi
    else
      FAILED="$1"
    fi
  }
  if command -v zsh >/dev/null 2>&1; then write "$HOME/.zshrc" "export PATH=\"$ref:\$PATH\""; fi
  if command -v bash >/dev/null 2>&1; then write "$bash_file" "export PATH=\"$ref:\$PATH\""; fi
  if command -v fish >/dev/null 2>&1; then write "$HOME/.config/fish/config.fish" "fish_add_path \"$ref\""; fi
  if [ -n "$CHANGED" ]; then say "added $ref to PATH in:$CHANGED"; fi
  if [ -z "$CHANGED" ] && [ -n "$FAILED" ]; then say "add it to PATH yourself: export PATH=\"$ref:\$PATH\""; fi
  if [ -n "$CHANGED" ]; then
    case "$(basename "${SHELL:-sh}")" in
      fish) say "reload it now: source $HOME/.config/fish/config.fish" ;;
      bash) say "reload it now: source $bash_file" ;;
      *) say "reload it now: exec \$SHELL   (or open a new terminal)" ;;
    esac
  fi
}

# What a finished install says: where it went, and the three commands that follow.
finish() {
  say "installed $PREFIX/veilbridge"
  case ":$PATH:" in
    *":$PREFIX:"*) ;;
    *) add_to_path ;;
  esac
  old="$HOME/.local/bin/veilbridge"
  if [ -x "$old" ] && [ "$old" != "$PREFIX/veilbridge" ]; then
    say "note: an older copy is at $old; remove it when you no longer need it: rm $old"
  fi
  "$PREFIX/veilbridge" --version
  say ""
  say "next:"
  say "  veilbridge doctor                      check this machine"
  say "  veilbridge hooks install claude-code   or another agent"
  say "  veilbridge serve dashboard             the web console"
}

# Linux downloads the published binary (x86_64 or aarch64). macOS has no published
# binary, so it builds from source. Anything else is refused by name.
detect_target() {
  case "$(uname -s)" in
    Linux) case "$(uname -m)" in
      x86_64|amd64) TARGET="x86_64-unknown-linux-gnu" ;;
      aarch64|arm64) TARGET="aarch64-unknown-linux-gnu" ;;
      *) die "no binary for this machine ($(uname -m)); builds are for x86_64 and aarch64 Linux" ;;
    esac ;;
    Darwin) TARGET="" ;;
    *) die "this release is for Linux, or built from source on macOS ($(uname -s) is not supported yet). See https://github.com/$REPO" ;;
  esac
}

install_from_source() {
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
}

install_from_release() {
  ASSET="veilbridge-$TARGET.tar.gz"
  # GitHub's layout: a tag lives at /releases/download/<tag>/<asset>, latest at /releases/latest/download/<asset>.
  case "$VERSION" in
    latest) RELEASE="$BASE/latest/download" ;;
    *) RELEASE="$BASE/download/$VERSION" ;;
  esac
  URL="$RELEASE/$ASSET"
  SUMS="$RELEASE/SHASUMS256.txt"
  fetch_or_die "$URL" "$TMP/$ASSET" "downloading" "no release at $URL - that version does not exist, or no release has been published yet. GitHub's 'latest' skips pre-releases; pin one with VEILBRIDGE_VERSION=<tag> (see https://github.com/$REPO/releases)"
  fetch_or_die "$SUMS" "$TMP/SHASUMS256.txt" "" "the release has no SHASUMS256.txt"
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
}

main() {
  detect_target
  command -v curl >/dev/null 2>&1 || die "curl is needed"
  command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 || die "sha256sum or shasum is needed"

  TMP="$(mktemp -d)"
  trap cleanup EXIT
  trap 'on_signal 130' INT
  trap 'on_signal 143' TERM

  if [ -z "$TARGET" ]; then
    install_from_source
  else
    install_from_release
  fi
}

main "$@"
