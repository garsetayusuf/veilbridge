#!/bin/sh
# Tests for install.sh: reliability and error paths. Every run uses a temporary HOME
# and a local mock release server, so it never touches the real HOME.
# Usage: sh scripts/test-install.sh [path to install.sh]   (default: the checkout's install.sh)
set -u

ROOT=$(cd "$(dirname "$0")/.." && pwd)
INSTALL=${1:-"$ROOT/install.sh"}
[ -f "$INSTALL" ] || { echo "test-install: no install.sh at $INSTALL" >&2; exit 2; }
command -v python3 >/dev/null 2>&1 || { echo "test-install: python3 is needed" >&2; exit 2; }
PYTHON=$(command -v python3)

TMP=$(mktemp -d)
BIN="$TMP/bin"
SERVER_PIDS=""
SLOW_PORT=""

cleanup() {
  for p in $SERVER_PIDS; do kill "$p" 2>/dev/null || :; done
  if [ -n "$SLOW_PORT" ] && command -v pkill >/dev/null 2>&1; then
    pkill -f "curl.*127.0.0.1:$SLOW_PORT/slow" 2>/dev/null || :
  fi
  rm -rf "$TMP" 2>/dev/null || :
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

PASS=0
FAIL=0
ok() { PASS=$((PASS + 1)); printf 'ok   %s\n' "$1"; }
bad() { FAIL=$((FAIL + 1)); printf 'FAIL %s\n' "$1"; }
# expect DESC CMD... -> ok when CMD succeeds; expect_not -> ok when CMD fails.
expect() { desc=$1; shift; if "$@"; then ok "$desc"; else bad "$desc"; fi; }
expect_not() { desc=$1; shift; if "$@"; then bad "$desc"; else ok "$desc"; fi; }
dir_empty() { [ -z "$(find "$1" -mindepth 1 -maxdepth 1 -print 2>/dev/null | head -1)" ]; }
no_new_bin() { [ -z "$(find "$1" -maxdepth 1 -name '.veilbridge.new.*' -print 2>/dev/null | head -1)" ]; }
binary_prints() { # binary substring
  got=$("$1" --version 2>&1) || return 1
  case "$got" in *"$2"*) return 0 ;; *) return 1 ;; esac
}
mode_of() { # file -> octal mode
  if stat -c %a "$1" >/dev/null 2>&1; then stat -c %a "$1"; else stat -f %Lp "$1"; fi
}
dir_list() { find "$1" -mindepth 1 -maxdepth 1 -print 2>/dev/null | tr '\n' ' '; }

# --- fake tools on PATH ----------------------------------------------------------
mkdir -p "$BIN"

# uname: Linux/x86_64 unless FAKE_OS / FAKE_ARCH say otherwise (the Darwin path test).
cat > "$BIN/uname" <<'EOF'
#!/bin/sh
case "${1:-}" in
  -s) echo "${FAKE_OS:-Linux}" ;;
  -m) echo "${FAKE_ARCH:-x86_64}" ;;
  *) echo unknown ;;
esac
EOF

chmod +x "$BIN/uname"

# --- mock release server -----------------------------------------------------------
cat > "$TMP/mockserver.py" <<'PY'
"""Mock release server for scripts/test-install.sh: files, 500s, and a slow stream."""
import http.server
import os
import socketserver
import sys
import time

ROOT = sys.argv[1]
PORTFILE = sys.argv[2]


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_HEAD(self):
        self._serve(False)

    def do_GET(self):
        self._serve(True)

    def _plain(self, code):
        self.send_response(code)
        self.send_header('Content-Length', '0')
        self.end_headers()

    def _serve(self, body):
        path = self.path.split('?', 1)[0]
        delayed = path.startswith('/delayed/')
        if delayed:
            path = path[len('/delayed'):]
        if path.startswith('/e500/'):
            return self._plain(500)
        if delayed:
            time.sleep(0.4)
        if path.startswith('/slow/'):
            self.send_response(200)
            self.send_header('Content-Length', str(50 * 1024 * 1024))
            self.end_headers()
            if not body:
                return
            chunk = b'\0' * 4096
            try:
                for _ in range(50 * 1024 * 1024 // 4096):
                    self.wfile.write(chunk)
                    self.wfile.flush()
                    time.sleep(0.2)
            except OSError:
                return
            return
        f = os.path.normpath(os.path.join(ROOT, path.lstrip('/')))
        if not f.startswith(ROOT) or not os.path.isfile(f):
            return self._plain(404)
        size = os.path.getsize(f)
        self.send_response(200)
        self.send_header('Content-Length', str(size))
        self.end_headers()
        if not body:
            return
        with open(f, 'rb') as fh:
            while True:
                chunk = fh.read(65536)
                if not chunk:
                    break
                self.wfile.write(chunk)


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


with Server(('127.0.0.1', 0), Handler) as srv:
    with open(PORTFILE, 'w') as fh:
        fh.write(str(srv.server_address[1]))
    srv.serve_forever()
PY

# Runs a command with stdout and stderr on a pseudo-terminal (so [ -t 2 ] is true).
cat > "$TMP/runpty.py" <<'PY'
"""Runs a command on a pty, writes its combined output (CR turned to LF) to a file,
and exits with the command's exit status."""
import os
import pty
import subprocess
import sys

out_path = sys.argv[1]
cmd = sys.argv[2:]
master, slave = pty.openpty()
def no_tty():
    os.setsid()


with open(out_path, 'wb') as out:
    proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=slave, stderr=slave, close_fds=True, preexec_fn=no_tty)
    os.close(slave)
    while True:
        try:
            data = os.read(master, 4096)
        except OSError:
            break
        if not data:
            break
        out.write(data.replace(b'\r', b'\n'))
    rc = proc.wait()
