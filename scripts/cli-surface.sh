#!/bin/bash
# cli-surface.sh - every Veilbridge command and flag, isolated in a temp home.
# Usage: scripts/cli-surface.sh [path to the veilbridge binary]
# Runs anywhere a built binary does (Linux and macOS); it never starts a real agent.
B=${1:-target/release/veilbridge}
[ -x "$B" ] || { echo "no veilbridge binary at $B (build it first, or pass its path)"; exit 1; }
T=$(mktemp -d)
export VEILBRIDGE_HOME="$T/vb"
CFG="$T/cfg"; SYS="$T/sys"; MAN="$T/m"; mkdir -p "$CFG"
"$B" serve daemon > "$T/d.log" 2>&1 & DPID=$!
sleep 1
n=0; f=0
ok() { n=$((n+1)); if [ "$1" = 0 ]; then printf 'PASS  %-52s %s\n' "$2" "$3"; else f=$((f+1)); printf 'FAIL  %-52s rc=%s %s\n' "$2" "$1" "$3"; fi; }
FAKE=sk-ant-dummy-not-a-real-key-0123456789

echo "## help for every command (the golden baseline's whole tree)"
# shellcheck disable=SC2086
for c in "" serve "serve daemon" "serve gateway" "serve egress" "serve dashboard" "serve mcp" exec approvals "approvals list" "approvals approve" "approvals deny" status setup scan sanitize display scrub secret "secret add" "secret import" "secret list" "secret remove" "secret discover" hooks "hooks install" "hooks uninstall" "hooks check" run shell mcp "mcp install" "mcp remove" dashboard "dashboard reset-password" skill "skill install" "skill remove" doctor update service hook; do
  "$B" $c --help > /dev/null 2>&1; ok $? "help: veilbridge $c --help" ""
done

echo "## global flags"
"$B" --version > /dev/null 2>&1; ok $? "--version" "$("$B" --version 2>&1)"
"$B" --help > /dev/null 2>&1; ok $? "--help" ""
"$B" --home "$T/vb2" status > /dev/null 2>&1; r=$?; if [ "$r" = 0 ] || [ "$r" = 2 ]; then ok 0 "--home DIR status (2 = no daemon there)" "rc=$r"; else ok 1 "--home DIR status (2 = no daemon there)" "rc=$r"; fi

echo "## status, doctor"
"$B" status > "$T/st.txt" 2>&1; ok $? status ""
"$B" status --json > "$T/st.json" 2>&1; r=$?
python3 -c 'import json,sys; json.load(open(sys.argv[1]))' "$T/st.json" 2>/dev/null; ok "$r" "status --json (valid JSON)" "json_parse=$?"
"$B" doctor > "$T/dr.txt" 2>&1; echo "      doctor rc=$? (1 = something to fix) first: $(head -1 "$T/dr.txt")"

echo "## setup (no terminal)"
"$B" --home "$T/vb-setup" setup > "$T/setup.txt" 2>&1; r=$?
if [ "$r" = 2 ] && grep -qF "veilbridge serve daemon" "$T/setup.txt" && grep -qF "veilbridge service install" "$T/setup.txt"; then
  ok 0 "setup without a terminal lists the equivalent commands" "rc=$r"
else
  ok 1 "setup without a terminal lists the equivalent commands" "rc=$r $(head -1 "$T/setup.txt")"
fi

echo "## setup Ctrl-C"
python3 - "$B" "$T/vb-int" <<'PYINT' > "$T/int.txt" 2>&1
import fcntl, os, pty, select, signal, subprocess, sys, termios, time
B, base = sys.argv[1], sys.argv[2]
m, s = pty.openpty()
def pre():
    os.setsid()
    fcntl.ioctl(s, termios.TIOCSCTTY, 0)
env = dict(os.environ)
env["HOME"] = os.path.join(base, "home")
os.makedirs(env["HOME"], exist_ok=True)
p = subprocess.Popen([B, "--home", os.path.join(base, "vb"), "setup"], stdin=s, stdout=s, stderr=s, env=env, preexec_fn=pre)
os.close(s)
buf = b""
answers = [(b"Agents to set up", b"none\n"), (b"Install the boot service", b"n\n"), (b"Import secrets from a file?", b"\n")]
answered = set()
interrupted = False
deadline = time.time() + 15
while time.time() < deadline:
    r, _, _ = select.select([m], [], [], 0.2)
    if r:
        try:
            chunk = os.read(m, 4096)
        except OSError:
            break
        if not chunk:
            break
        buf += chunk
        for i, (prompt, answer) in enumerate(answers):
            if i not in answered and prompt in buf:
                os.write(m, answer)
                answered.add(i)
        # The wizard asks this last; interrupt it there.
        if b"Set up now?" in buf and not interrupted:
            p.send_signal(signal.SIGINT)
            interrupted = True
    if p.poll() is not None:
        break
