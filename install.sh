#!/bin/sh
# Install Veilbridge: download the release binary for this machine (Linux or macOS),
# verify it, put it on PATH.
#
#   curl -fsSL https://veilbridge.seri.my.id/install.sh | sh
#
# Needs a published GitHub release (with the binary tarballs and SHASUMS256.txt);
# with none published yet it refuses with a clear message.
# Environment: VEILBRIDGE_VERSION (default latest), VEILBRIDGE_PREFIX (default ~/.veilbridge/bin),
# VEILBRIDGE_BASE_URL (the releases URL, for mirrors and tests).
# GitHub's "latest" skips pre-releases, so install one by pinning its tag:
#   VEILBRIDGE_VERSION=v0.8.6 sh install.sh
set -eu

REPO="garsetayusuf/veilbridge"
VERSION="${VEILBRIDGE_VERSION:-latest}"
PREFIX="${VEILBRIDGE_PREFIX:-$HOME/.veilbridge/bin}"
BASE="${VEILBRIDGE_BASE_URL:-https://github.com/$REPO/releases}"

TMP=""
CHILD_PID=""
NEW_BIN=""

say() { printf '%s\n' "$*"; }
progress() { printf '%s\n' "$*" >&2; }
# shellcheck disable=SC2088
short() { case "$1" in "$HOME"/*) printf '~/%s' "${1#"$HOME"/}" ;; *) printf '%s' "$1" ;; esac; }
die() { progress "veilbridge: $(printf '%s' "$*" | sed 's/\.$//')."; progress "fix: veilbridge doctor"; exit 1; }

cleanup() {
  if [ -n "$NEW_BIN" ]; then
    rm -f "$NEW_BIN" 2>/dev/null || :
  fi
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
      # The file appears only when curl starts writing; do not redirect from a missing one.
      if [ -f "$out" ]; then
        got=$(wc -c 2>/dev/null < "$out" | tr -d ' ')
      else
        got=""
      fi
      got=${got:-0}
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
  if [ -n "$label" ]; then progress "downloading $(basename "$out")"; fi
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
  if [ -n "$CHANGED" ]; then
    shown=""
    for f in $CHANGED; do shown="$shown $(short "$f")"; done
    say "added $(short "$ref") to PATH in:$shown"
  fi
  if [ -z "$CHANGED" ] && [ -n "$FAILED" ]; then progress "add it to PATH yourself: export PATH=\"$(short "$ref"):\$PATH\""; fi
  if [ -n "$CHANGED" ]; then
    case "$(basename "${SHELL:-sh}")" in
      fish) say "reload it now: source ~/.config/fish/config.fish" ;;
      bash) say "reload it now: source $(short "$bash_file")" ;;
      *) say "reload it now: exec \$SHELL   (or open a new terminal)" ;;
    esac
  fi
}

# Makes the just-installed binary usable in the shell that ran the installer. A
# script cannot change its parent's PATH, so link it into a folder that is already
# on PATH (one under your home, never overwriting anything) until the shell reloads.
link_into_path() {
  if [ "$(command -v veilbridge 2>/dev/null || true)" = "$PREFIX/veilbridge" ]; then
    return 0
  fi
  case ":$PATH:" in *":$PREFIX:"*) return 0 ;; esac
  old_ifs=$IFS; IFS=:
  linked=""
  for dir in $PATH; do
    IFS=$old_ifs
    case "$dir" in
      "$HOME"/*) ;;
      *) continue ;;
    esac
    if [ ! -d "$dir" ] || [ ! -w "$dir" ]; then continue; fi
    [ -e "$dir/veilbridge" ] && continue
    if ln -s "$PREFIX/veilbridge" "$dir/veilbridge" 2>/dev/null; then
      linked=$dir
      break
    fi
  done
  IFS=$old_ifs
  if [ -n "$linked" ]; then
    say "linked $(short "$linked/veilbridge") so this terminal can run it now"
  fi
}

# What a finished install says: where it went, and the three commands that follow.
finish() {
  say "installed $(short "$PREFIX/veilbridge")"
  earlier=$(command -v veilbridge 2>/dev/null || true)
  case ":$PATH:" in
    *":$PREFIX:"*) if [ "$earlier" != "$PREFIX/veilbridge" ]; then add_to_path; fi ;;
    *) add_to_path ;;
  esac
  # An older veilbridge earlier on PATH would win after the shell reloads. Show its
  # path and version, and ask through /dev/tty before removing it. Never delete silently.
  if [ -n "$earlier" ] && [ "$earlier" != "$PREFIX/veilbridge" ] && [ -f "$earlier" ]; then
    old_ver=$("$earlier" --version 2>/dev/null | head -1)
    case "$old_ver" in
      "veilbridge "*)
        say "warn: an older veilbridge is earlier on PATH: $(short "$earlier") ($old_ver)"
        if (exec 3<>/dev/tty) 2>/dev/null && printf 'Remove it? [y/N] ' > /dev/tty 2>/dev/null; then
          answer=""
          if IFS= read -r answer < /dev/tty; then :; else answer=""; fi
          case "$answer" in
            y|Y|yes|YES)
              if rm -f "$earlier"; then say "removed $(short "$earlier")"; else progress "could not remove $(short "$earlier"); remove it yourself"; fi ;;
            *) say "kept $(short "$earlier"); put $(short "$PREFIX") first on PATH after reloading" ;;
          esac
        else
          progress "remove it to avoid running the old version: rm $(short "$earlier")"
        fi
        ;;
    esac
  fi
  link_into_path
  "$PREFIX/veilbridge" --version
  say ""
  say "next:"
  say "  veilbridge doctor                      check this machine"
  say "  veilbridge hooks install claude-code   or another agent"
  say "  veilbridge serve dashboard             the web console"
  if (exec 3<>/dev/tty) 2>/dev/null && printf 'Set up now? [Y/n] ' > /dev/tty 2>/dev/null; then
    answer=""
    if IFS= read -r answer < /dev/tty; then :; else answer=""; fi
    case "$answer" in
      n|N|no|NO) say "setup skipped; run: veilbridge setup" ;;
      *) "$PREFIX/veilbridge" setup --yes ;;
    esac
  fi
}

# Create the install folder. The default folder sits inside the daemon home
# (~/.veilbridge), which must stay private: creating it with mkdir -p alone would
# leave it 0755 and `veilbridge doctor` would fail on it.
make_prefix() {
  case "$PREFIX" in
    "$HOME/.veilbridge"|"$HOME/.veilbridge/"*)
      if [ ! -d "$HOME/.veilbridge" ]; then
        (umask 077 && mkdir -p "$HOME/.veilbridge")
      fi
      if ! chmod 700 "$HOME/.veilbridge" 2>/dev/null; then
        progress "warn: could not make ~/.veilbridge private (chmod 700)"
      fi ;;
  esac
  mkdir -p "$PREFIX"
}

# The published binary for this machine: Linux and macOS, on x86_64 or aarch64.
detect_target() {
  case "$(uname -s)" in
    Linux) case "$(uname -m)" in
      x86_64|amd64) TARGET="x86_64-unknown-linux-gnu" ;;
      aarch64|arm64) TARGET="aarch64-unknown-linux-gnu" ;;
      *) die "no binary for this machine ($(uname -s) $(uname -m)); builds are for x86_64 and aarch64 Linux and macOS" ;;
    esac ;;
    Darwin) case "$(uname -m)" in
      x86_64|amd64) TARGET="x86_64-apple-darwin" ;;
      aarch64|arm64) TARGET="aarch64-apple-darwin" ;;
      *) die "no binary for this machine ($(uname -s) $(uname -m)); builds are for x86_64 and aarch64 Linux and macOS" ;;
    esac ;;
    *) die "this release is for Linux and macOS ($(uname -s) is not supported yet). See https://github.com/$REPO" ;;
  esac
}

# The release asset for a target: a readable name. Older releases used the Rust
# target triple, and the checksum list decides which one a release has.
asset_name() {
  case "$1" in
    x86_64-unknown-linux-gnu) printf 'veilbridge-linux-x86_64.tar.gz' ;;
    aarch64-unknown-linux-gnu) printf 'veilbridge-linux-aarch64.tar.gz' ;;
    x86_64-apple-darwin) printf 'veilbridge-macos-x86_64.tar.gz' ;;
    aarch64-apple-darwin) printf 'veilbridge-macos-aarch64.tar.gz' ;;
    *) printf 'veilbridge-%s.tar.gz' "$1" ;;
  esac
}

install_from_release() {
  # GitHub's layout: a tag lives at /releases/download/<tag>/<asset>, latest at /releases/latest/download/<asset>.
  case "$VERSION" in
    latest) RELEASE="$BASE/latest/download" ;;
    *) RELEASE="$BASE/download/$VERSION" ;;
  esac
  SUMS="$RELEASE/SHASUMS256.txt"
  fetch_or_die "$SUMS" "$TMP/SHASUMS256.txt" "" "no release at $SUMS - that version does not exist, or no release has been published yet. GitHub's 'latest' skips pre-releases; pin one with VEILBRIDGE_VERSION=<tag> (see https://github.com/$REPO/releases)"
  ASSET="$(asset_name "$TARGET")"
  if ! grep -q " $ASSET\$" "$TMP/SHASUMS256.txt" && grep -q " veilbridge-$TARGET.tar.gz\$" "$TMP/SHASUMS256.txt"; then
    ASSET="veilbridge-$TARGET.tar.gz"
  fi
  EXPECTED="$(grep " $ASSET\$" "$TMP/SHASUMS256.txt" | awk '{print $1}')"
  [ -n "$EXPECTED" ] || die "the checksum list does not name $ASSET"
  URL="$RELEASE/$ASSET"
  fetch_or_die "$URL" "$TMP/$ASSET" "downloading"
  if command -v sha256sum >/dev/null 2>&1; then
    ACTUAL="$(sha256sum "$TMP/$ASSET" | awk '{print $1}')"
  else
    ACTUAL="$(shasum -a 256 "$TMP/$ASSET" | awk '{print $1}')"
  fi
  [ "$EXPECTED" = "$ACTUAL" ] || die "checksum mismatch: refusing to install (expected $EXPECTED, got $ACTUAL)"
  tar -xzf "$TMP/$ASSET" -C "$TMP"
  [ -x "$TMP/veilbridge" ] || die "the archive does not contain a veilbridge binary"
  # A binary that cannot run must not replace a working install.
  if ! "$TMP/veilbridge" --version > "$TMP/version.out" 2> "$TMP/version.err"; then
    err=$(awk 'NF && !seen[$0]++' "$TMP/version.err" 2>/dev/null | tr '\n' ' ' | sed 's/[[:space:]]*$//')
    if [ -z "$err" ]; then err="(no error output)"; fi
    die "the downloaded binary did not run, so nothing was changed: $err"
  fi
  make_prefix
  # Install beside the old binary, then rename it into place.
  NEW_BIN="$PREFIX/.veilbridge.new.$$"
  cp "$TMP/veilbridge" "$NEW_BIN" || die "cannot write $NEW_BIN"
  chmod 0755 "$NEW_BIN" || die "cannot make $NEW_BIN executable"
  mv -f "$NEW_BIN" "$PREFIX/veilbridge" || die "cannot replace $PREFIX/veilbridge"
  NEW_BIN=""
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

  install_from_release
}

main "$@"