os.close(master)
sys.exit(rc)
PY

# Starts install.sh, waits for the test's go-ahead file, sends it one signal, and
# writes its exit status to a file. SIGINT is reset to its default first: a shell
# starts background jobs with SIGINT ignored, and the script must see a real one.
cat > "$TMP/sigrun.py" <<'PYRUN'
import os
import signal
import subprocess
import sys
import time

signal.signal(signal.SIGINT, signal.SIG_DFL)
sig = int(sys.argv[1])
out = sys.argv[2]
rcfile = sys.argv[3]
base = sys.argv[4]
install = sys.argv[5]
gofile = sys.argv[6]
bindir = sys.argv[7]
home = sys.argv[8]
env = {
    "PATH": bindir + ":/usr/bin:/bin:/usr/sbin:/sbin",
    "HOME": home,
    "TERM": "dumb",
    "FAKE_OS": "Linux",
    "FAKE_ARCH": "x86_64",
    "VEILBRIDGE_BASE_URL": base,
}
out_fh = open(out, "wb")
proc = subprocess.Popen(["sh", install], stdin=subprocess.DEVNULL, stdout=out_fh, stderr=subprocess.STDOUT, env=env)
deadline = time.time() + 20
while not os.path.exists(gofile):
    if time.time() > deadline:
        proc.kill()
        break
    time.sleep(0.05)
try:
    os.kill(proc.pid, sig)
except ProcessLookupError:
    pass
try:
    rc = proc.wait(timeout=5)
except subprocess.TimeoutExpired:
    proc.kill()
    rc = proc.wait()
out_fh.close()
with open(rcfile, "w") as fh:
    fh.write(str(rc))
PYRUN

# Runs a command with a controlling terminal so /dev/tty prompts work, answering
# the first prompt matching PROMPT with ANSWER.
cat > "$TMP/runtty.py" <<'PYTTY'
"""Runs a command with a controlling terminal so /dev/tty prompts work.
Usage: runtty.py OUT PROMPT=ANSWER [PROMPT=ANSWER ...] -- CMD...
Answers each prompt once, in order; a known prompt with no pair is answered 'n'."""
import fcntl
import os
import pty
import subprocess
import sys
import termios

out_path = sys.argv[1]
rest = sys.argv[2:]
sep = rest.index("--")
pairs = []
for a in rest[:sep]:
    k, _, v = a.partition("=")
    pairs.append((k.encode(), v.encode()))
cmd = rest[sep + 1:]
master, slave = pty.openpty()


def setup_tty():
    os.setsid()
    fcntl.ioctl(slave, termios.TIOCSCTTY, 0)


known = [b"Remove it? ", b"Set up now? "]
data = bytearray()
answered = set()
with open(out_path, "wb") as out:
    proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=slave, stderr=slave, preexec_fn=setup_tty, close_fds=True)
    os.close(slave)
    while True:
        try:
            chunk = os.read(master, 4096)
        except OSError:
            break
        if not chunk:
            break
        data.extend(chunk)
        for i, (prompt, answer) in enumerate(pairs):
            if i not in answered and prompt in data:
                os.write(master, answer + b"\n")
                answered.add(i)
        for prompt in known:
            if prompt in data and not any(p == prompt for p, _ in pairs) and prompt not in answered:
                os.write(master, b"n\n")
                answered.add(prompt)
    out.write(data.replace(b"\r", b"\n"))
os.close(master)
sys.exit(proc.wait())
PYTTY

start_server() { # root portfile -> prints the port
  python3 "$TMP/mockserver.py" "$1" "$2" >"$TMP/server.log" 2>&1 &
  SERVER_PIDS="$SERVER_PIDS $!"
  i=0
  while [ ! -s "$2" ]; do
    i=$((i + 1))
    [ "$i" -le 100 ] || { echo "test-install: mock server did not start" >&2; exit 2; }
    sleep 0.1
  done
  cat "$2"
}

sha_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

closed_port() {
  python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()'
}