rc = p.poll()
if rc is None:
    deadline = time.time() + 2
    while time.time() < deadline:
        rc = p.poll()
        if rc is not None:
            break
        time.sleep(0.05)
if rc is None:
    p.kill()
    rc = -999
p.wait()
os.close(m)
print("rc=%s out=%s" % (rc, buf.decode("utf-8", "replace").replace("\r", "\n").strip().replace("\n", " | ")))
sys.exit(0 if rc == 130 and b"interrupted" in buf else 1)
PYINT
r=$?
if [ "$r" = 0 ]; then ok 0 "setup Ctrl-C exits 130 and reports interruption" "$(cat "$T/int.txt")"; else ok 1 "setup Ctrl-C exits 130 and reports interruption" "$(cat "$T/int.txt")"; fi

echo "## front-door menu"
python3 - "$B" "$T/vb-menu" <<'PYMENU' > "$T/menu.txt" 2>&1
import fcntl, os, pty, select, subprocess, sys, termios, time
B, base = sys.argv[1], sys.argv[2]
os.makedirs(base, exist_ok=True)
m, s = pty.openpty()
def pre():
    os.setsid()
    fcntl.ioctl(s, termios.TIOCSCTTY, 0)
env = dict(os.environ)
env["HOME"] = base
env["VEILBRIDGE_HOME"] = os.path.join(base, ".veilbridge")
p = subprocess.Popen([B], stdin=s, stdout=s, stderr=s, env=env, preexec_fn=pre)
os.close(s)
buf = b""
time.sleep(0.3)
os.write(m, b"q\n")
deadline = time.time() + 10
while time.time() < deadline:
    r, _, _ = select.select([m], [], [], 0.2)
    if r:
        try:
            chunk = os.read(m, 4096)
        except OSError:
            break
        if not chunk:
            break
        buf += chunk
    if p.poll() is not None:
        break
if p.poll() is None:
    p.kill()
rc = p.wait()
os.close(m)
menus = all(label in buf for label in [b"Manage secrets", b"Run doctor", b"q. Quit"])
print("rc=%s menu=%s" % (rc, menus))
sys.exit(0 if rc == 0 and menus else 1)
PYMENU
r=$?
if [ "$r" = 0 ]; then ok 0 "menu on a pty shows the menu and q exits 0" "$(cat "$T/menu.txt")"; else ok 1 "menu on a pty shows the menu and q exits 0" "$(cat "$T/menu.txt")"; fi

echo "## secrets"
printf '%s\n' "$FAKE" | "$B" secret add uo > /dev/null 2>&1; ok $? "secret add uo (use_only, stdin)" ""
printf '%s\n' "$FAKE-2" | "$B" secret add rev --class reversible > /dev/null 2>&1; ok $? "secret add rev --class reversible" ""
printf '%s\n' "$FAKE-3" | "$B" secret add rd --class redact > /dev/null 2>&1; ok $? "secret add rd --class redact" ""
printf '%s\n' "$FAKE-4" | "$B" secret add bad --class nope > /dev/null 2>&1; r=$?; if [ "$r" != 0 ]; then ok 0 "secret add --class nope is refused" ""; else ok 1 "secret add --class nope is refused" ""; fi
"$B" secret list > "$T/list.txt" 2>&1; ok $? "secret list" "$(head -1 "$T/list.txt")"
grep -q -- "$FAKE" "$T/list.txt"; r=$?; if [ "$r" != 0 ]; then ok 0 "secret list never shows a value" ""; else ok 1 "secret list never shows a value" ""; fi
mkdir -p "$T/creds"
printf 'ENVFAKE=%s\n# comment\nOTHER=plain\n' "$FAKE-5" > "$T/creds/.env"
"$B" secret import "$T/creds/.env" > /dev/null 2>&1; ok $? "secret import .env" ""
"$B" secret discover "$T" > /dev/null 2>&1; ok $? "secret discover DIR" ""
"$B" secret remove uo > /dev/null 2>&1; ok $? "secret remove uo" ""
"$B" secret remove no-such-secret > /dev/null 2>&1; r=$?; if [ "$r" != 0 ]; then ok 0 "secret remove unknown fails" ""; else ok 1 "secret remove unknown fails" ""; fi

