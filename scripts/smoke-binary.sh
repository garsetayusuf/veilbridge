#!/bin/sh
# Smoke-tests a built release archive: installs it with install.sh from a local mock
# release, runs --version, starts the daemon, registers a fake secret and checks that
# scan finds it. Everything runs in a temporary HOME that is removed afterwards.
# Usage: sh scripts/smoke-binary.sh <archive.tar.gz> <target> [install.sh]
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
ARCHIVE=${1:?"usage: smoke-binary.sh <archive.tar.gz> <target> [install.sh]"}
TARGET=${2:?"usage: smoke-binary.sh <archive.tar.gz> <target> [install.sh]"}
INSTALL=${3:-"$ROOT/install.sh"}
[ -f "$ARCHIVE" ] || { echo "smoke: no archive at $ARCHIVE" >&2; exit 2; }
[ -f "$INSTALL" ] || { echo "smoke: no install.sh at $INSTALL" >&2; exit 2; }

TMP=$(mktemp -d)
SERVER=""
DAEMON=""

cleanup() {
  if [ -n "$DAEMON" ]; then kill "$DAEMON" 2>/dev/null || :; fi
  if [ -n "$SERVER" ]; then kill "$SERVER" 2>/dev/null || :; fi
  rm -rf "$TMP" 2>/dev/null || :
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

say() { printf 'smoke %s: %s\n' "$TARGET" "$*"; }
fail() { say "$*" >&2; exit 1; }

sha_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

# A mock release holding just this archive and its checksum list.
MOCK="$TMP/mock/releases/latest/download"
mkdir -p "$MOCK" "$TMP/home"
ASSET="veilbridge-$TARGET.tar.gz"
cp "$ARCHIVE" "$MOCK/$ASSET"
printf '%s  %s\n' "$(sha_of "$MOCK/$ASSET")" "$ASSET" > "$MOCK/SHASUMS256.txt"

PORT=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()')
python3 -m http.server "$PORT" --bind 127.0.0.1 --directory "$TMP/mock" >"$TMP/server.log" 2>&1 &
SERVER=$!
i=0
while ! curl -fsS "http://127.0.0.1:$PORT/releases/latest/download/SHASUMS256.txt" >/dev/null 2>&1; do
  i=$((i + 1))
  if [ "$i" -gt 100 ]; then
    cat "$TMP/server.log" >&2
    fail "the mock release server did not start"
  fi
  sleep 0.1
done

# Fake service managers: install.sh starts the boot service, and a smoke test must
# not load a real launchd/systemd unit on the machine running it.
mkdir -p "$TMP/fakebin"
printf '#!/bin/sh\nexit 0\n' > "$TMP/fakebin/launchctl"
printf '#!/bin/sh\nexit 0\n' > "$TMP/fakebin/systemctl"
chmod +x "$TMP/fakebin/launchctl" "$TMP/fakebin/systemctl"

# Install with the repository's install.sh against that mock release.
PREFIX="$TMP/prefix"
env -i PATH="$TMP/fakebin:$PATH" HOME="$TMP/home" TERM=dumb \
  VEILBRIDGE_BASE_URL="http://127.0.0.1:$PORT/releases" \
  VEILBRIDGE_PREFIX="$PREFIX" \
  sh "$INSTALL" >"$TMP/install.log" 2>&1 || {
    cat "$TMP/install.log" >&2
    fail "install.sh failed"
  }
[ -x "$PREFIX/veilbridge" ] || fail "no binary was installed"
VERSION_OUT=$("$PREFIX/veilbridge" --version 2>&1) || fail "the installed binary did not run"
case "$VERSION_OUT" in
  "veilbridge "*) say "installed: $VERSION_OUT" ;;
  *) fail "unexpected --version output: $VERSION_OUT" ;;
esac

# Start the daemon in its own temporary home and register a fake secret.
VBH="$TMP/vb"
HOME="$TMP/home" "$PREFIX/veilbridge" --home "$VBH" serve daemon >"$TMP/daemon.log" 2>&1 &
DAEMON=$!
i=0
while ! HOME="$TMP/home" "$PREFIX/veilbridge" --home "$VBH" status >/dev/null 2>&1; do
  i=$((i + 1))
  if [ "$i" -gt 100 ]; then
    cat "$TMP/daemon.log" >&2
    fail "the daemon did not start"
  fi
  sleep 0.1
done

FAKE="vb-smoke-not-a-real-secret-4c1f9a"
printf '%s\n' "$FAKE" | HOME="$TMP/home" "$PREFIX/veilbridge" --home "$VBH" secret add smoke-key >"$TMP/add.log" 2>&1 || {
  cat "$TMP/add.log" >&2
  fail "secret add failed"
}
printf 'token=%s\n' "$FAKE" > "$TMP/input.txt"
if HOME="$TMP/home" "$PREFIX/veilbridge" --home "$VBH" scan "$TMP/input.txt" >"$TMP/scan.out" 2>&1; then
  cat "$TMP/scan.out" >&2
  fail "scan did not find the registered secret"
else
  rc=$?
fi
[ "$rc" = 1 ] || { cat "$TMP/scan.out" >&2; fail "scan exited with $rc, expected 1"; }
say "daemon up, secret registered, scan found it"
say "ok"