# One archive per OS/processor pair, each naming its target so a test can see
# which asset was downloaded. The readable name is the one 0.8.8 and later publish.
asset_for() {
  case "$1" in
    x86_64-unknown-linux-gnu) printf 'veilbridge-linux-x86_64.tar.gz' ;;
    aarch64-unknown-linux-gnu) printf 'veilbridge-linux-aarch64.tar.gz' ;;
    x86_64-apple-darwin) printf 'veilbridge-macos-x86_64.tar.gz' ;;
    aarch64-apple-darwin) printf 'veilbridge-macos-aarch64.tar.gz' ;;
    *) printf 'veilbridge-%s.tar.gz' "$1" ;;
  esac
}
TARGETS="x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-apple-darwin aarch64-apple-darwin"
for target in $TARGETS; do
  mkdir -p "$TMP/asset-$target"
  cat > "$TMP/asset-$target/veilbridge" <<EOF
#!/bin/sh
if [ -n "\$INSTALL_TEST_SETUP_LOG" ]; then printf '%s\n' "\$*" >> "\$INSTALL_TEST_SETUP_LOG"; fi
echo "veilbridge 9.9.9 $target"
EOF
  chmod +x "$TMP/asset-$target/veilbridge"
  for d in "$TMP/good" "$TMP/bad"; do
    mkdir -p "$d/releases/latest/download"
    tar -czf "$d/releases/latest/download/$(asset_for "$target")" -C "$TMP/asset-$target" veilbridge
    printf '%s  %s\n' "$(sha_of "$d/releases/latest/download/$(asset_for "$target")")" "$(asset_for "$target")" >> "$d/releases/latest/download/SHASUMS256.txt"
  done
done
# The bad release has checksums that do not match.
zeros=$(printf '%064s' '' | tr ' ' '0')
: > "$TMP/bad/releases/latest/download/SHASUMS256.txt.new"
for target in $TARGETS; do
  printf '%s  %s\n' "$zeros" "$(asset_for "$target")" >> "$TMP/bad/releases/latest/download/SHASUMS256.txt.new"
done
mv "$TMP/bad/releases/latest/download/SHASUMS256.txt.new" "$TMP/bad/releases/latest/download/SHASUMS256.txt"

# A release whose binary cannot run (valid checksum, --version fails).
BADRUN_DIR="$TMP/good/badrun/releases/latest/download"
mkdir -p "$BADRUN_DIR" "$TMP/asset-bad"
printf '#!/bin/sh\necho "this binary cannot run" >&2\nexit 3\n' > "$TMP/asset-bad/veilbridge"
chmod +x "$TMP/asset-bad/veilbridge"
tar -czf "$BADRUN_DIR/veilbridge-x86_64-unknown-linux-gnu.tar.gz" -C "$TMP/asset-bad" veilbridge
printf '%s  %s\n' "$(sha_of "$BADRUN_DIR/veilbridge-x86_64-unknown-linux-gnu.tar.gz")" "veilbridge-x86_64-unknown-linux-gnu.tar.gz" > "$BADRUN_DIR/SHASUMS256.txt"

GOOD_PORT=$(start_server "$TMP/good" "$TMP/good.port")
BAD_PORT=$(start_server "$TMP/bad" "$TMP/bad.port")
GOOD_BASE="http://127.0.0.1:$GOOD_PORT/releases"
BAD_BASE="http://127.0.0.1:$BAD_PORT/releases"
BADRUN_BASE="http://127.0.0.1:$GOOD_PORT/badrun/releases"
NOPE_BASE="http://127.0.0.1:$GOOD_PORT/nope/releases"
E500_BASE="http://127.0.0.1:$GOOD_PORT/e500/releases"
DELAYED_BASE="http://127.0.0.1:$GOOD_PORT/delayed/releases"
SLOW_BASE="http://127.0.0.1:$GOOD_PORT/slow/releases"
TLS_BASE="https://127.0.0.1:$GOOD_PORT/releases"
SLOW_PORT="$GOOD_PORT"
CLOSED_PORT=$(closed_port)
CLOSED_BASE="http://127.0.0.1:$CLOSED_PORT/releases"

# --- running the installer ---------------------------------------------------------
OUT="$TMP/out.txt"
RC=0

# Runs a command with no controlling terminal (so /dev/tty prompts are skipped).
cat > "$TMP/notty.py" <<'PYNOTTY'
import os, sys
os.setsid()
os.execvp(sys.argv[1], sys.argv[1:])
PYNOTTY

run_any() { # script home [base_url]
  script=$1; home=$2; base=${3:-}
  OUT="$TMP/out.txt"
  env -i PATH="$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$home" TERM=dumb \
    FAKE_OS="${FAKE_OS:-Linux}" FAKE_ARCH="${FAKE_ARCH:-x86_64}" \
    VEILBRIDGE_BASE_URL="$base" \
    "$PYTHON" "$TMP/notty.py" sh "$script" > "$OUT" 2>&1 < /dev/null
  RC=$?
  printf '%s' "$RC" > "$TMP/rc"
}

run_install() { # home [base_url]
  run_any "$INSTALL" "$1" "${2:-}"
}