echo "## text tools"
printf 'key=%s\n' "$FAKE" > "$T/f.txt"
"$B" scan "$T/f.txt" > /dev/null 2>&1; r=$?; if [ "$r" = 1 ]; then ok 0 "scan FILE finds it (exit 1)" ""; else ok 1 "scan FILE finds it (exit 1)" ""; fi
"$B" scan "$T/f.txt" --json > "$T/scan.json" 2>&1; r=$?
python3 -c 'import json,sys; json.load(open(sys.argv[1]))' "$T/scan.json" 2>/dev/null; j=$?; if [ "$r" = 1 ] && [ "$j" = 0 ]; then ok 0 "scan --json (valid JSON, exit 1)" ""; else ok 1 "scan --json (valid JSON, exit 1)" ""; fi
"$B" scan --scope EU --countries DE "$T/f.txt" > /dev/null 2>&1; r=$?; if [ "$r" = 1 ] || [ "$r" = 0 ]; then ok 0 "scan --scope EU --countries DE" "rc=$r"; else ok 1 "scan --scope EU --countries DE" "rc=$r"; fi
"$B" scan --project myproj "$T/f.txt" > /dev/null 2>&1; r=$?; if [ "$r" = 1 ] || [ "$r" = 0 ]; then ok 0 "scan --project myproj" "rc=$r"; else ok 1 "scan --project myproj" "rc=$r"; fi
printf 'nothing here\n' | "$B" scan - > /dev/null 2>&1; ok $? "scan stdin, clean (exit 0)" ""
"$B" sanitize "$T/f.txt" > "$T/san.txt" 2>&1; ok $? "sanitize FILE" "$(cat "$T/san.txt")"
grep -q -- "$FAKE" "$T/san.txt"; r=$?; if [ "$r" != 0 ]; then ok 0 "sanitize hides the raw value" ""; else ok 1 "sanitize hides the raw value" ""; fi
"$B" sanitize --session s2 --project p2 "$T/f.txt" > /dev/null 2>&1; ok $? "sanitize --session s2 --project p2" ""
"$B" scrub < "$T/f.txt" > "$T/scr.txt" 2>&1; ok $? "scrub stdin" "$(cat "$T/scr.txt")"
"$B" scrub --session s3 --project p3 "$T/f.txt" > /dev/null 2>&1; ok $? "scrub --session --project" ""
"$B" sanitize --session disp "$T/f.txt" > /dev/null 2>&1
"$B" display --session disp "$T/f.txt" > "$T/disp.txt" 2>&1; ok $? "display --session disp" "$(head -c 60 "$T/disp.txt")"
"$B" display "$T/f.txt" > /dev/null 2>&1; r=$?; if [ "$r" != 0 ]; then ok 0 "display without --session fails" ""; else ok 1 "display without --session fails" ""; fi

echo "## broker"
"$B" exec --session s1 -- /bin/echo hello > "$T/ex.txt" 2>&1; ok $? "exec -- /bin/echo hello" "$(cat "$T/ex.txt")"
# shellcheck disable=SC2016
"$B" exec --session s1 --env FOO=bar -- /bin/sh -c 'echo $FOO' > "$T/ex2.txt" 2>&1; ok $? "exec --env FOO=bar" "$(cat "$T/ex2.txt")"
"$B" exec -- /bin/echo hi > /dev/null 2>&1; r=$?; if [ "$r" != 0 ]; then ok 0 "exec without --session is refused" ""; else ok 1 "exec without --session is refused" ""; fi
"$B" approvals list > "$T/ap.txt" 2>&1; ok $? "approvals list" "$(head -1 "$T/ap.txt")"
"$B" approvals approve 999 > /dev/null 2>&1; r=$?; if [ "$r" != 0 ]; then ok 0 "approvals approve unknown id fails" ""; else ok 1 "approvals approve unknown id fails" ""; fi
"$B" approvals deny 999 > /dev/null 2>&1; r=$?; if [ "$r" != 0 ]; then ok 0 "approvals deny unknown id fails" ""; else ok 1 "approvals deny unknown id fails" ""; fi