run_install_pty() { # home [base_url]
  home=$1; base=${2:-}
  OUT="$TMP/out.txt"
  env -i PATH="$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$home" TERM=dumb \
    FAKE_OS="${FAKE_OS:-Linux}" FAKE_ARCH="${FAKE_ARCH:-x86_64}" \
    VEILBRIDGE_BASE_URL="$base" \
    python3 "$TMP/runpty.py" "$OUT" sh "$INSTALL"
  RC=$?
}

count_in() { # file text -> occurrences
  if [ -f "$1" ]; then grep -cF -- "$2" "$1" 2>/dev/null || :; else echo 0; fi
}

path_lines() { # home label
  h=$1
  found=0
  for f in "$h/.zshrc" "$h/.bashrc" "$h/.bash_profile" "$h/.config/fish/config.fish"; do
    [ -f "$f" ] || continue
    if grep -qF "veilbridge/bin" "$f" 2>/dev/null; then
      found=1
      c=$(count_in "$f" "veilbridge/bin")
      expect "$2: PATH line once in $(basename "$f")" test "$c" = 1
    fi
  done
  expect "$2: a shell file has the PATH line" test "$found" = 1
}

# --- tests ---------------------------------------------------------------------------
test_install_twice() {
  H="$TMP/h1"; mkdir -p "$H"
  run_install "$H" "$GOOD_BASE"
  cp "$OUT" "$TMP/run1.out"
  expect "run 1 exits 0 (rc=$RC)" test "$RC" = 0
  expect "run 1 says where it installed" grep -qF "installed ~/.veilbridge/bin/veilbridge" "$TMP/run1.out"
  expect "run 1 prints the version" grep -qF "veilbridge 9.9.9" "$TMP/run1.out"
  expect "run 1 prints the next steps" grep -qF "next:" "$TMP/run1.out"
  expect "run 1 installs an executable" test -x "$H/.veilbridge/bin/veilbridge"
  path_lines "$H" "run 1"

  run_install "$H" "$GOOD_BASE"
  cp "$OUT" "$TMP/run2.out"
  expect "second run exits 0 (rc=$RC)" test "$RC" = 0
  expect "second run prints the version" grep -qF "veilbridge 9.9.9" "$TMP/run2.out"
  expect "second run prints the next steps" grep -qF "next:" "$TMP/run2.out"
  path_lines "$H" "run 2"

  HB="$TMP/h-badsum"; mkdir -p "$HB"
  run_install "$HB" "$BAD_BASE"
  expect "bad checksum exits 1 (got $RC)" test "$RC" = 1
  expect "bad checksum says so" grep -qF "checksum mismatch" "$OUT"
  expect_not "bad checksum installs nothing" test -e "$HB/.veilbridge/bin/veilbridge"
}

signal_case() { # signal expected-status
  sig=$1; want=$2
  case "$sig" in
    INT) num=2 ;;
    TERM) num=15 ;;
    *) echo "test-install: unknown signal $sig" >&2; exit 2 ;;
  esac
  H="$TMP/h-sig-$sig"; mkdir -p "$H"
  OUT="$TMP/sig-$sig.out"
  rcfile="$TMP/sig-$sig.rc"
  gofile="$TMP/sig-$sig.go"
  rm -f "$rcfile" "$gofile"
  python3 "$TMP/sigrun.py" "$num" "$OUT" "$rcfile" "$SLOW_BASE" "$INSTALL" "$gofile" "$BIN" "$H" &
  runner=$!
  i=0
  while ! grep -q "downloading" "$OUT" 2>/dev/null; do
    i=$((i + 1))
    [ "$i" -le 100 ] || break
    sleep 0.1
  done
  sleep 0.5
  curl_pid=$(pgrep -f "curl.*127.0.0.1:$GOOD_PORT/slow" 2>/dev/null | head -1)
  temp_dir=""
  expect "$sig: the download is running before the signal" test -n "$curl_pid"
  if [ -n "$curl_pid" ]; then
    out_file=$(ps -ww -p "$curl_pid" -o args= 2>/dev/null | tr ' ' '\n' | awk 'prev == "-o" { print; exit } { prev = $0 }')
    [ -n "$out_file" ] && temp_dir=$(dirname "$out_file")
  fi
  : > "$gofile"
  i=0
  while [ ! -s "$rcfile" ] && [ "$i" -lt 100 ]; do
    i=$((i + 1))
    sleep 0.1
  done
  rc=$(cat "$rcfile" 2>/dev/null || echo none)
  wait "$runner" 2>/dev/null || :
  expect "$sig: exits $want (got $rc)" test "$rc" = "$want"
  sleep 0.3
  if pgrep -f "curl.*127.0.0.1:$GOOD_PORT/slow" >/dev/null 2>&1; then
    bad "$sig: curl is still running"
    pkill -f "curl.*127.0.0.1:$GOOD_PORT/slow" 2>/dev/null || :
  else
    ok "$sig: curl stopped"
  fi
  expect_not "$sig: prints the missing-release message" grep -qF "no release" "$OUT"
  expect "$sig: found the temp dir from the curl command line" test -n "$temp_dir"
  if [ -n "$temp_dir" ]; then
    expect_not "$sig: temp dir removed" test -e "$temp_dir"
  fi
}

test_signals() {
  signal_case INT 130
  signal_case TERM 143
}

check_failure() { # tag base pattern want-hint(0/1) use-pty(0/1)
  tag=$1; base=$2; pattern=$3; hint=$4; pty=$5
  H="$TMP/h-err-$tag-$pty"; mkdir -p "$H"
  if [ "$pty" = 1 ]; then run_install_pty "$H" "$base"; else run_install "$H" "$base"; fi
  expect "$tag (pty=$pty): exits 1 (got $RC)" test "$RC" = 1
  if grep -qE -- "$pattern" "$OUT"; then
    ok "$tag (pty=$pty): message"
  else
    bad "$tag (pty=$pty): message /$pattern/ not in: $(tail -2 "$OUT" | tr '\n' ' ')"
  fi
  if [ "$hint" = 1 ]; then
    expect "$tag (pty=$pty): missing-release hint" grep -qF "no release at" "$OUT"
  else
    expect_not "$tag (pty=$pty): wrongly says no release" grep -qF "no release" "$OUT"
  fi
  expect_not "$tag (pty=$pty): installs nothing" test -e "$H/.veilbridge/bin/veilbridge"
}

test_download_errors() {
  for pty in 0 1; do
    check_failure 404 "$NOPE_BASE" "no release at" 1 "$pty"
    check_failure 500 "$E500_BASE" "500" 0 "$pty"
    check_failure refused "$CLOSED_BASE" "Failed to connect" 0 "$pty"
    check_failure tls "$TLS_BASE" "TLS|SSL|curl: \\(35\\)" 0 "$pty"
    check_failure badsum "$BAD_BASE" "checksum mismatch" 0 "$pty"
  done
}

test_truncation() {
  last=$(tail -n 1 "$INSTALL" | tr -d '\r')
  expect "the last line calls main (got: $last)" test "$last" = 'main "$@"'
  n=$(wc -l < "$INSTALL" | tr -d ' ')
  b=$(wc -c < "$INSTALL" | tr -d ' ')
  for cut in $((n / 4)) $((n / 2)) $((n * 3 / 4)) $((n - 1)); do
    if [ "$cut" -le 0 ] || [ "$cut" -ge "$n" ]; then continue; fi
    f="$TMP/trunc-l$cut.sh"
    head -n "$cut" "$INSTALL" > "$f"
    H="$TMP/h-trunc-l$cut"; mkdir -p "$H"
    run_any "$f" "$H" "$GOOD_BASE"
    if dir_empty "$H"; then ok "truncated at line $cut: HOME unchanged"; else bad "truncated at line $cut: HOME changed: $(dir_list "$H")"; fi
  done
  for cut in $((b / 3)) $((b * 2 / 3)); do
    f="$TMP/trunc-b$cut.sh"
    head -c "$cut" "$INSTALL" > "$f"
    H="$TMP/h-trunc-b$cut"; mkdir -p "$H"
    run_any "$f" "$H" "$GOOD_BASE"
    if dir_empty "$H"; then ok "truncated at byte $cut: HOME unchanged"; else bad "truncated at byte $cut: HOME changed: $(dir_list "$H")"; fi
  done
}

test_platform_targets() {
  for spec in "Linux x86_64" "Linux aarch64" "Darwin x86_64" "Darwin arm64"; do
    os=${spec%% *}; arch=${spec#* }
    case "$os/$arch" in
      Linux/x86_64) want="x86_64-unknown-linux-gnu" ;;
      Linux/aarch64) want="aarch64-unknown-linux-gnu" ;;
      Darwin/x86_64) want="x86_64-apple-darwin" ;;
      Darwin/arm64) want="aarch64-apple-darwin" ;;
    esac
    H="$TMP/h-target-$os-$arch"; mkdir -p "$H"
    FAKE_OS=$os; FAKE_ARCH=$arch
    run_install "$H" "$GOOD_BASE"
    FAKE_OS=Linux; FAKE_ARCH=x86_64
    expect "$os/$arch: exits 0 (rc=$RC)" test "$RC" = 0
    expect "$os/$arch: downloaded the $want asset" grep -qF "veilbridge 9.9.9 $want" "$OUT"
    expect "$os/$arch: installs the binary" test -x "$H/.veilbridge/bin/veilbridge"
    expect "$os/$arch: installed binary reports its target" binary_prints "$H/.veilbridge/bin/veilbridge" "veilbridge 9.9.9 $want"
    expect_not "$os/$arch: does not build from source" grep -qF "building from source" "$OUT"
  done
}