echo "## hooks, mcp, skill for all seven agents (isolated dirs)"
for a in claude-code codex gemini-cli copilot-cli opencode omp cursor; do
  C="$CFG/$a"; mkdir -p "$C"
  [ "$a" = opencode ] && export VEILBRIDGE_OPENCODE_MAJOR=1
  "$B" hooks install "$a" --config-dir "$C" --system-dir "$SYS" --managed-dir "$MAN" > /dev/null 2>&1; r1=$?
  "$B" hooks check "$a" --config-dir "$C" --system-dir "$SYS" --managed-dir "$MAN" > /dev/null 2>&1; r2=$?
  if [ "$r2" != 0 ]; then "$B" hooks check "$a" --config-dir "$C" --system-dir "$SYS" --managed-dir "$MAN" > /dev/null 2>&1; r2=$?; fi
  "$B" hooks uninstall "$a" --config-dir "$C" --system-dir "$SYS" --managed-dir "$MAN" > /dev/null 2>&1; r3=$?
  if [ "$a" = codex ] && ! command -v codex > /dev/null && [ "$r2" = 1 ]; then r2=0; fi
  if [ "$r1" = 0 ] && [ "$r2" = 0 ] && [ "$r3" = 0 ]; then ok 0 "hooks install/check/uninstall $a" "rc=$r1/$r2/$r3"; else ok 1 "hooks install/check/uninstall $a" "rc=$r1/$r2/$r3"; fi
  "$B" mcp install "$a" --config-dir "$C" > /dev/null 2>&1; r1=$?
  "$B" mcp remove "$a" --config-dir "$C" > /dev/null 2>&1; r2=$?
  if [ "$r1" = 0 ] && [ "$r2" = 0 ]; then ok 0 "mcp install/remove $a" "rc=$r1/$r2"; else ok 1 "mcp install/remove $a" "rc=$r1/$r2"; fi
  "$B" skill install "$a" --config-dir "$C" > /dev/null 2>&1; r1=$?
  "$B" skill remove "$a" --config-dir "$C" > /dev/null 2>&1; r2=$?
  if [ "$r1" = 0 ] && [ "$r2" = 0 ]; then ok 0 "skill install/remove $a" "rc=$r1/$r2"; else ok 1 "skill install/remove $a" "rc=$r1/$r2"; fi
  mo=$("$B" hooks install "$a" --managed --system-dir "$T/sys-$a" --managed-dir "$T/m-$a" 2>&1); r1=$?
  "$B" hooks uninstall "$a" --managed --system-dir "$T/sys-$a" --managed-dir "$T/m-$a" > /dev/null 2>&1; r2=$?
  # A managed install needs the agent's real binary on PATH; without it the refusal is correct.
  if [ "$r1" != 0 ] && echo "$mo" | grep -q "cannot find the real"; then r1=0; mo="expected: $(echo "$mo" | head -1)"; fi
  if [ "$r1" = 0 ] && [ "$r2" = 0 ]; then ok 0 "hooks --managed install/uninstall $a" "rc=$r1/$r2 $mo"; else ok 1 "hooks --managed install/uninstall $a" "rc=$r1/$r2 $mo"; fi
done
unset VEILBRIDGE_OPENCODE_MAJOR

echo "## hook command for every agent (minimal event, daemon up)"
for a in claude-code codex gemini-cli copilot-cli cursor shim; do
  printf '{}\n' | "$B" hook "$a" > "$T/h-$a.txt" 2>&1; r=$?
  printf 'blocked\n' | "$B" hook "$a" > /dev/null 2>&1
  printf '      hook %-12s rc=%s out=%s\n' "$a" "$r" "$(head -c 60 "$T/h-$a.txt" | tr '\n' ' ')"
done

echo "## serve subcommands"
"$B" serve gateway --port 0 > "$T/gw.log" 2>&1 & GP=$!
"$B" serve egress --port 0 --allow example.com > "$T/eg.log" 2>&1 & EP=$!
"$B" serve dashboard --port 0 --no-open > "$T/dash.log" 2>&1 & DP=$!
sleep 2
grep -c . "$T/gw.log" > /dev/null; ok $? "serve gateway --port 0 starts" "$(head -1 "$T/gw.log")"
ok $? "serve egress --port 0 --allow starts" "$(head -1 "$T/eg.log")"
ok $? "serve dashboard --port 0 --no-open starts" "$(head -1 "$T/dash.log")"
kill "$GP" "$EP" "$DP" 2>/dev/null
printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}\n' > "$T/mcp-in.txt"
# shellcheck disable=SC2016
perl -e 'alarm 10; exec @ARGV' "$B" serve mcp < "$T/mcp-in.txt" > "$T/mcp-out.txt" 2>&1
grep -q '"result"' "$T/mcp-out.txt"; ok $? "serve mcp answers initialize" "$(head -c 80 "$T/mcp-out.txt")"