test_link_into_path() {
  H="$TMP/h-link"; mkdir -p "$H/home/.local/bin"
  env -i PATH="$H/home/.local/bin:$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$H/home" TERM=dumb \
    VEILBRIDGE_BASE_URL="$GOOD_BASE" "$PYTHON" "$TMP/notty.py" sh "$INSTALL" > "$OUT" 2>&1 < /dev/null
  rc=$?
  expect "link into PATH: exits 0 (rc=$rc)" test "$rc" = 0
  expect "link into PATH: says it linked" grep -qF "so this terminal can run it now" "$OUT"
  expect "link into PATH: the same shell's PATH finds it" test -x "$H/home/.local/bin/veilbridge"
  got=$("$H/home/.local/bin/veilbridge" --version 2>&1)
  expect "link into PATH: it runs the installed version (got: $got)" test "$got" = "veilbridge 9.9.9 x86_64-unknown-linux-gnu"

  # A file already there is never overwritten.
  H2="$TMP/h-link2"; mkdir -p "$H2/home/.local/bin"
  printf '#!/bin/sh\necho keep-me\n' > "$H2/home/.local/bin/veilbridge"
  chmod +x "$H2/home/.local/bin/veilbridge"
  env -i PATH="$H2/home/.local/bin:$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$H2/home" TERM=dumb \
    VEILBRIDGE_BASE_URL="$GOOD_BASE" "$PYTHON" "$TMP/notty.py" sh "$INSTALL" > "$OUT" 2>&1 < /dev/null
  expect "link into PATH: an existing binary is kept" grep -qF "keep-me" "$H2/home/.local/bin/veilbridge"
}

test_legacy_asset_names() {
  H="$TMP/h-legacy"; mkdir -p "$H"
  OLD="$TMP/legacy/releases/latest/download"; mkdir -p "$OLD"
  cp "$TMP/asset-x86_64-unknown-linux-gnu/veilbridge" "$TMP/legacy-bin"
  ( cd "$TMP/asset-x86_64-unknown-linux-gnu" && tar -czf "$OLD/veilbridge-x86_64-unknown-linux-gnu.tar.gz" veilbridge )
  printf '%s  %s\n' "$(sha_of "$OLD/veilbridge-x86_64-unknown-linux-gnu.tar.gz")" "veilbridge-x86_64-unknown-linux-gnu.tar.gz" > "$OLD/SHASUMS256.txt"
  OLD_PORT=$(start_server "$TMP/legacy" "$TMP/legacy.port")
  run_install "$H" "http://127.0.0.1:$(cat "$TMP/legacy.port")/releases"
  expect "legacy asset names: exits 0 (rc=$RC)" test "$RC" = 0
  expect "legacy asset names: installs the binary" binary_prints "$H/.veilbridge/bin/veilbridge" "veilbridge 9.9.9 x86_64-unknown-linux-gnu"
  kill "$OLD_PORT" 2>/dev/null || :
}

test_darwin_bash_profile() { # uname saying Darwin; the mock release has the Darwin archive
  H="$TMP/h-darwin"; mkdir -p "$H"
  printf 'export KEEP_ME=1\n' > "$H/.profile"
  FAKE_OS=Darwin
  FAKE_ARCH=arm64
  run_install "$H" "$GOOD_BASE"
  FAKE_OS=Linux
  FAKE_ARCH=x86_64
  expect "macOS path: exits 0 (rc=$RC)" test "$RC" = 0
  line="export PATH=\"$H/.veilbridge/bin:\$PATH\""
  expect "macOS path: PATH line added to the existing ~/.profile" grep -qF -- "$line" "$H/.profile"
  expect "macOS path: ~/.profile keeps its content" grep -qF "KEEP_ME=1" "$H/.profile"
  expect_not "macOS path: no ~/.bash_profile created to hide ~/.profile" test -e "$H/.bash_profile"
  expect "macOS path: installs the downloaded binary" test -x "$H/.veilbridge/bin/veilbridge"
  expect "macOS path: prints the version" grep -qF "veilbridge 9.9.9 aarch64-apple-darwin" "$OUT"

  H2="$TMP/h-darwin-existing"; mkdir -p "$H2"
  printf 'export FROM_PROFILE=1\n' > "$H2/.profile"
  printf 'export FROM_BASH_PROFILE=1\n' > "$H2/.bash_profile"
  FAKE_OS=Darwin
  FAKE_ARCH=arm64
  run_install "$H2" "$GOOD_BASE"
  FAKE_OS=Linux
  FAKE_ARCH=x86_64
  line2="export PATH=\"$H2/.veilbridge/bin:\$PATH\""
  expect "macOS path: an existing ~/.bash_profile is reused" grep -qF -- "$line2" "$H2/.bash_profile"
  expect_not "macOS path: ~/.profile untouched when ~/.bash_profile exists" grep -qF "veilbridge/bin" "$H2/.profile"
}

test_bad_binary_keeps_the_old_install() {
  H="$TMP/h-badrun"; mkdir -p "$H"
  run_install "$H" "$GOOD_BASE"
  expect "bad binary: a working install first (rc=$RC)" test "$RC" = 0
  before=$(cat "$H/.veilbridge/bin/veilbridge")
  run_install "$H" "$BADRUN_BASE"
  expect "bad binary: installer exits 1 (got $RC)" test "$RC" = 1
  expect "bad binary: shows the error" grep -qF "this binary cannot run" "$OUT"
  expect "bad binary: the old binary still runs" binary_prints "$H/.veilbridge/bin/veilbridge" "veilbridge 9.9.9 x86_64-unknown-linux-gnu"
  expect "bad binary: the old binary is unchanged" test "$(cat "$H/.veilbridge/bin/veilbridge")" = "$before"
  expect "bad binary: no temp file left beside it" no_new_bin "$H/.veilbridge/bin"
}

test_home_folder_private() {
  for mask in 022 002; do
    H="$TMP/h-perm-$mask"; mkdir -p "$H/.veilbridge"; chmod 755 "$H/.veilbridge"
    ( umask "$mask"; run_install "$H" "$GOOD_BASE" )
    expect "home folder (umask $mask): fixes an existing 0755 ~/.veilbridge to 0700 (got $(mode_of "$H/.veilbridge"))" test "$(mode_of "$H/.veilbridge")" = 700
    H2="$TMP/h-perm2-$mask"; mkdir -p "$H2"
    ( umask "$mask"; run_install "$H2" "$GOOD_BASE" )
    expect "home folder (umask $mask): a fresh ~/.veilbridge is created 0700 (got $(mode_of "$H2/.veilbridge"))" test "$(mode_of "$H2/.veilbridge")" = 700
    expect "home folder (umask $mask): the binary is installed inside it" test -x "$H2/.veilbridge/bin/veilbridge"
  done
  H3="$TMP/h-oldcopy"; mkdir -p "$H3/.local/bin"
  printf '#!/bin/sh\necho "veilbridge 0.1.0"\n' > "$H3/.local/bin/veilbridge"
  chmod +x "$H3/.local/bin/veilbridge"
  env -i PATH="$H3/.local/bin:$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$H3/home" TERM=dumb \
    VEILBRIDGE_BASE_URL="$GOOD_BASE" "$PYTHON" "$TMP/notty.py" sh "$INSTALL" > "$OUT" 2>&1 < /dev/null
  expect "older ~/.local/bin copy is kept without a terminal" test -e "$H3/.local/bin/veilbridge"
  expect "older ~/.local/bin copy is reported without a terminal" grep -qF "an older veilbridge is earlier on PATH: $H3/.local/bin/veilbridge (veilbridge 0.1.0)" "$OUT"
  expect "older copy: shows the command to remove it" grep -qF "rm $H3/.local/bin/veilbridge" "$OUT"
}

test_old_copy_on_path() { # A2/A3
  for answer in y n none; do
    H="$TMP/h-old-$answer"; mkdir -p "$H/.local/bin" "$H/home"
    printf '#!/bin/sh\necho "veilbridge 0.8.3"\n' > "$H/.local/bin/veilbridge"
    chmod +x "$H/.local/bin/veilbridge"
    [ "$answer" = y ] && reply=y || reply=n
    OUT="$TMP/old-$answer.out"
    if [ "$answer" = none ]; then
      env -i PATH="$H/.local/bin:$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$H/home" TERM=dumb \
        VEILBRIDGE_BASE_URL="$GOOD_BASE" "$PYTHON" "$TMP/notty.py" sh "$INSTALL" > "$OUT" 2>&1 < /dev/null
      RC=$?
    else
      env -i PATH="$H/.local/bin:$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$H/home" TERM=dumb \
        VEILBRIDGE_BASE_URL="$GOOD_BASE" \
        python3 "$TMP/runtty.py" "$OUT" "Remove it?=$reply" "Set up now?=n" -- sh "$INSTALL"
      RC=$?
    fi
    expect "old copy ($answer): exits 0 (rc=$RC)" test "$RC" = 0
    expect "old copy ($answer): shows the old path and version" grep -qF "$H/.local/bin/veilbridge (veilbridge 0.8.3)" "$OUT"
    if [ "$answer" = y ]; then
      expect_not "old copy (y): the old binary is removed" test -e "$H/.local/bin/veilbridge"
      expect "old copy (y): says what it removed" grep -qF "removed $H/.local/bin/veilbridge" "$OUT"
      resolved=$(env -i PATH="$H/.local/bin:$H/home/.veilbridge/bin:/usr/bin:/bin" sh -c 'command -v veilbridge')
      expect "old copy (y): after reload, veilbridge is the new binary" test "$resolved" = "$H/home/.veilbridge/bin/veilbridge"
    else
      expect "old copy ($answer): leaves the old binary in place" test -x "$H/.local/bin/veilbridge"
      expect "old copy ($answer): tells the user what to do" grep -qF "$H/.local/bin/veilbridge" "$OUT"
    fi
  done
}