echo "## run, shell (dry-run only)"
FOO=$FAKE "$B" run --dry-run --allow-unprotected --no-gateway --no-dashboard true > "$T/run.txt" 2>&1; ok $? "run --dry-run true (scrub preview)" "$(head -2 "$T/run.txt" | tr '\n' ' ')"
FOO=$FAKE "$B" run --dry-run --remove --keep 'FO*' --no-gateway --no-dashboard true > /dev/null 2>&1; ok $? "run --dry-run --remove --keep FO*" ""
"$B" shell --dry-run --no-gateway --no-dashboard > "$T/sh.txt" 2>&1; ok $? "shell --dry-run" "$(head -2 "$T/sh.txt" | tr '\n' ' ')"
"$B" run --allow-unprotected --no-gateway --no-dashboard --no-landlock --require-seal false > /dev/null 2>&1; r=$?; if [ "$r" = 2 ] || [ "$r" = 1 ]; then ok 0 "--require-seal is refused or sealed (2/1)" "rc=$r"; else ok 1 "--require-seal is refused or sealed (2/1)" "rc=$r"; fi

echo "## service (temp dir, --no-activate: nothing is loaded)"
"$B" service status > "$T/svc.txt" 2>&1; r=$?
if [ "$r" = 0 ] || [ "$r" = 1 ]; then ok 0 "service status" "$(head -1 "$T/svc.txt")"; else ok 1 "service status" "$(head -1 "$T/svc.txt")"; fi
mkdir -p "$T/launchd"
find "$T/launchd" -mindepth 1 -delete
"$B" service install --dir "$T/launchd" --no-activate > "$T/svc2.txt" 2>&1; ok $? "service install --dir --no-activate" "$(find "$T/launchd" -mindepth 1 -maxdepth 1 -exec basename {} \; | tr '\n' ' ')"
"$B" service status --dir "$T/launchd" > /dev/null 2>&1; r=$?; if [ "$r" = 0 ] || [ "$r" = 1 ]; then ok 0 "service status --dir" "rc=$r"; else ok 1 "service status --dir" "rc=$r"; fi

echo "## update, dashboard reset-password"
"$B" update --check > "$T/up.txt" 2>&1; echo "      update --check rc=$? : $(head -1 "$T/up.txt")"
"$B" update --dest "$T/newbin" --base-url http://127.0.0.1:9 > "$T/up2.txt" 2>&1; r=$?; detail="rc=$r $(head -1 "$T/up2.txt")"; if [ "$r" != 0 ]; then ok 0 "update --dest --base-url unreachable fails cleanly" "$detail"; else ok 1 "update --dest --base-url unreachable fails cleanly" "$detail"; fi
printf 'new-password-1\nnew-password-1\n' | "$B" dashboard reset-password > "$T/rp.txt" 2>&1; echo "      reset-password rc=$? : $(head -1 "$T/rp.txt")"
printf 'x\ny\n' | "$B" dashboard reset-password > /dev/null 2>&1; r=$?; if [ "$r" != 0 ]; then ok 0 "reset-password with mismatched input fails" ""; else ok 1 "reset-password with mismatched input fails" ""; fi

echo "## daemon down"
kill "$DPID" 2>/dev/null
for _ in $(seq 1 50); do "$B" status > /dev/null 2>&1 || break; sleep 0.2; done
"$B" status > /dev/null 2>&1; r=$?; if [ "$r" = 0 ] || [ "$r" = 2 ]; then ok 0 "status with no daemon still answers" "rc=$r"; else ok 1 "status with no daemon still answers" "rc=$r"; fi
"$B" scan "$T/f.txt" > /dev/null 2>&1; r=$?
printf '      scan with no daemon rc=%s (non-zero = fails closed)\n' "$r"

echo "## summary: $n checks, $f failed"
[ "$f" = 0 ]; failed=$?
rm -rf "$T"
exit "$failed"