test_path_with_spaces_and_previous_versions() {
  H="$TMP/home with space"; mkdir -p "$H" "$TMP/shellbin"
  for shname in zsh fish; do
    printf '#!/bin/sh\nexit 0\n' > "$TMP/shellbin/$shname"
    chmod +x "$TMP/shellbin/$shname"
  done
  OUT="$TMP/out.txt"
  env -i PATH="$TMP/shellbin:$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$H" TERM=dumb \
    FAKE_OS=Linux FAKE_ARCH=x86_64 VEILBRIDGE_BASE_URL="$GOOD_BASE" \
    "$PYTHON" "$TMP/notty.py" sh "$INSTALL" > "$OUT" 2>&1 < /dev/null
  RC=$?
  expect "path with spaces: exits 0 (rc=$RC)" test "$RC" = 0
  expect "path with spaces: installs the binary" binary_prints "$H/.veilbridge/bin/veilbridge" "veilbridge 9.9.9 x86_64-unknown-linux-gnu"
  expect "path with spaces: PATH line is quoted in .zshrc" grep -qF "export PATH=\"$H/.veilbridge/bin:\$PATH\"" "$H/.zshrc"
  expect "path with spaces: PATH line is quoted in .bashrc" grep -qF "export PATH=\"$H/.veilbridge/bin:\$PATH\"" "$H/.bashrc"
  expect "path with spaces: PATH line is quoted in fish config" grep -qF "fish_add_path \"$H/.veilbridge/bin\"" "$H/.config/fish/config.fish"

  H2="$TMP/h-oldver"; mkdir -p "$H2/.veilbridge/bin"
  printf '#!/bin/sh\necho "veilbridge 0.8.5"\n' > "$H2/.veilbridge/bin/veilbridge"
  chmod +x "$H2/.veilbridge/bin/veilbridge"
  run_install "$H2" "$GOOD_BASE"
  expect "older version present: exits 0 (rc=$RC)" test "$RC" = 0
  expect "older version present: replaced with the new binary" binary_prints "$H2/.veilbridge/bin/veilbridge" "veilbridge 9.9.9 x86_64-unknown-linux-gnu"

  H3="$TMP/h-keep-old"; mkdir -p "$H3/.veilbridge/bin"
  printf '#!/bin/sh\necho "veilbridge 0.8.5"\n' > "$H3/.veilbridge/bin/veilbridge"
  chmod +x "$H3/.veilbridge/bin/veilbridge"
  run_install "$H3" "$NOPE_BASE"
  expect "a failed download exits 1 (rc=$RC)" test "$RC" = 1
  expect "a failed download leaves the previous install working" binary_prints "$H3/.veilbridge/bin/veilbridge" "veilbridge 0.8.5"
}

test_setup_prompt() {
  for answer in yes no none; do
    H="$TMP/h-setup-$answer"; mkdir -p "$H"
    LOG="$TMP/setup-$answer.log"; : > "$LOG"
    OUT="$TMP/setup-$answer.out"
    if [ "$answer" = none ]; then
      env -i PATH="$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$H" TERM=dumb \
        VEILBRIDGE_BASE_URL="$GOOD_BASE" INSTALL_TEST_SETUP_LOG="$LOG" \
        "$PYTHON" "$TMP/notty.py" sh "$INSTALL" > "$OUT" 2>&1 < /dev/null
      RC=$?
    else
      [ "$answer" = yes ] && reply="" || reply="n"
      env -i PATH="$BIN:/usr/bin:/bin:/usr/sbin:/sbin" HOME="$H" TERM=dumb \
        VEILBRIDGE_BASE_URL="$GOOD_BASE" INSTALL_TEST_SETUP_LOG="$LOG" \
        python3 "$TMP/runtty.py" "$OUT" "Set up now?=$reply" -- sh "$INSTALL"
      RC=$?
    fi
    expect "setup prompt ($answer): exits 0 (rc=$RC)" test "$RC" = 0
    if [ "$answer" = yes ]; then
      expect "setup prompt (yes): asks on the terminal" grep -qF "Set up now? [Y/n]" "$OUT"
      expect "setup prompt (yes): runs setup --yes" grep -qF "setup --yes" "$LOG"
    else
      expect_not "setup prompt ($answer): does not run setup" grep -qF "setup --yes" "$LOG"
      if [ "$answer" = none ]; then
        expect_not "setup prompt (none): does not prompt without a terminal" grep -qF "Set up now?" "$OUT"
      else
        expect "setup prompt (no): says setup was skipped" grep -qF "setup skipped" "$OUT"
      fi
    fi
  done
}

test_pty_progress_quiet() {
  H="$TMP/h-delayed"; mkdir -p "$H"
  run_install_pty "$H" "$DELAYED_BASE"
  expect "pty download: exits 0 (rc=$RC)" test "$RC" = 0
  expect "pty download: installs the binary" test -x "$H/.veilbridge/bin/veilbridge"
  expect "pty download: shows the finished bar" grep -qF "100% done" "$OUT"
  expect_not "pty download: no 'No such file or directory' from the progress loop" grep -qF "No such file or directory" "$OUT"
}

test_install_twice
test_signals
test_download_errors
test_truncation
test_platform_targets
test_darwin_bash_profile
test_link_into_path
test_legacy_asset_names
test_bad_binary_keeps_the_old_install
test_home_folder_private
test_old_copy_on_path
test_path_with_spaces_and_previous_versions
test_setup_prompt
test_pty_progress_quiet

printf '\n%d passed, %d failed\n' "$PASS" "$FAIL"
[ "$FAIL" = 0 ]
